use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec;

use super::*;
use crate::item::{Item, Kind, Lines};

fn matches(count: usize) -> Vec<Match> {
    (0..count).map(|item| Match { file: 0, item }).collect()
}

fn printables(count: usize) -> Vec<Disposition> {
    matches(count)
        .into_iter()
        .map(Disposition::Printable)
        .collect()
}

fn spanning(count: usize) -> Item {
    Item::unspanned(Kind::Fn, vec!["long".to_owned()], Lines::new(1, count))
}

fn short_outline(count: usize) -> Vec<Item> {
    (0..count).map(|_| spanning(1)).collect()
}

fn found_in(outline: &[Item]) -> Found {
    let items: Vec<usize> = (0..outline.len()).collect();
    let answers = FileAnswers {
        file: 0,
        outline,
        items: &items,
    };
    let mut found = Found::default();
    let _ = found.add(&answers);
    found
}

fn found(count: usize) -> Found {
    let outline = short_outline(count);
    found_in(&outline)
}

mod given_matches {
    use super::*;

    #[test]
    fn when_none_answer_then_the_name_is_missing() {
        assert_eq!(select(Found::default(), false), Selection::Missing);
    }

    #[test]
    fn when_one_answers_then_it_is_printed() {
        assert_eq!(select(found(1), false), Selection::Print(printables(1)));
    }

    #[test]
    fn when_several_answer_without_all_then_they_are_listed_instead() {
        assert_eq!(
            select(found(2), false),
            Selection::Several {
                matches: matches(2),
                count: 2
            }
        );
    }

    #[test]
    fn when_several_answer_with_all_then_each_is_printed() {
        assert_eq!(select(found(2), true), Selection::Print(printables(2)));
    }

    #[test]
    fn when_more_answer_than_all_prints_then_they_are_counted() {
        let count = PRINTED_MATCHES_MAX + 1;

        assert_eq!(select(found(count), true), Selection::TooMany(count));
    }

    #[test]
    fn when_exactly_as_many_answer_as_all_prints_then_each_is_printed() {
        assert_eq!(
            select(found(PRINTED_MATCHES_MAX), true),
            Selection::Print(printables(PRINTED_MATCHES_MAX))
        );
    }

    #[test]
    fn when_more_answer_than_are_kept_without_all_then_the_kept_are_listed_and_all_counted() {
        let count = KEPT_MATCHES_MAX + 5;

        assert_eq!(
            select(found(count), false),
            Selection::Several {
                matches: matches(KEPT_MATCHES_MAX),
                count
            }
        );
    }
}

mod given_files_with_answering_items {
    use super::*;

    struct ShortAnswers<'items> {
        file: usize,
        items: &'items [usize],
    }

    fn add_short_answers(found: &mut Found, short: &ShortAnswers<'_>) -> bool {
        let outline = short_outline(KEPT_MATCHES_MAX);
        let answers = FileAnswers {
            file: short.file,
            outline: &outline,
            items: short.items,
        };
        found.add(&answers)
    }

    #[test]
    fn when_added_then_the_first_items_are_kept_across_files_and_every_one_is_counted() {
        let first: Vec<usize> = (0..KEPT_MATCHES_MAX - 5).collect();
        let second: Vec<usize> = (0..10).collect();
        let mut found = Found::default();

        let _ = add_short_answers(
            &mut found,
            &ShortAnswers {
                file: 0,
                items: &first,
            },
        );
        let _ = add_short_answers(
            &mut found,
            &ShortAnswers {
                file: 1,
                items: &second,
            },
        );

        let mut expected = matches(KEPT_MATCHES_MAX - 5);
        for item in 0..5 {
            expected.push(Match { file: 1, item });
        }
        assert_eq!(
            select(found, false),
            Selection::Several {
                matches: expected,
                count: KEPT_MATCHES_MAX + 5
            }
        );
    }

    #[test]
    fn when_added_then_a_file_is_kept_only_where_one_of_its_items_is() {
        let filling: Vec<usize> = (0..KEPT_MATCHES_MAX - 1).collect();
        let mut found = Found::default();
        let _ = add_short_answers(
            &mut found,
            &ShortAnswers {
                file: 0,
                items: &filling,
            },
        );

        let second_kept = add_short_answers(
            &mut found,
            &ShortAnswers {
                file: 1,
                items: &[7, 8],
            },
        );
        let third_kept = add_short_answers(
            &mut found,
            &ShortAnswers {
                file: 2,
                items: &[3],
            },
        );
        let kept = [second_kept, third_kept];

        assert_eq!(kept, [true, false]);
    }
}

