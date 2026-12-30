use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use tree_sitter::Node;

use super::{Grammar, Leaf, PATH_SEGMENTS_MAX, Reading, Unresolved, WrittenPath, node_text};

pub(super) const GRAMMAR: Grammar = Grammar {
    word_extras: &['$'],
    read,
    written_path,
};

const IDENTIFIER_KINDS: [&str; 6] = [
    "identifier",
    "type_identifier",
    "property_identifier",
    "private_property_identifier",
    "shorthand_property_identifier",
    "shorthand_property_identifier_pattern",
];
const TAG_NAME_PARENTS: [&str; 2] = ["member_expression", "jsx_namespace_name"];

fn read(leaf: &Leaf<'_, '_>) -> Reading {
    if !IDENTIFIER_KINDS.contains(&leaf.node.kind()) {
        return Reading::NotAName;
    }
    for ancestor in leaf.ancestors.iter().rev() {
        let kind = ancestor.kind();
        if kind == "jsx_closing_element" {
            return Reading::ClosingTag;
        }
        if !TAG_NAME_PARENTS.contains(&kind) {
            break;
        }
    }
    Reading::Name {
        start: leaf.node.start_byte(),
    }
}

fn written_path(leaf: &Leaf<'_, '_>) -> WrittenPath {
    let parent = leaf.parent();
    let leaf_text = node_text(leaf.node, leaf.text).to_owned();
    let qualifier = match parent.kind() {
        "member_expression" | "nested_identifier" => {
            if parent.child_by_field_name("property") != Some(leaf.node) {
                return WrittenPath::Segments(vec![leaf_text]);
            }
            parent.child_by_field_name("object")
        }
        "nested_type_identifier" => {
            if parent.child_by_field_name("name") != Some(leaf.node) {
                return WrittenPath::Segments(vec![leaf_text]);
            }
            parent.child_by_field_name("module")
        }
        _ => return WrittenPath::Segments(vec![leaf_text]),
    };
    let Some(qualifier) = qualifier else {
        return WrittenPath::Unresolved;
    };
    let mut reversed = vec![leaf_text];
    let Ok(segments) = descend(qualifier, leaf.text) else {
        return WrittenPath::Unresolved;
    };
    reversed.extend(segments);
    reversed.reverse();
    WrittenPath::Segments(reversed)
}

fn descend(qualifier: Node<'_>, text: &str) -> Result<Vec<String>, Unresolved> {
    assert!(
        qualifier.end_byte() <= text.len(),
        "a qualifier's node lies within the text"
    );
    let mut reversed = Vec::new();
    let mut current = qualifier;
    for _ in 0..PATH_SEGMENTS_MAX {
        match current.kind() {
            "identifier" => {
                reversed.push(node_text(current, text).to_owned());
                return Ok(reversed);
            }
            "member_expression" | "nested_identifier" => {
                let Some(property) = current.child_by_field_name("property") else {
                    return Err(Unresolved);
                };
                reversed.push(node_text(property, text).to_owned());
                let Some(object) = current.child_by_field_name("object") else {
                    return Err(Unresolved);
                };
                current = object;
            }
            _ => return Err(Unresolved),
        }
    }
    Err(Unresolved)
}
