mod support {
    use std::path::Path;

    pub fn read(relative: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(relative);
        std::fs::read_to_string(path).unwrap()
    }

    /// The arguments of every line in a Markdown file's fenced blocks that runs excerpt,
    /// split as a shell splits words, single quotes included.
    pub fn commands(markdown: &str) -> Vec<Vec<String>> {
        let mut commands = Vec::new();
        for block in markdown.split("```").skip(1).step_by(2) {
            for line in block.lines() {
                if let Some(arguments) = line.strip_prefix("excerpt ") {
                    commands.push(words(arguments));
                }
            }
        }
        commands
    }

    const NUMBER_PLACEHOLDER_EXAMPLES: [(&str, &str); 5] = [
        ("LINE", "12"),
        ("COLUMN", "5"),
        ("FIRST", "12"),
        ("LAST", "14"),
        ("COUNT", "20"),
    ];

    pub fn offered(text: &str) -> Vec<Vec<String>> {
        let mut offered = Vec::new();
        for line in text.lines() {
            let Some(arguments) = line.strip_prefix("  excerpt ") else {
                continue;
            };
            let unbracketed = arguments.replace(['[', ']'], "");
            let mut filled = unbracketed.replace("...", "");
            for (placeholder, example) in NUMBER_PLACEHOLDER_EXAMPLES {
                filled = filled.replace(placeholder, example);
            }
            offered.push(words(&filled));
        }
        offered
    }

    fn words(line: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut current = String::new();
        let mut quoted = false;
        for character in line.chars() {
            match character {
                '\'' => quoted = !quoted,
                ' ' if !quoted => {
                    if !current.is_empty() {
                        words.push(std::mem::take(&mut current));
                    }
                }
                other => current.push(other),
            }
        }
        assert!(!quoted, "every quote in `{line}` is closed");
        if !current.is_empty() {
            words.push(current);
        }
        words
    }
}

mod given_the_documents {
    use super::support::{commands, offered, read};
    use crate::cli::tests::{display, parsed};
    use crate::cli::{Answer, Command};
    use excerpt::guard::{Denial, Reader};
    use excerpt::report::{guard_denial, subagent_brief};

    const SKILL: &str = "claude-code/excerpt/skills/excerpt/SKILL.md";
    const README: &str = "README.md";
    const READINGS_MAX: usize = 16;
    const DENIAL_PATHS: [&str; 2] = ["src/plan.rs", "'my plan.rs'"];

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Reading {
        Outline,
        ShowName,
        ShowPlace,
        ShowRange,
        Uses,
    }

    const fn reading(command: &Command) -> Option<Reading> {
        match command {
            Command::Outline { .. } => Some(Reading::Outline),
            Command::Show { .. } => Some(Reading::ShowName),
            Command::ShowPlace(_) => Some(Reading::ShowPlace),
            Command::ShowRange(_) => Some(Reading::ShowRange),
            Command::Uses { .. } => Some(Reading::Uses),
            Command::Guard | Command::Brief => None,
        }
    }

    const fn reading_after(reading: Reading) -> Option<Reading> {
        match reading {
            Reading::Outline => Some(Reading::ShowName),
            Reading::ShowName => Some(Reading::ShowPlace),
            Reading::ShowPlace => Some(Reading::ShowRange),
            Reading::ShowRange => Some(Reading::Uses),
            Reading::Uses => None,
        }
    }

    const fn replaces_a_blocked_read(reading: Reading) -> bool {
        match reading {
            Reading::Outline | Reading::ShowName | Reading::ShowPlace | Reading::ShowRange => true,
            Reading::Uses => false,
        }
    }

    fn every_reading() -> Vec<Reading> {
        let mut readings = Vec::new();
        let mut next = Some(Reading::Outline);
        while let Some(reading) = next {
            assert!(
                readings.len() < READINGS_MAX,
                "the readings run past {READINGS_MAX}"
            );
            assert!(
                !readings.contains(&reading),
                "{reading:?} follows one reading alone"
            );
            readings.push(reading);
            next = reading_after(reading);
        }
        readings
    }

    fn command_of(arguments: &[String]) -> Option<Command> {
        let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
        match parsed(&words) {
            Answer::Run { command } => Some(command),
            Answer::Display { .. } | Answer::Usage { .. } => None,
        }
    }

    fn readings_shown(shown: &[Vec<String>]) -> Vec<Reading> {
        let listed = every_reading();
        let mut readings = Vec::new();
        for arguments in shown {
            let Some(command) = command_of(arguments) else {
                continue;
            };
            let Some(reading) = reading(&command) else {
                continue;
            };
            assert!(listed.contains(&reading), "{reading:?} is a listed reading");
            readings.push(reading);
        }
        readings
    }

