use std::fs;
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::process::ExitCode;

use excerpt::cli::{self, Command};
use excerpt::guard::{self, Denial, ReadCall, ReadScreen, Verdict};
use excerpt::item::{self, Outline};
use excerpt::language::Language;
use excerpt::place::{Place, RangePlace};
use excerpt::query::{self, Answer};
use excerpt::report::{
    self, Entry, File, Listing, NameShape, OUTLINE_ITEMS_MAX, RangeView, Resumed, SideBySide, Skip,
    UsesEnd, UsesPage, UsesRequest,
};
use excerpt::select::{
    self, AtLine, AtRange, Disposition, FileAnswers, Found, LineQuery, Match, RangeQuery, Selection,
};
use excerpt::uses::{self, FileUses, Search};

use crate::exit::Exit;
use crate::hook::{BashCall, HOOK_INPUT_BYTES_MAX, HookInput, RewrittenCall};
use crate::parallel::{ATTEMPT_INPUT_BYTES_MAX, Attempt, Pool, Work};
use crate::refusal::Refusal;
use crate::visited::{Root, Visit, Visited};

mod exit;
mod file_message;
mod hook;
mod parallel;
mod refusal;
mod visited;

/// The largest file read; a larger one is named as skipped.
const FILE_BYTES_MAX: u64 = 2_097_152;
/// The most source files one call reads.
const FILES_MAX: usize = 20_000;
/// The most directory entries one call walks, source files or not.
const ENTRIES_MAX: usize = 1_000_000;
/// The prefix a walk from the working directory puts on every path, which says nothing.
const WORKING_DIRECTORY_PREFIX: &str = "./";

/// mimalloc serves every allocation the process makes on musl.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let exit = match cli::parse_arguments(&arguments) {
        Ok(Command::Help) => emit(report::HELP, "", Exit::Done),
        Ok(Command::Version) => {
            let version = format!("excerpt {}\n", env!("CARGO_PKG_VERSION"));
            emit(&version, "", Exit::Done)
        }
        Ok(Command::Outline { paths }) => run_outline(&paths),
        Ok(Command::Show { name, all, paths }) => run_show(&name, all, &paths),
        Ok(Command::ShowPlace(place)) => run_show_place(&place),
        Ok(Command::ShowRange(place)) => run_show_range(&place),
        Ok(Command::Uses { name, after, paths }) => run_uses(&UsesCall {
            name: &name,
            after: after.as_ref(),
            paths: &paths,
        }),
        Ok(Command::Guard) => run_guard(),
        Ok(Command::Brief) => run_brief(),
        Err(fault) => emit("", &report::usage_fault(&fault), Exit::Usage),
    };
    ExitCode::from(exit)
}

/// A source file to read: the path it is shown by, and its language.
struct Source {
    path: String,
    language: Language,
}

/// A source file opened for reading, or the size that keeps it closed.
enum Opened {
    File { file: fs::File, bytes: u64 },
    TooLarge(u64),
}

/// What reading an opened file gave.
enum Contents {
    Text(String),
    NotText,
    /// The file holds more bytes than the read allowed, having grown since its size was
    /// read.
    Longer,
}

/// What a read bounded to some bytes gave: every byte the source held, or that it held
/// more.
enum Bounded {
    Bytes(Vec<u8>),
    Longer,
}

/// What became of one source file: what was made of its text, or why it has none.
enum Sourced<T> {
    Used(T),
    TooLarge(u64),
    NotText,
    Failed(io::Error),
}

struct Collected {
    sources: Vec<Source>,
    failures: String,
}

