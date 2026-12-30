use alloc::string::String;
use alloc::vec::Vec;

use crate::item::{self, Item};
use crate::language::Language;
use crate::place::{Place, RangePlace};
use crate::report::{self, RangeView, SideBySide};
use crate::select::{self, AtLine, AtRange, Disposition, Found, LineQuery, RangeQuery, Selection};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedFile {
    pub path: String,
    pub language: Language,
    pub items: Vec<Item>,
    pub text: String,
}

impl LoadedFile {
    fn item(&self, index: usize) -> &Item {
        let Some(item) = self.items.get(index) else {
            unreachable!("an item to show is one of its file's outline");
        };
        item
    }

    fn header(&self, item: &Item) -> String {
        report::header(&self.path, self.language, item)
    }

    fn item_text(&self, index: usize) -> String {
        let item = self.item(index);
        report::item_text(&self.path, self.language, item, &self.text)
    }

    fn too_long(&self, index: usize) -> String {
        let item = self.item(index);
        let header = self.header(item);
        let line_count = item.lines().count();
        let member_headers: Vec<String> = item::members(&self.items, index)
            .iter()
            .map(|member| self.header(member))
            .collect();
        report::too_long(&header, line_count, &member_headers)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub printed: String,
    pub refusal: Option<String>,
}

impl Shown {
    const fn whole(printed: String) -> Self {
        Self {
            printed,
            refusal: None,
        }
    }

    const fn refused(refusal: String) -> Self {
        Self {
            printed: String::new(),
            refusal: Some(refusal),
        }
    }
}

pub struct NameSearch<'search> {
    pub name: &'search str,
    pub all: bool,
    pub paths: &'search [String],
    pub files: &'search [LoadedFile],
    pub found: Found,
}

#[must_use]
pub fn by_name(search: NameSearch<'_>) -> Shown {
    let NameSearch {
        name,
        all,
        paths,
        files,
        found,
    } = search;
    match select::select(found, all) {
        Selection::Print(chosen) => chosen_items(files, &chosen),
        Selection::Missing => Shown::refused(report::missing(name, paths)),
        Selection::Several { matches, count } => {
            let headers: Vec<String> = matches
                .iter()
                .map(|matched| {
                    let file = file_at(files, matched.file);
                    let item = file.item(matched.item);
                    file.header(item)
                })
                .collect();
            Shown::refused(report::several(name, &headers, count))
        }
        Selection::TooMany(count) => Shown::refused(report::too_many(name, count)),
    }
}

fn chosen_items(files: &[LoadedFile], chosen: &[Disposition]) -> Shown {
    assert!(!chosen.is_empty(), "a selection prints at least one match");
    let mut printed = Vec::new();
    let mut refusals = Vec::new();
    for disposition in chosen {
        let matched = disposition.matched();
        let file = file_at(files, matched.file);
        match disposition {
            Disposition::Printable(_) => {
                let text = file.item_text(matched.item);
                printed.push(text);
            }
            Disposition::TooLong(_) => {
                let refusal = file.too_long(matched.item);
                refusals.push(refusal);
            }
        }
    }
    let refusal = if refusals.is_empty() {
        None
    } else {
        Some(refusals.concat())
    };
    Shown {
        printed: printed.join("\n"),
        refusal,
    }
}

fn file_at(files: &[LoadedFile], index: usize) -> &LoadedFile {
    let Some(file) = files.get(index) else {
        unreachable!("a match names a loaded file");
    };
    file
}

/// # Panics
///
/// When `file` is not the one `place` names.
#[must_use]
pub fn by_line(place: &Place, file: &LoadedFile) -> Shown {
    assert_eq!(place.path, file.path, "a place is shown from its own file");
    let query = LineQuery {
        items: &file.items,
        text: &file.text,
        line: place.line,
    };
    match select::at_line(&query) {
        AtLine::PastEnd { line_count } => Shown::refused(report::past_end(place, line_count)),
        AtLine::Printable(index) => Shown::whole(file.item_text(index)),
        AtLine::TooLong(index) => Shown::refused(file.too_long(index)),
        AtLine::Unheld => Shown::refused(report::unheld(place)),
        AtLine::SideBySide { items, count } => {
            let headers: Vec<String> = items
                .iter()
                .map(|index| {
                    let item = file.item(*index);
                    file.header(item)
                })
                .collect();
            let refusal = SideBySide {
                place,
                headers: &headers,
                count,
            };
            Shown::refused(report::side_by_side(&refusal))
        }
    }
}

/// # Panics
///
/// When `file` is not the one `place` names.
#[must_use]
pub fn by_range(place: &RangePlace, file: &LoadedFile) -> String {
    assert_eq!(place.path, file.path, "a range is shown from its own file");
    let query = RangeQuery {
        items: &file.items,
        text: &file.text,
        range: place.range,
    };
    match select::at_range(&query) {
        AtRange::PastEnd { line_count } => report::range_past_end(&file.path, line_count),
        AtRange::Reached(reached) => report::range_text(&RangeView {
            path: &file.path,
            language: file.language,
            items: &file.items,
            text: &file.text,
            reached: &reached,
        }),
    }
}

#[cfg(test)]
mod tests;
