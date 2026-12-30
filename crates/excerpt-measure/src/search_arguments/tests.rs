use super::{SearchArguments, Searcher, read, searcher_of};

const EXPANSION_OPENING: char = '$';

fn arguments(line: &str) -> Vec<Option<String>> {
    line.split_whitespace()
        .map(|word| {
            if word.starts_with(EXPANSION_OPENING) {
                None
            } else {
                Some(word.to_owned())
            }
        })
        .collect()
}

fn read_line(searcher: Searcher, line: &str) -> Option<SearchArguments> {
    let words = arguments(line);
    read(searcher, &words)
}

fn named(searcher: Searcher, line: &str) -> (Vec<Option<String>>, Vec<Option<String>>) {
    let Some(read) = read_line(searcher, line) else {
        panic!("{line} names a search");
    };
    (read.patterns, read.paths)
}

mod given_a_program_name {
    use super::*;

    #[test]
    fn when_its_searcher_is_asked_then_rg_and_the_greps_are_named_and_others_are_none() {
        let rows = [
            ("rg", Some(Searcher::Rg)),
            ("grep", Some(Searcher::Grep)),
            ("egrep", Some(Searcher::Grep)),
            ("fgrep", Some(Searcher::Grep)),
            ("ripgrep", None),
            ("git", None),
            ("rga", None),
            ("", None),
        ];

        for (program, expected) in rows {
            assert_eq!(searcher_of(program), expected, "{program}");
        }
    }
}

mod given_the_words_of_a_search {
    use super::*;

    #[test]
    fn when_read_then_its_patterns_and_paths_are_named() {
        let rows: [(Searcher, &str, &str, &str); 37] = [
            (Searcher::Rg, "foo src", "foo", "src"),
            (Searcher::Rg, "foo", "foo", ""),
            (
                Searcher::Rg,
                "-n foo src/a.rs src/b.rs",
                "foo",
                "src/a.rs src/b.rs",
            ),
            (Searcher::Rg, "-e foo -e bar src", "foo bar", "src"),
            (Searcher::Rg, "-efoo src", "foo", "src"),
            (Searcher::Rg, "--regexp=foo src", "foo", "src"),
            (Searcher::Rg, "--regexp foo src", "foo", "src"),
            (Searcher::Rg, "-ne foo src", "foo", "src"),
            (Searcher::Rg, "-e -foo src", "-foo", "src"),
            (Searcher::Rg, "-ne-foo src", "-foo", "src"),
            (Searcher::Grep, "-e-foo src", "-foo", "src"),
            (Searcher::Rg, "-A 3 foo src", "foo", "src"),
            (Searcher::Rg, "-nC3 foo src", "foo", "src"),
            (Searcher::Rg, "-g *.rs foo src", "foo", "src"),
            (Searcher::Rg, "--type rust foo", "foo", ""),
            (Searcher::Rg, "--type=rust foo src", "foo", "src"),
            (Searcher::Rg, "--color never foo src", "foo", "src"),
            (Searcher::Rg, "--maxdepth 2 foo src", "foo", "src"),
            (Searcher::Rg, "-E utf8 foo src", "foo", "src"),
            (Searcher::Rg, "-r bar foo src", "foo", "src"),
            (Searcher::Rg, "-- -foo src", "-foo", "src"),
            (Searcher::Rg, "-n -- foo src -x", "foo", "src -x"),
            (Searcher::Rg, "-f patterns.txt src", "$", "src"),
            (Searcher::Rg, "--file=patterns.txt src", "$", "src"),
            (Searcher::Rg, "--file patterns.txt src", "$", "src"),
            (Searcher::Rg, "-nfpatterns.txt src", "$", "src"),
            (Searcher::Rg, "$PATTERN src", "$", "src"),
            (Searcher::Rg, "-e $PATTERN src", "$", "src"),
            (Searcher::Rg, "foo $DIRECTORY", "foo", "$"),
            (Searcher::Rg, "-e foo $DIRECTORY", "foo", "$"),
            (Searcher::Rg, "foo -", "foo", "-"),
            (Searcher::Rg, "-l", "", ""),
            (Searcher::Grep, "-rn foo src", "foo", "src"),
            (Searcher::Grep, "-E foo src", "foo", "src"),
            (Searcher::Grep, "-r foo src", "foo", "src"),
            (Searcher::Grep, "--include *.rs foo src", "foo", "src"),
            (Searcher::Grep, "-m1 -e foo a.txt", "foo", "a.txt"),
        ];

        for (searcher, line, patterns, paths) in rows {
            let expected = (arguments(patterns), arguments(paths));
            assert_eq!(named(searcher, line), expected, "{line}");
        }
    }

