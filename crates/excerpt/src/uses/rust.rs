use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use tree_sitter::Node;

use super::{Grammar, Leaf, PATH_SEGMENTS_MAX, Reading, Unresolved, WrittenPath, node_text};
use crate::item::{self, Item, Kind};

pub(super) const GRAMMAR: Grammar = Grammar {
    word_extras: &[],
    read,
    written_path,
};

const IDENTIFIER_KINDS: [&str; 4] = [
    "identifier",
    "type_identifier",
    "field_identifier",
    "shorthand_field_identifier",
];
const TOKEN_TREE_IDENTIFIER_KEYWORDS: [&str; 3] = ["default", "union", "gen"];
const TOKEN_TREE_KINDS: [&str; 4] = [
    "token_tree",
    "token_repetition",
    "token_tree_pattern",
    "token_repetition_pattern",
];
const NOT_NAMING_PARENTS: [&str; 2] = ["label", "lifetime"];
const NOT_NAMING_TOKEN_TREE_PREFIXES: [&str; 2] = ["'", "$"];
const DROPPED_PATH_HEADS: [&str; 3] = ["crate", "self", "super"];
const RAW_PREFIX: &str = "r#";
const SELF_TYPE: &str = "Self";

fn read(leaf: &Leaf<'_, '_>) -> Reading {
    let parent = leaf.parent();
    let in_token_tree = is_token_tree(parent);
    let kind = leaf.node.kind();
    if IDENTIFIER_KINDS.contains(&kind) {
        if !leaf.node.is_named() {
            return Reading::NotAName;
        }
    } else if in_token_tree {
        if leaf.node.is_named() {
            return Reading::NotAName;
        }
        if !TOKEN_TREE_IDENTIFIER_KEYWORDS.contains(&kind) {
            return Reading::NotAName;
        }
    } else {
        return Reading::NotAName;
    }
    if NOT_NAMING_PARENTS.contains(&parent.kind()) {
        return Reading::NotAName;
    }
    if in_token_tree {
        if let Some(previous) = leaf.node.prev_sibling() {
            if NOT_NAMING_TOKEN_TREE_PREFIXES.contains(&previous.kind()) {
                return Reading::NotAName;
            }
        }
    }
    let start = leaf.node.start_byte();
    if node_text(leaf.node, leaf.text).starts_with(RAW_PREFIX) {
        let Some(unprefixed) = start.checked_add(RAW_PREFIX.len()) else {
            unreachable!("a raw identifier's name starts within the text");
        };
        return Reading::Name { start: unprefixed };
    }
    Reading::Name { start }
}

fn written_path(leaf: &Leaf<'_, '_>) -> WrittenPath {
    let mut reversed = vec![segment_text(leaf.node, leaf.text)];
    let parent = leaf.parent();
    let top_depth = if is_token_tree(parent) {
        let Ok(qualifier) = token_tree_path(leaf) else {
            return WrittenPath::Unresolved;
        };
        reversed.extend(qualifier);
        leaf.ancestors.len()
    } else if is_scoped_name(parent, leaf.node) {
        if let Some(path) = parent.child_by_field_name("path") {
            let Ok(qualifier) = descend(path, leaf.text) else {
                return WrittenPath::Unresolved;
            };
            reversed.extend(qualifier);
        }
        let Some(depth) = leaf.ancestors.len().checked_sub(1) else {
            unreachable!("a leaf with a parent has an ancestor");
        };
        depth
    } else {
        leaf.ancestors.len()
    };
    let Some(above) = leaf.ancestors.get(..top_depth) else {
        unreachable!("the path's top node sits among the leaf's ancestors or is the leaf");
    };
    let top = leaf.ancestors.get(top_depth).copied().unwrap_or(leaf.node);
    let Ok(prefix) = use_list_path(&UseListPath { top, above }, leaf.text) else {
        return WrittenPath::Unresolved;
    };
    reversed.extend(prefix);
    resolved(leaf, reversed)
}

fn is_token_tree(node: Node<'_>) -> bool {
    TOKEN_TREE_KINDS.contains(&node.kind())
}

fn is_scoped_name(parent: Node<'_>, node: Node<'_>) -> bool {
    match parent.kind() {
        "scoped_identifier" | "scoped_type_identifier" => {
            parent.child_by_field_name("name") == Some(node)
        }
        _ => false,
    }
}

fn segment_text(node: Node<'_>, text: &str) -> String {
    let written = node_text(node, text);
    written
        .strip_prefix(RAW_PREFIX)
        .unwrap_or(written)
        .to_owned()
}

