use alloc::borrow::ToOwned;
use alloc::vec;
use alloc::vec::Vec;

use tree_sitter::Node;

use super::{Found, Grammar, Kind, NameNode, field_text, name_child, node_text};

pub(super) const GRAMMAR: Grammar = Grammar {
    classify,
    leading: &["comment", "decorator"],
    attached: &["decorator"],
    identifiers: &[
        "identifier",
        "type_identifier",
        "property_identifier",
        "private_property_identifier",
    ],
};

/// The name an anonymous default export is asked for by.
const DEFAULT_EXPORT_NAME: &str = "default";

fn classify<'tree>(node: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    let declaration = match node.kind() {
        "export_statement" => node
            .child_by_field_name("declaration")
            .or_else(|| node.child_by_field_name("value")),
        // A namespace written as a statement parses as an expression.
        "expression_statement" => node.named_child(0),
        _ => Some(node),
    };
    let Some(declaration) = declaration else {
        return Vec::new();
    };
    match declaration.kind() {
        "function_declaration" | "generator_function_declaration" => {
            named(Kind::Function, declaration, text)
        }
        "function_expression" | "function" => anonymous(Kind::Function, declaration, text),
        "class_declaration" | "abstract_class_declaration" => {
            container(Kind::Class, declaration, text)
        }
        "class" => anonymous(Kind::Class, declaration, text),
        "interface_declaration" => named(Kind::Interface, declaration, text),
        "type_alias_declaration" => named(Kind::Type, declaration, text),
        "enum_declaration" => named(Kind::Enum, declaration, text),
        "internal_module" | "module" => container(Kind::Namespace, declaration, text),
        "lexical_declaration" | "variable_declaration" => declarators(declaration, text),
        "method_definition" | "abstract_method_signature" => named(Kind::Method, declaration, text),
        "public_field_definition" => function_field(declaration, text),
        _ => Vec::new(),
    }
}

fn named<'tree>(kind: Kind, declaration: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    let Some(name_node) = name_child(declaration) else {
        return Vec::new();
    };
    vec![Found {
        kind,
        name: node_text(name_node, text).to_owned(),
        name_node: NameNode::Field(name_node),
        body: None,
    }]
}

fn anonymous<'tree>(kind: Kind, declaration: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    let (name, name_node) = match name_child(declaration) {
        Some(name_node) => (
            node_text(name_node, text).to_owned(),
            NameNode::Field(name_node),
        ),
        None => (DEFAULT_EXPORT_NAME.to_owned(), NameNode::Unnamed),
    };
    let body = declaration
        .child_by_field_name("body")
        .map(|body| (body, name.clone()));
    vec![Found {
        kind,
        name,
        name_node,
        body,
    }]
}

fn container<'tree>(kind: Kind, declaration: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    let Some(name_node) = name_child(declaration) else {
        return Vec::new();
    };
    let name = node_text(name_node, text).to_owned();
    let body = declaration
        .child_by_field_name("body")
        .map(|body| (body, name.clone()));
    vec![Found {
        kind,
        name,
        name_node: NameNode::Field(name_node),
        body,
    }]
}

fn declarators<'tree>(declaration: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    let keyword = field_text(declaration, "kind", text).unwrap_or_else(|| "var".to_owned());
    let Some(kind) = Kind::of_keyword(&keyword) else {
        return Vec::new();
    };
    let mut cursor = declaration.walk();
    let mut found = Vec::new();
    for declarator in declaration.named_children(&mut cursor) {
        if declarator.kind() != "variable_declarator" {
            continue;
        }
        let Some(name_node) = name_child(declarator) else {
            continue;
        };
        if name_node.kind() != "identifier" {
            continue;
        }
        found.push(Found {
            kind,
            name: node_text(name_node, text).to_owned(),
            name_node: NameNode::Field(name_node),
            body: None,
        });
    }
    found
}

/// A class field holding a function is a method in all but syntax; a field holding any
/// other value is state, and is left out.
fn function_field<'tree>(declaration: Node<'tree>, text: &str) -> Vec<Found<'tree>> {
    let Some(value) = declaration.child_by_field_name("value") else {
        return Vec::new();
    };
    match value.kind() {
        "arrow_function" | "function_expression" | "function" => {
            named(Kind::Method, declaration, text)
        }
        _ => Vec::new(),
    }
}
