use crate::item::Lines;
use crate::select::LineRange;

/// The path read when a command names none: the working directory.
const DEFAULT_PATH: &str = ".";
const PLACE_SEPARATOR: char = ':';
const RANGE_SEPARATOR: char = '-';
const AFTER_FLAG: &str = "--after";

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
    ShowRange(RangePlace),
    Uses {
        name: String,
        after: Option<Place>,
        paths: Vec<String>,
    },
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

/// A range of one file's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangePlace {
    pub path: String,
    pub range: LineRange,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UsageFault {
    MissingCommand,
    UnknownCommand(String),
    UnknownFlag(String),
    MissingName,
    PlaceAndPath(String),
    PlaceAndAll,
    PlaceLine(String),
    PlaceRange(String),
    MissingUsesName,
    AfterValueMissing,
    AfterValueMalformed(String),
    AfterRepeated,
    GuardArgument(String),
    BriefArgument(String),
}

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
        ["uses", rest @ ..] => parse_uses(rest),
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
    let command = match name_word(&name) {
        NameWord::Name => {
            return Ok(Command::Show {
                name,
                all,
                paths: or_working_directory(paths),
            });
        }
        NameWord::NoLine => return Err(UsageFault::PlaceLine(name)),
        NameWord::BackwardRange => return Err(UsageFault::PlaceRange(name)),
        NameWord::Place { path, line } => {
            assert!(line >= 1, "a place's line is numbered from 1");
            Command::ShowPlace(Place {
                path: path.to_owned(),
                line,
            })
        }
        NameWord::Range { path, range } => Command::ShowRange(RangePlace {
            path: path.to_owned(),
            range,
        }),
    };
    if let Some(path) = paths.first() {
        return Err(UsageFault::PlaceAndPath(path.clone()));
    }
    if all {
        return Err(UsageFault::PlaceAndAll);
    }
    Ok(command)
}

fn parse_uses(words: &[&str]) -> Result<Command, UsageFault> {
    let mut after = None;
    let mut name = None;
    let mut paths = Vec::new();
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        if *word == AFTER_FLAG {
            if after.is_some() {
                return Err(UsageFault::AfterRepeated);
            }
            let Some(value) = rest.next() else {
                return Err(UsageFault::AfterValueMissing);
            };
            let Some(place) = after_place(value) else {
                return Err(UsageFault::AfterValueMalformed((*value).to_owned()));
            };
            after = Some(place);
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
        return Err(UsageFault::MissingUsesName);
    };
    Ok(Command::Uses {
        name,
        after,
        paths: or_working_directory(paths),
    })
}

fn after_place(value: &str) -> Option<Place> {
    let (path, line_digits) = value.rsplit_once(PLACE_SEPARATOR)?;
    if path.is_empty() {
        return None;
    }
    if !is_digits(line_digits) {
        return None;
    }
    let line = line_digits.parse::<usize>().ok()?;
    if line == 0 {
        return None;
    }
    assert!(line >= 1, "a resume line is numbered from 1");
    Some(Place {
        path: path.to_owned(),
        line,
    })
}

enum NameWord<'word> {
    Name,
    Place { path: &'word str, line: usize },
    Range { path: &'word str, range: LineRange },
    NoLine,
    BackwardRange,
}

fn name_word(word: &str) -> NameWord<'_> {
    let Some((head, tail)) = word.rsplit_once(PLACE_SEPARATOR) else {
        return NameWord::Name;
    };
    if !is_digits(tail) {
        return range_word(head, tail);
    }
    let (path, line_digits) = match head.rsplit_once(PLACE_SEPARATOR) {
        Some((path, line_digits)) if is_digits(line_digits) => (path, line_digits),
        Some(_) | None => (head, tail),
    };
    if path.is_empty() {
        return NameWord::Name;
    }
    assert!(is_digits(line_digits), "a place's line is digits");
    match line_number(line_digits) {
        Some(line) => NameWord::Place { path, line },
        None => NameWord::NoLine,
    }
}

/// Reads the word `path:tail` whose tail is no line: a range where the tail is one,
/// `10-40`, `10-`, or `-20`, and a name otherwise.
fn range_word<'word>(path: &'word str, tail: &str) -> NameWord<'word> {
    let Some((first, last)) = tail.split_once(RANGE_SEPARATOR) else {
        return NameWord::Name;
    };
    let is_range = match (first, last) {
        ("", digits) | (digits, "") => is_digits(digits),
        (first, last) => is_digits(first) && is_digits(last),
    };
    if !is_range {
        return NameWord::Name;
    }
    if path.is_empty() {
        return NameWord::Name;
    }
    let range = match (line_number(first), line_number(last)) {
        (Some(first), Some(last)) if last < first => return NameWord::BackwardRange,
        (Some(first), Some(last)) => LineRange::Between(Lines::new(first, last)),
        (Some(first), None) if last.is_empty() => LineRange::From(first),
        (None, Some(count)) if first.is_empty() => LineRange::Last(count),
        _ => return NameWord::NoLine,
    };
    NameWord::Range { path, range }
}

/// The number digits spell, from 1; none for 0 or more than a usize holds.
fn line_number(digits: &str) -> Option<usize> {
    digits.parse::<usize>().ok().filter(|line| *line >= 1)
}

fn is_digits(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    text.bytes().all(|byte| byte.is_ascii_digit())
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
