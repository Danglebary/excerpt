use std::ops::ControlFlow;

use crate::brief::ADDITIONAL_CONTEXT_CHARACTERS_MAX;
use crate::cli::{Place, UsageFault};
use crate::exit_code;
use crate::guard::{Denial, HookInputFault, Reader, Rewrite, SUBAGENT_READ_LINES_MAX, shell_word};
use crate::item::{Item, Lines, Outline};
use crate::language::{EXTENSIONS, Language};
use crate::query::QueryFault;
use crate::select::{
    AtLine, ITEM_LINES_MAX, KEPT_MATCHES_MAX, LineQuery, PRINTED_MATCHES_MAX, Reached, at_line,
};
use crate::uses::{Enclosing, Extent, Name, USE_LINE_BYTES_MAX, UseLine, Uses};

/// The most items one outline lists before counting the rest.
pub const OUTLINE_ITEMS_MAX: usize = 500;
/// The most matches a refusal lists before counting the rest.
pub const LISTED_MATCHES_MAX: usize = 20;
pub const USES_LINES_MAX: usize = 100;
const _: () = assert!(
    LISTED_MATCHES_MAX <= KEPT_MATCHES_MAX,
    "a refusal lists no more matches than are kept"
);
/// The indent of an outline's item at the top level, under its file's path.
const OUTLINE_INDENT: &str = "  ";
/// The width a printed line's number is right-aligned to, the Read tool's.
const LINE_NUMBER_WIDTH: usize = 6;
/// What every refusal the hook writes opens with, ahead of the read it blocked.
pub const GUARD_DENIAL_OPENING: &str = "excerpt guard: blocked ";
/// The characters kept for the line counting the replacements a rewrite does not list,
/// `  and N more`: its words and the longest number.
const REWRITE_COUNT_CHARACTERS_MAX: usize = 32;

pub const HELP: &str = "\
excerpt: print a source file's outline, one of its items whole by name or by line, or
the lines that use a name, each beneath the item holding it.

Usage:
  excerpt outline [PATH...]
      List every item in each file, or in each source file under each directory, with
      the lines it spans: `src/plan.rs` then `  104-180 fn plan`. Nested items are
      indented under their container. PATH defaults to the working directory.
  excerpt show [--all] NAME [PATH...]
      Print the item NAME names, whole, its doc comments and attributes included, each
      line numbered. Refused when no item answers NAME, or when several do and --all is
      absent; the refusal lists them. --all prints every match, up to 20.
  excerpt show PATH:LINE
  excerpt show PATH:LINE:COLUMN
      Print the innermost item holding the line, whole, the way show NAME prints it: the
      place a compiler error or a stack trace names. A column is ignored. Refused when no
      item holds the line, such as an import, or when the line is past the file's end.
  excerpt show PATH:FIRST-LAST
  excerpt show PATH:FIRST-
  excerpt show PATH:-COUNT
      Print the items holding the lines from FIRST to LAST, from FIRST to the file's end,
      or the file's last COUNT, each whole, up to 20 items and 1,000 lines. An item with
      members, such as a class, is printed whole where the range covers it, and by the
      members the range reaches where it does not. What is not printed is named after the
      items: such a class, the items past the bounds, and the lines no item holds, such as
      imports.
  excerpt uses NAME [PATH...] [--after PATH:LINE]
      Print each line that uses NAME, numbered, beneath the innermost item holding it,
      or beneath the file's path where no item does. A use is NAME as code, matched
      against the syntax tree; the uses of a qualified name's last segment that are not
      tied to it, and NAME's text in comments and strings, are counted after the lines.
      A page holds up to 100 lines and ends with the command that prints the next one,
      which resumes --after the last line printed; a line held by more items than that
      prints 100 of them and counts the rest. NAME takes no kind. Refused when no line
      uses NAME. PATH defaults to the working directory.
  excerpt guard
      The Claude Code hook the plugin runs before each Bash, Monitor, and Read call.
      Reads the hook's input on stdin. Where a Bash command prints lines of a file
      excerpt reads through a `sed -n` line range, `awk` line numbers, `head`, `tail`,
      or `cat`, it prints the JSON that runs the command with each such read replaced by
      show or outline, or blocks the command where one of them has no exact replacement
      or the command holds more than common programs and plain or quoted arguments, or
      where a step after the first read can delete or overwrite files.
      It blocks a Monitor's command holding one, and a subagent's whole-file Read of a
      long file.
  excerpt brief
      The Claude Code hook the plugin runs as each subagent starts. Prints the JSON that
      adds the rule on reading code by item to the subagent's context.

NAME is an item's name, optionally qualified by the items it sits in and led by its
kind, exactly as an outline prints it after the line numbers:
  plan                       any item named plan
  Cursor::new  Service.run   the method new of Cursor, the method run of Service
  impl Cursor                the impl block, not the struct of the same name
  impl Display for Cursor    a trait impl

Reads .rs, .ts, .mts, .cts, and .tsx. A directory is walked as git sees it: ignored
and hidden files are skipped, and a file two paths share is read once.

Exit status:
  0  printed; for a range, also where no item holds its lines
  1  refused: no item answers, several do, one is too long to print, no item holds the
     line, no line uses the name or none past the --after line, the walk does not reach
     the --after file, or a named file is in a language excerpt does not read
  2  the arguments are malformed
  3  reading a path failed; what was printed may be incomplete
