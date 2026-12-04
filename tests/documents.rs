#[cfg(test)]
mod support {
    use std::path::Path;

    pub fn read(relative: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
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

    const PLACE_PLACEHOLDERS: [(&str, &str); 4] = [
        ("LINE", "12"),
        ("COLUMN", "5"),
        ("FIRST", "12"),
        ("LAST", "14"),
    ];

    pub fn offered(text: &str) -> Vec<Vec<String>> {
        let mut offered = Vec::new();
        for line in text.lines() {
            let Some(arguments) = line.strip_prefix("  excerpt ") else {
                continue;
            };
            let mut filled = arguments.replace(['[', ']'], "").replace("...", "");
            for (placeholder, place) in PLACE_PLACEHOLDERS {
                filled = filled.replace(placeholder, place);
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

mod given_the_plugin_manifest {
    use super::support::read;

    #[test]
    fn when_read_then_its_version_is_the_crate_version() {
        let manifest: serde_json::Value =
            serde_json::from_str(&read("claude-code/excerpt/.claude-plugin/plugin.json")).unwrap();

        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    }
}

mod given_the_documents {
    use super::support::{commands, offered, read};
    use excerpt::cli::{Command, parse_arguments};
    use excerpt::guard::{Denial, Reader};
    use excerpt::report::{HELP, guard_denial, subagent_brief};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Reading {
        Outline,
        ShowName,
        ShowPlace,
        Uses,
    }

    const fn reading(command: &Command) -> Option<Reading> {
        match command {
            Command::Outline { .. } => Some(Reading::Outline),
            Command::Show { .. } => Some(Reading::ShowName),
            Command::ShowPlace(_) => Some(Reading::ShowPlace),
            Command::Uses { .. } => Some(Reading::Uses),
            Command::Help | Command::Version | Command::Guard | Command::Brief => None,
        }
    }

    fn readings_shown(shown: &[Vec<String>]) -> Vec<Reading> {
        let mut readings = Vec::new();
        for arguments in shown {
            if let Ok(command) = parse_arguments(arguments) {
                readings.extend(reading(&command));
            }
        }
        readings
    }

    fn every_reading() -> Vec<Reading> {
        let forms = offered(HELP);
        assert_every_command_parses("the help", &forms, 1);
        let mut readings = readings_shown(&forms);
        readings.dedup();
        assert!(!readings.is_empty(), "the help lists reading commands");
        readings
    }

    fn assert_every_command_parses(source: &str, shown: &[Vec<String>], at_least: usize) {
        assert!(shown.len() >= at_least, "{source} shows its commands");
        for arguments in shown {
            let parsed = parse_arguments(arguments);
            assert!(parsed.is_ok(), "{source}: {arguments:?}");
            match parsed {
                Ok(Command::Show { name, .. }) => {
                    assert!(excerpt::query::parse(&name).is_ok(), "{source}: {name}");
                }
                Ok(Command::Uses { name, .. }) => {
                    assert!(excerpt::uses::parse(&name).is_ok(), "{source}: {name}");
                }
                Ok(_) | Err(_) => {}
            }
        }
    }

    fn assert_shows_readings(source: &str, shown: &[Vec<String>], expected: &[Reading]) {
        let readings = readings_shown(shown);
        for reading in expected {
            assert!(readings.contains(reading), "{source} shows {reading:?}");
        }
    }

    #[test]
    fn when_the_skill_is_read_then_every_command_it_shows_parses() {
        let relative = "claude-code/excerpt/skills/excerpt/SKILL.md";
        let shown = commands(&read(relative));
        assert_every_command_parses(relative, &shown, 8);
    }

    #[test]
    fn when_the_readme_is_read_then_every_command_it_shows_parses() {
        let relative = "README.md";
        let shown = commands(&read(relative));
        assert_every_command_parses(relative, &shown, 2);
    }

    #[test]
    fn when_the_skill_is_read_then_it_shows_every_reading_command() {
        let relative = "claude-code/excerpt/skills/excerpt/SKILL.md";
        let shown = commands(&read(relative));
        assert_shows_readings(relative, &shown, &every_reading());
    }

    #[test]
    fn when_the_readme_is_read_then_it_shows_every_reading_command() {
        let relative = "README.md";
        let shown = commands(&read(relative));
        assert_shows_readings(relative, &shown, &every_reading());
    }

    #[test]
    fn when_the_subagent_brief_is_rendered_then_every_command_it_shows_parses() {
        let shown = offered(&subagent_brief());
        assert_every_command_parses("the subagent brief", &shown, 4);
    }

    #[test]
    fn when_the_subagent_brief_is_rendered_then_it_shows_every_reading_command() {
        let shown = offered(&subagent_brief());
        assert_shows_readings("the subagent brief", &shown, &every_reading());
    }

    fn denials() -> Vec<(Reader, Vec<Vec<String>>)> {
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
            let denial = Denial {
                reader,
                path: "'my plan.rs'".to_owned(),
            };
            let message = guard_denial(&denial);
            denials.push((reader, offered(&message)));
        }
        denials
    }

    #[test]
    fn when_a_guard_denial_is_rendered_then_every_command_it_shows_parses() {
        for (reader, shown) in denials() {
            assert_every_command_parses(&format!("the {reader:?} denial"), &shown, 3);
        }
    }

    #[test]
    fn when_a_guard_denial_is_rendered_then_it_shows_every_reading_command_but_uses() {
        let mut expected = every_reading();
        expected.retain(|reading| *reading != Reading::Uses);
        for (reader, shown) in denials() {
            assert_shows_readings(&format!("the {reader:?} denial"), &shown, &expected);
        }
    }

    #[test]
    fn when_a_guard_denial_is_rendered_then_it_shows_no_uses() {
        for (reader, shown) in denials() {
            let readings = readings_shown(&shown);
            assert!(!readings.contains(&Reading::Uses), "the {reader:?} denial");
        }
    }
}

#[cfg(test)]
mod given_the_readme_s_exit_table {
    use super::support::read;
    use excerpt::report::HELP;

    fn flowed(text: &str) -> String {
        let words: Vec<&str> = text.split_whitespace().collect();
        words.join(" ")
    }

    fn is_code(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    }

    fn help_meanings() -> Vec<(String, String)> {
        let (_, section) = HELP.split_once("Exit status:\n").unwrap();
        let mut meanings: Vec<(String, String)> = Vec::new();
        for line in section.lines() {
            if !line.starts_with(' ') {
                break;
            }
            let trimmed = line.trim_start();
            match trimmed.split_once("  ") {
                Some((code, meaning)) if is_code(code) => {
                    meanings.push((code.to_owned(), meaning.to_owned()));
                }
                Some(_) | None => {
                    let (_, meaning) = meanings.last_mut().unwrap();
                    meaning.push(' ');
                    meaning.push_str(trimmed);
                }
            }
        }
        meanings
            .into_iter()
            .map(|(code, meaning)| (code, flowed(&meaning)))
            .collect()
    }

    fn readme_meanings() -> Vec<(String, String)> {
        let readme = read("README.md");
        let (_, section) = readme.split_once("## Exit status\n").unwrap();
        let mut meanings = Vec::new();
        for line in section.lines() {
            let Some(cells) = line
                .strip_prefix("| ")
                .and_then(|row| row.strip_suffix(" |"))
            else {
                continue;
            };
            let Some((code, meaning)) = cells.split_once(" | ") else {
                continue;
            };
            if is_code(code) {
                meanings.push((code.to_owned(), flowed(meaning)));
            }
        }
        meanings
    }

    #[test]
    fn when_read_then_each_code_means_what_the_help_says() {
        let help = help_meanings();
        assert_eq!(help.len(), 4);
        assert_eq!(readme_meanings(), help);
    }
}