    #[test]
    fn when_none_are_given_then_no_pattern_and_no_path_is_named() {
        let expected = SearchArguments {
            patterns: Vec::new(),
            paths: Vec::new(),
            recursive: false,
        };

        assert_eq!(read(Searcher::Grep, &[]), Some(expected));
    }
}

mod given_a_run_of_short_flags_holding_a_dash {
    use super::*;

    #[test]
    fn when_read_then_no_search_is_named() {
        let rows = [
            (Searcher::Grep, "-rw-r--r--"),
            (Searcher::Grep, "-rn -Wl,-rpath ."),
            (Searcher::Grep, "-1-"),
            (Searcher::Rg, "-n- foo src"),
            (Searcher::Rg, "foo -n-"),
        ];

        for (searcher, line) in rows {
            assert_eq!(read_line(searcher, line), None, "{line}");
        }
    }
}

mod given_a_run_listing_rather_than_searching {
    use super::*;

    #[test]
    fn when_read_then_no_search_is_named() {
        let rows = [
            (Searcher::Rg, "--files src"),
            (Searcher::Rg, "--files"),
            (Searcher::Rg, "--type-list"),
            (Searcher::Rg, "--version"),
            (Searcher::Rg, "-V"),
            (Searcher::Rg, "--help"),
            (Searcher::Rg, "-h"),
            (Searcher::Rg, "-nh"),
            (Searcher::Rg, "--pcre2-version"),
            (Searcher::Rg, "--generate man"),
            (Searcher::Rg, "--generate=complete-bash"),
            (Searcher::Rg, "-g *.rs --files"),
            (Searcher::Grep, "--version"),
            (Searcher::Grep, "-V"),
            (Searcher::Grep, "--help"),
        ];

        for (searcher, line) in rows {
            assert_eq!(read_line(searcher, line), None, "{line}");
        }
    }

    #[test]
    fn when_the_listing_flag_is_a_value_or_an_operand_then_the_search_is_named() {
        let rows = [
            (Searcher::Rg, "-e --files src", "--files", "src"),
            (Searcher::Rg, "-- --version src", "--version", "src"),
            (Searcher::Rg, "-eh src", "h", "src"),
            (Searcher::Grep, "-h foo src", "foo", "src"),
            (Searcher::Grep, "--regexp=--help src", "--help", "src"),
        ];

        for (searcher, line, patterns, paths) in rows {
            let expected = (arguments(patterns), arguments(paths));
            assert_eq!(named(searcher, line), expected, "{line}");
        }
    }
}

mod given_the_flags_of_a_search {
    use super::*;

    #[test]
    fn when_read_then_recursion_is_named_by_grep_r_and_its_long_forms() {
        let rows = [
            (Searcher::Grep, "-r foo", true),
            (Searcher::Grep, "-R foo", true),
            (Searcher::Grep, "-rn foo", true),
            (Searcher::Grep, "-nr foo", true),
            (Searcher::Grep, "--recursive foo", true),
            (Searcher::Grep, "--dereference-recursive foo", true),
            (Searcher::Grep, "-d recurse foo", true),
            (Searcher::Grep, "-drecurse foo", true),
            (Searcher::Grep, "-nd recurse foo", true),
            (Searcher::Grep, "--directories=recurse foo", true),
            (Searcher::Grep, "--directories recurse foo", true),
            (Searcher::Grep, "-d skip foo", false),
            (Searcher::Grep, "--directories=read foo", false),
            (Searcher::Grep, "-e recurse foo", false),
            (Searcher::Rg, "-d recurse foo", false),
            (Searcher::Grep, "foo src", false),
            (Searcher::Grep, "-n foo", false),
            (Searcher::Grep, "-e r foo", false),
            (Searcher::Grep, "-er foo", false),
            (Searcher::Grep, "-- -r foo", false),
            (Searcher::Rg, "-r bar foo", false),
            (Searcher::Rg, "foo", false),
        ];

        for (searcher, line, recursive) in rows {
            let read = read_line(searcher, line).map(|read| read.recursive);
            assert_eq!(read, Some(recursive), "{line}");
        }
    }
}