fn collect_sources(paths: &[String]) -> Result<Collected, (Exit, String)> {
    let roots = resolve_roots(paths)?;
    assert_eq!(roots.len(), paths.len(), "every path has its root");
    let mut sources = Vec::new();
    let mut failures = String::new();
    let mut entries: usize = 0;
    let mut visited = Visited::new(FILES_MAX);
    for (path, root) in paths.iter().zip(&roots) {
        for walked in walker(path) {
            entries = add(entries, 1);
            if entries > ENTRIES_MAX {
                let reason = file_message::too_many_files(FILES_MAX);
                let refusal = Refusal {
                    failures: &failures,
                    reason: &reason,
                };
                return Err(refusal::ending(&refusal));
            }
            let entry = match walked {
                Ok(entry) => entry,
                Err(error) => {
                    let failure = file_message::read_failure(path, &error.to_string());
                    failures.push_str(&failure);
                    continue;
                }
            };
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            let walked_path = entry.path().to_string_lossy();
            let Some(language) = Language::of_path(&walked_path) else {
                continue;
            };
            match visited.visit(root.key(entry.path())) {
                Visit::First => {}
                Visit::Repeat => continue,
                Visit::Full => {
                    let reason = file_message::too_many_files(FILES_MAX);
                    let refusal = Refusal {
                        failures: &failures,
                        reason: &reason,
                    };
                    return Err(refusal::ending(&refusal));
                }
            }
            sources.push(Source {
                path: shown_path(&walked_path),
                language,
            });
            assert!(
                sources.len() <= FILES_MAX,
                "each source is a distinct visited file"
            );
        }
    }
    if sources.is_empty() {
        let reason = file_message::no_sources(paths);
        let refusal = Refusal {
            failures: &failures,
            reason: &reason,
        };
        return Err(refusal::ending(&refusal));
    }
    Ok(Collected { sources, failures })
}

fn resolve_roots(paths: &[String]) -> Result<Vec<Root>, (Exit, String)> {
    let mut roots = Vec::new();
    for path in paths {
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) => {
                return Err((
                    Exit::Fault,
                    file_message::read_failure(path, &error.to_string()),
                ));
            }
        };
        if metadata.is_file() {
            if Language::of_path(path).is_none() {
                return Err((Exit::Refused, file_message::unsupported(path)));
            }
        }
        let canonical = match fs::canonicalize(path) {
            Ok(canonical) => canonical,
            Err(error) => {
                return Err((
                    Exit::Fault,
                    file_message::read_failure(path, &error.to_string()),
                ));
            }
        };
        roots.push(Root {
            canonical,
            argument: PathBuf::from(path),
        });
    }
    assert_eq!(roots.len(), paths.len(), "every path has its root");
    Ok(roots)
}