guard speaks Claude Code's hook codes instead: 0 lets the command run, as it stands or
as the JSON it prints rewrites it, 2 blocks it, and 1 reports a hook input it cannot
read without blocking the command. brief exits 0 once its JSON is printed.
";

/// One item's line in an outline or a refusal: `src/plan.rs:104-180 fn plan`.
#[must_use]
pub fn header(path: &str, language: Language, item: &Item) -> String {
    let lines = item.lines();
    format!(
        "{path}:{}-{} {} {}",
        lines.first(),
        lines.last(),
        item.kind().keyword(),
        item.qualified_name(language)
    )
}

/// An item's header and then each of its lines, numbered.
#[must_use]
pub fn item_text(path: &str, language: Language, item: &Item, text: &str) -> String {
    let lines = item.lines();
    let mut rendered = vec![header(path, language, item)];
    let Some(skipped) = lines.first().checked_sub(1) else {
        unreachable!("lines are numbered from 1");
    };
    let mut number = lines.first();
    for line in text.lines().skip(skipped).take(lines.count()) {
        rendered.push(format!("{number:>LINE_NUMBER_WIDTH$}\t{line}"));
        let Some(next) = number.checked_add(1) else {
            unreachable!("a line number is below usize::MAX");
        };
        number = next;
    }
    joined(&rendered)
}

/// An outline listed one file at a time in walk order, up to `items_max` items.
pub struct Listing {
    lines: Vec<String>,
    listed: usize,
    items_max: usize,
}

impl Listing {
    /// # Panics
    ///
    /// When `items_max` is 0.
    #[must_use]
    pub const fn new(items_max: usize) -> Self {
        assert!(items_max > 0, "an outline lists at least one item");
        Self {
            lines: Vec::new(),
            listed: 0,
            items_max,
        }
    }

