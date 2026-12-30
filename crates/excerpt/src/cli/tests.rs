use super::*;
use crate::item::Lines;
use crate::select::LineRange;

fn parsed(words: &[&str]) -> Result<Command, UsageFault> {
    let arguments: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    parse_arguments(&arguments)
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

mod given_outline {
    use super::*;

    #[test]
    fn when_parsed_holding_paths_then_each_is_outlined() {
        assert_eq!(
            parsed(&["outline", "src/lib.rs", "src/main.rs"]),
            Ok(Command::Outline {
                paths: owned(&["src/lib.rs", "src/main.rs"])
            })
        );
    }

    #[test]
    fn when_parsed_holding_no_path_then_the_working_directory_is_outlined() {
        assert_eq!(
            parsed(&["outline"]),
            Ok(Command::Outline {
                paths: owned(&["."])
            })
        );
    }

    #[test]
    fn when_parsed_holding_a_flag_then_it_is_refused() {
        assert_eq!(
            parsed(&["outline", "--all", "src"]),
            Err(UsageFault::UnknownFlag("--all".to_owned()))
        );
    }
}

mod given_show {
    use super::*;

    #[test]
    fn when_parsed_holding_a_name_and_paths_then_the_name_is_shown_from_them() {
        assert_eq!(
            parsed(&["show", "Cursor::new", "src/plan"]),
            Ok(Command::Show {
                name: "Cursor::new".to_owned(),
                all: false,
                paths: owned(&["src/plan"]),
            })
        );
    }

    #[test]
    fn when_parsed_holding_no_path_then_the_name_is_shown_from_the_working_directory() {
        assert_eq!(
            parsed(&["show", "plan"]),
            Ok(Command::Show {
                name: "plan".to_owned(),
                all: false,
                paths: owned(&["."]),
            })
        );
    }

    #[test]
    fn when_parsed_holding_all_after_the_paths_then_every_match_is_shown() {
        assert_eq!(
            parsed(&["show", "new", "src", "--all"]),
            Ok(Command::Show {
                name: "new".to_owned(),
                all: true,
                paths: owned(&["src"]),
            })
        );
    }

    #[test]
    fn when_parsed_holding_no_name_then_it_is_refused() {
        assert_eq!(parsed(&["show", "--all"]), Err(UsageFault::MissingName));
    }

    #[test]
    fn when_parsed_holding_an_unknown_flag_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "-n", "plan"]),
            Err(UsageFault::UnknownFlag("-n".to_owned()))
        );
    }
}

mod given_a_place {
    use super::*;

    fn place(path: &str, line: usize) -> Command {
        Command::ShowPlace(Place {
            path: path.to_owned(),
            line,
        })
    }

    #[test]
    fn when_parsed_as_a_path_and_a_line_then_that_line_is_shown() {
        assert_eq!(
            parsed(&["show", "src/plan.rs:6"]),
            Ok(place("src/plan.rs", 6))
        );
    }

    #[test]
    fn when_parsed_as_a_line_range_then_the_range_is_shown() {
        let expected = Command::ShowRange(RangePlace {
            path: "a.rs".to_owned(),
            range: LineRange::Between(Lines::new(5, 7)),
        });

        assert_eq!(parsed(&["show", "a.rs:5-7"]), Ok(expected));
    }

    #[test]
    fn when_parsed_as_a_range_with_a_path_or_all_beside_it_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "a.rs:5-7", "src"]),
            Err(UsageFault::PlaceAndPath("src".to_owned()))
        );
        assert_eq!(
            parsed(&["show", "--all", "a.rs:5-7"]),
            Err(UsageFault::PlaceAndAll)
        );
    }

    #[test]
    fn when_parsed_with_a_path_after_it_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "src/plan.rs:6", "src"]),
            Err(UsageFault::PlaceAndPath("src".to_owned()))
        );
    }

    #[test]
    fn when_parsed_with_all_then_it_is_refused() {
        assert_eq!(
            parsed(&["show", "--all", "src/plan.rs:6"]),
            Err(UsageFault::PlaceAndAll)
        );
    }

    #[test]
    fn when_parsed_naming_no_line_then_it_is_refused() {
        let fault = PlaceFault::NoLine("src/plan.rs:0".to_owned());

        assert_eq!(
            parsed(&["show", "src/plan.rs:0"]),
            Err(UsageFault::Place(fault))
        );
    }
}

