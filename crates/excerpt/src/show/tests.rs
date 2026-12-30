use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{LoadedFile, NameSearch, Shown, by_name};
use crate::item;
use crate::language::Language;
use crate::select::{FileAnswers, Found, ITEM_LINES_MAX, PRINTED_MATCHES_MAX};

const SHORT: &str = "fn run() {}\n";

fn file(path: &str, text: &str) -> LoadedFile {
    let outline = item::outline(Language::Rust, text);
    LoadedFile {
        path: path.to_owned(),
        language: Language::Rust,
        items: outline.items,
        text: text.to_owned(),
    }
}

fn searched(files: &[LoadedFile], all: bool) -> Shown {
    let mut found = Found::default();
    for (index, file) in files.iter().enumerate() {
        let items: Vec<usize> = (0..file.items.len()).collect();
        let _ = found.add(&FileAnswers {
            file: index,
            outline: &file.items,
            items: &items,
        });
    }
    let paths = ["src".to_owned(), "lib".to_owned()];
    by_name(NameSearch {
        name: "run",
        all,
        paths: &paths,
        files,
        found,
    })
}

fn refused(refusal: String) -> Shown {
    Shown {
        printed: String::new(),
        refusal: Some(refusal),
    }
}

mod given_answering_items {
    use super::*;

    #[test]
    fn when_shown_with_all_and_some_are_too_long_then_the_rest_are_printed_beside_a_refusal_of_each()
     {
        let blank_lines = "\n".repeat(ITEM_LINES_MAX);
        let long = format!("fn run() {{{blank_lines}}}\n");
        let files = [
            file("a.rs", &long),
            file("b.rs", SHORT),
            file("c.rs", &long),
            file("d.rs", SHORT),
        ];
        let expected = Shown {
            printed: "b.rs:1-1 fn run\n     1\tfn run() {}\n\nd.rs:1-1 fn run\n     1\tfn run() {}\n"
                .to_owned(),
            refusal: Some(
                "excerpt: a.rs:1-1001 fn run spans 1001 lines, more than the 1000 a show prints; read a range of it with the Read tool\n\
                 excerpt: c.rs:1-1001 fn run spans 1001 lines, more than the 1000 a show prints; read a range of it with the Read tool\n"
                    .to_owned(),
            ),
        };
        assert_eq!(searched(&files, true), expected);
    }

    #[test]
    fn when_several_are_shown_without_all_then_each_is_listed_under_its_own_file() {
        let files = [
            file("a.rs", SHORT),
            file("b.rs", "struct Plan;\nfn run() {}\n"),
        ];
        let expected = "excerpt: 3 items answer `run`; name one by its kind or a qualified name, or pass --all to print each:\n  \
             a.rs:1-1 fn run\n  \
             b.rs:1-1 struct Plan\n  \
             b.rs:2-2 fn run\n";
        assert_eq!(searched(&files, false), refused(expected.to_owned()));
    }

    #[test]
    fn when_more_than_all_prints_are_shown_with_all_then_only_their_count_is_named() {
        let count = PRINTED_MATCHES_MAX.checked_add(1).unwrap();
        let text = SHORT.repeat(count);
        let files = [file("a.rs", &text)];
        let expected = "excerpt: 21 items answer `run`, more than the 20 --all prints; name them by kind or a qualified name\n";
        assert_eq!(searched(&files, true), refused(expected.to_owned()));
    }
}

mod given_no_answering_item {
    use super::*;

    #[test]
    fn when_shown_then_the_refusal_names_every_path_searched() {
        let expected = "excerpt: no item answers `run` under src lib; `excerpt outline PATH` lists the items there\n";
        assert_eq!(searched(&[], false), refused(expected.to_owned()));
    }
}
