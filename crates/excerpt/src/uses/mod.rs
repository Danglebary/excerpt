use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use tree_sitter::Node;

use crate::item::{self, ByteRange, Item, NameRange};
use crate::language::Language;
use crate::query::{self, QueryFault};
use crate::report;

mod rust;
mod typescript;

pub const USE_LINE_BYTES_MAX: usize = 200;
const PATH_SEGMENTS_MAX: usize = 64;
const PRIVATE_NAME_PREFIX: char = '#';
const DOLLAR: char = '$';
const IDENTIFIER_START_EXTRAS: [char; 2] = ['_', DOLLAR];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    segments: Vec<String>,
}

pub struct Search<'search> {
    pub language: Language,
    pub path: &'search str,
    pub text: &'search str,
    pub name: &'search Name,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileUses {
    Screened,
    Searched(Uses),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uses {
    pub lines: Vec<UseLine>,
    pub other_use_lines: Vec<usize>,
    pub text_match_lines: Vec<usize>,
    pub first_error_line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseLine {
    pub number: usize,
    pub text: String,
    pub extent: Extent,
    pub enclosing: Enclosing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    Whole,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Enclosing {
    Item(String),
    File,
}

/// # Errors
///
/// Returns the fault when the text holds no name, a separator with nothing on one side, a
/// leading kind keyword, or a segment that is not one identifier.
///
/// # Panics
///
/// When a name parsed with a kind holds no whitespace to split the kind's keyword at, or a
/// parsed name holds no segment.
pub fn parse(text: &str) -> Result<Name, QueryFault> {
    let query = query::parse(text)?;
    let named = name_of(query.segments());
    if query.kind().is_none() {
        return named;
    }
    let Some((keyword, rest)) = text.trim().split_once(char::is_whitespace) else {
        unreachable!("a kind keyword is split off at whitespace");
    };
    assert!(!keyword.is_empty(), "a kind keyword is a word");
    match named {
        Ok(_) => Err(QueryFault::LeadingKind {
            keyword: keyword.to_owned(),
            name: rest.trim().to_owned(),
        }),
        Err(_) => Err(QueryFault::LeadingKindBeforeNoName {
            keyword: keyword.to_owned(),
        }),
    }
}

fn name_of(segments: &[String]) -> Result<Name, QueryFault> {
    assert!(!segments.is_empty(), "a parsed name holds a segment");
    for segment in segments {
        if !is_one_identifier(segment) {
            return Err(QueryFault::NotOneIdentifier(segment.clone()));
        }
    }
    let name = Name {
        segments: segments.to_vec(),
    };
    assert!(
        name.segments.len() == segments.len(),
        "a name keeps every segment"
    );
    Ok(name)
}

fn is_one_identifier(segment: &str) -> bool {
    assert!(!segment.is_empty(), "a parsed segment holds a character");
    let unprefixed = segment.strip_prefix(PRIVATE_NAME_PREFIX).unwrap_or(segment);
    let mut characters = unprefixed.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if is_identifier_start(first) {
        characters.all(is_identifier_continue)
    } else {
        false
    }
}

fn is_identifier_start(character: char) -> bool {
    unicode_ident::is_xid_start(character) || IDENTIFIER_START_EXTRAS.contains(&character)
}

fn is_identifier_continue(character: char) -> bool {
    unicode_ident::is_xid_continue(character) || character == DOLLAR
}

impl Name {
    #[must_use]
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    #[must_use]
    pub fn last(&self) -> &str {
        let Some(last) = self.segments.last() else {
            unreachable!("a parsed name holds a segment");
        };
        last
    }

    #[must_use]
    pub const fn is_qualified(&self) -> bool {
        self.segments.len() > 1
    }
}

struct Grammar {
    word_extras: &'static [char],
    read: for<'context, 'tree> fn(&Leaf<'context, 'tree>) -> Reading,
    written_path: for<'context, 'tree> fn(&Leaf<'context, 'tree>) -> WrittenPath,
}

struct Leaf<'context, 'tree> {
    node: Node<'tree>,
    ancestors: &'context [Node<'tree>],
    text: &'context str,
    items: &'context [Item],
}

impl<'tree> Leaf<'_, 'tree> {
    fn parent(&self) -> Node<'tree> {
        let Some(parent) = self.ancestors.last() else {
            unreachable!("a leaf of a walked tree sits below its root");
        };
        *parent
    }
}

