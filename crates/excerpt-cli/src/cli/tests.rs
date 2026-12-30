use std::num::NonZeroUsize;
use std::os::unix::ffi::OsStringExt;

use excerpt::item::Lines;
use excerpt::place::PlaceFault;
use excerpt::select::LineRange;

use super::*;

mod documents;
mod measured_uses;

fn parsed(words: &[&str]) -> Answer {
    let mut arguments = vec![OsString::from(TOOL)];
    arguments.extend(words.iter().map(OsString::from));
    answer(&arguments)
}

fn run(command: Command) -> Answer {
    Answer::Run { command }
}

fn refused(fault: &UsageFault) -> Answer {
    Answer::Usage {
        text: grammar::usage_fault(fault),
    }
}

fn refusal(words: &[&str]) -> String {
    match parsed(words) {
        Answer::Usage { text } => text,
        other => panic!("{words:?} is not refused: {other:?}"),
    }
}

fn display(words: &[&str]) -> String {
    match parsed(words) {
        Answer::Display { text } => text,
        other => panic!("{words:?} displays nothing: {other:?}"),
    }
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn outline(paths: &[&str]) -> Answer {
    run(Command::Outline {
        paths: owned(paths),
    })
}

fn show(name: &str, paths: &[&str]) -> Answer {
    run(Command::Show {
        name: name.to_owned(),
        all: false,
        paths: owned(paths),
    })
}

fn show_all(name: &str, paths: &[&str]) -> Answer {
    run(Command::Show {
        name: name.to_owned(),
        all: true,
        paths: owned(paths),
    })
}

fn uses(name: &str, after: Option<(&str, usize)>, paths: &[&str]) -> Answer {
    run(Command::Uses {
        name: name.to_owned(),
        after: after.map(|(path, line)| Place {
            path: path.to_owned(),
            line: NonZeroUsize::new(line).unwrap(),
        }),
        paths: owned(paths),
    })
}

mod given_outline {
    use super::*;

    #[test]
    fn when_parsed_holding_paths_then_each_is_outlined() {
        assert_eq!(
            parsed(&["outline", "src/lib.rs", "src/main.rs"]),
            outline(&["src/lib.rs", "src/main.rs"])
        );
    }

    #[test]
    fn when_parsed_holding_no_path_then_the_working_directory_is_outlined() {
        assert_eq!(parsed(&["outline"]), outline(&["."]));
        assert_eq!(parsed(&["outline", "--"]), outline(&["."]));
    }

    #[test]
    fn when_parsed_holding_a_flag_then_it_is_refused() {
        assert!(refusal(&["outline", "--all", "src"]).contains("'--all'"));
        assert!(refusal(&["outline", "src", "-x.rs"]).contains("'-x.rs'"));
    }

    #[test]
    fn when_parsed_holding_a_hyphen_alone_then_it_is_a_path() {
        assert_eq!(parsed(&["outline", "-"]), outline(&["-"]));
    }

    #[test]
    fn when_parsed_holding_an_empty_word_then_it_is_a_path() {
        assert_eq!(parsed(&["outline", ""]), outline(&[""]));
    }

    #[test]
    fn when_parsed_holding_a_path_after_two_hyphens_then_its_own_hyphen_is_no_flag() {
        assert_eq!(parsed(&["outline", "--", "-x.rs"]), outline(&["-x.rs"]));
    }
}

mod given_show {
    use super::*;

    #[test]
    fn when_parsed_holding_a_name_and_paths_then_the_name_is_shown_from_them() {
        assert_eq!(
            parsed(&["show", "Cursor::new", "src/plan"]),
            show("Cursor::new", &["src/plan"])
        );
    }

    #[test]
    fn when_parsed_holding_no_path_then_the_name_is_shown_from_the_working_directory() {
        assert_eq!(parsed(&["show", "plan"]), show("plan", &["."]));
    }

    #[test]
    fn when_parsed_holding_all_anywhere_then_every_match_is_shown() {
        for words in [
            ["show", "--all", "new", "src"],
            ["show", "new", "--all", "src"],
            ["show", "new", "src", "--all"],
        ] {
            assert_eq!(parsed(&words), show_all("new", &["src"]), "{words:?}");
        }
    }

    #[test]
    fn when_parsed_holding_all_more_than_once_then_every_match_is_shown() {
        assert_eq!(
            parsed(&["show", "--all", "new", "--all", "src", "--all"]),
            show_all("new", &["src"])
        );
    }

    #[test]
    fn when_parsed_holding_no_name_then_it_is_refused() {
        assert!(refusal(&["show"]).contains("NAME"));
        assert!(refusal(&["show", "--all"]).contains("NAME"));
    }

    #[test]
    fn when_parsed_holding_an_unknown_flag_then_it_is_refused() {
        assert!(refusal(&["show", "-n", "plan"]).contains("'-n'"));
        assert!(refusal(&["show", "-12", "src"]).contains("'-12'"));
        assert!(refusal(&["show", "--al", "plan"]).contains("'--al'"));
    }

    #[test]
    fn when_parsed_holding_a_value_for_all_then_it_is_refused() {
        assert!(refusal(&["show", "--all=true", "plan"]).contains("--all"));
    }

    #[test]
    fn when_parsed_holding_an_empty_name_then_it_is_a_name() {
        assert_eq!(parsed(&["show", "", "src"]), show("", &["src"]));
    }

    #[test]
    fn when_parsed_holding_two_hyphens_then_every_word_after_them_is_a_name_or_a_path() {
        assert_eq!(
            parsed(&["show", "plan", "--", "-x.rs"]),
            show("plan", &["-x.rs"])
        );
        assert_eq!(
            parsed(&["show", "--", "--all", "src"]),
            show("--all", &["src"])
        );
    }
}

mod given_a_place {
    use super::*;

    fn place(path: &str, line: usize) -> Answer {
        run(Command::ShowPlace(Place {
            path: path.to_owned(),
            line: NonZeroUsize::new(line).unwrap(),
        }))
    }

    #[test]
    fn when_parsed_as_a_path_and_a_line_then_that_line_is_shown() {
        assert_eq!(parsed(&["show", "src/plan.rs:6"]), place("src/plan.rs", 6));
    }

    #[test]
    fn when_parsed_after_two_hyphens_then_its_path_may_start_with_one() {
        assert_eq!(parsed(&["show", "--", "-x.rs:3"]), place("-x.rs", 3));
    }

    #[test]
    fn when_parsed_as_a_line_range_then_the_range_is_shown() {
        let expected = Command::ShowRange(RangePlace {
            path: "a.rs".to_owned(),
            range: LineRange::Between(Lines::new(5, 7)),
        });

        assert_eq!(parsed(&["show", "a.rs:5-7"]), run(expected));
    }

    #[test]
    fn when_parsed_as_a_range_with_a_path_or_all_beside_it_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "a.rs:5-7", "src"]),
            refused(&UsageFault::PlaceAndPath("src".to_owned()))
        );
        assert_eq!(
            parsed(&["show", "--all", "a.rs:5-7"]),
            refused(&UsageFault::PlaceAndAll)
        );
    }

    #[test]
    fn when_parsed_with_a_path_after_it_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "src/plan.rs:6", "src"]),
            refused(&UsageFault::PlaceAndPath("src".to_owned()))
        );
        assert_eq!(
            parsed(&["show", "src/plan.rs:6", "."]),
            refused(&UsageFault::PlaceAndPath(".".to_owned()))
        );
    }

    #[test]
    fn when_parsed_with_all_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "--all", "src/plan.rs:6"]),
            refused(&UsageFault::PlaceAndAll)
        );
    }

    #[test]
    fn when_parsed_naming_no_line_then_it_is_refused() {
        let fault = PlaceFault::NoLine("src/plan.rs:0".to_owned());

        assert_eq!(
            parsed(&["show", "src/plan.rs:0"]),
            refused(&UsageFault::Place(fault))
        );
    }
}

