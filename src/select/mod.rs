use std::fmt;
use std::ops::RangeInclusive;

use crate::item::{self, Item, Lines};

/// The most items `--all` prints.
pub const PRINTED_MATCHES_MAX: usize = 20;
/// The most matches `Found` keeps, which is as many as any selection prints.
pub const KEPT_MATCHES_MAX: usize = PRINTED_MATCHES_MAX;
/// The most lines one item may span and still be printed whole, and the most a range
/// prints across its items.
pub const ITEM_LINES_MAX: usize = 1_000;

/// An item answering a name: the index of its file among those read, and its index in
/// that file's outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub file: usize,
    pub item: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Found {
    kept: Vec<Disposition>,
    count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    Printable(Match),
    TooLong(Match),
}

impl Disposition {
    #[must_use]
    pub const fn matched(self) -> Match {
        match self {
            Self::Printable(matched) | Self::TooLong(matched) => matched,
        }
    }
}

pub struct FileAnswers<'file> {
    pub file: usize,
    pub outline: &'file [Item],
    pub items: &'file [usize],
}

impl Found {
    /// # Panics
    ///
    /// When an answering item is not one of the file's outline, or the kept matches are
    /// not the first of those counted up to `KEPT_MATCHES_MAX`.
    pub fn add(&mut self, answers: &FileAnswers<'_>) -> bool {
        let FileAnswers {
            file,
            outline,
            items,
        } = *answers;
        let Some(count) = self.count.checked_add(items.len()) else {
            unreachable!("a count of matches fits in a usize");
        };
        self.count = count;
        let Some(room) = KEPT_MATCHES_MAX.checked_sub(self.kept.len()) else {
            unreachable!("the kept matches stay within their bound");
        };
        let kept_count = items.len().min(room);
        for index in items.iter().take(kept_count) {
            let Some(item) = outline.get(*index) else {
                unreachable!("an answering item is one of its file's outline");
            };
            let matched = Match { file, item: *index };
            if printable(item) {
                self.kept.push(Disposition::Printable(matched));
            } else {
                self.kept.push(Disposition::TooLong(matched));
            }
        }
        assert_kept_first(&self.kept, self.count);
        kept_count > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Print(Vec<Disposition>),
    Missing,
    Several { matches: Vec<Match>, count: usize },
    TooMany(usize),
}

/// # Panics
///
/// When `found` keeps a match where it counts none, keeps none where it counts one, keeps
/// other than the first of those it counts up to `KEPT_MATCHES_MAX` where it counts
/// several, or `--all` prints a match `found` did not keep.
#[must_use]
pub fn select(found: Found, all: bool) -> Selection {
    let Found { kept, count } = found;
    match count {
        0 => {
            assert!(kept.is_empty(), "no match is kept where none is counted");
            Selection::Missing
        }
        1 => {
            assert_eq!(kept.len(), 1, "the one match a selection prints is kept");
            Selection::Print(kept)
        }
        count => {
            assert_kept_first(&kept, count);
            if !all {
                let matches: Vec<Match> = kept.into_iter().map(Disposition::matched).collect();
                return Selection::Several { matches, count };
            }
            if count > PRINTED_MATCHES_MAX {
                return Selection::TooMany(count);
            }
            assert_eq!(kept.len(), count, "every match --all prints is kept");
            Selection::Print(kept)
        }
    }
}

fn assert_kept_first(kept: &[Disposition], count: usize) {
    let kept_count = count.min(KEPT_MATCHES_MAX);
    assert_eq!(
        kept.len(),
        kept_count,
        "the kept matches are the first of those counted"
    );
}

fn printable(item: &Item) -> bool {
    item.lines().count() <= ITEM_LINES_MAX
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holding {
    Innermost(usize),
    Unheld,
    SideBySide { items: Vec<usize>, count: usize },
}

pub struct LineQuery<'file> {
    pub items: &'file [Item],
    pub text: &'file str,
    pub line: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AtLine {
    PastEnd { line_count: usize },
    Printable(usize),
    TooLong(usize),
    Unheld,
    SideBySide { items: Vec<usize>, count: usize },
}

/// # Panics
///
/// When the query's line is 0, since lines are numbered from 1.
#[must_use]
pub fn at_line(query: &LineQuery<'_>) -> AtLine {
    let LineQuery { items, text, line } = *query;
    assert!(line >= 1, "lines are numbered from 1");
    let line_count = text.lines().count();
    if line > line_count {
        return AtLine::PastEnd { line_count };
    }
    match holding(items, line) {
        Holding::Innermost(index) => {
            let Some(item) = items.get(index) else {
                unreachable!("the innermost item is one of its file's outline");
            };
            assert!(
                item.lines().last() <= line_count,
                "an item ends within its file"
            );
            if printable(item) {
                AtLine::Printable(index)
            } else {
                AtLine::TooLong(index)
            }
        }
        Holding::Unheld => AtLine::Unheld,
        Holding::SideBySide {
            items: side_by_side,
            count,
        } => AtLine::SideBySide {
            items: side_by_side,
            count,
        },
    }
}

/// # Panics
///
/// When `line` is 0, since lines are numbered from 1.
#[must_use]
pub fn holding(items: &[Item], line: usize) -> Holding {
    assert!(line >= 1, "lines are numbered from 1");
    let mut innermost = Vec::new();
    let mut count: usize = 0;
    for (index, candidate) in items.iter().enumerate() {
        if !holds(candidate, line) {
            continue;
        }
        let members = item::members(items, index);
        if members.iter().any(|member| holds(member, line)) {
            continue;
        }
        let Some(next_count) = count.checked_add(1) else {
            unreachable!("a count of a file's items fits in a usize");
        };
        count = next_count;
        if innermost.len() < KEPT_MATCHES_MAX {
            innermost.push(index);
        }
    }
    assert!(innermost.len() <= count, "every kept item is counted");
    match innermost.as_slice() {
        [] => {
            assert_eq!(count, 0, "no item is kept only where none is counted");
            Holding::Unheld
        }
        [only] => {
            assert_eq!(count, 1, "an item kept alone is the only one counted");
            Holding::Innermost(*only)
        }
        [_, _, ..] => Holding::SideBySide {
            items: innermost,
            count,
        },
    }
}

const fn holds(item: &Item, line: usize) -> bool {
    let lines = item.lines();
    if lines.first() <= line {
        line <= lines.last()
    } else {
        false
    }
}

/// The lines of a file a range names, written `10-40`, `10-` for line 10 and every one
/// after it, or `-20` for the last 20.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineRange {
    Between(Lines),
    From(usize),
    Last(usize),
}

impl LineRange {
    /// The lines the range names in a file of `line_count`, or none where the file ends
    /// before the range starts.
    ///
    /// # Panics
    ///
    /// When the range starts from line 0 or names the last 0 lines.
    #[must_use]
    pub fn within(self, line_count: usize) -> Option<Lines> {
        let (first, last) = match self {
            Self::Between(lines) => (lines.first(), lines.last().min(line_count)),
            Self::From(first) => (first, line_count),
            Self::Last(count) => {
                assert!(count >= 1, "a range names at least one line");
                let Some(first) = line_count.saturating_sub(count).checked_add(1) else {
                    unreachable!("a line number fits a usize");
                };
                (first, line_count)
            }
        };
        assert!(first >= 1, "lines are numbered from 1");
        if first > last {
            return None;
        }
        Some(Lines::new(first, last))
    }
}

impl fmt::Display for LineRange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Between(lines) => write!(formatter, "{}-{}", lines.first(), lines.last()),
            Self::From(first) => write!(formatter, "{first}-"),
            Self::Last(count) => write!(formatter, "-{count}"),
        }
    }
}

