use crate::item::{self, Item};

/// The most items `--all` prints.
pub const PRINTED_MATCHES_MAX: usize = 20;
/// The most matches `Found` keeps, which is as many as any selection prints.
pub const KEPT_MATCHES_MAX: usize = PRINTED_MATCHES_MAX;
/// The most lines one item may span and still be printed whole.
pub const ITEM_LINES_MAX: usize = 1_000;

/// An item answering a name: the index of its file among those read, and its index in
/// that file's outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub file: usize,
    pub item: usize,
}

/// The items answering a name in the files read, in walk order: the first
/// `KEPT_MATCHES_MAX` of them, and the count of every one.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Found {
    kept: Vec<Match>,
    count: usize,
}

impl Found {
    /// Counts `items`, the answering items of one more file, and keeps as many of them
    /// as there is room for, each a match in `file`. Returns whether any was kept, which
    /// is whether a selection may print from the file.
    ///
    /// # Panics
    ///
    /// When more matches are kept than are counted.
    pub fn add(&mut self, file: usize, items: &[usize]) -> bool {
        let Some(count) = self.count.checked_add(items.len()) else {
            unreachable!("a count of matches fits in a usize");
        };
        self.count = count;
        let Some(room) = KEPT_MATCHES_MAX.checked_sub(self.kept.len()) else {
            unreachable!("the kept matches stay within their bound");
        };
        let kept_count = items.len().min(room);
        for item in items.iter().take(kept_count) {
            self.kept.push(Match { file, item: *item });
        }
        assert!(self.kept.len() <= self.count, "every kept match is counted");
        kept_count > 0
    }
}

/// What `show` does with the matches it found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Print(Vec<Match>),
    Missing,
    /// More than one item answers and the reader asked for one: the matches kept, and the
    /// count of every one.
    Several {
        matches: Vec<Match>,
        count: usize,
    },
    /// More items answer than `--all` prints; the count of them.
    TooMany(usize),
}

/// What `show` does with the matches `found` holds, `--all` given or not.
///
/// # Panics
///
/// When `--all` prints a match `found` did not keep.
#[must_use]
pub fn select(found: Found, all: bool) -> Selection {
    let Found { kept, count } = found;
    match count {
        0 => Selection::Missing,
        1 => Selection::Print(kept),
        count => {
            if !all {
                return Selection::Several {
                    matches: kept,
                    count,
                };
            }
            if count > PRINTED_MATCHES_MAX {
                return Selection::TooMany(count);
            }
            assert_eq!(kept.len(), count, "every match --all prints is kept");
            Selection::Print(kept)
        }
    }
}

/// Whether an item is short enough to print whole.
#[must_use]
pub fn printable(item: &Item) -> bool {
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

#[cfg(test)]
mod tests;