enum Reading {
    NotAName,
    ClosingTag,
    Name { start: usize },
}

enum WrittenPath {
    Segments(Vec<String>),
    Unresolved,
}

struct Unresolved;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Use,
    Declaration,
    ClosingTag,
    OtherUse,
    Text,
}

const fn grammar_of(language: Language) -> &'static Grammar {
    match language {
        Language::Rust => &rust::GRAMMAR,
        Language::TypeScript | Language::Tsx => &typescript::GRAMMAR,
    }
}

/// # Panics
///
/// When a compiled-in grammar is one this tree-sitter version cannot load, or the walk
/// breaks an invariant of its own: a match classed twice, or a tree walked past twice its
/// node count.
#[must_use]
pub fn find(search: &Search<'_>) -> FileUses {
    let grammar = grammar_of(search.language);
    let word = search.name.last();
    let starts = whole_word_starts(&WordSearch {
        text: search.text,
        word,
        extras: grammar.word_extras,
    });
    if starts.is_empty() {
        return FileUses::Screened;
    }
    let parsed = item::parse(search.language, search.text);
    let declared = declared_name_starts(&parsed.outline.items);
    let walk = Walk {
        grammar,
        text: search.text,
        name: search.name,
        items: &parsed.outline.items,
        declared: &declared,
        starts: &starts,
    };
    let classes = walk.classes(parsed.tree.root_node());
    assert!(
        classes.len() == starts.len(),
        "every match of the name is classed"
    );
    let uses = gather(&Gathering {
        search,
        items: &parsed.outline.items,
        starts: &starts,
        classes: &classes,
    });
    FileUses::Searched(Uses {
        first_error_line: parsed.outline.first_error_line,
        ..uses
    })
}

fn declared_name_starts(items: &[Item]) -> Vec<usize> {
    let mut starts: Vec<usize> = Vec::new();
    for item in items {
        match item.name_range() {
            NameRange::Identifier(range) => starts.push(range.start),
            NameRange::NoSingleIdentifier => {}
        }
    }
    starts.sort_unstable();
    starts
}

fn is_word_character(character: char, extras: &[char]) -> bool {
    unicode_ident::is_xid_continue(character) || extras.contains(&character)
}

struct WordSearch<'search> {
    text: &'search str,
    word: &'search str,
    extras: &'search [char],
}

fn whole_word_starts(search: &WordSearch<'_>) -> Vec<usize> {
    let WordSearch { text, word, extras } = *search;
    assert!(!word.is_empty(), "a name's segment is not empty");
    let mut starts = Vec::new();
    for (start, _) in text.match_indices(word) {
        let Some(before) = text.get(..start) else {
            unreachable!("a match starts on a character boundary");
        };
        let Some(end) = start.checked_add(word.len()) else {
            unreachable!("a match ends within the text");
        };
        let Some(after) = text.get(end..) else {
            unreachable!("a match ends on a character boundary");
        };
        let joins_before = before
            .chars()
            .next_back()
            .is_some_and(|character| is_word_character(character, extras));
        let joins_after = after
            .chars()
            .next()
            .is_some_and(|character| is_word_character(character, extras));
        if !joins_before {
            if !joins_after {
                starts.push(start);
            }
        }
    }
    assert!(starts.is_sorted(), "matches are found in the text's order");
    starts
}

struct Walk<'walk> {
    grammar: &'walk Grammar,
    text: &'walk str,
    name: &'walk Name,
    items: &'walk [Item],
    declared: &'walk [usize],
    starts: &'walk [usize],
}