mod given_answering_items_of_differing_lengths {
    use super::*;

    const FIRST: Match = Match { file: 0, item: 0 };
    const SECOND: Match = Match { file: 0, item: 1 };

    #[test]
    fn when_one_spanning_the_most_lines_a_show_prints_is_selected_then_it_is_printable() {
        let outline = [spanning(ITEM_LINES_MAX)];

        assert_eq!(
            select(found_in(&outline), false),
            Selection::Print(vec![Disposition::Printable(FIRST)])
        );
    }

    #[test]
    fn when_one_longer_than_a_show_prints_is_selected_then_it_is_too_long() {
        let outline = [spanning(ITEM_LINES_MAX + 1)];

        assert_eq!(
            select(found_in(&outline), false),
            Selection::Print(vec![Disposition::TooLong(FIRST)])
        );
    }

    #[test]
    fn when_a_short_and_a_long_one_are_selected_with_all_then_each_has_its_own_outcome() {
        let outline = [spanning(1), spanning(ITEM_LINES_MAX + 1)];

        assert_eq!(
            select(found_in(&outline), true),
            Selection::Print(vec![
                Disposition::Printable(FIRST),
                Disposition::TooLong(SECOND)
            ])
        );
    }

    #[test]
    fn when_a_short_and_a_long_one_are_selected_without_all_then_both_are_listed() {
        let outline = [spanning(1), spanning(ITEM_LINES_MAX + 1)];

        assert_eq!(
            select(found_in(&outline), false),
            Selection::Several {
                matches: vec![FIRST, SECOND],
                count: 2
            }
        );
    }
}

mod given_kept_matches_short_of_those_counted {
    use super::*;

    fn unkept(count: usize) -> Found {
        Found {
            kept: Vec::new(),
            count,
        }
    }

    #[test]
    #[should_panic(expected = "the kept matches are the first of those counted")]
    fn when_one_more_file_is_added_then_it_panics() {
        let mut found = unkept(1);
        let outline = short_outline(1);
        let answers = FileAnswers {
            file: 0,
            outline: &outline,
            items: &[0],
        };

        let _ = found.add(&answers);
    }

    #[test]
    #[should_panic(expected = "the kept matches are the first of those counted")]
    fn when_several_are_selected_without_all_then_it_panics() {
        let _ = select(unkept(2), false);
    }

    #[test]
    #[should_panic(expected = "the kept matches are the first of those counted")]
    fn when_more_than_all_prints_are_selected_with_all_then_it_panics() {
        let _ = select(unkept(PRINTED_MATCHES_MAX + 1), true);
    }
}

mod given_an_item {
    use super::*;

    #[test]
    fn when_it_spans_the_most_lines_a_show_prints_then_it_is_printable() {
        assert!(printable(&spanning(ITEM_LINES_MAX)));
    }

    #[test]
    fn when_it_spans_more_lines_than_a_show_prints_then_it_is_not() {
        assert!(!printable(&spanning(ITEM_LINES_MAX + 1)));
    }
}

mod given_a_line {
    use super::*;
    use crate::item::outline;
    use crate::language::Language;
    use core::fmt::Write as _;

    fn holding_in(text: &str, line: usize) -> Holding {
        let items = outline(Language::Rust, text).items;
        holding(&items, line)
    }

    const PLAN: &str = "\
#[derive(Debug)]
pub struct Plan;

impl Plan {
    pub fn new() -> Self {
        Self
    }

    pub fn run(&self) {}
}
";

    #[test]
    fn when_a_method_s_body_holds_it_then_the_method_is_innermost() {
        assert_eq!(holding_in(PLAN, 6), Holding::Innermost(2));
    }

    #[test]
    fn when_an_item_s_attribute_holds_it_then_the_item_is_innermost() {
        assert_eq!(holding_in(PLAN, 1), Holding::Innermost(0));
    }

    #[test]
    fn when_a_container_holds_it_between_its_members_then_the_container_is_innermost() {
        assert_eq!(holding_in(PLAN, 8), Holding::Innermost(1));
    }

    #[test]
    fn when_no_item_holds_it_then_it_is_unheld() {
        assert_eq!(
            holding_in("use std::fs;\n\nfn a() {}\n", 1),
            Holding::Unheld
        );
    }

    #[test]
    fn when_a_one_line_impl_holds_it_then_its_method_is_innermost() {
        assert_eq!(
            holding_in("impl A { fn new() {} }\n", 1),
            Holding::Innermost(1)
        );
    }

