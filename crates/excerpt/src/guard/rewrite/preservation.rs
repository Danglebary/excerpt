use alloc::string::String;
use alloc::vec::Vec;

use super::super::{is_line_number_program, is_option, prints_line_ranges};
use super::plain::{Expansion, PlainCommand};

const READERS: [&str; 37] = [
    "basename", "cat", "cd", "cmp", "column", "comm", "cut", "date", "df", "diff", "dirname", "du",
    "echo", "excerpt", "false", "grep", "head", "jq", "ls", "nl", "od", "paste", "printf", "ps",
    "pwd", "readlink", "realpath", "rev", "seq", "sleep", "tac", "tail", "tr", "true", "uname",
    "wc", "which",
];

const FIND_CHANGES: [&str; 5] = ["-delete", "-exec", "-fls", "-fprint", "-ok"];
const RIPGREP_PROGRAMS: [&str; 2] = ["--hostname-bin", "--pre"];
const GIT_READERS: [&str; 5] = ["diff", "log", "rev-parse", "show", "status"];
const GIT_OUTPUT_FILE: [&str; 1] = ["--ou"];

pub(super) fn preserves_files(command: &PlainCommand) -> bool {
    if command.overwrites_a_file {
        return false;
    }
    let words: Vec<&str> = command.words.iter().map(String::as_str).collect();
    let Some((program, arguments)) = words.split_first() else {
        unreachable!("a command names the program it runs");
    };
    if READERS.contains(program) {
        return true;
    }
    if command.expansion == Expansion::FilesOrOptions {
        return false;
    }
    match *program {
        "awk" | "gawk" | "mawk" | "nawk" => arguments
            .first()
            .is_some_and(|script| is_line_number_program(script)),
        "find" => holds_none_led_by(arguments, &FIND_CHANGES),
        "git" => git_preserves_files(arguments),
        "rg" => holds_none_led_by(arguments, &RIPGREP_PROGRAMS),
        "sed" | "gsed" => sed_preserves_files(arguments),
        _ => false,
    }
}

fn git_preserves_files(arguments: &[&str]) -> bool {
    let (["-C", _, rest @ ..] | ["--no-pager", rest @ ..] | rest) = arguments;
    let Some((subcommand, options)) = rest.split_first() else {
        return false;
    };
    if GIT_READERS.contains(subcommand) {
        holds_none_led_by(options, &GIT_OUTPUT_FILE)
    } else {
        false
    }
}

fn sed_preserves_files(arguments: &[&str]) -> bool {
    let ["-n" | "--quiet" | "--silent", script, files @ ..] = arguments else {
        return false;
    };
    if prints_line_ranges(script) {
        !files.iter().any(|file| is_option(file))
    } else {
        false
    }
}

fn holds_none_led_by(words: &[&str], openings: &[&str]) -> bool {
    assert!(!openings.is_empty(), "a word is checked against an opening");
    !words
        .iter()
        .any(|word| openings.iter().any(|opening| word.starts_with(opening)))
}