impl Walk<'_> {
    fn word_length(&self) -> usize {
        self.name.last().len()
    }

    fn classes(&self, root: Node<'_>) -> Vec<Class> {
        let mut classes = vec![Class::Text; self.starts.len()];
        let mut cursor = root.walk();
        let mut ancestors: Vec<Node<'_>> = Vec::new();
        let mut next_start = 0;
        let mut entering = true;
        let Some(steps_max) = root
            .descendant_count()
            .checked_mul(2)
            .and_then(|steps| steps.checked_add(1))
        else {
            unreachable!("a tree's node count fits in a usize twice over");
        };
        for _ in 0..steps_max {
            let node = cursor.node();
            if entering {
                if node.child_count() == 0 {
                    let matched = self.class_leaf(&LeafAt {
                        node,
                        ancestors: &ancestors,
                        next_start,
                    });
                    next_start = match matched {
                        LeafMatch::Unmatched { next_start } => next_start,
                        LeafMatch::Matched { start_index, class } => {
                            let Some(slot) = classes.get_mut(start_index) else {
                                unreachable!("a match index names a class slot");
                            };
                            assert!(*slot == Class::Text, "each match is classed by one leaf");
                            *slot = class;
                            start_index
                        }
                    };
                } else if cursor.goto_first_child() {
                    ancestors.push(node);
                    continue;
                }
            }
            if cursor.goto_next_sibling() {
                entering = true;
                continue;
            }
            if !cursor.goto_parent() {
                assert!(ancestors.is_empty(), "the walk ends back at the root");
                return classes;
            }
            let left = ancestors.pop();
            assert!(
                left.is_some(),
                "a node the walk climbs to was descended from"
            );
            entering = false;
        }
        unreachable!("a walk visits each node at most twice");
    }

    fn class_leaf(&self, at: &LeafAt<'_, '_>) -> LeafMatch {
        let word_length = self.word_length();
        assert!(word_length > 0, "a name's segment is not empty");
        let end = at.node.end_byte();
        let Some(remaining) = self.starts.get(at.next_start..) else {
            unreachable!("the next match is at most one past the last");
        };
        let skipped = remaining
            .iter()
            .take_while(|start| {
                let Some(match_end) = start.checked_add(word_length) else {
                    unreachable!("a match ends within the text");
                };
                match_end < end
            })
            .count();
        let Some(next_start) = at.next_start.checked_add(skipped) else {
            unreachable!("a match index fits in a usize");
        };
        let unmatched = LeafMatch::Unmatched { next_start };
        let Some(start) = self.starts.get(next_start).copied() else {
            return unmatched;
        };
        let Some(match_end) = start.checked_add(word_length) else {
            unreachable!("a match ends within the text");
        };
        if match_end != end {
            return unmatched;
        }
        if start < at.node.start_byte() {
            return unmatched;
        }
        let leaf = Leaf {
            node: at.node,
            ancestors: at.ancestors,
            text: self.text,
            items: self.items,
        };
        LeafMatch::Matched {
            start_index: next_start,
            class: self.class_of(&leaf, start),
        }
    }

    fn class_of(&self, leaf: &Leaf<'_, '_>, start: usize) -> Class {
        if leaf.parent().is_error() {
            return Class::Text;
        }
        match (self.grammar.read)(leaf) {
            Reading::NotAName => return Class::Text,
            Reading::ClosingTag => return Class::ClosingTag,
            Reading::Name { start: name_start } => {
                if name_start != start {
                    return Class::Text;
                }
            }
        }
        if self.declared.binary_search(&leaf.node.start_byte()).is_ok() {
            return Class::Declaration;
        }
        if !self.name.is_qualified() {
            return Class::Use;
        }
        match (self.grammar.written_path)(leaf) {
            WrittenPath::Segments(written) => {
                if path_matches(&Paths {
                    written: &written,
                    query: self.name.segments(),
                }) {
                    Class::Use
                } else {
                    Class::OtherUse
                }
            }
            WrittenPath::Unresolved => Class::OtherUse,
        }
    }
}

struct LeafAt<'at, 'tree> {
    node: Node<'tree>,
    ancestors: &'at [Node<'tree>],
    next_start: usize,
}

enum LeafMatch {
    Unmatched { next_start: usize },
    Matched { start_index: usize, class: Class },
}

struct Paths<'paths> {
    written: &'paths [String],
    query: &'paths [String],
}

fn path_matches(paths: &Paths<'_>) -> bool {
    let Paths { written, query } = *paths;
    assert!(
        query.len() >= 2,
        "only a qualified name is matched as a path"
    );
    if written.len() < 2 {
        return false;
    }
    written.ends_with(query) || query.ends_with(written)
}

struct Gathering<'gathering> {
    search: &'gathering Search<'gathering>,
    items: &'gathering [Item],
    starts: &'gathering [usize],
    classes: &'gathering [Class],
}