mod given_an_unknown_word_with_a_hyphen {
    use super::*;

    #[test]
    fn when_refused_then_the_whole_word_is_named_with_a_tip_that_works() {
        let rows: [(&[&str], &str, &[&str]); 8] = [
            (&["outline"], "-x.rs", &[]),
            (&["outline", "src"], "-x.rs", &["tests"]),
            (&["outline"], "--x=y.rs", &[]),
            (&["show"], "-x.rs", &["src"]),
            (&["show", "--all", "plan"], "-x.rs", &[]),
            (&["show"], "-12", &["src"]),
            (&["uses"], "-x.rs", &["src"]),
            (&["uses", "plan", "--after", "-x.rs:1"], "-x.rs", &[]),
        ];
        for (before, word, after) in rows {
            let refused = [before, &[word], after].concat();
            let followed = [before, &["--", word], after].concat();

            let text = refusal(&refused);

            let opening = format!(
                "error: unexpected argument '{word}' found\n\n  tip: to pass '{word}' as a value, use '-- {word}' after every option\n"
            );
            assert!(text.starts_with(&opening), "{text}");
            assert!(
                matches!(parsed(&followed), Answer::Run { .. }),
                "{followed:?}"
            );
        }
    }

    #[test]
    fn when_the_command_takes_no_value_then_the_whole_word_is_named_without_a_tip() {
        for words in [&["guard", "-x.rs"][..], &["-x.rs", "show"][..]] {
            let text = refusal(words);

            assert!(text.contains("'-x.rs'"), "{text}");
            assert!(!text.contains("tip:"), "{text}");
        }
    }