fn descend(path: Node<'_>, text: &str) -> Result<Vec<String>, Unresolved> {
    assert!(
        path.end_byte() <= text.len(),
        "a path's node lies within the text"
    );
    let mut reversed = Vec::new();
    let mut current = path;
    for _ in 0..PATH_SEGMENTS_MAX {
        let next = match current.kind() {
            "scoped_identifier" | "scoped_type_identifier" => {
                let Some(name) = current.child_by_field_name("name") else {
                    return Err(Unresolved);
                };
                reversed.push(segment_text(name, text));
                let Some(path) = current.child_by_field_name("path") else {
                    return Ok(reversed);
                };
                path
            }
            "identifier" | "type_identifier" | "crate" | "self" | "super" => {
                reversed.push(segment_text(current, text));
                return Ok(reversed);
            }
            "generic_type" | "qualified_type" => {
                let Some(inner) = current.child_by_field_name("type") else {
                    return Err(Unresolved);
                };
                inner
            }
            "bracketed_type" => {
                let Some(inner) = current.named_child(0) else {
                    return Err(Unresolved);
                };
                inner
            }
            _ => return Err(Unresolved),
        };
        current = next;
    }
    Err(Unresolved)
}

fn token_tree_path(leaf: &Leaf<'_, '_>) -> Result<Vec<String>, Unresolved> {
    assert!(
        is_token_tree(leaf.parent()),
        "a token tree's path is read from a leaf of one"
    );
    let mut reversed = Vec::new();
    let mut current = leaf.node;
    for _ in 0..PATH_SEGMENTS_MAX {
        let Some(separator) = current.prev_sibling() else {
            return Ok(reversed);
        };
        if separator.kind() != "::" {
            return Ok(reversed);
        }
        let Some(segment) = separator.prev_sibling() else {
            return Ok(reversed);
        };
        match segment.kind() {
            "identifier" | "crate" | "self" | "super" => {
                reversed.push(segment_text(segment, leaf.text));
            }
            _ => return Ok(reversed),
        }
        current = segment;
    }
    Err(Unresolved)
}

struct UseListPath<'path, 'tree> {
    top: Node<'tree>,
    above: &'path [Node<'tree>],
}

fn use_list_path(path: &UseListPath<'_, '_>, text: &str) -> Result<Vec<String>, Unresolved> {
    assert!(
        path.top.end_byte() <= text.len(),
        "a path's top node lies within the text"
    );
    let mut reversed = Vec::new();
    let mut child = path.top;
    let mut ancestors = path.above.iter().rev().copied();
    for _ in 0..PATH_SEGMENTS_MAX {
        let Some(mut list) = ancestors.next() else {
            return Ok(reversed);
        };
        if list.kind() == "use_as_clause" {
            if list.child_by_field_name("path") != Some(child) {
                return Ok(reversed);
            }
            let Some(above) = ancestors.next() else {
                return Ok(reversed);
            };
            list = above;
        }
        if list.kind() != "use_list" {
            return Ok(reversed);
        }
        let Some(scoped) = ancestors.next() else {
            return Ok(reversed);
        };
        if scoped.kind() != "scoped_use_list" {
            return Ok(reversed);
        }
        let Some(prefix) = scoped.child_by_field_name("path") else {
            return Ok(reversed);
        };
        let segments = descend(prefix, text)?;
        reversed.extend(segments);
        child = scoped;
    }
    Err(Unresolved)
}

fn resolved(leaf: &Leaf<'_, '_>, reversed: Vec<String>) -> WrittenPath {
    let mut segments = reversed;
    segments.reverse();
    let dropped = segments
        .iter()
        .take_while(|segment| DROPPED_PATH_HEADS.contains(&segment.as_str()))
        .count();
    let Some(kept) = segments.get(dropped..) else {
        unreachable!("a count of leading segments is at most their number");
    };
    let Some((head, rest)) = kept.split_first() else {
        return WrittenPath::Segments(Vec::new());
    };
    if head != SELF_TYPE {
        return WrittenPath::Segments(kept.to_vec());
    }
    let Some(mut resolved) = impl_type_path(leaf) else {
        return WrittenPath::Unresolved;
    };
    resolved.extend_from_slice(rest);
    WrittenPath::Segments(resolved)
}

fn impl_type_path(leaf: &Leaf<'_, '_>) -> Option<Vec<String>> {
    let mut nearest_impl = None;
    for ancestor in leaf.ancestors.iter().rev() {
        match ancestor.kind() {
            "impl_item" => {
                nearest_impl = Some(*ancestor);
                break;
            }
            "trait_item" => return None,
            _ => {}
        }
    }
    let impl_node = nearest_impl?;
    let type_node = impl_node.child_by_field_name("type")?;
    let type_name = item::bare_type_name(type_node, leaf.text)?;
    let impl_item = leaf.items.iter().find(|item| is_item_of(item, impl_node));
    let mut path = match impl_item {
        Some(item) => {
            let Some((_, scope)) = item.path().split_last() else {
                unreachable!("an item has a name");
            };
            scope.to_vec()
        }
        None => Vec::new(),
    };
    path.push(type_name);
    Some(path)
}

fn is_item_of(item: &Item, node: Node<'_>) -> bool {
    if item.kind() != Kind::Impl {
        return false;
    }
    if item.bytes().end != node.end_byte() {
        return false;
    }
    item.bytes().start <= node.start_byte()
}