fn gather(gathering: &Gathering<'_>) -> Uses {
    let text = gathering.search.text;
    let word_length = gathering.search.name.last().len();
    let line_starts = line_starts(text);
    let mut uses = Uses {
        lines: Vec::new(),
        other_use_lines: Vec::new(),
        text_match_lines: Vec::new(),
        first_error_line: None,
    };
    for (start, class) in gathering.starts.iter().zip(gathering.classes) {
        let number = line_starts.partition_point(|line_start| line_start <= start);
        assert!(
            number >= 1,
            "the first line starts at the text's first byte"
        );
        match class {
            Class::Use => {
                let Some(end) = start.checked_add(word_length) else {
                    unreachable!("a match ends within the text");
                };
                let enclosing = enclosing(gathering, ByteRange::new(*start, end));
                let line = LineOfUse {
                    number,
                    enclosing,
                    text,
                    line_starts: &line_starts,
                };
                if is_unreported(&uses.lines, &line) {
                    let use_line = use_line(&line);
                    uses.lines.push(use_line);
                }
            }
            Class::OtherUse => {
                assert!(
                    gathering.search.name.is_qualified(),
                    "only a qualified name leaves uses unreported"
                );
                uses.other_use_lines.push(number);
            }
            Class::Text => uses.text_match_lines.push(number),
            Class::Declaration | Class::ClosingTag => {}
        }
    }
    uses
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (newline, _) in text.match_indices('\n') {
        let Some(next) = newline.checked_add(1) else {
            unreachable!("a newline sits within the text");
        };
        starts.push(next);
    }
    starts
}

fn enclosing(gathering: &Gathering<'_>, span: ByteRange) -> Enclosing {
    let mut innermost: Option<(&Item, usize)> = None;
    for item in gathering.items {
        let bytes = item.bytes();
        if bytes.start <= span.start {
            if span.end <= bytes.end {
                let Some(size) = bytes.end.checked_sub(bytes.start) else {
                    unreachable!("a byte range ends after it starts");
                };
                let smaller = innermost.is_none_or(|(_, smallest)| size < smallest);
                if smaller {
                    innermost = Some((item, size));
                }
            }
        }
    }
    match innermost {
        Some((item, _)) => Enclosing::Item(report::header(
            gathering.search.path,
            gathering.search.language,
            item,
        )),
        None => Enclosing::File,
    }
}

struct LineOfUse<'line> {
    number: usize,
    enclosing: Enclosing,
    text: &'line str,
    line_starts: &'line [usize],
}

fn is_unreported(lines: &[UseLine], line: &LineOfUse<'_>) -> bool {
    let ordered = lines.last().is_none_or(|last| last.number <= line.number);
    assert!(ordered, "uses are gathered in the text's order");
    let mut on_its_line = lines
        .iter()
        .rev()
        .take_while(|reported| reported.number == line.number);
    let reported = on_its_line.any(|reported| reported.enclosing == line.enclosing);
    !reported
}

fn use_line(line: &LineOfUse<'_>) -> UseLine {
    assert!(line.number >= 1, "lines are numbered from 1");
    let whole = line_text(line);
    let (text, extent) = if whole.len() > USE_LINE_BYTES_MAX {
        let cut = whole.floor_char_boundary(USE_LINE_BYTES_MAX);
        let Some(kept) = whole.get(..cut) else {
            unreachable!("a floor character boundary lies within the line");
        };
        (kept, Extent::Cut)
    } else {
        (whole, Extent::Whole)
    };
    assert!(
        text.len() <= USE_LINE_BYTES_MAX,
        "a use line is cut to its bound"
    );
    UseLine {
        number: line.number,
        text: text.to_owned(),
        extent,
        enclosing: line.enclosing.clone(),
    }
}

fn line_text<'text>(line: &LineOfUse<'text>) -> &'text str {
    let Some(index) = line.number.checked_sub(1) else {
        unreachable!("lines are numbered from 1");
    };
    let Some(start) = line.line_starts.get(index).copied() else {
        unreachable!("a use's line is a line of the text");
    };
    let end = match line.line_starts.get(line.number) {
        Some(next) => {
            let Some(newline) = next.checked_sub(1) else {
                unreachable!("a later line starts after a newline");
            };
            newline
        }
        None => line.text.len(),
    };
    let Some(whole) = line.text.get(start..end) else {
        unreachable!("a line's bounds are character boundaries of the text");
    };
    whole.strip_suffix('\r').unwrap_or(whole)
}

fn node_text<'text>(node: Node<'_>, text: &'text str) -> &'text str {
    let Ok(slice) = node.utf8_text(text.as_bytes()) else {
        unreachable!("a node of a parsed str spans whole characters");
    };
    slice
}

#[cfg(test)]
mod tests;