    #[test]
    fn when_a_whole_long_flag_is_refused_then_clap_s_own_tip_stands() {
        let text = refusal(&["outline", "--unknown", "src"]);

        assert!(
            text.contains("tip: to pass '--unknown' as a value, use '-- --unknown'\n"),
            "{text}"
        );
    }
}

mod given_no_subcommand {
    use super::*;

    #[test]
    fn when_parsed_holding_nothing_then_it_is_refused_naming_the_commands() {
        let text = refusal(&[]);

        for command in ["outline", "show", "uses", "guard", "brief", "--help"] {
            assert!(text.contains(command), "{command}: {text}");
        }
    }

    #[test]
    fn when_parsed_holding_an_unknown_word_then_it_is_refused() {
        assert!(refusal(&["find", "plan"]).contains("'find'"));
        assert!(refusal(&["out", "src"]).contains("'out'"));
        assert!(refusal(&[""]).contains("''"));
        assert!(refusal(&["-"]).contains("'-'"));
    }

    #[test]
    fn when_parsed_holding_a_flag_of_a_command_then_it_is_refused() {
        assert!(refusal(&["--all", "show", "plan"]).contains("'--all'"));
    }

    #[test]
    fn when_parsed_holding_a_word_that_is_not_utf_8_then_it_is_refused() {
        let bytes = OsString::from_vec(vec![b'f', 0xff]);
        for command in ["outline", "show", "uses", "guard", "brief"] {
            let arguments = [TOOL.into(), command.into(), bytes.clone()];

            assert!(
                matches!(answer(&arguments), Answer::Usage { .. }),
                "{command}"
            );
        }
        let command_alone = [TOOL.into(), bytes];
        assert!(matches!(answer(&command_alone), Answer::Usage { .. }));
    }
}

mod given_a_hook_command {
    use super::*;

    #[test]
    fn when_parsed_alone_or_with_two_hyphens_then_it_is_the_command_of_its_hook() {
        assert_eq!(parsed(&["guard"]), run(Command::Guard));
        assert_eq!(parsed(&["guard", "--"]), run(Command::Guard));
        assert_eq!(parsed(&["brief"]), run(Command::Brief));
        assert_eq!(parsed(&["brief", "--"]), run(Command::Brief));
    }

    #[test]
    fn when_parsed_holding_an_argument_then_it_is_refused() {
        assert!(refusal(&["guard", "--strict"]).contains("'--strict'"));
        assert!(refusal(&["guard", "Bash"]).contains("'Bash'"));
        assert!(refusal(&["guard", ""]).contains("''"));
        assert!(refusal(&["brief", "Explore"]).contains("'Explore'"));
    }
}

mod given_uses {
    use super::*;

    #[test]
    fn when_parsed_holding_a_name_and_paths_then_its_uses_are_found_under_them() {
        assert_eq!(
            parsed(&["uses", "Fold::new", "src", "tests"]),
            uses("Fold::new", None, &["src", "tests"])
        );
    }

    #[test]
    fn when_parsed_holding_no_path_then_the_working_directory_is_searched() {
        assert_eq!(parsed(&["uses", "plan"]), uses("plan", None, &["."]));
    }

    #[test]
    fn when_parsed_holding_after_anywhere_then_the_call_resumes_after_its_place() {
        let expected = uses("plan", Some(("src/a.rs", 12)), &["src"]);
        for words in [
            ["uses", "--after", "src/a.rs:12", "plan", "src"],
            ["uses", "plan", "--after", "src/a.rs:12", "src"],
            ["uses", "plan", "src", "--after", "src/a.rs:12"],
        ] {
            assert_eq!(parsed(&words), expected, "{words:?}");
        }
    }

    #[test]
    fn when_parsed_holding_the_after_place_past_an_equals_sign_then_the_call_resumes_after_it() {
        assert_eq!(
            parsed(&["uses", "plan", "src", "--after=src/a.rs:12"]),
            uses("plan", Some(("src/a.rs", 12)), &["src"])
        );
    }

