use alloc::borrow::ToOwned;
use alloc::string::String;
use core::num::NonZeroUsize;

use crate::item::Lines;
use crate::select::LineRange;

const PLACE_SEPARATOR: char = ':';
const RANGE_SEPARATOR: char = '-';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub line: NonZeroUsize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangePlace {
    pub path: String,
    pub range: LineRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Name(String),
    Line(Place),
    Range(RangePlace),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceFault {
    NoLine(String),
    BackwardRange(String),
    NotAPlace(String),
}

impl Subject {
    /// # Errors
    ///
    /// Returns [`PlaceFault::NoLine`] when the word names line 0 or a line past any count,
    /// and [`PlaceFault::BackwardRange`] when its range ends before it starts.
    ///
    /// # Panics
    ///
    /// When a place read from the word names no file, which reading it rules out.
    pub fn from_word(word: &str) -> Result<Self, PlaceFault> {
        match name_word(word) {
            NameWord::Name => Ok(Self::Name(word.to_owned())),
            NameWord::NoLine => Err(PlaceFault::NoLine(word.to_owned())),
            NameWord::BackwardRange => Err(PlaceFault::BackwardRange(word.to_owned())),
            NameWord::Place { path, line } => {
                assert!(!path.is_empty(), "a place names its file");
                Ok(Self::Line(Place {
                    path: path.to_owned(),
                    line,
                }))
            }
            NameWord::Range { path, range } => {
                assert!(!path.is_empty(), "a range names its file");
                Ok(Self::Range(RangePlace {
                    path: path.to_owned(),
                    range,
                }))
            }
        }
    }
}

impl Place {
    /// # Errors
    ///
    /// Returns [`PlaceFault::NotAPlace`] when the value is not a path, a colon, and a line
    /// numbered from 1.
    pub fn from_after_value(value: &str) -> Result<Self, PlaceFault> {
        match after_place(value) {
            Some(place) => Ok(place),
            None => Err(PlaceFault::NotAPlace(value.to_owned())),
        }
    }
}

fn after_place(value: &str) -> Option<Place> {
    let (path, line_digits) = value.rsplit_once(PLACE_SEPARATOR)?;
    if path.is_empty() {
        return None;
    }
    if !is_digits(line_digits) {
        return None;
    }
    let line = line_number(line_digits)?;
    Some(Place {
        path: path.to_owned(),
        line,
    })
}

enum NameWord<'word> {
    Name,
    Place {
        path: &'word str,
        line: NonZeroUsize,
    },
    Range {
        path: &'word str,
        range: LineRange,
    },
    NoLine,
    BackwardRange,
}

fn name_word(word: &str) -> NameWord<'_> {
    let Some((head, tail)) = word.rsplit_once(PLACE_SEPARATOR) else {
        return NameWord::Name;
    };
    if !is_digits(tail) {
        return range_word(head, tail);
    }
    let (path, line_digits) = match head.rsplit_once(PLACE_SEPARATOR) {
        Some((path, line_digits)) if is_digits(line_digits) => (path, line_digits),
        Some(_) | None => (head, tail),
    };
    if path.is_empty() {
        return NameWord::Name;
    }
    assert!(is_digits(line_digits), "a place's line is digits");
    match line_number(line_digits) {
        Some(line) => NameWord::Place { path, line },
        None => NameWord::NoLine,
    }
}

fn range_word<'word>(path: &'word str, tail: &str) -> NameWord<'word> {
    let Some((first, last)) = tail.split_once(RANGE_SEPARATOR) else {
        return NameWord::Name;
    };
    let is_range = match (first, last) {
        ("", digits) | (digits, "") => is_digits(digits),
        (first, last) => is_digits(first) && is_digits(last),
    };
    if !is_range {
        return NameWord::Name;
    }
    if path.is_empty() {
        return NameWord::Name;
    }
    let range = match (line_number(first), line_number(last)) {
        (Some(first), Some(last)) if last < first => return NameWord::BackwardRange,
        (Some(first), Some(last)) => LineRange::Between(Lines::new(first.get(), last.get())),
        (Some(first), None) if last.is_empty() => LineRange::From(first),
        (None, Some(count)) if first.is_empty() => LineRange::Last(count),
        _ => return NameWord::NoLine,
    };
    NameWord::Range { path, range }
}

fn line_number(digits: &str) -> Option<NonZeroUsize> {
    digits.parse().ok()
}

fn is_digits(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests;