    /// Lists `file` under the files before it: its items up to the bound, each indented
    /// by nesting, and a count of the rest. Breaks once the outline holds its bound of
    /// items, after which no file is pushed.
    ///
    /// # Panics
    ///
    /// When a file is pushed after the listing broke.
    pub fn push(&mut self, file: &File<'_>) -> ControlFlow<()> {
        assert!(
            self.listed < self.items_max,
            "no file is pushed once the bound is reached"
        );
        self.lines.push(file.path.to_owned());
        let Entry::Outlined {
            language,
            abridgment,
        } = &file.entry
        else {
            let reason = skip_reason(&file.entry);
            self.lines.push(format!("{OUTLINE_INDENT}({reason})"));
            return ControlFlow::Continue(());
        };
        let items = &abridgment.outline.items;
        if items.is_empty() {
            assert_eq!(
                abridgment.left_out, 0,
                "an abridgment keeps items it can list"
            );
            self.lines.push(format!("{OUTLINE_INDENT}(no items)"));
        }
        let Some(room) = self.items_max.checked_sub(self.listed) else {
            unreachable!("the listed items stay within the bound");
        };
        let shown = items.len().min(room);
        for item in items.iter().take(shown) {
            self.lines.push(outline_line(item, *language));
        }
        self.listed = add(self.listed, shown);
        let Some(unshown) = items.len().checked_sub(shown) else {
            unreachable!("no more items are shown than a file holds");
        };
        let left_out = add(unshown, abridgment.left_out);
        if left_out > 0 {
            let noun = noun_for(left_out, "item", "items");
            self.lines
                .push(format!("{OUTLINE_INDENT}({left_out} more {noun} left out)"));
        }
        if let Some(line) = abridgment.outline.first_error_line {
            self.lines.push(format!(
                "{OUTLINE_INDENT}(a syntax error at line {line}; items past it may be missing)"
            ));
        }
        if self.listed == self.items_max {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }

    /// The outline, closed by a count of the files left out after the bound was reached.
    ///
    /// # Panics
    ///
    /// When files are left out of a listing that did not reach its bound.
    #[must_use]
    pub fn text(self, files_left_out: usize) -> String {
        let mut lines = self.lines;
        if files_left_out > 0 {
            assert_eq!(
                self.listed, self.items_max,
                "files are left out only once the bound is reached"
            );
            let noun = noun_for(files_left_out, "file", "files");
            lines.push(format!(
                "{files_left_out} more {noun} left out; outline a narrower path"
            ));
        }
        joined(&lines)
    }
}

/// One file's outline as an outline keeps it: no more than its first `items_max` items,
/// and the count of the items it drops.
#[derive(Debug, PartialEq, Eq)]
pub struct Abridgment {
    pub outline: Outline,
    pub left_out: usize,
}

/// `outline` holding no more than its first `items_max` items, counting the rest.
///
/// # Panics
///
/// When the items kept and the items counted differ from the items `outline` held.
#[must_use]
pub fn abridge(outline: Outline, items_max: usize) -> Abridgment {
    let Outline {
        mut items,
        first_error_line,
    } = outline;
    let item_count = items.len();
    let left_out = item_count.saturating_sub(items_max);
    items.truncate(items_max);
    assert_eq!(
        add(items.len(), left_out),
        item_count,
        "every item is kept or counted"
    );
    Abridgment {
        outline: Outline {
            items,
            first_error_line,
        },
        left_out,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameShape<'name> {
    Bare,
    Qualified { last: &'name str },
}

impl<'name> NameShape<'name> {
    /// # Panics
    ///
    /// When a qualified name's last segment is empty, which parsing the name rules out.
    #[must_use]
    pub fn of(name: &'name Name) -> Self {
        if name.is_qualified() {
            let last = name.last();
            assert!(!last.is_empty(), "a qualified name ends in a segment");
            Self::Qualified { last }
        } else {
            Self::Bare
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Resumed<'walk, Source> {
    From(&'walk [Source]),
    Unwalked(&'walk Place),
}

/// # Panics
///
/// When the source found by its path does not lead the sources the walk resumes from.
#[must_use]
pub fn resumed<'walk, Source>(
    sources: &'walk [Source],
    after: Option<&'walk Place>,
    path_of: impl Fn(&Source) -> &str,
) -> Resumed<'walk, Source> {
    let Some(place) = after else {
        return Resumed::From(sources);
    };
    let found = sources
        .iter()
        .position(|source| path_of(source) == place.path);
    let Some(first) = found else {
        return Resumed::Unwalked(place);
    };
    let Some(walked) = sources.get(first..) else {
        unreachable!("the resume file is one of the sources");
    };
    let resumed_path = walked.first().map(&path_of);
    assert_eq!(
        resumed_path,
        Some(place.path.as_str()),
        "the walk resumes at the file --after names"
    );
    Resumed::From(walked)
}

pub struct UsesRequest<'request> {
    pub name: &'request str,
    pub shape: NameShape<'request>,
    pub paths: &'request [String],
    pub after: Option<&'request Place>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UsesEnd {
    Printed(String),
    NoUse(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Tally {
    other_uses: usize,
    text_matches: usize,
}

pub struct UsesPage<'request> {
    request: UsesRequest<'request>,
    lines: Vec<String>,
    printed: usize,
    header: Option<String>,
    last_printed: Option<Place>,
    committed: Tally,
    pending: Tally,
    broken: bool,
}

impl<'request> UsesPage<'request> {
    #[must_use]
    pub const fn new(request: UsesRequest<'request>) -> Self {
        Self {
            request,
            lines: Vec::new(),
            printed: 0,
            header: None,
            last_printed: None,
            committed: Tally {
                other_uses: 0,
                text_matches: 0,
            },
            pending: Tally {
                other_uses: 0,
                text_matches: 0,
            },
            broken: false,
        }
    }

    /// # Panics
    ///
    /// When a file is pushed after the page broke, or a file's use lines or counted
    /// matches are out of line order.
    pub fn push(&mut self, path: &str, uses: &Uses) -> ControlFlow<()> {
        assert!(!self.broken, "no file is pushed once the page breaks");
        let skipped_through = self.skipped_through(path);
        let first_shown = uses
            .lines
            .partition_point(|line| line.number <= skipped_through);
        let Some(shown) = uses.lines.get(first_shown..) else {
            unreachable!("a partition point lies within its slice");
        };
        let mut other_uses = Remaining::after(&uses.other_use_lines, skipped_through);
        let mut text_matches = Remaining::after(&uses.text_match_lines, skipped_through);
        let mut printed_here = false;
        for entries in shown.chunk_by(|left, right| left.number == right.number) {
            let Some(room) = USES_LINES_MAX.checked_sub(self.printed) else {
                unreachable!("a page prints no more lines than its bound");
            };
            let fits = entries.len() <= room;
            if !fits {
                if self.printed > 0 {
                    self.broken = true;
                    break;
                }
            }
            let kept_count = entries.len().min(room);
            let Some(kept) = entries.get(..kept_count) else {
                unreachable!("no more entries are kept than a line holds");
            };
            self.print_line(path, kept);
            let Some(last) = kept.last() else {
                unreachable!("a page with room keeps an entry of each line");
            };
            if !fits {
                assert_eq!(
                    self.printed, USES_LINES_MAX,
                    "a line held by more items than the bound fills its page"
                );
                let Some(left_out) = entries.len().checked_sub(kept_count) else {
                    unreachable!("no more entries are kept than a line holds");
                };
                self.lines.push(left_out_items(left_out, last.number));
            }
            let other_uses_through = other_uses.through(last.number);
            let text_matches_through = text_matches.through(last.number);
            self.commit_pending();
            self.committed.other_uses = add(self.committed.other_uses, other_uses_through);
            self.committed.text_matches = add(self.committed.text_matches, text_matches_through);
            printed_here = true;
        }
        if printed_here {
            if let Some(line) = uses.first_error_line {
                self.lines.push(format!(
                    "{OUTLINE_INDENT}(a syntax error at line {line}; uses past it may be misread)"
                ));
            }
        }
        if self.broken {
            return ControlFlow::Break(());
        }
        let other_uses_rest = other_uses.rest();
        let text_matches_rest = text_matches.rest();
        self.pending.other_uses = add(self.pending.other_uses, other_uses_rest);
        self.pending.text_matches = add(self.pending.text_matches, text_matches_rest);
        ControlFlow::Continue(())
    }

    /// # Panics
    ///
    /// When a page that printed nothing broke, or one that broke printed no line.
    #[must_use]
    pub fn finish(mut self) -> UsesEnd {
        if !self.broken {
            self.commit_pending();
        }
        let counted = counted(&self.request, self.committed);
        if self.printed == 0 {
            assert!(!self.broken, "a page breaks only past a printed line");
            return UsesEnd::NoUse(no_use(&self.request, &counted));
        }
        let mut lines = self.lines;
        lines.push(format!("({counted})"));
        if self.broken {
            let Some(last) = &self.last_printed else {
                unreachable!("a page that printed a line holds its last");
            };
            lines.push(next_page(&self.request, last));
        }
        UsesEnd::Printed(joined(&lines))
    }

    fn skipped_through(&self, path: &str) -> usize {
        let Some(after) = self.request.after else {
            return 0;
        };
        if after.path == path { after.line } else { 0 }
    }

    fn print_line(&mut self, path: &str, entries: &[UseLine]) {
        assert!(!entries.is_empty(), "a printed line holds an entry");
        for entry in entries {
            if let Some(last) = &self.last_printed {
                if last.path == path {
                    assert!(
                        last.line <= entry.number,
                        "a file's use lines are printed in line order, a line's entries together"
                    );
                }
            }
            let header = match &entry.enclosing {
                Enclosing::Item(header) => header.clone(),
                Enclosing::File => path.to_owned(),
            };
            if self.header.as_ref() != Some(&header) {
                self.lines.push(header.clone());
                self.header = Some(header);
            }
            let number = entry.number;
            let text = &entry.text;
            let line = match entry.extent {
                Extent::Whole => format!("{number:>LINE_NUMBER_WIDTH$}\t{text}"),
                Extent::Cut => format!(
                    "{number:>LINE_NUMBER_WIDTH$}\t{text} [cut at {USE_LINE_BYTES_MAX} bytes]"
                ),
            };
            self.lines.push(line);
            self.printed = add(self.printed, 1);
            self.last_printed = Some(Place {
                path: path.to_owned(),
                line: number,
            });
        }
        assert!(
            self.printed <= USES_LINES_MAX,
            "a page prints no more lines than its bound"
        );
    }

    fn commit_pending(&mut self) {
        self.committed.other_uses = add(self.committed.other_uses, self.pending.other_uses);
        self.committed.text_matches = add(self.committed.text_matches, self.pending.text_matches);
        self.pending = Tally::default();
    }
}

struct Remaining<'lines> {
    lines: &'lines [usize],
    next: usize,
}

impl<'lines> Remaining<'lines> {
    fn after(lines: &'lines [usize], skipped_through: usize) -> Self {
        assert!(
            lines.is_sorted(),
            "a file's counted matches are in line order"
        );
        let next = lines.partition_point(|line| *line <= skipped_through);
        Self { lines, next }
    }

    fn through(&mut self, number: usize) -> usize {
        let end = self.lines.partition_point(|line| *line <= number);
        let Some(count) = end.checked_sub(self.next) else {
            unreachable!("a page counts forward through a file's lines");
        };
        self.next = end;
        count
    }

    fn rest(&self) -> usize {
        let Some(count) = self.lines.len().checked_sub(self.next) else {
            unreachable!("the next uncounted match lies within the file's matches");
        };
        count
    }
}

fn left_out_items(count: usize, line: usize) -> String {
    assert!(count >= 1, "a mark counts at least one item left out");
    assert!(line >= 1, "a use line is numbered from 1");
    let noun = noun_for(count, "item", "items");
    format!(
        "{OUTLINE_INDENT}({count} more {noun} holding uses on line {line}, left out at the page's bound of {USES_LINES_MAX})"
    )
}

fn counted(request: &UsesRequest<'_>, tally: Tally) -> String {
    let Tally {
        other_uses,
        text_matches,
    } = tally;
    match request.shape {
        NameShape::Bare => {
            let noun = noun_for(text_matches, "match", "matches");
            let name = request.name;
            format!("{text_matches} text {noun} of `{name}` in comments, strings, and the like")
        }
        NameShape::Qualified { last } => {
            let use_noun = noun_for(other_uses, "use", "uses");
            let match_noun = noun_for(text_matches, "match", "matches");
            let name = request.name;
            format!(
                "{other_uses} {use_noun} of `{last}` not tied to `{name}`, and {text_matches} text {match_noun} of `{last}` in comments, strings, and the like"
            )
        }
    }
}

fn no_use(request: &UsesRequest<'_>, counted: &str) -> String {
    let name = request.name;
    let paths = request.paths.join(" ");
    match request.after {
        Some(Place { path, line }) => {
            format!("excerpt: no use of `{name}` under {paths} past {path}:{line}; {counted}\n")
        }
        None => format!("excerpt: no use of `{name}` under {paths}; {counted}\n"),
    }
}

fn next_page(request: &UsesRequest<'_>, last: &Place) -> String {
    assert!(
        !request.paths.is_empty(),
        "a uses call walks at least one path"
    );
    assert!(last.line >= 1, "a printed line is numbered from 1");
    let mut words = vec![shell_word(request.name)];
    for path in request.paths {
        words.push(shell_word(path));
    }
    let Place { path, line } = last;
    let after = shell_word(&format!("{path}:{line}"));
    let arguments = words.join(" ");
    format!("more uses stand; the next page is: excerpt uses {arguments} --after {after}")
}

/// # Panics
///
/// When no path is walked or the resume line is 0, which parsing the call rules out.
#[must_use]
pub fn unwalked_after(paths: &[String], after: &Place) -> String {
    assert!(!paths.is_empty(), "a uses call walks at least one path");
    assert!(after.line >= 1, "a resume line is numbered from 1");
    let Place { path, .. } = after;
    let walked = paths.join(" ");
    format!(
        "excerpt: --after names {path}, which the walk of {walked} does not reach; pass a path as uses printed it\n"
    )
}

/// One item's line in an outline: `  104-180 fn plan`, indented by its nesting.
fn outline_line(item: &Item, language: Language) -> String {
    let lines = item.lines();
    let indent = OUTLINE_INDENT.repeat(add(item.depth(), 1));
    format!(
        "{indent}{}-{} {} {}",
        lines.first(),
        lines.last(),
        item.kind().keyword(),
        item.qualified_name(language)
    )
}

/// `singular` for a count of one, `plural` for any other.
const fn noun_for(count: usize, singular: &'static str, plural: &'static str) -> &'static str {
    if count == 1 { singular } else { plural }
}

fn skip_reason(entry: &Entry<'_>) -> String {
    match entry {
        Entry::TooLarge { bytes, bytes_max } => {
            format!("skipped: {bytes} bytes, more than the {bytes_max} excerpt reads")
        }
        Entry::NotText => "skipped: not UTF-8 text".to_owned(),
        Entry::Outlined { .. } => unreachable!("an outlined file is listed, not skipped"),
    }
}

fn add(left: usize, right: usize) -> usize {
    let Some(sum) = left.checked_add(right) else {
        unreachable!("a count of items fits in a usize");
    };
    sum
}

/// Lines ended by a newline each, or nothing for no lines.
fn joined(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// Up to `LISTED_MATCHES_MAX` headers, indented under a refusal, and a count of the rest
/// of `count`.
fn listed(headers: &[String], count: usize) -> Vec<String> {
    assert!(headers.len() <= count, "every header is counted");
    let mut lines: Vec<String> = headers
        .iter()
        .take(LISTED_MATCHES_MAX)
        .map(|header| format!("  {header}"))
        .collect();
    let Some(unlisted) = count.checked_sub(lines.len()) else {
        unreachable!("no more headers are listed than are counted");
    };
    if unlisted > 0 {
        lines.push(format!("  and {unlisted} more"));
    }
    lines
}

#[must_use]
pub fn missing(name: &str, paths: &[String]) -> String {
    format!(
        "excerpt: no item answers `{name}` under {}; `excerpt outline PATH` lists the items there\n",
        paths.join(" ")
    )
}

/// The refusal for a name `count` items answer, listing `headers`, the first of them, up
/// to the bound.
#[must_use]
pub fn several(name: &str, headers: &[String], count: usize) -> String {
    let mut rendered = vec![format!(
        "excerpt: {count} items answer `{name}`; name one by its kind or a qualified name, or pass --all to print each:"
    )];
    rendered.extend(listed(headers, count));
    joined(&rendered)
}

#[must_use]
pub fn too_many(name: &str, count: usize) -> String {
    format!(
        "excerpt: {count} items answer `{name}`, more than the {PRINTED_MATCHES_MAX} --all prints; name them by kind or a qualified name\n"
    )
}

/// The refusal for an item too long to print, offering what to read instead.
#[must_use]
pub fn too_long(header: &str, count: usize, member_headers: &[String]) -> String {
    let opening = format!(
        "excerpt: {header} spans {count} lines, more than the {ITEM_LINES_MAX} a show prints"
    );
    if member_headers.is_empty() {
        return format!("{opening}; read a range of it with the Read tool\n");
    }
    let mut rendered = vec![format!("{opening}; show one of its members:")];
    rendered.extend(listed(member_headers, member_headers.len()));
    joined(&rendered)
}

#[must_use]
pub fn unsupported(path: &str) -> String {
    format!(
        "excerpt: {path} is not a file excerpt reads; it reads {}\n",
        extension_list()
    )
}

#[must_use]
pub fn unheld(place: &Place) -> String {
    let Place { path, line } = place;
    format!(
        "excerpt: no item holds line {line} of {path}; `excerpt outline {path}` lists the items there\n"
    )
}

/// # Panics
///
/// When the place's line is within `line_count`.
#[must_use]
pub fn past_end(place: &Place, line_count: usize) -> String {
    let Place { path, line } = place;
    assert!(
        *line > line_count,
        "a line past a file's end is beyond its line count"
    );
    let noun = noun_for(line_count, "line", "lines");
    format!("excerpt: line {line} is past the end of {path}, which holds {line_count} {noun}\n")
}

pub struct SideBySide<'refusal> {
    pub place: &'refusal Place,
    pub headers: &'refusal [String],
    pub count: usize,
}

/// # Panics
///
/// When `count` is below two, or below the headers' count.
#[must_use]
pub fn side_by_side(refusal: &SideBySide<'_>) -> String {
    let SideBySide {
        place: Place { path, line },
        headers,
        count,
    } = refusal;
    assert!(*count >= 2, "items side by side are at least two");
    let mut rendered = vec![format!(
        "excerpt: {count} items side by side hold line {line} of {path}; name one by its kind or a qualified name:"
    )];
    rendered.extend(listed(headers, *count));
    joined(&rendered)
}

/// What `show` prints for a range: the file it is of, and what the range reaches in it.
pub struct RangeView<'view> {
    pub path: &'view str,
    pub language: Language,
    pub items: &'view [Item],
    pub text: &'view str,
    pub reached: &'view Reached,
}

/// The items a range prints, each under its header, and then a note on each part of the
/// range they leave out.
#[must_use]
pub fn range_text(view: &RangeView<'_>) -> String {
    let RangeView {
        path,
        language,
        items,
        text,
        reached,
    } = *view;
    let item_at = |index: &usize| {
        let Some(item) = items.get(*index) else {
            unreachable!("an item a range reaches is one of its file's outline");
        };
        item
    };
    let headers = |indices: &[usize]| -> Vec<String> {
        indices
            .iter()
            .map(|index| header(path, language, item_at(index)))
            .collect()
    };
    let mut parts: Vec<String> = reached
        .printed
        .iter()
        .map(|index| item_text(path, language, item_at(index), text))
        .collect();
    // An item too long to print, or one a member shares the first line of, is not what
    // `show` prints at that line.
    let is_shown_at_its_first_line = |index: &usize| {
        let query = LineQuery {
            items,
            text,
            line: item_at(index).lines().first(),
        };
        at_line(&query) == AtLine::Printable(*index)
    };
    let (shown, unshown): (Vec<usize>, Vec<usize>) = reached
        .in_part
        .iter()
        .partition(|index| is_shown_at_its_first_line(index));
    let in_part = [
        (shown, "; `show` at its first line prints it"),
        (unshown, ""),
    ];
    for (indices, where_shown) in in_part {
        if indices.is_empty() {
            continue;
        }
        let mut note = vec![format!(
            "(not printed whole, only the members of it the range reaches{where_shown}:"
        )];
        note.extend(listed(&headers(&indices), indices.len()));
        parts.push(closed(&note));
    }
    if !reached.left_out.is_empty() {
        let mut note = vec![format!(
            "(left out past the {PRINTED_MATCHES_MAX} items and {ITEM_LINES_MAX} lines a range prints:"
        )];
        note.extend(listed(&headers(&reached.left_out), reached.left_out.len()));
        parts.push(closed(&note));
    }
    if !reached.unheld.is_empty() {
        let lines = line_list(&reached.unheld);
        parts.push(format!(
            "(no item holds {lines} of {path}; the Read tool's offset and limit read them)\n"
        ));
    }
    if parts.is_empty() {
        return format!("(the range holds only blank lines of {path})\n");
    }
    parts.join("\n")
}

/// Lines ended by a newline each, the last closing the note the first opened.
fn closed(lines: &[String]) -> String {
    let note = lines.join("\n");
    format!("{note})\n")
}

/// `line 8`, or `lines 1-3, 8, and 12-14`: up to `LISTED_MATCHES_MAX` runs and a count of
/// the rest.
fn line_list(runs: &[Lines]) -> String {
    let mut listed: Vec<String> = runs
        .iter()
        .take(LISTED_MATCHES_MAX)
        .map(|run| {
            if run.count() == 1 {
                run.first().to_string()
            } else {
                format!("{}-{}", run.first(), run.last())
            }
        })
        .collect();
    let Some(unlisted) = runs.len().checked_sub(listed.len()) else {
        unreachable!("no more runs are listed than there are");
    };
    if unlisted > 0 {
        let noun = noun_for(unlisted, "run", "runs");
        listed.push(format!("{unlisted} more {noun} of lines"));
    }
    let line_count: usize = runs.iter().map(|run| run.count()).sum();
    let noun = noun_for(line_count, "line", "lines");
    match listed.as_slice() {
        [] => unreachable!("a list of lines names at least one"),
        [only] => format!("{noun} {only}"),
        [first, second] => format!("{noun} {first} and {second}"),
        [rest @ .., last] => format!("{noun} {}, and {last}", rest.join(", ")),
    }
}

/// What `show` prints for a range past the end of a file of `line_count` lines.
#[must_use]
pub fn range_past_end(path: &str, line_count: usize) -> String {
    let noun = noun_for(line_count, "line", "lines");
    format!("(the range starts past the end of {path}, which holds {line_count} {noun})\n")
}

#[must_use]
pub fn not_a_source_file(path: &str) -> String {
    format!(
        "excerpt: a place names a line of one {} file, and {path} is not one\n",
        extension_list()
    )
}

#[must_use]
pub fn no_sources(paths: &[String]) -> String {
    format!(
        "excerpt: no {} file under {}\n",
        extension_list(),
        paths.join(" ")
    )
}

#[must_use]
pub fn too_many_files(files_max: usize) -> String {
    format!("excerpt: the paths hold more than {files_max} source files; name a narrower path\n")
}

#[must_use]
pub fn read_failure(path: &str, error: &str) -> String {
    format!("excerpt: could not read {path}: {error}\n")
}

pub struct Refusal<'text> {
    pub failures: &'text str,
    pub reason: &'text str,
}

/// # Panics
///
/// When the reason is empty, or the reason or the failures do not end their last line.
#[must_use]
pub fn refusal_ending(refusal: &Refusal<'_>) -> (u8, String) {
    let Refusal { failures, reason } = *refusal;
    assert!(!reason.is_empty(), "a refusal states its reason");
    assert!(reason.ends_with('\n'), "a refusal's reason ends its line");
    if failures.is_empty() {
        (exit_code::REFUSED, reason.to_owned())
    } else {
        assert!(failures.ends_with('\n'), "every read failure ends its line");
        let message = format!("{failures}{reason}");
        (exit_code::IO, message)
    }
}

/// The note `show` prints for a file it skipped, which may have held a match.
#[must_use]
pub fn skipped(path: &str, entry: &Entry<'_>) -> String {
    format!("excerpt: {path}: {}\n", skip_reason(entry))
}

#[must_use]
pub fn usage_fault(fault: &UsageFault) -> String {
    let problem = match fault {
        UsageFault::MissingCommand => {
            "name a command: outline, show, uses, guard, or brief".to_owned()
        }
        UsageFault::UnknownCommand(word) => {
            format!(
                "`{word}` is not a command; the commands are outline, show, uses, guard, and brief"
            )
        }
        UsageFault::UnknownFlag(flag) => format!("`{flag}` is not a flag excerpt takes"),
        UsageFault::MissingName => "show needs the name of the item to print".to_owned(),
        UsageFault::PlaceAndPath(word) => {
            format!(
                "a place names its own file, so show takes no path after it, and `{word}` is one"
            )
        }
        UsageFault::PlaceAndAll => {
            "a place names one item, so show takes no --all with it".to_owned()
        }
        UsageFault::PlaceLine(word) => {
            format!("`{word}` names no line of a file; lines are numbered from 1")
        }
        UsageFault::PlaceRange(word) => {
            format!("`{word}` names a range that ends before it starts")
        }
        UsageFault::MissingUsesName => "uses needs the name whose uses to find".to_owned(),
        UsageFault::AfterValueMissing => {
            "--after needs the place a page ended at, written PATH:LINE".to_owned()
        }
        UsageFault::AfterValueMalformed(word) => {
            format!("`{word}` is not a place written PATH:LINE, its line numbered from 1")
        }
        UsageFault::AfterRepeated => "uses takes one --after".to_owned(),
        UsageFault::GuardArgument(word) => {
            format!("guard takes no arguments, and `{word}` is one")
        }
        UsageFault::BriefArgument(word) => {
            format!("brief takes no arguments, and `{word}` is one")
        }
    };
    format!("excerpt: {problem}\nRun `excerpt --help` for the grammar.\n")
}

#[must_use]
pub fn query_fault(fault: &QueryFault) -> String {
    match fault {
        QueryFault::Empty => "excerpt: the name is blank\n".to_owned(),
        QueryFault::EmptySegment(name) => {
            format!("excerpt: `{name}` has a separator with no name on one side of it\n")
        }
        QueryFault::LeadingKind { keyword, name } => format!(
            "excerpt: `uses` takes a name without its kind, and `{keyword}` is one; pass `{name}`\n"
        ),
        QueryFault::LeadingKindBeforeNoName { keyword } => format!(
            "excerpt: `uses` takes a name without its kind, and `{keyword}` is one; `uses` takes a name whose every segment is one identifier, such as `Fold` or `Fold::new`\n"
        ),
        QueryFault::NotOneIdentifier(segment) => format!(
            "excerpt: `{segment}` is not one identifier; `uses` takes a name whose every segment is one, such as `Fold` or `Fold::new`\n"
        ),
    }
}

/// `.rs, .ts, .mts, .cts, or .tsx`.
fn extension_list() -> String {
    let dotted: Vec<String> = EXTENSIONS
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect();
    let Some((last, rest)) = dotted.split_last() else {
        unreachable!("excerpt reads at least one extension");
    };
    format!("{}, or {last}", rest.join(", "))
}

/// What became of one file an outline read.
pub enum Entry<'outline> {
    Outlined {
        language: Language,
        abridgment: &'outline Abridgment,
    },
    TooLarge {
        bytes: u64,
        bytes_max: u64,
    },
    NotText,
}