pub struct RangeQuery<'file> {
    pub items: &'file [Item],
    pub text: &'file str,
    pub range: LineRange,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AtRange {
    PastEnd { line_count: usize },
    Reached(Reached),
}

/// What a range of lines reaches, each item by its index in the file's outline. A blank
/// line reaches nothing.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reached {
    /// The items printed whole.
    pub printed: Vec<usize>,
    /// The containers holding a line of the range outside their members, which are not
    /// printed whole: the range covers a part of each, or it is longer than fits.
    pub in_part: Vec<usize>,
    /// The items past what a range prints.
    pub left_out: Vec<usize>,
    /// The runs of lines no item holds.
    pub unheld: Vec<Lines>,
}

/// The items holding the lines of a range.
///
/// An item with no members is printed whole wherever the range reaches it. One with
/// members is printed whole where the range covers it, and by the members the range
/// reaches where it does not, so a range inside a class prints the methods it touches
/// rather than the class. A range prints no more than `PRINTED_MATCHES_MAX` items and
/// `ITEM_LINES_MAX` lines.
///
/// # Panics
///
/// When the range starts from line 0 or names the last 0 lines.
#[must_use]
pub fn at_range(query: &RangeQuery<'_>) -> AtRange {
    let RangeQuery { items, text, range } = *query;
    let line_count = text.lines().count();
    let Some(span) = range.within(line_count) else {
        return AtRange::PastEnd { line_count };
    };
    let written = written_lines(text, span);
    let ranged = Stretch {
        written: &written,
        span,
    };
    let mut reached = Reached {
        unheld: between_items(ranged, items),
        ..Reached::default()
    };
    let mut room = ITEM_LINES_MAX;
    let mut index: usize = 0;
    for _ in 0..=items.len() {
        let Some(item) = items.get(index) else {
            assert!(
                reached.printed.len() <= PRINTED_MATCHES_MAX,
                "a range prints no more items than its bound"
            );
            return AtRange::Reached(reached);
        };
        let lines = item.lines();
        let members = item::members(items, index);
        let member = after(index, 1);
        let past_members = after(member, members.len());
        let stretch = Stretch {
            written: &written,
            span: lines,
        };
        if stretch.lines().is_empty() {
            index = past_members;
            continue;
        }
        let is_leaf = members.is_empty();
        let is_whole = is_leaf || covers(span, lines);
        let fitting = room
            .checked_sub(lines.count())
            .filter(|_| reached.printed.len() < PRINTED_MATCHES_MAX);
        match fitting {
            Some(left) if is_whole => {
                room = left;
                reached.printed.push(index);
                index = past_members;
            }
            _ if is_leaf => {
                reached.left_out.push(index);
                index = past_members;
            }
            _ => {
                if !between_items(stretch, members).is_empty() {
                    reached.in_part.push(index);
                }
                index = member;
            }
        }
    }
    unreachable!("each pass moves past at least one item, so the items run out first");
}

