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
        let mut texts: Vec<HeredocText> = Vec::new();
        let node_count = root.descendant_count();
        let mut cursor = tree.walk();
        for _ in 0..=node_count {
            let node = cursor.node();
            if node.kind() == "heredoc_start" {
                let previous = texts.last().map(|text| &text.span);
                let is_text = previous.is_some_and(|span| span.contains(&node.start_byte()));
                if !is_text {
                    let earliest = previous.map_or(0, |span| span.end);
                    let text = HeredocText::below(node, source, earliest);
                    texts.push(text);
                }
            }
            if !advance(&mut cursor, node_count) {
                return Self(texts);
            }
        }
        unreachable!("the walk visits each of the tree's nodes once and then leaves the root");
    }

    pub(super) fn at(&self, position: usize) -> Option<&HeredocText> {
        let index = self.0.partition_point(|text| text.span.end <= position);
        self.0.get(index).filter(|text| text.span.start <= position)
    }
}

impl HeredocText {
    fn below(start: Node<'_>, source: &str, earliest: usize) -> Self {
        assert_eq!(
            start.kind(),
            "heredoc_start",
            "a heredoc's text stands below the word that opens it"
        );
        let delimiter = Delimiter::of(node_text(start, source));
        let (Some(ahead), Some(opening)) = (
            source.get(..start.start_byte()),
            source.get(start.start_byte()..),
        ) else {
            unreachable!("nodes of a parsed string start and end on whole characters of it");
        };
        let strips_tabs = ahead.trim_end().ends_with(TAB_STRIPPING_OPERATOR);
        let line_length = opening_line_length(opening);
        let Some(line_end) = start.start_byte().checked_add(line_length) else {
            unreachable!("a line of a string ends within it");
        };
        let first = line_end.max(earliest);
        let Some(below) = source.get(first..) else {
            unreachable!("a line of a string ends on a whole character of it");
        };
        let mut end = first;
        for line in below.split_inclusive('\n') {
            let Some(line_end) = end.checked_add(line.len()) else {
                unreachable!("a line of a string ends within it");
            };
            end = line_end;
            let bare = line.trim_end_matches('\n');
            let word = if strips_tabs {
                bare.trim_start_matches('\t')
            } else {
                bare
            };
            if word == delimiter.word {
                break;
            }
        }
        assert!(
            end <= source.len(),
            "a heredoc's text ends within its source"
        );
        Self {
            span: first..end,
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
