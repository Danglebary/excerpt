use alloc::format;
use core::num::NonZeroUsize;

use super::*;

fn place(path: &str, line: usize) -> Place {
    Place {
        path: path.to_owned(),
        line: numbered(line),
    }
}

fn numbered(line: usize) -> NonZeroUsize {
    NonZeroUsize::new(line).unwrap()
}

mod given_a_word_to_show {
    use super::*;

    #[test]
    fn when_read_as_a_path_and_a_line_then_it_is_that_line() {
        assert_eq!(
            Subject::from_word("src/plan.rs:6"),
            Ok(Subject::Line(place("src/plan.rs", 6)))
        );
    }

    #[test]
    fn when_read_with_a_column_then_the_column_is_ignored() {
        assert_eq!(
            Subject::from_word("src/plan.rs:6:9"),
            Ok(Subject::Line(place("src/plan.rs", 6)))
        );
    }

    #[test]
    fn when_read_as_a_line_range_then_it_is_that_range() {
        let rows = [
            ("a.rs:5-7", LineRange::Between(Lines::new(5, 7))),
            ("a.rs:5-5", LineRange::Between(Lines::new(5, 5))),
            ("a.rs:5-", LineRange::From(numbered(5))),
            ("a.rs:-7", LineRange::Last(numbered(7))),
        ];
        for (word, range) in rows {
            let expected = Subject::Range(RangePlace {
                path: "a.rs".to_owned(),
                range,
            });
            assert_eq!(Subject::from_word(word), Ok(expected), "{word}");
            assert_eq!(word, format!("a.rs:{range}"));
        }
    }

    #[test]
    fn when_read_as_a_range_that_ends_before_it_starts_then_it_is_refused() {
        assert_eq!(
            Subject::from_word("a.rs:7-5"),
            Err(PlaceFault::BackwardRange("a.rs:7-5".to_owned()))
        );
    }

    #[test]
    fn when_read_as_a_range_naming_no_line_then_it_is_refused() {
        let words = [
            "a.rs:0-5",
            "a.rs:0-",
            "a.rs:-0",
            "a.rs:5-99999999999999999999",
        ];
        for word in words {
            assert_eq!(
                Subject::from_word(word),
                Err(PlaceFault::NoLine(word.to_owned())),
                "{word}"
            );
        }
    }

    #[test]
    fn when_read_holding_colons_in_its_path_then_the_last_ones_split_off_the_line() {
        assert_eq!(
            Subject::from_word("notes:1/plan.rs:6"),
            Ok(Subject::Line(place("notes:1/plan.rs", 6)))
        );
        assert_eq!(
            Subject::from_word("notes:1/plan.rs:6:9"),
            Ok(Subject::Line(place("notes:1/plan.rs", 6)))
        );
    }

    #[test]
    fn when_read_with_a_tail_other_than_digits_then_the_word_is_a_name() {
        let words = [
            "Cursor::new",
            "plan.rs:",
            "plan.rs:six",
            "plan.rs:-",
            "plan.rs:5-x",
            "plan.rs:5-7-9",
            "plan.rs:+6",
            ":6",
            ":5-7",
        ];
        for word in words {
            assert_eq!(
                Subject::from_word(word),
                Ok(Subject::Name(word.to_owned())),
                "{word}"
            );
        }
    }

    #[test]
    fn when_read_naming_line_0_then_it_is_refused() {
        assert_eq!(
            Subject::from_word("src/plan.rs:0"),
            Err(PlaceFault::NoLine("src/plan.rs:0".to_owned()))
        );
    }

    #[test]
    fn when_read_naming_a_line_past_any_count_then_it_is_refused() {
        let word = "src/plan.rs:99999999999999999999999";

        assert_eq!(
            Subject::from_word(word),
            Err(PlaceFault::NoLine(word.to_owned()))
        );
    }
}

mod given_the_value_of_after {
    use super::*;

    #[test]
    fn when_read_as_a_path_and_a_line_then_it_is_that_place() {
        assert_eq!(
            Place::from_after_value("src/a.rs:12"),
            Ok(place("src/a.rs", 12))
        );
    }

    #[test]
    fn when_read_holding_colons_in_its_path_then_the_last_one_splits_off_the_line() {
        assert_eq!(Place::from_after_value("a:b.rs:3"), Ok(place("a:b.rs", 3)));
        assert_eq!(Place::from_after_value("a.rs:3:1"), Ok(place("a.rs:3", 1)));
    }

    #[test]
    fn when_read_malformed_then_it_is_refused_naming_it() {
        for value in [
            "",
            "src/a.rs",
            "src/a.rs:",
            ":12",
            "src/a.rs:0",
            "src/a.rs:x1",
            "src/a.rs:3-9",
            "src/a.rs:99999999999999999999999",
        ] {
            assert_eq!(
                Place::from_after_value(value),
                Err(PlaceFault::NotAPlace(value.to_owned())),
                "{value}"
            );
        }
    }
}
