use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use tree_sitter::Node;

use super::{Found, Grammar, Kind, NameNode, name_child, node_text};

pub(super) const GRAMMAR: Grammar = Grammar {
    classify,
    leading: &["line_comment", "block_comment", "attribute_item"],
    attached: &["attribute_item"],
    identifiers: &["identifier", "type_identifier"],
};

/// How many wrappers a type is unwrapped through, a reference to a generic in a module
/// path among them, before its name is taken as written.
const TYPE_UNWRAPPINGS_MAX: usize = 8;

fn classify<'tree>(node: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    if node.kind() == "impl_item" {
        return impl_found(node, text).into_iter().collect();
    }
    let kind = match node.kind() {
        "function_item" | "function_signature_item" => Kind::Fn,
        "struct_item" => Kind::Struct,
        "enum_item" => Kind::Enum,
        "union_item" => Kind::Union,
        "type_item" => Kind::Type,
        "const_item" => Kind::Const,
        "static_item" => Kind::Static,
        "macro_definition" => Kind::Macro,
        "trait_item" => Kind::Trait,
        "mod_item" => Kind::Mod,
        _ => return Vec::new(),
    };
    let Some(name_node) = name_child(node) else {
        return Vec::new();
    };
    let name = node_text(name_node, text).to_owned();
    let body = match node.child_by_field_name("body") {
        Some(body) if matches!(kind, Kind::Trait | Kind::Mod) => Some((body, name.clone())),
        _ => None,
    };
    vec![Found {
        kind,
        name,
        name_node: NameNode::Field(name_node),
        body,
    }]
}

fn impl_found<'tree>(node: Node<'tree>, text: &str) -> Option<Found<'tree>> {
    let type_node = node.child_by_field_name("type")?;
    let type_name = bare_type_name(type_node, text)?;
    let name = match node.child_by_field_name("trait") {
        Some(trait_node) => {
            let trait_name = bare_type_name(trait_node, text)?;
            format!("{trait_name} for {type_name}")
        }
        None => type_name.clone(),
    };
    let body = node
        .child_by_field_name("body")
        .map(|body| (body, type_name));
    Some(Found {
        kind: Kind::Impl,
        name,
        name_node: NameNode::Unnamed,
        body,
    })
}

pub fn bare_type_name(node: Node<'_>, text: &str) -> Option<String> {
    let mut current = node;
    for _ in 0..TYPE_UNWRAPPINGS_MAX {
        let inner = match current.kind() {
            "generic_type" | "reference_type" | "pointer_type" => {
                current.child_by_field_name("type")
            }
            "scoped_type_identifier" => current.child_by_field_name("name"),
            _ => {
                if current.is_missing() {
                    return None;
                }
                return Some(node_text(current, text).to_owned());
            }
        };
        current = inner?;
    }
    None
}
