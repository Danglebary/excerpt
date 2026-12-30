use super::*;

mod given_a_usage_fault {
    use super::*;

    #[test]
    fn when_a_place_is_given_a_path_then_the_message_says_it_takes_none() {
        assert_eq!(
            usage_fault(&UsageFault::PlaceAndPath("src".to_owned())),
            "excerpt: a place names its own file, so show takes no path after it, and `src` is one\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_place_is_given_all_then_the_message_says_it_names_one_item() {
        assert_eq!(
            usage_fault(&UsageFault::PlaceAndAll),
            "excerpt: a place names one item, so show takes no --all with it\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_place_names_no_line_then_the_message_says_lines_count_from_1() {
        let fault = PlaceFault::NoLine("src/lib.rs:0".to_owned());

        assert_eq!(
            usage_fault(&UsageFault::Place(fault)),
            "excerpt: `src/lib.rs:0` names no line of a file; lines are numbered from 1\nRun `excerpt --help` for the grammar.\n"
        );
    }

    #[test]
    fn when_a_range_ends_before_it_starts_then_the_message_says_so() {
        let fault = PlaceFault::BackwardRange("a.rs:7-5".to_owned());
        let message = usage_fault(&UsageFault::Place(fault));

        assert!(
            message.contains("`a.rs:7-5` names a range that ends before it starts"),
            "{message}"
        );
    }

    #[test]
    fn when_after_is_given_a_malformed_value_then_the_message_names_it_and_its_shape() {
        let fault = PlaceFault::NotAPlace("src/a.rs:0".to_owned());

        assert_eq!(
            usage_fault(&UsageFault::Place(fault)),
            "excerpt: `src/a.rs:0` is not a place written PATH:LINE, its line numbered from 1\nRun `excerpt --help` for the grammar.\n"
        );
    }
}

mod given_the_grammar {
    use super::*;

    #[test]
    fn when_read_then_it_names_every_command_form() {
        let forms = [
            "excerpt outline [PATH...]",
            "excerpt show [--all] NAME [PATH...]",
            "excerpt show PATH:LINE",
            "excerpt show PATH:LINE:COLUMN",
            "excerpt show PATH:FIRST-LAST",
            "excerpt uses NAME [PATH...] [--after PATH:LINE]",
        ];
        for form in forms {
            assert!(GRAMMAR.contains(form), "{form}");
        }
    }

    #[test]
    fn when_read_then_exit_1_names_both_ways_a_resumed_uses_call_is_refused() {
        let words: Vec<&str> = GRAMMAR.split_whitespace().collect();
        let flowed = words.join(" ");
        let refusals = [
            "no line uses the name or none past the --after line",
            "the walk does not reach the --after file",
        ];
        for refusal in refusals {
            assert!(flowed.contains(refusal), "{refusal}");
        }
    }
}