    #[test]
    fn when_parsed_holding_an_after_path_that_starts_with_a_hyphen_then_it_is_a_place() {
        for words in [
            &["uses", "plan", "--after", "-x.rs:101"][..],
            &["uses", "plan", "--after=-x.rs:101"][..],
        ] {
            assert_eq!(
                parsed(words),
                uses("plan", Some(("-x.rs", 101)), &["."]),
                "{words:?}"
            );
        }
    }

    #[test]
    fn when_parsed_holding_a_path_after_two_hyphens_then_its_own_hyphen_is_no_flag() {
        assert_eq!(
            parsed(&["uses", "plan", "--after", "a.rs:1", "--", "-x.rs"]),
            uses("plan", Some(("a.rs", 1)), &["-x.rs"])
        );
    }

    #[test]
    fn when_parsed_holding_no_name_then_it_is_refused() {
        assert!(refusal(&["uses"]).contains("NAME"));
        assert!(refusal(&["uses", "--after", "a.rs:1"]).contains("NAME"));
    }

    #[test]
    fn when_parsed_holding_after_with_no_value_then_it_is_refused() {
        assert!(refusal(&["uses", "plan", "--after"]).contains("--after"));
    }

    #[test]
    fn when_parsed_holding_a_malformed_after_value_then_it_is_refused_naming_it() {
        for value in ["src/a.rs:0", "--all", ""] {
            let fault = PlaceFault::NotAPlace(value.to_owned());

            assert_eq!(
                parsed(&["uses", "plan", "--after", value]),
                refused(&UsageFault::Place(fault)),
                "{value}"
            );
        }
    }

    #[test]
    fn when_parsed_holding_after_twice_then_it_is_refused() {
        for second in ["a.rs:2", "a.rs:1"] {
            let text = refusal(&["uses", "plan", "--after", "a.rs:1", "--after", second]);

            assert!(text.contains("--after"), "{text}");
        }
    }

    #[test]
    fn when_parsed_holding_an_unknown_flag_then_it_is_refused() {
        assert!(refusal(&["uses", "--all", "plan"]).contains("'--all'"));
        assert!(refusal(&["uses", "plan", "--aft", "a.rs:1"]).contains("'--aft'"));
    }
}

mod given_a_request_for_help {
    use super::*;

    #[test]
    fn when_parsed_at_the_root_then_the_grammar_stands_below_the_usage() {
        for words in [
            &["--help"][..],
            &["-h"][..],
            &["help"][..],
            &["--help", "outline"][..],
            &["--help", "bogus"][..],
            &["--help", "--version"][..],
        ] {
            let text = display(words);
            let (above, _) = text.split_once(GRAMMAR.trim_end()).unwrap();

            assert!(above.contains("Usage: excerpt"), "{words:?}: {above}");
        }
    }

    #[test]
    fn when_parsed_short_then_it_prints_what_the_long_form_prints() {
        for command in ["outline", "show", "uses", "guard", "brief"] {
            assert_eq!(
                display(&[command, "-h"]),
                display(&[command, "--help"]),
                "{command}"
            );
        }
        assert_eq!(display(&["-h"]), display(&["--help"]));
    }

    #[test]
    fn when_parsed_for_a_command_then_its_own_usage_is_printed() {
        for words in [
            &["show", "--help"][..],
            &["show", "plan", "src", "--help"][..],
            &["help", "show"][..],
        ] {
            let text = display(words);

            assert!(text.contains("Usage: excerpt show"), "{words:?}: {text}");
            assert!(text.contains("--all"), "{words:?}: {text}");
        }
    }

    #[test]
    fn when_parsed_for_an_unknown_command_then_it_is_refused() {
        assert!(refusal(&["help", "bogus"]).contains("'bogus'"));
    }
}

mod given_a_request_for_the_version {
    use super::*;

    #[test]
    fn when_parsed_alone_or_beside_another_word_then_the_version_is_printed() {
        let expected = format!("excerpt {}\n", env!("CARGO_PKG_VERSION"));
        for words in [
            &["--version"][..],
            &["-V"][..],
            &["--version", "outline"][..],
            &["--version", "--help"][..],
        ] {
            assert_eq!(display(words), expected, "{words:?}");
        }
    }

    #[test]
    fn when_parsed_after_a_command_then_it_is_refused() {
        assert!(refusal(&["outline", "--version"]).contains("'--version'"));
    }
}