/// A walk of one path as git sees it, every option stated: hidden files and whatever
/// `.gitignore`, `.ignore`, and git's exclude files name are skipped, in a repository or
/// not, and symbolic links are not followed. Entries come sorted by name, so the output
/// is the same on every run.
fn walker(path: &str) -> ignore::Walk {
    ignore::WalkBuilder::new(path)
        .hidden(true)
        .ignore(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .parents(true)
        .require_git(false)
        .follow_links(false)
        .sort_by_file_name(std::ffi::OsStr::cmp)
        .build()
}

fn shown_path(walked_path: &str) -> String {
    let shown = match walked_path.strip_prefix(WORKING_DIRECTORY_PREFIX) {
        Some(rest) => rest,
        None => walked_path,
    };
    shown.to_owned()
}

fn open_source(path: &str) -> io::Result<Opened> {
    let file = fs::File::open(path)?;
    let bytes = file.metadata()?.len();
    if bytes > FILE_BYTES_MAX {
        return Ok(Opened::TooLarge(bytes));
    }
    Ok(Opened::File { file, bytes })
}

/// Reads up to `bytes_max` bytes of an opened file, telling a file that holds more apart.
fn read_contents(file: &fs::File, bytes_max: u64) -> io::Result<Contents> {
    let Bounded::Bytes(buffer) = read_bounded(file, bytes_max)? else {
        return Ok(Contents::Longer);
    };
    match String::from_utf8(buffer) {
        Ok(text) => Ok(Contents::Text(text)),
        Err(_) => Ok(Contents::NotText),
    }
}

/// Reads up to `bytes_max` bytes, telling a source that holds more apart.
fn read_bounded(source: impl Read, bytes_max: u64) -> io::Result<Bounded> {
    let Some(read_max) = bytes_max.checked_add(1) else {
        unreachable!("a byte bound is below u64::MAX");
    };
    let mut buffer = Vec::new();
    source.take(read_max).read_to_end(&mut buffer)?;
    let Ok(read_bytes) = u64::try_from(buffer.len()) else {
        unreachable!("a buffer's length fits a u64");
    };
    if read_bytes > bytes_max {
        return Ok(Bounded::Longer);
    }
    assert!(
        read_bytes <= bytes_max,
        "a bounded read holds no more than its bound"
    );
    Ok(Bounded::Bytes(buffer))
}

fn run_guard() -> Exit {
    let input = match read_bounded(io::stdin().lock(), HOOK_INPUT_BYTES_MAX) {
        Ok(Bounded::Bytes(input)) => input,
        Ok(Bounded::Longer) => {
            let message = hook::hook_input_unreadable("it is longer than excerpt guard reads");
            return emit("", &message, Exit::HookError);
        }
        Err(error) => {
            let message = hook::hook_input_unreadable(&error.to_string());
            return emit("", &message, Exit::HookError);
        }
    };
    match hook::hook_input(&input) {
        Ok(HookInput::Bash(call)) => run_bash_guard(&call),
        Ok(HookInput::Monitor(command)) => match guard::refusal(&command) {
            Some(denial) => block(&denial),
            None => Exit::Done,
        },
        Ok(HookInput::Read(call)) => match judge_read(&call) {
            Verdict::Deny(denial) => block(&denial),
            Verdict::Allow | Verdict::Rewrite(_) => Exit::Done,
        },
        Ok(HookInput::OtherTool) => Exit::Done,
        Err(fault) => emit("", &hook::hook_input_fault(&fault), Exit::HookError),
    }
}

fn run_bash_guard(call: &BashCall) -> Exit {
    match guard::verdict(&call.command) {
        Verdict::Allow => Exit::Done,
        Verdict::Rewrite(rewrite) => {
            let context = report::guard_rewrite(&rewrite);
            let output = hook::rewritten_call_output(&RewrittenCall {
                call,
                rewrite: &rewrite,
                context: &context,
            });
            emit(&output, "", Exit::Done)
        }
        Verdict::Deny(denial) => block(&denial),
    }
}

fn block(denial: &Denial) -> Exit {
    emit("", &report::guard_denial(denial), Exit::HookBlock)
}

/// The Claude Code `SubagentStart` hook: prints the context every subagent starts with.
/// The hook's input on stdin is left unread, since the context is the same for every
/// subagent.
fn run_brief() -> Exit {
    let context = report::subagent_brief();
    let output = hook::subagent_start_output(&context);
    emit(&output, "", Exit::Done)
}

/// Judges a Read call, counting its file's lines where the count decides it. A file that
/// cannot be read is let through, since the Read itself reports why.
fn judge_read(call: &ReadCall) -> Verdict {
    match guard::read_screen(call) {
        ReadScreen::Allowed => Verdict::Allow,
        ReadScreen::LineCountDecides => match count_lines(&call.path) {
            Ok(line_count) => guard::read_verdict(call, line_count),
            Err(_) => Verdict::Allow,
        },
    }
}

/// The lines of the file at `path` within its first `FILE_BYTES_MAX` bytes, which hold
/// every line of any file excerpt reads.
fn count_lines(path: &str) -> io::Result<usize> {
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(FILE_BYTES_MAX).read_to_end(&mut bytes)?;
    let Ok(read_bytes) = u64::try_from(bytes.len()) else {
        unreachable!("a buffer's length fits a u64");
    };
    assert!(
        read_bytes <= FILE_BYTES_MAX,
        "a bounded read holds no more than its bound"
    );
    Ok(guard::line_count(&bytes))
}

/// One source file read and its text handed to `use_text`, or why it has no text.
fn use_source<T>(source: &Source, use_text: &impl Fn(&Source, String) -> T) -> Sourced<T> {
    let file = match open_source(&source.path) {
        Ok(Opened::File { file, .. }) => file,
        Ok(Opened::TooLarge(bytes)) => return Sourced::TooLarge(bytes),
        Err(error) => return Sourced::Failed(error),
    };
    match read_contents(&file, FILE_BYTES_MAX) {
        Ok(Contents::Text(text)) => Sourced::Used(use_text(source, text)),
        Ok(Contents::NotText) => Sourced::NotText,
        Ok(Contents::Longer) => grown(&file),
        Err(error) => Sourced::Failed(error),
    }
}

/// A file that grew past `FILE_BYTES_MAX` after its size was read, by the size it has now.
fn grown<T>(file: &fs::File) -> Sourced<T> {
    match file.metadata() {
        Ok(metadata) => Sourced::TooLarge(metadata.len()),
        Err(error) => Sourced::Failed(error),
    }
}

/// As `use_source`, except that a file an attempt defers is left unread.
fn attempt_source<T>(
    source: &Source,
    use_text: &impl Fn(&Source, String) -> T,
) -> Attempt<Sourced<T>> {
    let file = match open_source(&source.path) {
        Ok(Opened::File { file, bytes }) => {
            if parallel::attempt_defers(bytes) {
                return Attempt::Deferred;
            }
            file
        }
        Ok(Opened::TooLarge(bytes)) => return Attempt::Done(Sourced::TooLarge(bytes)),
        Err(error) => return Attempt::Done(Sourced::Failed(error)),
    };
    match read_contents(&file, ATTEMPT_INPUT_BYTES_MAX) {
        Ok(Contents::Text(text)) => Attempt::Done(Sourced::Used(use_text(source, text))),
        Ok(Contents::NotText) => Attempt::Done(Sourced::NotText),
        Ok(Contents::Longer) => Attempt::Deferred,
        Err(error) => Attempt::Done(Sourced::Failed(error)),
    }
}

/// Every source's outcome handed to `consume` in walk order until it breaks, the files an
/// attempt defers read by few threads at once, since a parse's memory grows with its file.
fn consume_sources<'sources, T: Send>(
    sources: &'sources [Source],
    use_text: impl Fn(&Source, String) -> T + Sync,
    consume: impl FnMut(&'sources Source, Sourced<T>) -> ControlFlow<()>,
) {
    let pool = Pool::new(available_threads());
    let work = Work {
        attempt: |source: &Source| attempt_source(source, &use_text),
        deferred: |source: &Source| use_source(source, &use_text),
    };
    pool.consume_in_order(sources, &work, consume);
}

/// The threads the machine offers this process, or one where it cannot say.
fn available_threads() -> NonZeroUsize {
    match std::thread::available_parallelism() {
        Ok(available) => available,
        Err(_) => NonZeroUsize::MIN,
    }
}

fn run_outline(paths: &[String]) -> Exit {
    let collected = match collect_sources(paths) {
        Ok(collected) => collected,
        Err((exit, message)) => return emit("", &message, exit),
    };
    let mut failures = collected.failures;
    let mut listing = Listing::new(OUTLINE_ITEMS_MAX);
    let mut taken: usize = 0;
    let abridge_source = |source: &Source, text: String| {
        let outline = item::outline(source.language, &text);
        report::abridge(outline, OUTLINE_ITEMS_MAX)
    };
    consume_sources(&collected.sources, abridge_source, |source, outcome| {
        taken = add(taken, 1);
        let entry = match &outcome {
            Sourced::Used(abridgment) => Entry::Outlined {
                language: source.language,
                abridgment,
            },
            Sourced::TooLarge(bytes) => Entry::Skipped(too_large(*bytes)),
            Sourced::NotText => Entry::Skipped(Skip::NotText),
            Sourced::Failed(error) => {
                failures.push_str(&file_message::read_failure(
                    &source.path,
                    &error.to_string(),
                ));
                return ControlFlow::Continue(());
            }
        };
        listing.push(&File {
            path: &source.path,
            entry,
        })
    });
    let Some(left_out) = collected.sources.len().checked_sub(taken) else {
        unreachable!("no more sources are taken than were collected");
    };
    let text = listing.text(left_out);
    let exit = if failures.is_empty() {
        Exit::Done
    } else {
        Exit::Fault
    };
    emit(&text, &failures, exit)
}

const fn too_large(bytes: u64) -> Skip {
    Skip::TooLarge {
        bytes,
        bytes_max: FILE_BYTES_MAX,
    }
}

/// A file `show` found a match in, kept with its text so the match can be printed.
struct Loaded {
    path: String,
    language: Language,
    outline: Outline,
    text: String,
}

/// One file's answer to the name `show` asks for, keeping the text only where items answer,
/// since those are printed from it.
enum Kept {
    Answered {
        outline: Outline,
        items: Vec<usize>,
        text: String,
    },
    Unanswered,
}

/// What `show` found across the files it read, in walk order: the files holding the
/// answering items it kept, the matches, and the notes on files skipped or failed.
struct Gathered {
    loaded: Vec<Loaded>,
    found: Found,
    notes: String,
    failed: bool,
}

fn run_show(name: &str, all: bool, paths: &[String]) -> Exit {
    let query = match query::parse(name) {
        Ok(query) => query,
        Err(fault) => return emit("", &report::query_fault(&fault), Exit::Usage),
    };
    let collected = match collect_sources(paths) {
        Ok(collected) => collected,
        Err((exit, message)) => return emit("", &message, exit),
    };
    let gathered = gather(collected, |source, text| {
        let answer = query.answer_in(source.language, &text);
        kept(answer, text)
    });
    let selection = select::select(gathered.found, all);
    let (printed, refusal) = render_selection(name, paths, &gathered.loaded, selection);
    let mut notes = gathered.notes;
    notes.push_str(&refusal);
    let exit = if gathered.failed {
        Exit::Fault
    } else if refusal.is_empty() {
        Exit::Done
    } else {
        Exit::Refused
    };
    emit(&printed, &notes, exit)
}

struct UsesCall<'call> {
    name: &'call str,
    after: Option<&'call Place>,
    paths: &'call [String],
}

