use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::place::{Place, PlaceFault, RangePlace, Subject};

/// The path read when a command names none: the working directory.
const DEFAULT_PATH: &str = ".";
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

#[derive(Debug, PartialEq, Eq)]
pub enum UsageFault {
    MissingCommand,
    UnknownCommand(String),
    UnknownFlag(String),
    MissingName,
    PlaceAndPath(String),
    PlaceAndAll,
    Place(PlaceFault),
    MissingUsesName,
    AfterValueMissing,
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
    let subject = Subject::from_word(&name).map_err(UsageFault::Place)?;
    let command = match subject {
        Subject::Name(name) => {
            return Ok(Command::Show {
                name,
                all,
                paths: or_working_directory(paths),
            });
        }
        Subject::Line(place) => Command::ShowPlace(place),
        Subject::Range(place) => Command::ShowRange(place),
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
            let place = Place::from_after_value(value).map_err(UsageFault::Place)?;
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