/// One file of an outline, by the path it was reached at.
pub struct File<'file> {
    pub path: &'file str,
    pub entry: Entry<'file>,
}

/// # Panics
///
/// When the denial names an empty path, which would render `excerpt show :LINE`, a
/// command the grammar reads as a name.
#[must_use]
pub fn guard_denial(denial: &Denial) -> String {
    assert!(
        !denial.path.is_empty(),
        "a denial names the file it blocked"
    );
    let read = match denial.reader {
        Reader::SedRange => "a `sed -n` line-range read",
        Reader::AwkRange => "an `awk` line-number read",
        Reader::WholeFileRead => "a subagent's whole-file Read",
        Reader::Head => "a `head` read",
        Reader::Tail => "a `tail` read",
        Reader::Cat => "a `cat` read",
    };
    let path = &denial.path;
    let message = format!(
        "{GUARD_DENIAL_OPENING}{read} of {path}.\n\
         Read code by item instead:\n\
         \x20 excerpt outline {path}\n\
         \x20 excerpt show NAME {path}\n\
         \x20 excerpt show {path}:LINE\n\
         \x20 excerpt show {path}:FIRST-LAST\n\
         `outline` lists every item in the file with the lines it spans; `show NAME` prints \
         the one NAME names, whole, NAME written as the outline prints it; `show` at LINE \
         prints the item holding that line, and at FIRST-LAST, such as a blocked range, the \
         items holding those lines. A line no item holds, such as an import, is read with \
         the Read tool's offset and limit.\n"
    );
    assert!(
        message.starts_with(GUARD_DENIAL_OPENING),
        "a denial opens as every refusal the hook writes does"
    );
    assert!(message.ends_with('\n'), "a denial ends its last line");
    message
}