fn run_uses(call: &UsesCall<'_>) -> Exit {
    let UsesCall { name, after, paths } = *call;
    let parsed = match uses::parse(name) {
        Ok(parsed) => parsed,
        Err(fault) => return emit("", &report::query_fault(&fault), Exit::Usage),
    };
    let collected = match collect_sources(paths) {
        Ok(collected) => collected,
        Err((exit, message)) => return emit("", &message, exit),
    };
    let walked = match report::resumed(&collected.sources, after, |source| &source.path) {
        Resumed::From(walked) => walked,
        Resumed::Unwalked(place) => {
            let reason = file_message::unwalked_after(paths, place);
            let refusal = Refusal {
                failures: &collected.failures,
                reason: &reason,
            };
            let (exit, message) = refusal::ending(&refusal);
            return emit("", &message, exit);
        }
    };
    let shape = NameShape::of(&parsed);
    let mut page = UsesPage::new(UsesRequest {
        name,
        shape,
        paths,
        after,
    });
    let mut failed = !collected.failures.is_empty();
    let mut notes = collected.failures;
    let find_uses = |source: &Source, text: String| {
        uses::find(&Search {
            language: source.language,
            path: &source.path,
            text: &text,
            name: &parsed,
        })
    };
    consume_sources(walked, find_uses, |source, outcome| match outcome {
        Sourced::Used(FileUses::Searched(found)) => page.push(&source.path, &found),
        Sourced::Used(FileUses::Screened) => ControlFlow::Continue(()),
        Sourced::TooLarge(bytes) => {
            notes.push_str(&file_message::skipped(&source.path, &too_large(bytes)));
            ControlFlow::Continue(())
        }
        Sourced::NotText => {
            notes.push_str(&file_message::skipped(&source.path, &Skip::NotText));
            ControlFlow::Continue(())
        }
        Sourced::Failed(error) => {
            notes.push_str(&file_message::read_failure(
                &source.path,
                &error.to_string(),
            ));
            failed = true;
            ControlFlow::Continue(())
        }
    });
    let (printed, found_exit) = match page.finish() {
        UsesEnd::Printed(text) => (text, Exit::Done),
        UsesEnd::NoUse(refusal) => {
            notes.push_str(&refusal);
            (String::new(), Exit::Refused)
        }
    };
    let exit = if failed { Exit::Fault } else { found_exit };
    emit(&printed, &notes, exit)
}

