//! The languages excerpt reads, each named by a file's extension.

/// A language whose grammar is compiled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Rust,
    TypeScript,
    Tsx,
}

/// Every extension excerpt reads, for the message naming them.
pub const EXTENSIONS: [&str; 5] = ["rs", "ts", "mts", "cts", "tsx"];
const PATH_SEPARATOR: char = '/';
const CURRENT_DIRECTORY: &str = ".";
const PARENT_DIRECTORY: &str = "..";
const EXTENSION_SEPARATOR: char = '.';

impl Language {
    #[must_use]
    pub fn of_path(path: &str) -> Option<Self> {
        let extension = extension_of(path)?;
        match extension {
            "rs" => Some(Self::Rust),
            "ts" | "mts" | "cts" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            _ => None,
        }
    }

    /// The tree-sitter grammar that parses the language.
    #[must_use]
    pub fn grammar(self) -> tree_sitter::Language {
        match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }

    /// What joins an item's name to the names of the items it sits in, as the language
    /// writes a path to it.
    #[must_use]
    pub const fn separator(self) -> &'static str {
        match self {
            Self::Rust => "::",
            Self::TypeScript | Self::Tsx => ".",
        }
    }
}

fn extension_of(path: &str) -> Option<&str> {
    let mut segments = path.rsplit(PATH_SEPARATOR);
    let name = segments.find(|segment| !segment.is_empty() && *segment != CURRENT_DIRECTORY)?;
    if name == PARENT_DIRECTORY {
        return None;
    }
    let (stem, extension) = name.rsplit_once(EXTENSION_SEPARATOR)?;
    if stem.is_empty() {
        return None;
    }
    assert!(
        !extension.contains(PATH_SEPARATOR),
        "an extension stands within its path's last segment"
    );
    Some(extension)
}

#[cfg(test)]
mod tests;
