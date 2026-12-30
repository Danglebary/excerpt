#[cfg(test)]
mod tests;

use std::ffi::OsString;

use clap::builder::StyledStr;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Args, Parser, Subcommand};
use excerpt::place::{Place, RangePlace, Subject};

use crate::grammar::{self, GRAMMAR, UsageFault};

pub const TOOL: &str = "excerpt";

const WORKING_DIRECTORY: &str = ".";
const SHORT_FLAG_OPENING: char = '-';
const LONG_FLAG_OPENING: &str = "--";
const FLAG_VALUE_SEPARATOR: char = '=';

#[derive(Debug, Parser)]
#[command(
    name = TOOL,
    version,
    about,
    after_help = GRAMMAR,
    arg_required_else_help = false
)]
struct Arguments {
    #[command(subcommand)]
    form: Form,
}

#[derive(Debug, Subcommand)]
enum Form {
    #[command(about = "Lists every item in each file, with the lines it spans")]
    Outline(OutlineWords),
    #[command(about = "Prints an item whole, by its name, by a line it holds, or by a range")]
    Show(ShowWords),
    #[command(about = "Prints each line that uses a name, beneath the item holding it")]
    Uses(UsesWords),
    #[command(
        about = "Claude Code's PreToolUse hook: reads its JSON on stdin and replaces or blocks a call that prints lines of a file excerpt reads"
    )]
    Guard,
    #[command(
        about = "Claude Code's SubagentStart hook: prints the JSON that tells a starting subagent how to read code with excerpt"
    )]
    Brief,
}

#[derive(Debug, Args)]
struct OutlineWords {
    #[arg(
        value_name = "PATH",
        help = "A file, or a directory to walk; the working directory where none is named"
    )]
    paths: Vec<String>,
}

#[derive(Debug, Args)]
struct ShowWords {
    #[arg(
        long,
        overrides_with = "all",
        help = "Print every item that answers NAME"
    )]
    all: bool,
    #[arg(
        value_name = "NAME",
        help = "An item's name, or PATH:LINE, PATH:LINE:COLUMN, PATH:FIRST-LAST, PATH:FIRST-, or PATH:-COUNT"
    )]
    name: String,
    #[arg(
        value_name = "PATH",
        help = "Where to look for NAME; the working directory where none is named"
    )]
    paths: Vec<String>,
}

#[derive(Debug, Args)]
struct UsesWords {
    #[arg(
        long,
        value_name = "PATH:LINE",
        allow_hyphen_values = true,
        help = "Resume past the last line a page printed"
    )]
    after: Option<String>,
    #[arg(value_name = "NAME", help = "The name whose uses to find")]
    name: String,
    #[arg(
        value_name = "PATH",
        help = "Where to look for uses; the working directory where none is named"
    )]
    paths: Vec<String>,
}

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
    Guard,
    Brief,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Display { text: String },
    Usage { text: String },
    Run { command: Command },
}

/// # Panics
///
/// Panics when `arguments` is empty, since the arguments a process receives begin with
/// the program's name.
#[must_use]
pub fn answer(arguments: &[OsString]) -> Answer {
    assert!(
        !arguments.is_empty(),
        "the arguments begin with the program's name"
    );
    let parsed = Arguments::try_parse_from(arguments);
    let answer = match parsed {
        Ok(Arguments { form }) => match command_of(form) {
            Ok(command) => Answer::Run { command },
            Err(fault) => Answer::Usage {
                text: grammar::usage_fault(&fault),
            },
        },
        Err(error) => {
            let error = naming_the_whole_word(error, arguments);
            let text = error.render().to_string();
            if error.use_stderr() {
                Answer::Usage { text }
            } else {
                Answer::Display { text }
            }
        }
    };
    match &answer {
        Answer::Display { text } | Answer::Usage { text } => {
            assert!(!text.is_empty(), "every answer carries text");
        }
        Answer::Run { .. } => {}
    }
    answer
}

fn naming_the_whole_word(mut error: clap::Error, arguments: &[OsString]) -> clap::Error {
    let Some(ContextValue::String(part)) = error.get(ContextKind::InvalidArg) else {
        return error;
    };
    let part = part.clone();
    let Some(word) = refused_word(&part, arguments) else {
        return error;
    };
    let is_a_whole_long_flag = word == part && word.starts_with(LONG_FLAG_OPENING);
    if is_a_whole_long_flag {
        return error;
    }
    if let Some(ContextValue::StyledStrs(tips)) = error.get(ContextKind::Suggested) {
        let tip_for_the_part = format!("to pass '{part}' as a value, use '-- {part}'");
        let mut tips = tips.clone();
        for tip in &mut tips {
            if tip.to_string() == tip_for_the_part {
                *tip = StyledStr::from(grammar::operand_tip(word));
            }
        }
        error.insert(ContextKind::Suggested, ContextValue::StyledStrs(tips));
    }
    let whole = ContextValue::String(word.to_owned());
    error.insert(ContextKind::InvalidArg, whole);
    error
}

fn refused_word<'arguments>(
    part: &str,
    arguments: &'arguments [OsString],
) -> Option<&'arguments str> {
    for (index, argument) in arguments.iter().enumerate() {
        let Some(word) = argument.to_str() else {
            continue;
        };
        if !opens_with_flag(word, part) {
            continue;
        }
        let Some(up_to_the_word) = arguments.get(..=index) else {
            unreachable!("the word is one of the arguments");
        };
        if let Err(error) = Arguments::try_parse_from(up_to_the_word) {
            if error.kind() == ErrorKind::UnknownArgument {
                return Some(word);
            }
        }
    }
    None
}

fn opens_with_flag(word: &str, flag: &str) -> bool {
    let Some(rest) = word.strip_prefix(flag) else {
        return false;
    };
    if flag.starts_with(LONG_FLAG_OPENING) {
        rest.is_empty() || rest.starts_with(FLAG_VALUE_SEPARATOR)
    } else {
        flag.starts_with(SHORT_FLAG_OPENING)
    }
}

fn command_of(form: Form) -> Result<Command, UsageFault> {
    match form {
        Form::Outline(OutlineWords { paths }) => Ok(Command::Outline {
            paths: or_working_directory(paths),
        }),
        Form::Show(words) => shown(words),
        Form::Uses(words) => used(words),
        Form::Guard => Ok(Command::Guard),
        Form::Brief => Ok(Command::Brief),
    }
}

fn shown(words: ShowWords) -> Result<Command, UsageFault> {
    let ShowWords { all, name, paths } = words;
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

fn used(words: UsesWords) -> Result<Command, UsageFault> {
    let UsesWords { after, name, paths } = words;
    let after = match after {
        Some(value) => {
            let place = Place::from_after_value(&value).map_err(UsageFault::Place)?;
            Some(place)
        }
        None => None,
    };
    Ok(Command::Uses {
        name,
        after,
        paths: or_working_directory(paths),
    })
}

fn or_working_directory(paths: Vec<String>) -> Vec<String> {
    if paths.is_empty() {
        return vec![WORKING_DIRECTORY.to_owned()];
    }
    paths
}
