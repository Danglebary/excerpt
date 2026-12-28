//! The command the hook hands back in place of one it blocks, each read in it replaced by
//! the excerpt command that answers it. A read is replaced only where `plain` accepts the
//! whole command, the read prints to the terminal, and its words select a file and a range
//! excerpt can name; every other command is refused.

mod plain;
mod preservation;

use std::path::Path;

use tree_sitter::Node;

use self::plain::{PlainCommand, plain_commands};
use self::preservation::preserves_files;
use super::{
    Document, awk_comparison, is_digits, is_line_number_program, is_option, is_record_number,
    node_text, shell_word,
};
use crate::item::Lines;
use crate::language::Language;
use crate::select::LineRange;

/// The lines `head` and `tail` print where no count is named.
const DEFAULT_LINES: usize = 10;

/// A command as it runs once each read the hook blocks is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewrite {
    pub command: String,
    pub replacements: Vec<Replacement>,
}

/// One read as the command wrote it, and the excerpt command standing in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pub read: String,
    pub excerpt: String,
}

/// The reads the hook blocks in a command, simple commands in document order, and the root
/// of the tree they stand in.
pub(super) struct Blocked<'tree, 'reads> {
    pub(super) root: Node<'tree>,
    pub(super) reads: &'reads [Node<'tree>],
}

/// The document with each read replaced, or none where any one of them has no replacement.
pub(super) fn rewrite(document: &Document<'_>, blocked: &Blocked<'_, '_>) -> Option<Rewrite> {
    let Blocked { root, reads } = *blocked;
    assert!(!reads.is_empty(), "a command is rewritten for a read in it");
    if root.has_error() {
        return None;
    }
    let commands = plain_commands(document, root)?;
    if !preserves_files_from(&commands, reads) {
        return None;
    }
    let mut command = String::with_capacity(document.text.len());
    let mut replacements = Vec::new();
    let mut copied: usize = 0;
    for read in reads {
        let command_read = commands
            .iter()
            .find(|command| command.span == read.byte_range())?;
        let excerpt = replacement(command_read)?;
        let Some(before) = document.text.get(copied..read.start_byte()) else {
            unreachable!("reads stand in document order, none inside another");
        };
        command.push_str(before);
        command.push_str(&excerpt);
        copied = read.end_byte();
        let written = node_text(*read, document.text);
        replacements.push(Replacement {
            read: written.to_owned(),
            excerpt,
        });
    }
    let Some(after) = document.text.get(copied..) else {
        unreachable!("a read ends within the text it was parsed from");
    };
    command.push_str(after);
    assert_eq!(
        replacements.len(),
        reads.len(),
        "every read is replaced or none is"
    );
    Some(Rewrite {
        command,
        replacements,
    })
}

fn preserves_files_from(commands: &[PlainCommand], reads: &[Node<'_>]) -> bool {
    let Some(first) = reads.first() else {
        unreachable!("a command is rewritten for a read in it");
    };
    let mut from_first_read = commands
        .iter()
        .skip_while(|command| command.span.start < first.start_byte());
    from_first_read.all(preserves_files)
}

/// The excerpt command that answers one read, or none where the read has none.
fn replacement(read: &PlainCommand) -> Option<String> {
    let is_replaceable = read.is_spelled_out && read.prints_to_the_terminal;
    if !is_replaceable {
        return None;
    }
    let words: Vec<&str> = read.words.iter().map(String::as_str).collect();
    let (program, arguments) = words.split_first()?;
    match *program {
        "cat" => outline_for_cat(arguments),
        "sed" | "gsed" => show_for(&sed_range(arguments)?),
        "awk" | "gawk" | "mawk" | "nawk" => show_for(&awk_range(arguments)?),
        "head" => show_for(&head_range(arguments)?),
        "tail" => show_for(&tail_range(arguments)?),
        _ => None,
    }
}

/// A line-range read: one code file and the lines printed of it.
struct RangeRead<'w> {
    path: &'w str,
    range: LineRange,
}

fn show_for(read: &RangeRead<'_>) -> Option<String> {
    let RangeRead { path, range } = *read;
    if !is_code_path(path) {
        return None;
    }
    let place = shell_word(&format!("{path}:{range}"));
    Some(format!("excerpt show {place}"))
}

/// `cat` of code files alone, numbered or not, as an outline of each.
fn outline_for_cat(arguments: &[&str]) -> Option<String> {
    let (["-n" | "--number", paths @ ..] | paths) = arguments;
    if paths.is_empty() {
        return None;
    }
    let mut command = String::from("excerpt outline");
    for path in paths {
        if !is_code_path(path) {
            return None;
        }
        command.push(' ');
        command.push_str(&shell_word(path));
    }
    Some(command)
}

/// Whether a word names a file excerpt reads, is no flag to it, and stands bare in a
/// command as it is: zsh reads a leading `=` as a program to look up.
fn is_code_path(word: &str) -> bool {
    let is_bare = !is_option(word) && !word.starts_with('=');
    is_bare && Language::of_path(Path::new(word)).is_some()
}

/// `sed -n SCRIPT FILE`, its script printing one range numbered at both ends.
fn sed_range<'w>(arguments: &[&'w str]) -> Option<RangeRead<'w>> {
    let ["-n" | "--quiet" | "--silent", script, path] = arguments else {
        return None;
    };
    let mut commands = script.split([';', '\n']).map(str::trim);
    let address = commands.next()?.strip_suffix('p')?;
    let range = sed_address_range(address.trim_end())?;
    if let Some(quit) = commands.next() {
        let quit_line = line_number(quit.strip_suffix('q')?.trim_end())?;
        let LineRange::Between(lines) = range else {
            return None;
        };
        if quit_line < lines.last() {
            return None;
        }
    }
    if commands.next().is_some() {
        return None;
    }
    Some(RangeRead { path, range })
}

