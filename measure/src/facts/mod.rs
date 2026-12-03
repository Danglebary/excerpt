//! What one transcript holds that the measures count: each Bash call naming a code file
//! and each Read of one, made inside the window, with what its result came to.
//!
//! Pure: the shell hands in each line as it reads it, so a transcript replays from fixture
//! lines.

use std::collections::HashMap;
use std::path::Path;

use claude_code_transcript::calls::{
    Awaited, CALLS_AWAITING_MAX, Call, Completed, Paired, Pairing, calls_of, results_of,
};
use claude_code_transcript::record::{Assistant, Line, ResultPart, ToolResult, ToolUse, User};
use excerpt::guard::{ReadSpan, SimpleCommand, Verdict, read_span, simple_commands, verdict};
use excerpt::language::{EXTENSIONS, Language};
use excerpt::report::GUARD_DENIAL_OPENING;
use serde_json::Value;

use crate::search::{Search, search_of};
use crate::window::Window;
use crate::{Full, one_more};

/// The most calls one transcript's facts hold.
pub const FACTS_PER_TRANSCRIPT_MAX: usize = 100_000;

/// The tools whose calls the measures count, by the names their calls carry.
const BASH_TOOL: &str = "Bash";
const READ_TOOL: &str = "Read";
const EDIT_TOOL: &str = "Edit";
const WRITE_TOOL: &str = "Write";
const MULTI_EDIT_TOOL: &str = "MultiEdit";
const NOTEBOOK_EDIT_TOOL: &str = "NotebookEdit";
const EXCERPT_PROGRAM: &str = "excerpt";
const SHOW_SUBCOMMAND: &str = "show";
const OUTLINE_SUBCOMMAND: &str = "outline";

/// Claude Code records a `PreToolUse` hook's refusal as the call's error result, its text
/// `PreToolUse:<tool> hook error: [<command>]: <stderr>`, the command being the hook's.
/// Claude Code documents no transcript schema; the form was read off all 496 refusals in
/// this machine's transcripts on 2026-10-30.
const HOOK_ERROR_OPENING: &str = "PreToolUse:";
const GUARD_HOOK_LABEL: &str = " hook error: [excerpt guard]: ";

/// The calls one transcript made inside the window, each with what its result came to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Each Bash call naming a code file, in the order its result arrived.
    pub commands: Vec<CodeCommand>,
    /// Each Read of a code file, in the order its result arrived.
    pub reads: Vec<CodeRead>,
    pub searches: Vec<SearchCall>,
    /// The calls the pairing handed back, each a duplicate of an id awaiting its result or
    /// past the bound of calls awaiting.
    pub unheld: usize,
}

/// A Bash call naming a code file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeCommand {
    pub command: String,
    pub refused: bool,
}

