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

#[cfg(test)]
mod tests;
