use std::path::Path;

use excerpt::guard::{SimpleCommand, StandardInput, simple_commands};
use excerpt::item::Kind;
use excerpt::language::Language;

use crate::search_arguments::{SearchArguments, Searcher, read, searcher_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pattern {
    Identifier,
    Alternation,
    Qualified,
    Declaration,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    CodeFiles,
    Tree,
    OtherFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Search {
    pub pattern: Pattern,
    pub scope: Scope,
}

const SEARCHER_WORDS: [&str; 2] = ["rg", "grep"];
const CURRENT_DIRECTORY: &str = ".";
const PARENT_DIRECTORY: &str = "..";
const PATH_SEPARATOR: char = '/';
const STANDARD_INPUT_PATH: &str = "-";
const EXTENSION_SEPARATOR: char = '.';
const GLOB_CHARACTERS: [char; 4] = ['*', '?', '[', '{'];
const WORD_OPENINGS: [&str; 2] = [r"\b", r"\<"];
const WORD_CLOSINGS: [&str; 4] = [r"\b", r"\>", r"\(", "("];
const WHITESPACE_TOKENS: [&str; 5] = [r"\s+", r"\s*", r"\s", " +", " *"];
const WORD_SEPARATOR: &str = " ";
const QUALIFIER_TOKENS: [&str; 2] = ["::", r"\."];
const QUALIFIER_SEPARATOR: &str = ".";
const GROUPS: [(&str, &str); 3] = [("(?:", ")"), (r"\(", r"\)"), ("(", ")")];
const ALTERNATION_TOKEN: &str = r"\|";
const ALTERNATION_SEPARATOR: &str = "|";
const IDENTIFIER_JOINER: char = '_';
const JOINED_IDENTIFIERS_MIN: usize = 2;

/// # Panics
///
/// When the compiled-in shell grammar is one this tree-sitter version cannot load, which
/// excerpt's tests would have caught.
#[must_use]
pub fn search_of(command: &str) -> Option<Search> {
    let names_searcher = SEARCHER_WORDS.iter().any(|word| command.contains(word));
    if names_searcher {
        let commands = simple_commands(command);
        let arguments = commands.iter().find_map(files_searched)?;
        let pattern = pattern_of(&arguments.patterns);
        let scope = scope_of(&arguments.paths);
        if arguments.patterns.is_empty() {
            assert_eq!(
                pattern,
                Pattern::Other,
                "a search naming no pattern is other"
            );
        }
        if arguments.paths.is_empty() {
            assert_eq!(scope, Scope::Tree, "a search naming no path reads the tree");
        }
        Some(Search { pattern, scope })
    } else {
        None
    }
}

fn files_searched(simple: &SimpleCommand) -> Option<SearchArguments> {
    let searcher = searcher_of(&simple.program)?;
    let arguments = read(searcher, &simple.arguments)?;
    assert!(
        arguments.paths.len() <= simple.arguments.len(),
        "each path is an argument"
    );
    let named: Vec<Option<String>> = arguments
        .paths
        .iter()
        .filter(|path| path.as_deref() != Some(STANDARD_INPUT_PATH))
        .cloned()
        .collect();
    assert!(
        named.len() <= arguments.paths.len(),
        "each path named is a path"
    );
    if named.is_empty() {
        if arguments.paths.is_empty() {
            let reads_tree = match searcher {
                Searcher::Grep => arguments.recursive,
                Searcher::Rg => match simple.standard_input {
                    StandardInput::Inherited | StandardInput::NullDevice => true,
                    StandardInput::Piped | StandardInput::Redirected => false,
                },
            };
            if reads_tree { Some(arguments) } else { None }
        } else {
            None
        }
    } else {
        Some(SearchArguments {
            paths: named,
            ..arguments
        })
    }
}

fn scope_of(paths: &[Option<String>]) -> Scope {
    let code_files = paths.iter().all(|path| names_code_file(path.as_deref()));
    if paths.is_empty() {
        Scope::Tree
    } else if code_files {
        Scope::CodeFiles
    } else if paths.iter().any(|path| names_tree(path.as_deref())) {
        Scope::Tree
    } else {
        assert!(
            paths.iter().all(Option::is_some),
            "an expansion names a tree"
        );
        Scope::OtherFiles
    }
}

fn names_code_file(path: Option<&str>) -> bool {
    let Some(text) = path else {
        return false;
    };
    let language = Language::of_path(Path::new(text));
    language.is_some()
}

fn names_tree(path: Option<&str>) -> bool {
    let Some(text) = path else {
        return true;
    };
    let directory =
        text == CURRENT_DIRECTORY || text == PARENT_DIRECTORY || text.ends_with(PATH_SEPARATOR);
    let glob = text.contains(GLOB_CHARACTERS);
    let extension = Path::new(text).extension();
    let tree = directory || glob || extension.is_none();
    if text.is_empty() {
        assert!(tree, "an empty path names no extension");
    }
    if extension.is_some() {
        assert!(
            text.contains(EXTENSION_SEPARATOR),
            "a path with an extension holds its separator"
        );
    }
    tree
}

fn pattern_of(patterns: &[Option<String>]) -> Pattern {
    let mut texts: Vec<&str> = Vec::new();
    for pattern in patterns {
        let Some(text) = pattern.as_deref() else {
            return Pattern::Other;
        };
        texts.push(text);
    }
    assert_eq!(texts.len(), patterns.len(), "every pattern is text");
    match texts.as_slice() {
        [] => Pattern::Other,
        [one] => pattern_of_one(one),
        several => {
            if all_identifiers(several) {
                Pattern::Alternation
            } else {
                Pattern::Other
            }
        }
    }
}

fn pattern_of_one(text: &str) -> Pattern {
    let word = stripped(text);
    if is_identifier(word) {
        Pattern::Identifier
    } else if is_declaration(text) {
        Pattern::Declaration
    } else if is_qualified(text) {
        Pattern::Qualified
    } else if is_alternation(text) {
        Pattern::Alternation
    } else {
        Pattern::Other
    }
}

fn is_declaration(text: &str) -> bool {
    let mut spaced = text.to_owned();
    for token in WHITESPACE_TOKENS {
        spaced = spaced.replace(token, WORD_SEPARATOR);
    }
    let words: Vec<&str> = spaced
        .split(WORD_SEPARATOR)
        .filter(|word| !word.is_empty())
        .collect();
    match words.as_slice() {
        [.., keyword, name] => {
            let kind = Kind::of_keyword(keyword);
            if kind.is_some() {
                let word = stripped(name);
                is_identifier(word)
            } else {
                false
            }
        }
        [] | [_] => false,
    }
}

fn is_qualified(text: &str) -> bool {
    let mut joined = text.to_owned();
    for token in QUALIFIER_TOKENS {
        joined = joined.replace(token, QUALIFIER_SEPARATOR);
    }
    let parts: Vec<&str> = joined.split(QUALIFIER_SEPARATOR).collect();
    assert!(!parts.is_empty(), "a split yields at least one part");
    all_identifiers(&parts)
}

fn is_alternation(text: &str) -> bool {
    let word = stripped(text);
    let inner = ungrouped(word);
    let joined = inner.replace(ALTERNATION_TOKEN, ALTERNATION_SEPARATOR);
    let parts: Vec<&str> = joined.split(ALTERNATION_SEPARATOR).collect();
    assert!(!parts.is_empty(), "a split yields at least one part");
    all_identifiers(&parts)
}

fn all_identifiers(parts: &[&str]) -> bool {
    if parts.len() >= JOINED_IDENTIFIERS_MIN {
        parts.iter().all(|part| {
            let word = stripped(part);
            is_identifier(word)
        })
    } else {
        false
    }
}

fn stripped(text: &str) -> &str {
    let opened = WORD_OPENINGS
        .iter()
        .find_map(|opening| text.strip_prefix(opening))
        .unwrap_or(text);
    let closed = WORD_CLOSINGS
        .iter()
        .find_map(|closing| opened.strip_suffix(closing))
        .unwrap_or(opened);
    assert!(closed.len() <= text.len(), "stripping removes text");
    assert!(text.contains(closed), "what is left stands in the text");
    closed
}

fn ungrouped(text: &str) -> &str {
    let inner = GROUPS
        .iter()
        .find_map(|(opening, closing)| text.strip_prefix(opening)?.strip_suffix(closing))
        .unwrap_or(text);
    assert!(inner.len() <= text.len(), "ungrouping removes text");
    assert!(text.contains(inner), "what is left stands in the text");
    inner
}

fn is_identifier(text: &str) -> bool {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if first == IDENTIFIER_JOINER || first.is_ascii_alphabetic() {
        let rest_joined = characters
            .all(|character| character == IDENTIFIER_JOINER || character.is_ascii_alphanumeric());
        let holds_letter = text
            .chars()
            .any(|character| character.is_ascii_alphabetic());
        let identifier = if rest_joined { holds_letter } else { false };
        if identifier {
            assert!(text.is_ascii(), "an identifier is ASCII");
            assert!(!text.is_empty(), "an identifier holds a character");
        }
        identifier
    } else {
        false
    }
}

#[cfg(test)]
mod tests;