/// The lines `12`, `10,40`, `100,$`, `5,+10`, or `$` selects.
fn sed_address_range(address: &str) -> Option<LineRange> {
    if address == "$" {
        return Some(LineRange::Last(1));
    }
    let Some((first, last)) = address.split_once(',') else {
        let line = line_number(address)?;
        return lines_between(line, line);
    };
    let first = line_number(first)?;
    if last == "$" {
        return Some(LineRange::From(first));
    }
    let last = match last.strip_prefix('+') {
        Some(count) => first.checked_add(number(count)?)?,
        None => line_number(last)?,
    };
    lines_between(first, last)
}

/// One counting flag of `head` or `tail` and the file it reads, the count as written.
struct EndRead<'w> {
    count: Option<&'w str>,
    path: &'w str,
}

fn end_read<'w>(arguments: &[&'w str]) -> Option<EndRead<'w>> {
    let (count, path) = match arguments {
        [path] => (None, *path),
        ["-n" | "--lines", count, path] => (Some(*count), *path),
        [flag, path] => {
            let count = flag
                .strip_prefix("--lines=")
                .or_else(|| flag.strip_prefix("-n"))
                .or_else(|| flag.strip_prefix('-').filter(|digits| is_digits(digits)))?;
            (Some(count), *path)
        }
        _ => return None,
    };
    Some(EndRead { count, path })
}

fn head_range<'w>(arguments: &[&'w str]) -> Option<RangeRead<'w>> {
    let EndRead { count, path } = end_read(arguments)?;
    let last = match count {
        Some(count) => line_number(count)?,
        None => DEFAULT_LINES,
    };
    let range = lines_between(1, last)?;
    Some(RangeRead { path, range })
}

fn tail_range<'w>(arguments: &[&'w str]) -> Option<RangeRead<'w>> {
    let EndRead { count, path } = end_read(arguments)?;
    let range = match count {
        Some(count) => match count.strip_prefix('+') {
            Some(first) => LineRange::From(line_number(first)?),
            None => LineRange::Last(line_number(count)?),
        },
        None => LineRange::Last(DEFAULT_LINES),
    };
    Some(RangeRead { path, range })
}

/// `awk PROGRAM FILE`, its program printing one run of lines chosen by number.
fn awk_range<'w>(arguments: &[&'w str]) -> Option<RangeRead<'w>> {
    let [program, path] = arguments else {
        return None;
    };
    assert!(
        is_line_number_program(program),
        "only a read by line number is replaced"
    );
    let (condition, action) = match program.split_once('{') {
        Some((condition, action)) => (condition, Some(action.trim_start())),
        None => (*program, None),
    };
    let mut first = 1;
    let mut last = None;
    for term in condition.split("&&") {
        let bounds = awk_bounds(term)?;
        first = first.max(bounds.first);
        last = match (last, bounds.last) {
            (Some(known), Some(bound)) => Some(bound.min(known)),
            (known, bound) => known.or(bound),
        };
    }
    let range = match last {
        Some(last) => lines_between(first, last)?,
        None => LineRange::From(first),
    };
    if let Some(action) = action {
        // `exit` ends the read at the first line selected, once it is printed.
        if action.contains("exit") {
            if last != Some(first) {
                return None;
            }
            if !action.starts_with("print") {
                return None;
            }
        }
    }
    Some(RangeRead { path, range })
}

/// The lines one comparison of a record number lets through; no last where it bounds none.
struct AwkBounds {
    first: usize,
    last: Option<usize>,
}

fn awk_bounds(term: &str) -> Option<AwkBounds> {
    let (left, right) = awk_comparison(term)?;
    let sides = term.trim();
    let operator = sides.strip_prefix(left)?.strip_suffix(right)?.trim();
    let (operator, bound) = if is_record_number(left) {
        (operator, number(right)?)
    } else {
        (mirrored(operator)?, number(left)?)
    };
    let (first, last) = match operator {
        "==" => (bound, Some(bound)),
        ">=" => (bound, None),
        ">" => (bound.checked_add(1)?, None),
        "<=" => (1, Some(bound)),
        "<" => (1, Some(bound.checked_sub(1)?)),
        _ => return None,
    };
    Some(AwkBounds { first, last })
}

/// The comparison that holds of a pair where `operator` holds of the pair turned around.
fn mirrored(operator: &str) -> Option<&'static str> {
    match operator {
        "==" => Some("=="),
        ">=" => Some("<="),
        ">" => Some("<"),
        "<=" => Some(">="),
        "<" => Some(">"),
        _ => None,
    }
}

fn lines_between(first: usize, last: usize) -> Option<LineRange> {
    if first == 0 {
        return None;
    }
    if last < first {
        return None;
    }
    Some(LineRange::Between(Lines::new(first, last)))
}

/// A number of a line or of lines, from 1.
fn line_number(text: &str) -> Option<usize> {
    number(text).filter(|line| *line >= 1)
}

fn number(text: &str) -> Option<usize> {
    if !is_digits(text) {
        return None;
    }
    text.parse::<usize>().ok()
}

#[cfg(test)]
mod tests;
