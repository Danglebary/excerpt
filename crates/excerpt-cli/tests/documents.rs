#[cfg(test)]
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

mod given_the_plugin_manifest {
    use super::support::read;

    #[test]
    fn when_read_then_its_version_is_the_crate_version() {
        let manifest: serde_json::Value =
            serde_json::from_str(&read("claude-code/excerpt/.claude-plugin/plugin.json")).unwrap();

        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    }
}

mod given_the_plugin_s_hooks {
    use super::support::read;

    #[test]
    fn when_read_then_the_guard_is_matched_on_each_tool_it_judges_by_name() {
        let hooks: serde_json::Value =
            serde_json::from_str(&read("claude-code/excerpt/hooks/hooks.json")).unwrap();

        let guarded = &hooks["hooks"]["PreToolUse"][0];
        assert_eq!(guarded["hooks"][0]["command"], "excerpt guard");
        assert_eq!(guarded["matcher"], "Bash|Monitor|Read");
    }
}

mod given_the_documents {
    use super::support::{commands, offered, read};
    use excerpt::cli::{Command, parse_arguments};
    use excerpt::guard::{Denial, Reader, Verdict, verdict};
    use excerpt::report::{HELP, guard_denial, subagent_brief};

    const SKILL: &str = "claude-code/excerpt/skills/excerpt/SKILL.md";
    const README: &str = "README.md";
    const READINGS_MAX: usize = 16;
    const DENIAL_PATHS: [&str; 2] = ["src/plan.rs", "'my plan.rs'"];
    const README_VERDICTS: [(&str, &str); 5] = [
        ("cat dir.ts || echo fallback", "rewrite"),
        ("cat \"$f.ts\"", "allow"),
        ("cat a.ts \"$f\"", "deny"),
        ("cat a.ts && rm a.ts", "deny"),
        ("cat src/*.rs", "deny"),
    ];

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
            Command::Help | Command::Version | Command::Guard | Command::Brief => None,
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

    fn readings_shown(shown: &[Vec<String>]) -> Vec<Reading> {
        let listed = every_reading();
        let mut readings = Vec::new();
        for arguments in shown {
            let Ok(command) = parse_arguments(arguments) else {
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
        let shown = offered(HELP);
        assert_every_command_parses("the help", &shown);
    }

    #[test]
    fn when_the_help_is_read_then_it_shows_every_reading_command() {
        let shown = offered(HELP);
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
    fn when_the_skill_is_read_then_every_program_it_runs_is_excerpt() {
        let text = read(SKILL);
        let mut others = Vec::new();
        for block in text.split("```bash\n").skip(1) {
            for line in block.lines().take_while(|line| *line != "```") {
                if !line.starts_with("excerpt ") {
                    others.push(line);
                }
            }
        }
        assert_eq!(others, Vec::<&str>::new());
    }

    #[test]
    fn when_the_readme_is_read_then_it_shows_every_reading_command() {
        let shown = commands(&read(README));
        assert_shows_every_reading(README, &shown);
    }

    #[test]
    fn when_the_readme_names_a_command_in_prose_then_the_guard_judges_it_as_the_readme_says() {
        let readme = read(README);

        for (command, expected) in README_VERDICTS {
            let judged = match verdict(command) {
                Verdict::Allow => "allow",
                Verdict::Rewrite(_) => "rewrite",
                Verdict::Deny(_) => "deny",
            };

            assert!(readme.contains(&format!("`{command}`")), "{command}");
            assert_eq!(judged, expected, "{command}");
        }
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