mod given_no_subcommand {
    use super::*;

    #[test]
    fn when_parsed_holding_nothing_then_it_is_refused() {
        assert_eq!(parsed(&[]), Err(UsageFault::MissingCommand));
    }

    #[test]
    fn when_parsed_holding_an_unknown_word_then_it_is_refused() {
        assert_eq!(
            parsed(&["find", "plan"]),
            Err(UsageFault::UnknownCommand("find".to_owned()))
        );
    }

    #[test]
    fn when_parsed_holding_help_or_version_then_each_is_its_own_command() {
        assert_eq!(parsed(&["--help"]), Ok(Command::Help));
        assert_eq!(parsed(&["-h"]), Ok(Command::Help));
        assert_eq!(parsed(&["--version"]), Ok(Command::Version));
        assert_eq!(parsed(&["-V"]), Ok(Command::Version));
    }
}

mod given_guard {
    use super::*;

    #[test]
    fn when_parsed_alone_then_it_is_the_hook_command() {
        assert_eq!(parsed(&["guard"]), Ok(Command::Guard));
    }

    #[test]
    fn when_parsed_holding_an_argument_then_it_is_refused() {
        assert_eq!(
            parsed(&["guard", "--strict"]),
            Err(UsageFault::GuardArgument("--strict".to_owned()))
        );
    }
}

mod given_brief {
    use super::*;

    #[test]
    fn when_parsed_alone_then_it_is_the_subagent_hook_command() {
        assert_eq!(parsed(&["brief"]), Ok(Command::Brief));
    }

    #[test]
    fn when_parsed_holding_an_argument_then_it_is_refused() {
        assert_eq!(
            parsed(&["brief", "Explore"]),
            Err(UsageFault::BriefArgument("Explore".to_owned()))
        );
    }
}

mod given_uses {
    use super::*;

    fn uses(name: &str, after: Option<(&str, usize)>, paths: &[&str]) -> Command {
        Command::Uses {
            name: name.to_owned(),
            after: after.map(|(path, line)| Place {
                path: path.to_owned(),
                line,
            }),
            paths: owned(paths),
        }
    }

    #[test]
    fn when_parsed_holding_a_name_and_paths_then_its_uses_are_found_under_them() {
        assert_eq!(
            parsed(&["uses", "Fold::new", "src", "tests"]),
            Ok(uses("Fold::new", None, &["src", "tests"]))
        );
    }

    #[test]
    fn when_parsed_holding_no_path_then_the_working_directory_is_searched() {
        assert_eq!(parsed(&["uses", "plan"]), Ok(uses("plan", None, &["."])));
    }

    #[test]
    fn when_parsed_holding_after_anywhere_then_the_call_resumes_after_its_place() {
        let expected = Ok(uses("plan", Some(("src/a.rs", 12)), &["src"]));
        assert_eq!(
            parsed(&["uses", "--after", "src/a.rs:12", "plan", "src"]),
            expected
        );
        assert_eq!(
            parsed(&["uses", "plan", "src", "--after", "src/a.rs:12"]),
            expected
        );
    }

    #[test]
    fn when_parsed_holding_no_name_then_it_is_refused() {
        assert_eq!(parsed(&["uses"]), Err(UsageFault::MissingUsesName));
    }

    #[test]
    fn when_parsed_holding_after_with_no_value_then_it_is_refused() {
        assert_eq!(
            parsed(&["uses", "plan", "--after"]),
            Err(UsageFault::AfterValueMissing)
        );
    }

    #[test]
    fn when_parsed_holding_a_malformed_after_value_then_it_is_refused_naming_it() {
        let fault = PlaceFault::NotAPlace("src/a.rs:0".to_owned());

        assert_eq!(
            parsed(&["uses", "plan", "--after", "src/a.rs:0"]),
            Err(UsageFault::Place(fault))
        );
    }

    #[test]
    fn when_parsed_holding_after_twice_then_it_is_refused() {
        assert_eq!(
            parsed(&["uses", "plan", "--after", "a.rs:1", "--after", "a.rs:2"]),
            Err(UsageFault::AfterRepeated)
        );
    }

    #[test]
    fn when_parsed_holding_an_unknown_flag_then_it_is_refused() {
        assert_eq!(
            parsed(&["uses", "--all", "plan"]),
            Err(UsageFault::UnknownFlag("--all".to_owned()))
        );
    }
}