enum Placed {
    Loaded(Loaded),
    Skipped(String),
}

fn load_place(path: &str) -> Result<Placed, (Exit, String)> {
    let failed = |error: &io::Error| {
        let message = file_message::read_failure(path, &error.to_string());
        (Exit::Fault, message)
    };
    let metadata = fs::metadata(path).map_err(|error| failed(&error))?;
    let language = if metadata.is_file() {
        Language::of_path(path)
    } else {
        None
    };
    let Some(language) = language else {
        return Err((Exit::Refused, file_message::not_a_source_file(path)));
    };
    let source = Source {
        path: path.to_owned(),
        language,
    };
    let load = |source: &Source, text: String| Loaded {
        path: source.path.clone(),
        language: source.language,
        outline: item::outline(source.language, &text),
        text,
    };
    match use_source(&source, &load) {
        Sourced::Used(loaded) => Ok(Placed::Loaded(loaded)),
        Sourced::TooLarge(bytes) => Ok(Placed::Skipped(file_message::skipped(
            path,
            &too_large(bytes),
        ))),
        Sourced::NotText => Ok(Placed::Skipped(file_message::skipped(path, &Skip::NotText))),
        Sourced::Failed(error) => Err(failed(&error)),
    }
}

fn run_show_range(place: &RangePlace) -> Exit {
    let loaded = match load_place(&place.path) {
        Ok(Placed::Loaded(loaded)) => loaded,
        Ok(Placed::Skipped(note)) => return emit(&note, "", Exit::Done),
        Err((exit, message)) => return emit("", &message, exit),
    };
    let items = &loaded.outline.items;
    let query = RangeQuery {
        items,
        text: &loaded.text,
        range: place.range,
    };
    let printed = match select::at_range(&query) {
        AtRange::PastEnd { line_count } => report::range_past_end(&place.path, line_count),
        AtRange::Reached(reached) => report::range_text(&RangeView {
            path: &loaded.path,
            language: loaded.language,
            items,
            text: &loaded.text,
            reached: &reached,
        }),
    };
    emit(&printed, "", Exit::Done)
}