/// A Read of a code file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeRead {
    pub span: ReadSpan,
    pub refused: bool,
    pub result: ReadResult,
    /// The model calls the transcript records after the one making the Read.
    pub calls_after: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchCall {
    pub search: Search,
    pub next: Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Next {
    Show,
    Outline,
    ShellRead,
    Search,
    ReadRanged,
    ReadWhole,
    Edit,
    Other,
    NoCall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFacts {
    Held,
    Skipped,
}

/// What a Read's result holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadResult {
    /// The file's lines, numbered from 1: how many, and the result's characters.
    Numbered { lines: usize, characters: usize },
    /// No numbered lines, such as a refusal or a file that could not be read.
    Unnumbered,
}

/// A call the measures count, as its input names it.
enum Counted<'call> {
    Command(&'call str),
    Read,
}

/// A Read whose transcript has not ended, which decides how many calls came after it.
struct PendingRead {
    span: ReadSpan,
    refused: bool,
    result: ReadResult,
    ordinal: usize,
}

struct PendingSearch {
    search: Search,
    ordinal: usize,
    next: Option<Next>,
}

pub struct Fold {
    window: Window,
    search_facts: SearchFacts,
    pairing: Pairing,
    ordinals_by_message_id: HashMap<String, usize>,
    awaiting_read_ordinals_by_read_id: HashMap<String, usize>,
    commands: Vec<CodeCommand>,
    reads: Vec<PendingRead>,
    awaiting_searches: HashMap<String, PendingSearch>,
    searches: Vec<PendingSearch>,
    undecided_searches: Vec<usize>,
    unheld: usize,
}

impl Fold {
    #[must_use]
    pub fn new(window: Window, search_facts: SearchFacts) -> Self {
        Self {
            window,
            search_facts,
            pairing: Pairing::new(),
            ordinals_by_message_id: HashMap::new(),
            awaiting_read_ordinals_by_read_id: HashMap::new(),
            commands: Vec::new(),
            reads: Vec::new(),
            awaiting_searches: HashMap::new(),
            searches: Vec::new(),
            undecided_searches: Vec::new(),
            unheld: 0,
        }
    }

    /// Takes the transcript's next line.
    ///
    /// # Errors
    ///
    /// [`Full::Facts`] where a result would take the transcript's facts past
    /// [`FACTS_PER_TRANSCRIPT_MAX`].
    pub fn take(&mut self, line: &Line) -> Result<(), Full> {
        match line {
            Line::Assistant(assistant) => {
                self.take_calls(assistant);
                Ok(())
            }
            Line::User(user) => self.take_results(user),
            Line::Attachment(_) | Line::Other | Line::Malformed(_) => Ok(()),
        }
    }

    /// # Panics
    ///
    /// When a Read's call stands outside the transcript's model calls, or a search awaiting
    /// its next call is not held as undecided, which no sequence of lines can cause.
    #[must_use]
    pub fn finish(self) -> Facts {
        let calls = self.ordinals_by_message_id.len();
        let mut reads = Vec::with_capacity(self.reads.len());
        for pending in self.reads {
            assert!(pending.ordinal < calls, "a Read's call is the transcript's");
            let Some(calls_after) = calls
                .checked_sub(pending.ordinal)
                .and_then(|from_the_call| from_the_call.checked_sub(1))
            else {
                unreachable!("a Read's call stands before the transcript's end")
            };
            reads.push(CodeRead {
                span: pending.span,
                refused: pending.refused,
                result: pending.result,
                calls_after,
            });
        }
        let undecided = self
            .searches
            .iter()
            .filter(|pending| pending.next.is_none())
            .count();
        assert_eq!(
            undecided,
            self.undecided_searches.len(),
            "each search awaiting its next call is held as undecided"
        );
        let mut searches = Vec::with_capacity(self.searches.len());
        for pending in self.searches {
            let next = pending.next.unwrap_or(Next::NoCall);
            searches.push(SearchCall {
                search: pending.search,
                next,
            });
        }
        assert!(
            searches.len() <= FACTS_PER_TRANSCRIPT_MAX,
            "the searches held stay within the facts bound"
        );
        if self.search_facts == SearchFacts::Skipped {
            assert!(searches.is_empty(), "a fold skipping searches holds none");
        }
        Facts {
            commands: self.commands,
            reads,
            searches,
            unheld: self.unheld,
        }
    }

    fn take_calls(&mut self, assistant: &Assistant) {
        let ordinal = self.ordinal_of(&assistant.message_id);
        for call in calls_of(assistant) {
            self.decide_searches(&call.tool_use, ordinal);
            if self.window.holds(call.envelope.timestamp) {
                self.hold(call, ordinal);
            }
        }
        assert!(
            self.awaiting_read_ordinals_by_read_id.len() <= self.pairing.awaiting(),
            "each Read with a place awaits its result"
        );
        assert!(
            self.awaiting_searches.len() <= self.pairing.awaiting(),
            "each search held awaits its result"
        );
    }

    fn hold(&mut self, call: Call, ordinal: usize) {
        let counted_as = counted(&call.tool_use);
        let is_read = matches!(counted_as, Some(Counted::Read));
        let is_counted = counted_as.is_some();
        let search = match self.search_facts {
            SearchFacts::Held => search_in(&call.tool_use),
            SearchFacts::Skipped => None,
        };
        if is_read {
            assert!(search.is_none(), "a Read is no search");
        }
        if is_counted || search.is_some() {
            let id = call.tool_use.id.clone();
            match self.pairing.await_call(call) {
                Awaited::Held => {
                    if is_read {
                        let earlier = self
                            .awaiting_read_ordinals_by_read_id
                            .insert(id.clone(), ordinal);
                        assert!(earlier.is_none(), "a Read awaits its result once");
                    }
                    if let Some(search) = search {
                        let pending = PendingSearch {
                            search,
                            ordinal,
                            next: None,
                        };
                        let earlier = self.awaiting_searches.insert(id, pending);
                        assert!(earlier.is_none(), "a search awaits its result once");
                    }
                }
                Awaited::Duplicate(_) | Awaited::Full(_) => self.unheld = one_more(self.unheld),
            }
        }
        assert!(
            self.awaiting_searches.len() <= CALLS_AWAITING_MAX,
            "the searches awaiting stop at the pairing's bound"
        );
        if self.search_facts == SearchFacts::Skipped {
            assert!(
                self.awaiting_searches.is_empty(),
                "a fold skipping searches awaits none"
            );
        }
    }

    fn decide_searches(&mut self, tool_use: &ToolUse, ordinal: usize) {
        let mut decided: Option<Next> = None;
        let awaiting_next = self
            .awaiting_searches
            .values_mut()
            .filter(|pending| pending.next.is_none());
        for pending in awaiting_next {
            if pending.ordinal < ordinal {
                let next = *decided.get_or_insert_with(|| next_of(tool_use));
                pending.next = Some(next);
            }
        }
        let searches = &mut self.searches;
        self.undecided_searches.retain(|index| {
            let Some(pending) = searches.get_mut(*index) else {
                unreachable!("an undecided search is one held")
            };
            assert!(
                pending.next.is_none(),
                "an undecided search awaits its next call"
            );
            if pending.ordinal < ordinal {
                let next = *decided.get_or_insert_with(|| next_of(tool_use));
                pending.next = Some(next);
                false
            } else {
                true
            }
        });
        assert!(
            self.undecided_searches.len() <= self.searches.len(),
            "each undecided search is one held"
        );
    }

    fn take_results(&mut self, user: &User) -> Result<(), Full> {
        for result in results_of(user) {
            if let Completed::Paired(paired) = self.pairing.complete(result) {
                let adding = self.facts_adding(&paired.call.tool_use);
                let commands_held = self.commands.len();
                let Some(commands_and_reads) = commands_held.checked_add(self.reads.len()) else {
                    unreachable!("the facts held stay below their bound")
                };
                let Some(facts_held) = commands_and_reads.checked_add(self.searches.len()) else {
                    unreachable!("the facts held stay below their bound")
                };
                let Some(held) = facts_held.checked_add(adding) else {
                    unreachable!("the facts held stay below their bound")
                };
                if held <= FACTS_PER_TRANSCRIPT_MAX {
                    self.take_paired(paired);
                } else {
                    return Err(Full::Facts);
                }
            }
        }
        Ok(())
    }

    fn facts_adding(&self, tool_use: &ToolUse) -> usize {
        let counted_facts = usize::from(counted(tool_use).is_some());
        let search_facts = usize::from(self.awaiting_searches.contains_key(&tool_use.id));
        let Some(adding) = counted_facts.checked_add(search_facts) else {
            unreachable!("a call adds at most two facts")
        };
        assert!(adding >= 1, "a call paired is counted or a search");
        adding
    }

    fn take_paired(&mut self, paired: Paired) {
        let tool_use = paired.call.tool_use;
        let search = self.awaiting_searches.remove(&tool_use.id);
        let text = text_of(&paired.result);
        let refused = is_refusal(&paired.result, &tool_use.name, &text);
        match counted(&tool_use) {
            Some(Counted::Command(command)) => self.commands.push(CodeCommand {
                command: command.to_owned(),
                refused,
            }),
            Some(Counted::Read) => {
                let Some(ordinal) = self.awaiting_read_ordinals_by_read_id.remove(&tool_use.id)
                else {
                    unreachable!("a Read held awaits with the place of its call")
                };
                let result = if refused {
                    ReadResult::Unnumbered
                } else {
                    read_result_of(&text)
                };
                self.reads.push(PendingRead {
                    span: read_span(&tool_use.input),
                    refused,
                    result,
                    ordinal,
                });
                assert!(search.is_none(), "a Read is no search");
            }
            None => assert!(search.is_some(), "only a counted call or a search is held"),
        }
        if let Some(pending) = search {
            if pending.next.is_none() {
                self.undecided_searches.push(self.searches.len());
            }
            self.searches.push(pending);
        }
        assert!(
            self.searches.len() <= FACTS_PER_TRANSCRIPT_MAX,
            "the searches held stay within the facts bound"
        );
    }

    fn ordinal_of(&mut self, message_id: &str) -> usize {
        let ordinal = if let Some(known) = self.ordinals_by_message_id.get(message_id) {
            *known
        } else {
            let next = self.ordinals_by_message_id.len();
            let earlier = self
                .ordinals_by_message_id
                .insert(message_id.to_owned(), next);
            assert!(earlier.is_none(), "a model call is placed once");
            next
        };
        assert!(
            ordinal < self.ordinals_by_message_id.len(),
            "a model call's place falls among the model calls seen"
        );
        ordinal
    }
}

/// Whether a measure counts the call, and as which.
fn counted(tool_use: &ToolUse) -> Option<Counted<'_>> {
    match tool_use.name.as_str() {
        BASH_TOOL => {
            let command = tool_use.input.get("command").and_then(Value::as_str)?;
            if names_code_file(command) {
                Some(Counted::Command(command))
            } else {
                None
            }
        }
        READ_TOOL => {
            let path = tool_use.input.get("file_path").and_then(Value::as_str)?;
            Language::of_path(Path::new(path)).map(|_| Counted::Read)
        }
        _ => None,
    }
}

