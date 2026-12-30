use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use tree_sitter::{Node, Tree};

use super::{advance, node_text};

const TAB_STRIPPING_OPERATOR: &str = "<<-";
const WORD_ENDS: [char; 10] = [' ', '\t', '\n', ';', '&', '|', '<', '>', '(', ')'];

pub(super) struct HeredocText {
    span: Range<usize>,
    runs_substitutions: bool,
}

pub(super) struct HeredocTexts(Vec<HeredocText>);

impl HeredocTexts {
    pub(super) fn of(tree: &Tree, source: &str) -> Self {
        let root = tree.root_node();
        let mut texts = Self(Vec::new());
        let node_count = root.descendant_count();
        let mut cursor = tree.walk();
        for _ in 0..=node_count {
            let node = cursor.node();
            if node.kind() == "heredoc_start" {
                if texts.at(node.start_byte()).is_none() {
                    texts.insert(node, source);
                }
            }
            if !advance(&mut cursor, node_count) {
                return texts;
            }
        }
        unreachable!("the walk visits each of the tree's nodes once and then leaves the root");
    }

    fn insert(&mut self, start: Node<'_>, source: &str) {
        let mut first = opening_line_end(start, source);
        for _ in 0..self.0.len() {
            let Some(text) = self.at(first) else {
                break;
            };
            first = text.span.end;
        }
        let index = self.0.partition_point(|text| text.span.start < first);
        let next = self.0.get(index);
        let last = next.map_or(source.len(), |text| text.span.start);
        let text = HeredocText::within(first..last, start, source);
        self.0.insert(index, text);
    }

    pub(super) fn at(&self, position: usize) -> Option<&HeredocText> {
        let index = self.0.partition_point(|text| text.span.end <= position);
        self.0.get(index).filter(|text| text.span.start <= position)
    }
}

impl HeredocText {
    fn within(room: Range<usize>, start: Node<'_>, source: &str) -> Self {
        let (Some(ahead), Some(below)) =
            (source.get(..start.start_byte()), source.get(room.clone()))
        else {
            unreachable!("nodes and lines of a string start and end on whole characters of it");
        };
        let strips_tabs = ahead.trim_end().ends_with(TAB_STRIPPING_OPERATOR);
        let delimiter = Delimiter::of(node_text(start, source));
        let length = delimiter.text_length(below, strips_tabs);
        let Some(end) = room.start.checked_add(length) else {
            unreachable!("a heredoc's text ends within its source");
        };
        assert!(end <= room.end, "a heredoc's text ends within its room");
        Self {
            span: room.start..end,
            runs_substitutions: !delimiter.is_quoted,
        }
    }

    pub(super) const fn starts_after(&self, position: usize) -> bool {
        self.span.start > position
    }

    pub(super) fn runs(&self, command: Node<'_>, node_count: usize) -> bool {
        assert!(
            self.span.contains(&command.start_byte()),
            "only a command written in the text is asked about"
        );
        if !self.runs_substitutions {
            return false;
        }
        let mut node = command;
        for _ in 0..=node_count {
            let Some(parent) = node.parent() else {
                return false;
            };
            if parent.start_byte() < self.span.start {
                return false;
            }
            if parent.kind() == "command_substitution" {
                return true;
            }
            node = parent;
        }
        unreachable!("a node has fewer ancestors than the tree has nodes");
    }
}

struct Delimiter {
    word: String,
    is_quoted: bool,
}

impl Delimiter {
    fn of(written: &str) -> Self {
        let mut word = String::new();
        let mut is_quoted = false;
        let mut quote = Quote::None;
        let mut characters = written.chars();
        while let Some(character) = characters.next() {
            let next = quote.after(character);
            if next != quote {
                quote = next;
                is_quoted = true;
            } else if quote.reads_escapes() && character == '\\' {
                word.extend(characters.next());
                is_quoted = true;
            } else if quote == Quote::None && WORD_ENDS.contains(&character) {
                break;
            } else {
                word.push(character);
            }
        }
        assert!(
            word.len() <= written.len(),
            "a delimiter only loses its quotes"
        );
        Self { word, is_quoted }
    }

    fn text_length(&self, below: &str, strips_tabs: bool) -> usize {
        let mut length: usize = 0;
        let mut length_to_parenthesis = None;
        for line in below.split_inclusive('\n') {
            let indent = if strips_tabs {
                line.len()
                    .saturating_sub(line.trim_start_matches('\t').len())
            } else {
                0
            };
            let rest = line
                .get(indent..)
                .and_then(|word| word.strip_prefix(self.word.as_str()));
            let Some(line_end) = length.checked_add(line.len()) else {
                unreachable!("a line of a string ends within it");
            };
            if let Some(rest) = rest {
                if rest.trim_end_matches('\n').is_empty() {
                    return line_end;
                }
                if rest.starts_with(')') {
                    let word_end = line_end.saturating_sub(rest.len());
                    length_to_parenthesis = length_to_parenthesis.or(Some(word_end));
                }
            }
            length = line_end;
        }
        length_to_parenthesis.unwrap_or(length)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    None,
    Single,
    Double,
}

impl Quote {
    const fn after(self, character: char) -> Self {
        match (self, character) {
            (Self::None, '\'') => Self::Single,
            (Self::None, '"') => Self::Double,
            (Self::Single, '\'') | (Self::Double, '"') => Self::None,
            _ => self,
        }
    }

    const fn reads_escapes(self) -> bool {
        match self {
            Self::None | Self::Double => true,
            Self::Single => false,
        }
    }
}

fn opening_line_end(start: Node<'_>, source: &str) -> usize {
    assert_eq!(
        start.kind(),
        "heredoc_start",
        "a heredoc's opening line holds the word that opens it"
    );
    let Some(opening) = source.get(start.start_byte()..) else {
        unreachable!("a node of a parsed string starts on a whole character of it");
    };
    let length = opening_line_length(opening);
    let Some(end) = start.start_byte().checked_add(length) else {
        unreachable!("a line of a string ends within it");
    };
    end
}

fn opening_line_length(text: &str) -> usize {
    let mut quote = Quote::None;
    let mut is_at_word_start = false;
    let mut characters = text.char_indices();
    while let Some((index, character)) = characters.next() {
        let Some(rest) = text.get(index..) else {
            unreachable!("a character starts on a boundary of its string");
        };
        let ends_line = character == '\n' || (character == '#' && is_at_word_start);
        if quote == Quote::None && ends_line {
            let last = rest.split_inclusive('\n').next().unwrap_or(rest);
            let Some(length) = index.checked_add(last.len()) else {
                unreachable!("a line of a string ends within it");
            };
            return length;
        }
        if quote.reads_escapes() && character == '\\' {
            characters.next();
        }
        quote = quote.after(character);
        is_at_word_start = WORD_ENDS.contains(&character);
    }
    text.len()
}
