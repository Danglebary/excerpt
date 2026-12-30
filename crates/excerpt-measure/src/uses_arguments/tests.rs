use super::*;

const EXPANSION: &str = "$";

fn word(text: &str) -> Option<String> {
    if text == EXPANSION {
        None
    } else {
        Some(text.to_owned())
    }
}

fn read(line: &str) -> Option<UsesArguments> {
    let words: Vec<Option<String>> = line.split_whitespace().map(word).collect();
    uses_arguments(&words)
}

mod given_the_words_after_uses {
    use super::*;

    #[test]
    fn when_they_name_something_then_the_name_and_the_paths_are_read() {
        let rows: [(&str, &str, &[&str]); 18] = [
            ("plan", "plan", &["."]),
            ("plan src tests", "plan", &["src", "tests"]),
            ("plan -", "plan", &["-"]),
            ("- src", "-", &["src"]),
            ("--after a.rs:1 plan src", "plan", &["src"]),
            ("plan --after a.rs:1 src", "plan", &["src"]),
            ("plan src --after a.rs:1", "plan", &["src"]),
            ("plan --after -x.rs:1", "plan", &["."]),
            ("plan src --after=a.rs:1", "plan", &["src"]),
            ("--after=-x.rs:1 plan", "plan", &["."]),
            ("plan -- -x.rs", "plan", &["-x.rs"]),
            ("-- plan src", "plan", &["src"]),
            ("plan --", "plan", &["."]),
            ("-- plan -- src", "plan", &["--", "src"]),
            ("plan --after a.rs:1 -- --after", "plan", &["--after"]),
            ("$ src", "$", &["src"]),
            ("plan $ src", "plan", &["$", "src"]),
            ("plan src --after $", "plan", &["src"]),
        ];

        for (line, name, paths) in rows {
            let expected = UsesArguments {
                name: word(name),
                paths: paths.iter().map(|path| word(path)).collect(),
            };
            assert_eq!(read(line), Some(expected), "{line}");
        }
    }

    #[test]
    fn when_they_name_nothing_or_hold_a_malformed_flag_then_nothing_is_read() {
        let rows = [
            "",
            "--",
            "--after a.rs:1",
            "--after=a.rs:1",
            "plan --after",
            "plan --after --",
            "plan --after=",
            "plan --after a.rs",
            "plan --after=a.rs:0",
            "plan --after a.rs:1 --after a.rs:2",
            "plan --after a.rs:1 --after=a.rs:1",
            "plan --aft a.rs:1",
            "plan --all",
            "plan -x.rs",
            "plan --help",
            "--- plan",
        ];

        for line in rows {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