fn run_show_place(place: &Place) -> Exit {
    let loaded = match load_place(&place.path) {
        Ok(Placed::Loaded(loaded)) => loaded,
        Ok(Placed::Skipped(note)) => return emit("", &note, Exit::Refused),
        Err((exit, message)) => return emit("", &message, exit),
    };
    let (printed, refusal) = render_place(place, &loaded);
    let exit = if refusal.is_empty() {
        Exit::Done
    } else {
        Exit::Refused
    };
    emit(&printed, &refusal, exit)
}

fn render_place(place: &Place, loaded: &Loaded) -> (String, String) {
    let items = &loaded.outline.items;
    let query = LineQuery {
        items,
        text: &loaded.text,
        line: place.line,
    };
    match select::at_line(&query) {
        AtLine::PastEnd { line_count } => (String::new(), report::past_end(place, line_count)),
        AtLine::Printable(index) => {
            let Some(item) = items.get(index) else {
                unreachable!("the innermost item is one of its file's outline");
            };
            let text = report::item_text(&loaded.path, loaded.language, item, &loaded.text);
            (text, String::new())
        }
        AtLine::TooLong(index) => (String::new(), too_long(loaded, index)),
        AtLine::Unheld => (String::new(), report::unheld(place)),
        AtLine::SideBySide {
            items: side_by_side,
            count,
        } => {
            let headers: Vec<String> = side_by_side
                .iter()
                .map(|index| {
                    let Some(item) = items.get(*index) else {
                        unreachable!("an item side by side is one of its file's outline");
                    };
                    report::header(&loaded.path, loaded.language, item)
                })
                .collect();
            let refusal = SideBySide {
                place,
                headers: &headers,
                count,
            };
            (String::new(), report::side_by_side(&refusal))
        }
    }
}

/// A file's answer to the name, kept with its text where items answer.
fn kept(answer: Answer, text: String) -> Kept {
    match answer {
        Answer::Answered { outline, items } => Kept::Answered {
            outline,
            items,
            text,
        },
        Answer::Screened | Answer::Unanswered => Kept::Unanswered,
    }
}

