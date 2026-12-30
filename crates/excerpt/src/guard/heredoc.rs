use alloc::vec::Vec;
use core::ops::Range;

use tree_sitter::{Node, Tree};

use super::{advance, node_text};

const TAB_STRIPPING_OPERATOR: &str = "<<-";
const QUOTES: [char; 3] = ['\'', '"', '\\'];

pub(super) struct HeredocText {
    span: Range<usize>,
    runs_substitutions: bool,
}

pub(super) struct HeredocTexts(Vec<HeredocText>);

impl HeredocTexts {
    pub(super) fn of(tree: &Tree, source: &str) -> Self {
        let root = tree.root_node();
        let mut texts: Vec<HeredocText> = Vec::new();
        if !root.has_error() {
            return Self(texts);
        }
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
        let written = node_text(start, source);
        let delimiter = written.replace(QUOTES, "");
        let (Some(ahead), Some(opening)) = (
            source.get(..start.start_byte()),
            source.get(start.end_byte()..),
        ) else {
            unreachable!("nodes of a parsed string start and end on whole characters of it");
        };
        let strips_tabs = ahead.trim_end().ends_with(TAB_STRIPPING_OPERATOR);
        let line_length = line_length(opening);
        let Some(line_end) = start.end_byte().checked_add(line_length) else {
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
            if word == delimiter {
                break;
            }
        }
        assert!(
            end <= source.len(),
            "a heredoc's text ends within its source"
        );
        Self {
            span: first..end,
            runs_substitutions: written == delimiter,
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

fn line_length(text: &str) -> usize {
    let mut length: usize = 0;
    for line in text.split_inclusive('\n') {
        let Some(longer) = length.checked_add(line.len()) else {
            unreachable!("a line of a string ends within it");
        };
        length = longer;
        if !line.ends_with("\\\n") {
            return length;
        }
    }
    length
}