    #[test]
    fn when_items_side_by_side_hold_it_then_each_is_listed() {
        assert_eq!(
            holding_in("struct A; struct B;\n", 1),
            Holding::SideBySide {
                items: vec![0, 1],
                count: 2
            }
        );
    }

    #[test]
    fn when_members_side_by_side_hold_it_then_each_is_listed_without_their_container() {
        assert_eq!(
            holding_in("impl A { fn a() {} fn b() {} }\n", 1),
            Holding::SideBySide {
                items: vec![1, 2],
                count: 2
            }
        );
    }

    #[test]
    fn when_more_items_side_by_side_hold_it_than_are_kept_then_the_rest_are_counted() {
        let count = KEPT_MATCHES_MAX + 5;
        let mut text = String::new();
        for index in 0..count {
            write!(text, "struct S{index}; ").unwrap();
        }

        assert_eq!(
            holding_in(&text, 1),
            Holding::SideBySide {
                items: (0..KEPT_MATCHES_MAX).collect(),
                count
            }
        );
    }
}

mod given_a_line_of_a_file {
    use super::*;
    use crate::item::outline;
    use crate::language::Language;

    fn at(text: &str, line: usize) -> AtLine {
        let items = outline(Language::Rust, text).items;
        let query = LineQuery {
            items: &items,
            text,
            line,
        };
        at_line(&query)
    }

    const PLAN: &str = "\
#[derive(Debug)]
pub struct Plan;

impl Plan {
    pub fn new() -> Self {
        Self
    }

    pub fn run(&self) {}
}
";

    #[test]
    fn when_it_is_past_the_last_line_then_the_line_count_is_named() {
        assert_eq!(at(PLAN, 11), AtLine::PastEnd { line_count: 10 });
    }

    #[test]
    fn when_it_is_the_last_line_then_the_item_holding_it_is_printable() {
        assert_eq!(at(PLAN, 10), AtLine::Printable(1));
    }

    #[test]
    fn when_a_short_item_holds_it_then_the_item_is_printable() {
        assert_eq!(at(PLAN, 6), AtLine::Printable(2));
    }

    #[test]
    fn when_an_item_longer_than_a_show_prints_holds_it_then_it_is_too_long() {
        let mut text = String::from("fn long() {\n");
        for _ in 0..ITEM_LINES_MAX {
            text.push_str("    step();\n");
        }
        text.push_str("}\n");

        assert_eq!(at(&text, 2), AtLine::TooLong(0));
    }

    #[test]
    fn when_no_item_holds_it_then_it_is_unheld() {
        assert_eq!(at("use std::fs;\n\nfn a() {}\n", 1), AtLine::Unheld);
    }

    #[test]
    fn when_items_side_by_side_hold_it_then_each_is_listed() {
        assert_eq!(
            at("struct A; struct B;\n", 1),
            AtLine::SideBySide {
                items: vec![0, 1],
                count: 2
            }
        );
    }
}

mod given_a_range_of_a_file {
    use super::*;
    use crate::item::outline;
    use crate::language::Language;
    use core::fmt::Write as _;

    fn at(text: &str, range: LineRange) -> AtRange {
        let items = outline(Language::Rust, text).items;
        let query = RangeQuery {
            items: &items,
            text,
            range,
        };
        at_range(&query)
    }

    const fn between(lines: Lines) -> LineRange {
        LineRange::Between(lines)
    }

    const PLAN: &str = "\
use std::fs;
use std::io;

#[derive(Debug)]
pub struct Plan;

impl Plan {
    // A loose note.

    pub fn new() -> Self {
        Self
    }

    pub fn run(&self) {}
}

static_assert!(true);
";