fn gather(
    collected: Collected,
    answer_source: impl Fn(&Source, String) -> Kept + Sync,
) -> Gathered {
    let failed = !collected.failures.is_empty();
    let mut gathered = Gathered {
        loaded: Vec::new(),
        found: Found::default(),
        notes: collected.failures,
        failed,
    };
    consume_sources(&collected.sources, answer_source, |source, outcome| {
        match outcome {
            Sourced::Used(Kept::Answered {
                outline,
                items,
                text,
            }) => {
                let file = gathered.loaded.len();
                let answers = FileAnswers {
                    file,
                    outline: &outline.items,
                    items: &items,
                };
                if gathered.found.add(&answers) {
                    gathered.loaded.push(Loaded {
                        path: source.path.clone(),
                        language: source.language,
                        outline,
                        text,
                    });
                }
            }
            Sourced::Used(Kept::Unanswered) => {}
            Sourced::TooLarge(bytes) => {
                let note = file_message::skipped(&source.path, &too_large(bytes));
                gathered.notes.push_str(&note);
            }
            Sourced::NotText => {
                let note = file_message::skipped(&source.path, &Skip::NotText);
                gathered.notes.push_str(&note);
            }
            Sourced::Failed(error) => {
                let note = file_message::read_failure(&source.path, &error.to_string());
                gathered.notes.push_str(&note);
                gathered.failed = true;
            }
        }
        ControlFlow::Continue(())
    });
    gathered
}

fn render_selection(
    name: &str,
    paths: &[String],
    loaded: &[Loaded],
    selection: Selection,
) -> (String, String) {
    match selection {
        Selection::Print(chosen) => {
            let mut printed = Vec::new();
            let mut refusal = String::new();
            for disposition in chosen {
                match disposition {
                    Disposition::Printable(matched) => {
                        let (file, item) = resolve(loaded, matched);
                        let text = report::item_text(&file.path, file.language, item, &file.text);
                        printed.push(text);
                    }
                    Disposition::TooLong(matched) => {
                        let (file, _) = resolve(loaded, matched);
                        let message = too_long(file, matched.item);
                        refusal.push_str(&message);
                    }
                }
            }
            (printed.join("\n"), refusal)
        }
        Selection::Missing => (String::new(), report::missing(name, paths)),
        Selection::Several { matches, count } => {
            let headers: Vec<String> = matches
                .into_iter()
                .map(|matched| {
                    let (file, item) = resolve(loaded, matched);
                    report::header(&file.path, file.language, item)
                })
                .collect();
            (String::new(), report::several(name, &headers, count))
        }
        Selection::TooMany(count) => (String::new(), report::too_many(name, count)),
    }
}

fn too_long(file: &Loaded, index: usize) -> String {
    let Some(item) = file.outline.items.get(index) else {
        unreachable!("a match names an item of its file's outline");
    };
    let members: Vec<String> = item::members(&file.outline.items, index)
        .iter()
        .map(|member| report::header(&file.path, file.language, member))
        .collect();
    let header = report::header(&file.path, file.language, item);
    report::too_long(&header, item.lines().count(), &members)
}

fn resolve(loaded: &[Loaded], found: Match) -> (&Loaded, &item::Item) {
    let Some(file) = loaded.get(found.file) else {
        unreachable!("a match names a loaded file");
    };
    let Some(item) = file.outline.items.get(found.item) else {
        unreachable!("a match names an item of its file's outline");
    };
    (file, item)
}

fn emit(output: &str, messages: &str, intended: Exit) -> Exit {
    let mut exit = intended;
    if !output.is_empty() {
        let written = io::stdout().lock().write_all(output.as_bytes());
        if failed_for_a_reader(written) {
            exit = Exit::Fault;
        }
    }
    if !messages.is_empty() {
        let written = io::stderr().lock().write_all(messages.as_bytes());
        if failed_for_a_reader(written) {
            exit = Exit::Fault;
        }
    }
    exit
}

/// Whether a write failed while its reader was still reading; a closed pipe means the
/// reader took what it wanted, as `| head` does.
fn failed_for_a_reader(written: io::Result<()>) -> bool {
    match written {
        Ok(()) => false,
        Err(error) => error.kind() != io::ErrorKind::BrokenPipe,
    }
}

fn add(left: usize, right: usize) -> usize {
    let Some(sum) = left.checked_add(right) else {
        unreachable!("a count of entries fits in a usize");
    };
    sum
}