fn search_in(tool_use: &ToolUse) -> Option<Search> {
    if tool_use.name == BASH_TOOL {
        let command = tool_use.input.get("command").and_then(Value::as_str)?;
        let search = search_of(command);
        if search.is_some() {
            assert!(!command.is_empty(), "a search is spelled by its command");
        }
        search
    } else {
        None
    }
}

fn next_of(tool_use: &ToolUse) -> Next {
    let next = match tool_use.name.as_str() {
        BASH_TOOL => match tool_use.input.get("command").and_then(Value::as_str) {
            Some(command) => next_of_command(command),
            None => Next::Other,
        },
        READ_TOOL => match read_span(&tool_use.input) {
            ReadSpan::Ranged => Next::ReadRanged,
            ReadSpan::Whole => Next::ReadWhole,
        },
        EDIT_TOOL | WRITE_TOOL | MULTI_EDIT_TOOL | NOTEBOOK_EDIT_TOOL => Next::Edit,
        _ => Next::Other,
    };
    match next {
        Next::Show | Next::Outline | Next::ShellRead | Next::Search => {
            assert_eq!(tool_use.name, BASH_TOOL, "only a Bash call runs a command");
        }
        Next::ReadRanged | Next::ReadWhole => {
            assert_eq!(tool_use.name, READ_TOOL, "only a Read reads a span");
        }
        Next::Edit | Next::Other => {}
        Next::NoCall => unreachable!("a call made is no absent call"),
    }
    next
}

