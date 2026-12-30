use std::path::Path;

use excerpt::cli::{Command, parse_arguments};
use excerpt::guard::{SimpleCommand, StandardInput, simple_commands};
use excerpt::item::Kind;
use excerpt::language::Language;
use excerpt::uses;

use crate::search_arguments::{SearchArguments, Searcher, read, searcher_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Program {
    Rg,
    Grep,
    Uses,
}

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
    pub program: Program,
    pub pattern: Pattern,
    pub scope: Scope,
}

struct Searched {
    program: Program,
    patterns: Vec<Option<String>>,
    paths: Vec<Option<String>>,
}

pub const USES_SUBCOMMAND: &str = "uses";
const SEARCH_WORDS: [&str; 3] = ["rg", "grep", USES_SUBCOMMAND];
const EXCERPT_PROGRAM: &str = "excerpt";
const EXCERPT_WORDS: usize = 2;
const EXPANSION_PLACEHOLDER: &str = "\0:1";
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
    let names_searcher = SEARCH_WORDS.iter().any(|word| command.contains(word));
    if names_searcher {
        let commands = simple_commands(command);
        let searched = commands.iter().find_map(searched_by)?;
        let pattern = pattern_of(&searched.patterns);
        let scope = scope_of(&searched.paths);
        if searched.patterns.is_empty() {
            assert_eq!(
                pattern,
                Pattern::Other,
                "a search naming no pattern is other"
            );
        }
        if searched.paths.is_empty() {
            assert_eq!(scope, Scope::Tree, "a search naming no path reads the tree");
        }
        if searched.program == Program::Uses {
            assert_eq!(searched.patterns.len(), 1, "a uses call names one name");
        }
        Some(Search {
            program: searched.program,
            pattern,
            scope,
        })
    } else {
        None
    }
}

/// # Panics
///
/// When the subcommand's position falls outside the command's arguments, which finding it
/// among them rules out.
#[must_use]
pub fn excerpt_arguments<'simple>(
    simple: &'simple SimpleCommand,
    subcommand: &str,
) -> Option<&'simple [Option<String>]> {
    let end = subcommand_end(simple, subcommand)?;
    assert!(end >= 1, "the subcommand is an argument");
    let Some(words) = simple.arguments.get(end..) else {
        unreachable!("the subcommand is one of the arguments")
    };
    assert!(
        words.len() < simple.arguments.len(),
        "the words follow the subcommand"
    );
    Some(words)
}

fn subcommand_end(simple: &SimpleCommand, subcommand: &str) -> Option<usize> {
    if simple.program == EXCERPT_PROGRAM {
        let first = simple.arguments.first().and_then(Option::as_deref);
        if first == Some(subcommand) {
            return Some(1);
        }
    }
    let pair_start = simple
        .arguments
        .windows(EXCERPT_WORDS)
        .position(|pair| names_subcommand(pair, subcommand))?;
    let Some(end) = pair_start.checked_add(EXCERPT_WORDS) else {
        unreachable!("a pair found ends within the arguments")
    };
    Some(end)
}

fn names_subcommand(pair: &[Option<String>], subcommand: &str) -> bool {
    match pair {
        [Some(program), Some(word)] if program == EXCERPT_PROGRAM => word == subcommand,
        _ => false,
    }
}

fn searched_by(simple: &SimpleCommand) -> Option<Searched> {
    let Some(searcher) = searcher_of(&simple.program) else {
        let words = excerpt_arguments(simple, USES_SUBCOMMAND)?;
        return uses_searched(words);
    };
    let arguments = files_searched(searcher, simple)?;
    let program = match searcher {
        Searcher::Rg => Program::Rg,
        Searcher::Grep => Program::Grep,
    };
    Some(Searched {
        program,
        patterns: arguments.patterns,
        paths: arguments.paths,
    })
}

fn uses_searched(words: &[Option<String>]) -> Option<Searched> {
    let mut arguments = vec![USES_SUBCOMMAND.to_owned()];
    for word in words {
        let argument = word
            .clone()
            .unwrap_or_else(|| EXPANSION_PLACEHOLDER.to_owned());
        arguments.push(argument);
    }
    assert!(
        arguments.len() > words.len(),
        "the subcommand leads the words"
    );
    let (name, paths) = match parse_arguments(&arguments) {
        Ok(Command::Uses { name, paths, .. }) => (name, paths),
        Ok(other) => unreachable!("a call opening with uses parses as uses: {other:?}"),
        Err(_) => return None,
    };
    let pattern = expanded(name);
    if let Some(text) = pattern.as_deref() {
        if uses::parse(text).is_err() {
            return None;
        }
    }
    let named: Vec<Option<String>> = paths.into_iter().map(expanded).collect();
    assert!(!named.is_empty(), "a uses call walks at least one path");
    Some(Searched {
        program: Program::Uses,
        patterns: vec![pattern],
        paths: named,
    })
}

fn expanded(argument: String) -> Option<String> {
    if argument == EXPANSION_PLACEHOLDER {
        None
    } else {
        Some(argument)
    }
}

fn files_searched(searcher: Searcher, simple: &SimpleCommand) -> Option<SearchArguments> {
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