/// # Panics
///
/// When a rewrite names no replacement.
#[must_use]
pub fn guard_rewrite(rewrite: &Rewrite) -> String {
    assert!(
        !rewrite.replacements.is_empty(),
        "a rewritten command had a read replaced"
    );
    let closing = "The rest of the command is as it was written. Rust and TypeScript code is \
                   read by item: `outline` lists every item in a file with the lines it spans, \
                   `show PATH:FIRST-LAST` prints the items holding those lines, and \
                   `excerpt show NAME PATH` prints the one NAME names.\n";
    let mut message = String::from("excerpt guard replaced a read in this command:\n");
    let mut listed_count: usize = 0;
    for replacement in &rewrite.replacements {
        let line = format!("  `{}` with `{}`\n", replacement.read, replacement.excerpt);
        let characters = [message.as_str(), &line, closing]
            .iter()
            .map(|part| part.chars().count())
            .fold(REWRITE_COUNT_CHARACTERS_MAX, add);
        if characters > ADDITIONAL_CONTEXT_CHARACTERS_MAX {
            break;
        }
        message.push_str(&line);
        listed_count = add(listed_count, 1);
    }
    let Some(unlisted) = rewrite.replacements.len().checked_sub(listed_count) else {
        unreachable!("no more replacements are listed than were made");
    };
    if unlisted > 0 {
        let count_line = format!("  and {unlisted} more\n");
        message.push_str(&count_line);
    }
    message.push_str(closing);
    assert!(
        message.chars().count() <= ADDITIONAL_CONTEXT_CHARACTERS_MAX,
        "the replacements listed leave the context whole"
    );
    message
}

