#[cfg(test)]
mod support {
    use std::path::Path;

    pub fn read(relative: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(relative);
        std::fs::read_to_string(path).unwrap()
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
    use super::support::read;
    use excerpt::guard::{Verdict, verdict};

    const SKILL: &str = "claude-code/excerpt/skills/excerpt/SKILL.md";
    const README: &str = "README.md";
    const README_VERDICTS: [(&str, &str); 5] = [
        ("cat dir.ts || echo fallback", "rewrite"),
        ("cat \"$f.ts\"", "allow"),
        ("cat a.ts \"$f\"", "deny"),
        ("cat a.ts && rm a.ts", "deny"),
        ("cat src/*.rs", "deny"),
    ];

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
}

#[cfg(test)]
mod given_the_readme_s_exit_table {
    use super::support::read;
    use std::process::Command;

    fn flowed(text: &str) -> String {
        let words: Vec<&str> = text.split_whitespace().collect();
        words.join(" ")
    }

    fn is_code(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    }

    fn help() -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .arg("--help")
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    }

    fn help_meanings() -> Vec<(String, String)> {
        let help = help();
        let (_, section) = help.split_once("Exit status:\n").unwrap();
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