    fn assert_every_command_parses(source: &str, shown: &[Vec<String>]) {
        assert!(!shown.is_empty(), "{source} shows commands");
        for arguments in shown {
            let command = command_of(arguments);
            assert!(command.is_some(), "{source}: {arguments:?}");
            match command {
                Some(Command::Show { name, .. }) => {
                    assert!(excerpt::query::parse(&name).is_ok(), "{source}: {name}");
                }
                Some(Command::Uses { name, .. }) => {
                    assert!(excerpt::uses::parse(&name).is_ok(), "{source}: {name}");
                }
                Some(_) | None => {}
            }
        }
    }

    fn assert_shows_every_reading(source: &str, shown: &[Vec<String>]) {
        let readings = readings_shown(shown);
        for reading in every_reading() {
            assert!(readings.contains(&reading), "{source} shows {reading:?}");
        }
    }

    fn denials() -> Vec<(String, Vec<Vec<String>>)> {
        let readers = [
            Reader::SedRange,
            Reader::AwkRange,
            Reader::WholeFileRead,
            Reader::Head,
            Reader::Tail,
            Reader::Cat,
        ];
        let mut denials = Vec::new();
        for reader in readers {
            for path in DENIAL_PATHS {
                let denial = Denial {
                    reader,
                    path: path.to_owned(),
                };
                let message = guard_denial(&denial);
                let source = format!("the {reader:?} denial of {path}");
                denials.push((source, offered(&message)));
            }
        }
        denials
    }

    #[test]
    fn when_the_help_is_read_then_every_command_it_shows_parses() {
        let shown = offered(&display(&["--help"]));
        assert_every_command_parses("the help", &shown);
    }

    #[test]
    fn when_the_help_is_read_then_it_shows_every_reading_command() {
        let shown = offered(&display(&["--help"]));
        assert_shows_every_reading("the help", &shown);
    }

    #[test]
    fn when_the_skill_is_read_then_every_command_it_shows_parses() {
        let shown = commands(&read(SKILL));
        assert!(shown.len() >= 8, "{SKILL} shows its commands");
        assert_every_command_parses(SKILL, &shown);
    }

    #[test]
    fn when_the_readme_is_read_then_every_command_it_shows_parses() {
        let shown = commands(&read(README));
        assert!(shown.len() >= 2, "{README} shows its commands");
        assert_every_command_parses(README, &shown);
    }

    #[test]
    fn when_the_skill_is_read_then_it_shows_every_reading_command() {
        let shown = commands(&read(SKILL));
        assert_shows_every_reading(SKILL, &shown);
    }

    #[test]
    fn when_the_readme_is_read_then_it_shows_every_reading_command() {
        let shown = commands(&read(README));
        assert_shows_every_reading(README, &shown);
    }

    #[test]
    fn when_the_subagent_brief_is_rendered_then_every_command_it_shows_parses() {
        let shown = offered(&subagent_brief());
        assert_eq!(shown.len(), 5, "the subagent brief shows its commands");
        assert_every_command_parses("the subagent brief", &shown);
    }

    #[test]
    fn when_the_subagent_brief_is_rendered_then_it_shows_every_reading_command() {
        let shown = offered(&subagent_brief());
        assert_shows_every_reading("the subagent brief", &shown);
    }

    #[test]
    fn when_a_guard_denial_is_rendered_then_every_command_it_shows_parses() {
        for (source, shown) in denials() {
            assert_eq!(shown.len(), 4, "{source} shows its commands");
            assert_every_command_parses(&source, &shown);
        }
    }

    #[test]
    fn when_a_guard_denial_is_rendered_then_it_shows_every_reading_that_replaces_a_blocked_read() {
        for (source, shown) in denials() {
            let readings = readings_shown(&shown);
            for reading in every_reading() {
                if replaces_a_blocked_read(reading) {
                    assert!(readings.contains(&reading), "{source} shows {reading:?}");
                }
            }
        }
    }

    #[test]
    fn when_a_guard_denial_is_rendered_then_it_shows_no_reading_that_cannot_replace_a_blocked_read()
    {
        for (source, shown) in denials() {
            let readings = readings_shown(&shown);
            for reading in every_reading() {
                if !replaces_a_blocked_read(reading) {
                    assert!(
                        !readings.contains(&reading),
                        "{source} shows no {reading:?}"
                    );
                }
            }
        }
    }
}