/// The numbers of the lines within `span` that are not blank.
fn written_lines(text: &str, span: Lines) -> Vec<usize> {
    let skipped = span.first().saturating_sub(1);
    let within = text.lines().skip(skipped).take(span.count());
    (span.first()..)
        .zip(within)
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, _)| number)
        .collect()
}

/// The written lines of a range, by number, and the span they are looked at within.
#[derive(Clone, Copy)]
struct Stretch<'lines> {
    written: &'lines [usize],
    span: Lines,
}

impl<'lines> Stretch<'lines> {
    fn lines(self) -> &'lines [usize] {
        let Self { written, span } = self;
        let start = written.partition_point(|line| *line < span.first());
        let end = written.partition_point(|line| *line <= span.last());
        let Some(within) = written.get(start..end) else {
            unreachable!("a span ends at or after its first line");
        };
        within
    }

    /// The written lines `within` holds as one run, from the first of them to the last.
    fn run(self, within: RangeInclusive<usize>) -> Option<Lines> {
        if within.is_empty() {
            return None;
        }
        let (first, last) = within.into_inner();
        let part = Self {
            written: self.written,
            span: Lines::new(first, last),
        };
        let run = part.lines();
        let (first, last) = (run.first()?, run.last()?);
        Some(Lines::new(*first, *last))
    }
}

/// The runs of written lines that none of `items` holds, `items` in document order and
/// each run between two of them.
fn between_items(stretch: Stretch<'_>, items: &[Item]) -> Vec<Lines> {
    let span = stretch.span;
    let mut runs = Vec::new();
    let mut next = span.first();
    for item in items {
        let lines = item.lines();
        let before = lines.first().saturating_sub(1).min(span.last());
        runs.extend(stretch.run(next..=before));
        next = next.max(after(lines.last(), 1));
    }
    runs.extend(stretch.run(next..=span.last()));
    runs
}

const fn covers(span: Lines, lines: Lines) -> bool {
    if span.first() <= lines.first() {
        lines.last() <= span.last()
    } else {
        false
    }
}

fn after(position: usize, count: usize) -> usize {
    let Some(past) = position.checked_add(count) else {
        unreachable!("a position in a file fits a usize");
    };
    past
}

#[cfg(test)]
mod tests;