    #[test]
    fn when_read_then_each_item_it_reaches_is_printed_and_each_line_it_does_not_print_is_named() {
        let rows: [(&str, LineRange, Reached); 8] = [
            (
                "a range inside one method prints the method",
                between(Lines::new(11, 11)),
                Reached {
                    printed: vec![2],
                    ..Reached::default()
                },
            ),
            (
                "a range over two methods prints both, and not their container",
                between(Lines::new(11, 14)),
                Reached {
                    printed: vec![2, 3],
                    ..Reached::default()
                },
            ),
            (
                "a range covering a container prints it once, whole",
                between(Lines::new(7, 15)),
                Reached {
                    printed: vec![1],
                    ..Reached::default()
                },
            ),
            (
                "a range over a container's own lines names it beside its members",
                between(Lines::new(8, 11)),
                Reached {
                    printed: vec![2],
                    in_part: vec![1],
                    ..Reached::default()
                },
            ),
            (
                "a range over imports names their lines, less the blank one",
                between(Lines::new(1, 5)),
                Reached {
                    printed: vec![0],
                    unheld: vec![Lines::new(1, 2)],
                    ..Reached::default()
                },
            ),
            (
                "a range from a line reaches the file's end",
                LineRange::From(12),
                Reached {
                    printed: vec![2, 3],
                    in_part: vec![1],
                    unheld: vec![Lines::new(17, 17)],
                    ..Reached::default()
                },
            ),
            (
                "a range of the last lines counts from the file's end",
                LineRange::Last(4),
                Reached {
                    printed: vec![3],
                    in_part: vec![1],
                    unheld: vec![Lines::new(17, 17)],
                    ..Reached::default()
                },
            ),
            (
                "a range of blank lines reaches nothing",
                between(Lines::new(13, 13)),
                Reached::default(),
            ),
        ];
        for (behavior, range, reached) in rows {
            assert_eq!(at(PLAN, range), AtRange::Reached(reached), "{behavior}");
        }
    }

    #[test]
    fn when_it_runs_past_the_file_s_end_then_it_is_read_to_the_end() {
        assert_eq!(
            at("fn a() {}\n", between(Lines::new(1, 40))),
            AtRange::Reached(Reached {
                printed: vec![0],
                ..Reached::default()
            })
        );
        assert_eq!(
            at("fn a() {}\n", LineRange::Last(40)),
            AtRange::Reached(Reached {
                printed: vec![0],
                ..Reached::default()
            })
        );
    }

    #[test]
    fn when_it_is_the_lines_of_a_container_sharing_one_with_its_member_then_it_prints_the_container()
     {
        assert_eq!(
            at("impl P { fn f() {} }\n", between(Lines::new(1, 1))),
            AtRange::Reached(Reached {
                printed: vec![0],
                ..Reached::default()
            })
        );
    }

    #[test]
    fn when_it_starts_past_the_file_s_end_then_the_line_count_is_named() {
        let past = AtRange::PastEnd { line_count: 1 };
        assert_eq!(at("fn a() {}\n", between(Lines::new(2, 3))), past);
        assert_eq!(at("fn a() {}\n", LineRange::From(2)), past);
        assert_eq!(
            at("", LineRange::Last(1)),
            AtRange::PastEnd { line_count: 0 }
        );
    }

    #[test]
    fn when_it_reaches_more_items_than_a_range_prints_then_the_rest_are_left_out() {
        let mut text = String::new();
        for index in 0..PRINTED_MATCHES_MAX + 2 {
            writeln!(text, "fn f{index}() {{}}").unwrap();
        }

        assert_eq!(
            at(&text, LineRange::From(1)),
            AtRange::Reached(Reached {
                printed: (0..PRINTED_MATCHES_MAX).collect(),
                left_out: vec![PRINTED_MATCHES_MAX, PRINTED_MATCHES_MAX + 1],
                ..Reached::default()
            })
        );
    }

    fn function(name: &str, body_line_count: usize) -> String {
        let body = "    step();\n".repeat(body_line_count);
        format!("fn {name}() {{\n{body}}}\n")
    }

    #[test]
    fn when_its_items_hold_more_lines_than_a_range_prints_then_those_past_the_bound_are_left_out() {
        let first = function("first", ITEM_LINES_MAX - 3);
        let second = function("second", 0);
        let text = format!("{first}{second}fn third() {{}}\n");

        assert_eq!(
            at(&text, LineRange::From(1)),
            AtRange::Reached(Reached {
                printed: vec![0, 2],
                left_out: vec![1],
                ..Reached::default()
            })
        );
    }

    #[test]
    fn when_it_covers_a_container_longer_than_a_range_prints_then_its_members_are_printed() {
        let blank = "\n".repeat(ITEM_LINES_MAX);
        let text = format!("impl Huge {{\n    fn a() {{}}\n{blank}    fn b() {{}}\n}}\n");

        assert_eq!(
            at(&text, LineRange::From(1)),
            AtRange::Reached(Reached {
                printed: vec![1, 2],
                in_part: vec![0],
                ..Reached::default()
            })
        );
    }

    #[test]
    #[should_panic(expected = "lines are numbered from 1")]
    fn when_it_starts_from_line_0_then_it_crashes() {
        let _ = at("fn a() {}\n", LineRange::From(0));
    }

    #[test]
    #[should_panic(expected = "a range names at least one line")]
    fn when_it_names_the_last_0_lines_then_it_crashes() {
        let _ = at("fn a() {}\n", LineRange::Last(0));
    }
}
