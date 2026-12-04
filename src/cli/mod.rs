/// The path read when a command names none: the working directory.
const DEFAULT_PATH: &str = ".";
const PLACE_SEPARATOR: char = ':';
const RANGE_SEPARATOR: char = '-';

/// What one invocation does.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Outline {
        paths: Vec<String>,
    },
    Show {
        name: String,
        all: bool,
        paths: Vec<String>,
    },
    ShowPlace(Place),
    Help,
    Version,
    Guard,
    Brief,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub line: usize,
}

/// Every way the arguments break the grammar.
#[derive(Debug, PartialEq, Eq)]
pub enum UsageFault {
    MissingCommand,
    UnknownCommand(String),
    UnknownFlag(String),
    MissingName,
    PlaceAndPath(String),
    PlaceAndAll,
    PlaceLine(String),
    GuardArgument(String),
    BriefArgument(String),
}

/// Parses the arguments after the program name.
///
/// # Errors
///
/// Returns the first argument the grammar refuses.
pub fn parse_arguments(arguments: &[String]) -> Result<Command, UsageFault> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => Err(UsageFault::MissingCommand),
        ["--help" | "-h"] => Ok(Command::Help),
        ["--version" | "-V"] => Ok(Command::Version),
        ["outline", rest @ ..] => parse_outline(rest),
        ["show", rest @ ..] => parse_show(rest),
        ["guard"] => Ok(Command::Guard),
        ["guard", first, ..] => Err(UsageFault::GuardArgument((*first).to_owned())),
        ["brief"] => Ok(Command::Brief),
        ["brief", first, ..] => Err(UsageFault::BriefArgument((*first).to_owned())),
        [first, ..] => Err(UsageFault::UnknownCommand((*first).to_owned())),
    }
}

fn parse_outline(words: &[&str]) -> Result<Command, UsageFault> {
    let mut paths = Vec::new();
    for word in words {
        if is_flag(word) {
            return Err(UsageFault::UnknownFlag((*word).to_owned()));
        }
        paths.push((*word).to_owned());
    }
    Ok(Command::Outline {
        paths: or_working_directory(paths),
    })
}

fn parse_show(words: &[&str]) -> Result<Command, UsageFault> {
    let mut all = false;
    let mut name = None;
    let mut paths = Vec::new();
    for word in words {
        if *word == "--all" {
            all = true;
            continue;
        }
        if is_flag(word) {
            return Err(UsageFault::UnknownFlag((*word).to_owned()));
        }
        if name.is_none() {
            name = Some((*word).to_owned());
        } else {
            paths.push((*word).to_owned());
        }
    }
    let Some(name) = name else {
        return Err(UsageFault::MissingName);
    };
    match name_word(&name) {
        NameWord::Name => Ok(Command::Show {
            name,
            all,
            paths: or_working_directory(paths),
        }),
        NameWord::Place { path, line } => {
            if let Some(path) = paths.first() {
                return Err(UsageFault::PlaceAndPath(path.clone()));
            }
            if all {
                return Err(UsageFault::PlaceAndAll);
            }
            assert!(line >= 1, "a place's line is numbered from 1");
            Ok(Command::ShowPlace(Place {
                path: path.to_owned(),
                line,
            }))
        }
        NameWord::NoLine => Err(UsageFault::PlaceLine(name)),
    }
}

enum NameWord<'word> {
    Name,
    Place { path: &'word str, line: usize },
    NoLine,
}

fn name_word(word: &str) -> NameWord<'_> {
    let Some((head, tail)) = word.rsplit_once(PLACE_SEPARATOR) else {
        return NameWord::Name;
    };
    let (path, line_digits) = if is_digits(tail) {
        match head.rsplit_once(PLACE_SEPARATOR) {
            Some((path, line_digits)) if is_digits(line_digits) => (path, line_digits),
            Some(_) | None => (head, tail),
        }
    } else {
        match tail.split_once(RANGE_SEPARATOR) {
            Some((first, last)) if is_digits(first) && is_digits(last) => (head, first),
            Some(_) | None => return NameWord::Name,
        }
    };
    if path.is_empty() {
        return NameWord::Name;
    }
    assert!(is_digits(line_digits), "a place's line is digits");
    match line_digits.parse::<usize>() {
        Ok(0) | Err(_) => NameWord::NoLine,
        Ok(line) => NameWord::Place { path, line },
    }
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_flag(word: &str) -> bool {
    word.starts_with('-') && word != "-"
}

fn or_working_directory(paths: Vec<String>) -> Vec<String> {
    if paths.is_empty() {
        return vec![DEFAULT_PATH.to_owned()];
    }
    paths
}

#[cfg(test)]
mod tests;