/// # Panics
///
/// When the brief runs past `ADDITIONAL_CONTEXT_CHARACTERS_MAX`, where the subagent would
/// see a preview cut short.
#[must_use]
pub fn subagent_brief() -> String {
    let extensions = extension_list();
    assert!(
        !extensions.is_empty(),
        "the brief names the extensions excerpt reads"
    );
    let brief = format!(
        "Read Rust and TypeScript code ({extensions}) by item with excerpt:\n\
         \x20 excerpt outline PATH\n\
         \x20 excerpt show NAME [PATH]\n\
         \x20 excerpt show PATH:LINE\n\
         \x20 excerpt show PATH:FIRST-LAST\n\
         \x20 excerpt uses NAME [PATH]\n\
         `outline` lists every item in a file, or in each source file under a directory, \
         with the lines it spans; `show NAME` prints the one NAME names, whole, NAME written \
         as the outline prints it; `show PATH:LINE` prints the item holding the line, such \
         as the line a compiler error names, and `show PATH:FIRST-LAST` the items holding \
         those lines; `uses` prints each line using NAME beneath the item holding it, in \
         place of `grep -n NAME`. The excerpt plugin's hook replaces printing these files' \
         lines from Bash through a `sed -n` line range, `awk` line numbers, `head`, `tail`, \
         or `cat` with the `show` or `outline` that answers it, and refuses the whole command \
         where a pipe, a pattern, a variable, or a heredoc leaves it none, or where a step \
         after the read can delete or overwrite files. It refuses a Read of one past \
         {SUBAGENT_READ_LINES_MAX} lines that names no offset or limit. A line no item \
         holds, such as an import, is read with the Read tool's offset and limit.\n"
    );
    let characters = brief.chars().count();
    assert!(
        characters <= ADDITIONAL_CONTEXT_CHARACTERS_MAX,
        "the brief runs to {characters} characters, past what Claude Code adds whole"
    );
    assert!(brief.ends_with('\n'), "the brief ends its last line");
    brief
}

#[must_use]
pub fn hook_input_unreadable(detail: &str) -> String {
    format!("excerpt guard: could not read the hook input: {detail}\n")
}

#[must_use]
pub fn hook_input_fault(fault: &HookInputFault) -> String {
    let detail = match fault {
        HookInputFault::NotJson(message) => format!("it is not JSON: {message}"),
        HookInputFault::NoToolName => "it holds no `tool_name`".to_owned(),
        HookInputFault::NoCommand => "a Bash call holds no `tool_input.command`".to_owned(),
        HookInputFault::NoFilePath => "a Read call holds no `tool_input.file_path`".to_owned(),
    };
    format!("excerpt guard: the hook input is not what Claude Code sends: {detail}\n")
}

#[cfg(test)]
mod tests;