fn next_of_command(command: &str) -> Next {
    let commands = simple_commands(command);
    let shows = commands
        .iter()
        .any(|simple| runs_excerpt(simple, SHOW_SUBCOMMAND));
    let outlines = commands
        .iter()
        .any(|simple| runs_excerpt(simple, OUTLINE_SUBCOMMAND));
    let next = if shows {
        Next::Show
    } else if outlines {
        Next::Outline
    } else if let Verdict::Deny(_) = verdict(command) {
        Next::ShellRead
    } else if search_of(command).is_some() {
        Next::Search
    } else {
        Next::Other
    };
    if shows {
        assert_eq!(next, Next::Show, "a command running show is a show");
    }
    if next == Next::Outline {
        assert!(outlines, "an outline runs excerpt outline");
    }
    next
}

fn runs_excerpt(simple: &SimpleCommand, subcommand: &str) -> bool {
    let mut words = Vec::with_capacity(one_more(simple.arguments.len()));
    words.push(Some(simple.program.as_str()));
    for argument in &simple.arguments {
        words.push(argument.as_deref());
    }
    assert_eq!(
        words.len(),
        one_more(simple.arguments.len()),
        "the words are the program and each argument"
    );
    words.windows(2).any(|pair| match pair {
        [Some(EXCERPT_PROGRAM), Some(word)] => *word == subcommand,
        _ => false,
    })
}

/// Whether `command` names a file in a language excerpt reads: one of its extensions,
/// after a dot and before no letter, digit, or underscore.
fn names_code_file(command: &str) -> bool {
    for extension in EXTENSIONS {
        let suffix = format!(".{extension}");
        for (start, matched) in command.match_indices(suffix.as_str()) {
            let Some(end) = start.checked_add(matched.len()) else {
                unreachable!("a match ends within its text")
            };
            let next = command.get(end..).and_then(|rest| rest.chars().next());
            let ends_word = match next {
                Some(character) => !is_word_character(character),
                None => true,
            };
            if ends_word {
                return true;
            }
        }
    }
    false
}

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The text of a result's text parts, joined.
fn text_of(result: &ToolResult) -> String {
    let mut text = String::new();
    for part in &result.parts {
        if let ResultPart::Text(part_text) = part {
            text.push_str(part_text);
        }
    }
    text
}

/// Whether the result is the guard's refusal of a call to `tool`.
fn is_refusal(result: &ToolResult, tool: &str, text: &str) -> bool {
    if result.is_error {
        let opening = format!("{HOOK_ERROR_OPENING}{tool}{GUARD_HOOK_LABEL}{GUARD_DENIAL_OPENING}");
        text.starts_with(&opening)
    } else {
        false
    }
}

/// What a Read's result holds. The Read tool numbers its lines as `cat -n` does, a
/// right-aligned number and a tab before each line, from 1.
fn read_result_of(text: &str) -> ReadResult {
    let mut lines = text.lines();
    let first = lines.next().and_then(line_number_of);
    if first == Some("1") {
        let mut numbered = 1;
        for line in lines {
            if line_number_of(line).is_some() {
                numbered = one_more(numbered);
            }
        }
        ReadResult::Numbered {
            lines: numbered,
            characters: text.chars().count(),
        }
    } else {
        ReadResult::Unnumbered
    }
}

/// The number a numbered line opens with, or none for a line the Read tool did not number.
fn line_number_of(line: &str) -> Option<&str> {
    let (number, _) = line.trim_start_matches(' ').split_once('\t')?;
    if number.is_empty() {
        None
    } else if number.bytes().all(|byte| byte.is_ascii_digit()) {
        Some(number)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
