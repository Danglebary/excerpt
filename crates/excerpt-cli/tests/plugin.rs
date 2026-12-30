#[cfg(test)]
mod support {
    use std::env;
    use std::ffi::OsStr;
    use std::fs::{self, Permissions};
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use serde_json::{Value, json};

    const CHECK_SECONDS_MAX: u64 = 10;
    pub const ANY_MATCHER: &str = "any matcher";
    const HOOKS: &str = "claude-code/excerpt/hooks/hooks.json";
    static DIRECTORIES: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug)]
    pub enum Binary {
        Answering(&'static str),
        Failing,
        Missing,
    }

    #[derive(Debug)]
    pub struct Pair {
        pub plugin: &'static str,
        pub binary: Binary,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub struct Run {
        pub code: i32,
        pub stdout: String,
        pub stderr: String,
    }

    impl Run {
        pub const fn silent() -> Self {
            Self {
                code: 0,
                stdout: String::new(),
                stderr: String::new(),
            }
        }
    }

    pub struct Directory {
        pub root: PathBuf,
    }

    impl Directory {
        pub fn new(name: &str) -> Self {
            let count = DIRECTORIES.fetch_add(1, Ordering::Relaxed);
            let unique = format!("excerpt-{name}-{}-{count}", std::process::id());
            let root = std::env::temp_dir().join(unique);
            if root.exists() {
                fs::remove_dir_all(&root).unwrap();
            }
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let file = self.root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, text).unwrap();
            file
        }

        fn write_stand_in(&self, script: &str) -> PathBuf {
            let stand_in = self.write("bin/excerpt", script);
            fs::set_permissions(&stand_in, Permissions::from_mode(0o755)).unwrap();
            stand_in.parent().unwrap().to_path_buf()
        }

        pub fn check(&self, pair: &Pair) -> Run {
            let manifest = json!({ "name": "excerpt", "version": pair.plugin });
            let text = serde_json::to_string_pretty(&manifest).unwrap();
            self.write(".claude-plugin/plugin.json", &text);
            let search_path = match pair.binary {
                Binary::Answering(version) => {
                    let script = format!("#!/bin/sh\necho 'excerpt {version}'\n");
                    self.write_stand_in(&script)
                }
                Binary::Failing => self.write_stand_in("#!/bin/sh\nexit 101\n"),
                Binary::Missing => PathBuf::new(),
            };
            check_binary(&self.root, search_path.as_os_str())
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            if !thread::panicking() {
                fs::remove_dir_all(&self.root).unwrap();
            }
        }
    }

    pub fn in_repository(relative: &str) -> PathBuf {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        root.join(relative)
    }

    pub fn read(relative: &str) -> String {
        let path = in_repository(relative);
        fs::read_to_string(path).unwrap()
    }

    pub fn json(relative: &str) -> Value {
        let text = read(relative);
        serde_json::from_str(&text).unwrap()
    }

    pub fn hooks() -> Vec<Value> {
        let settings = json(HOOKS);
        let events = settings["hooks"].as_object().unwrap();
        let mut hooks = Vec::new();
        for groups in events.values() {
            for group in groups.as_array().unwrap() {
                for hook in group["hooks"].as_array().unwrap() {
                    hooks.push(hook.clone());
                }
            }
        }
        assert_ne!(hooks, Vec::<Value>::new());
        hooks
    }

    pub fn hooks_of(event: &str, matcher: &str) -> Vec<Value> {
        let settings = json(HOOKS);
        let mut hooks = Vec::new();
        let Some(groups) = settings["hooks"][event].as_array() else {
            return hooks;
        };
        for group in groups {
            if matcher == ANY_MATCHER || group["matcher"] == matcher {
                hooks.extend_from_slice(group["hooks"].as_array().unwrap());
            }
        }
        hooks
    }

    pub fn built_binary_folder() -> &'static Path {
        let binary = Path::new(env!("CARGO_BIN_EXE_excerpt"));
        binary.parent().unwrap()
    }

    pub fn run_hook(hook: &Value, input: &str) -> Run {
        let inherited = env::var_os("PATH").unwrap();
        let mut folders = vec![built_binary_folder().to_path_buf()];
        folders.extend(env::split_paths(&inherited));
        let search_path = env::join_paths(folders).unwrap();
        let directory = Directory::new("hooks");
        let root = &directory.root;
        let placeholders = [
            ("CLAUDE_PLUGIN_ROOT", in_repository("claude-code/excerpt")),
            ("CLAUDE_PLUGIN_DATA", root.clone()),
            ("CLAUDE_PROJECT_DIR", root.clone()),
        ];
        let mut command = command_of(hook, &placeholders);
        command
            .current_dir(root)
            .envs(placeholders.clone())
            .env("HOME", root)
            .env("PATH", &search_path);
        let feed = Feed {
            input,
            seconds_max: hook["timeout"].as_u64().unwrap(),
        };
        run_fed(&mut command, &feed)
    }

    fn command_of(hook: &Value, placeholders: &[(&str, PathBuf)]) -> Command {
        let text = hook["command"].as_str().unwrap();
        let Some(arguments) = hook.get("args") else {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", text]);
            return command;
        };
        let mut command = Command::new(filled(text, placeholders));
        for argument in arguments.as_array().unwrap() {
            let text = argument.as_str().unwrap();
            command.arg(filled(text, placeholders));
        }
        command
    }

    fn filled(text: &str, placeholders: &[(&str, PathBuf)]) -> String {
        let mut filled = text.to_owned();
        for (name, path) in placeholders {
            let placeholder = format!("${{{name}}}");
            filled = filled.replace(&placeholder, path.to_str().unwrap());
        }
        filled
    }

    struct Feed<'input> {
        input: &'input str,
        seconds_max: u64,
    }

    fn run_fed(command: &mut Command, feed: &Feed) -> Run {
        let seconds_max = feed.seconds_max;
        let mut child = command
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("{error}: {command:?}"));
        let group = child.id();
        let mut stdin = child.stdin.take().unwrap();
        let input = feed.input.to_owned();
        thread::spawn(move || {
            if let Err(error) = stdin.write_all(input.as_bytes()) {
                assert_eq!(error.kind(), ErrorKind::BrokenPipe);
            }
        });
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || sender.send(child.wait_with_output()));
        let limit = Duration::from_secs(seconds_max);
        let Ok(finished) = receiver.recv_timeout(limit) else {
            let kill = format!("kill -s KILL -- -{group}");
            Command::new("/bin/sh")
                .args(["-c", &kill])
                .status()
                .unwrap();
            panic!("still running after {seconds_max} seconds: {command:?}");
        };
        let output = finished.unwrap();
        let Some(code) = output.status.code() else {
            panic!("ended by a signal: {command:?}");
        };
        Run {
            code,
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    pub fn check_binary(plugin: &Path, search_path: &OsStr) -> Run {
        let script = in_repository("claude-code/excerpt/hooks/check-binary.sh");
        let mut command = Command::new("/bin/sh");
        command
            .arg(script)
            .env("CLAUDE_PLUGIN_ROOT", plugin)
            .env("PATH", search_path);
        let feed = Feed {
            input: "{}",
            seconds_max: CHECK_SECONDS_MAX,
        };
        run_fed(&mut command, &feed)
    }
}

mod given_the_plugin_manifest {
    use super::support::json;

    const MANIFEST: &str = "claude-code/excerpt/.claude-plugin/plugin.json";

    #[test]
    fn when_read_then_its_version_is_the_package_version() {
        let manifest = json(MANIFEST);

        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn when_read_then_its_description_is_the_package_description() {
        let manifest = json(MANIFEST);

        assert_eq!(manifest["description"], env!("CARGO_PKG_DESCRIPTION"));
    }
}

mod given_the_readme {
    use super::support::read;

    #[test]
    fn when_read_then_the_first_line_under_its_title_is_the_package_description() {
        let readme = read("README.md");

        let mut lines = readme.lines().filter(|line| !line.is_empty());
        let title = lines.next().unwrap();
        let under_title = lines.next().unwrap();
        assert!(title.starts_with("# "));
        assert_eq!(under_title, env!("CARGO_PKG_DESCRIPTION"));
    }
}

mod given_the_hooks_of_the_plugin {
    use serde_json::json;

    use super::support::{ANY_MATCHER, hooks, hooks_of, run_hook};

    const CODE_BLOCKED: i32 = 2;
    const CODE_USAGE: i32 = 64;
    const CODE_PANICKED: i32 = 101;
    const CODE_NOT_STARTED_OR_KILLED_MIN: i32 = 126;

    #[test]
    fn when_read_then_each_has_a_timeout() {
        for hook in hooks() {
            assert!(hook["timeout"].is_u64(), "{hook}");
        }
    }

    #[test]
    fn when_read_then_the_binary_is_checked_as_a_session_starts_or_resumes() {
        let check = json!({
            "type": "command",
            "command": "sh \"${CLAUDE_PLUGIN_ROOT}/hooks/check-binary.sh\"",
            "timeout": 10,
        });

        let hooks = hooks_of("SessionStart", "startup|resume");

        assert!(hooks.contains(&check), "{hooks:?}");
    }

    #[test]
    fn when_read_then_each_command_before_a_call_says_what_its_failure_does_to_the_call() {
        for hook in hooks_of("PreToolUse", ANY_MATCHER) {
            if hook["type"] == "command" {
                assert!(hook["onFailure"].is_string(), "{hook}");
            }
        }
    }

    #[test]
    fn when_each_command_is_run_then_it_ends_in_time_without_a_crash_a_block_or_a_usage_mistake() {
        for hook in hooks() {
            if hook["type"] != "command" {
                continue;
            }

            let run = run_hook(&hook, "{}");

            assert_ne!(run.code, CODE_BLOCKED, "{hook} {run:?}");
            assert_ne!(run.code, CODE_USAGE, "{hook} {run:?}");
            assert_ne!(run.code, CODE_PANICKED, "{hook} {run:?}");
            assert!(run.code < CODE_NOT_STARTED_OR_KILLED_MIN, "{hook} {run:?}");
        }
    }
}

mod given_a_bash_call_that_pipes_the_lines_of_a_source_file {
    use serde_json::json;

    use super::support::{hooks_of, run_hook};

    #[test]
    fn when_the_hook_before_the_call_is_run_then_it_blocks_the_call_and_says_why() {
        let command = "sed -n 1,40p src/plan.rs | sort";
        let call = json!({ "tool_name": "Bash", "tool_input": { "command": command } });
        let input = call.to_string();
        let hooks = hooks_of("PreToolUse", "Bash|Monitor|Read");
        assert_eq!(hooks.len(), 1);

        for hook in hooks {
            let run = run_hook(&hook, &input);

            assert_eq!((run.code, run.stdout.as_str()), (2, ""), "{run:?}");
            assert!(run.stderr.contains("src/plan.rs"), "{run:?}");
        }
    }
}

mod given_a_subagent_start_with_more_input_than_a_pipe_holds {
    use excerpt::report::subagent_brief;
    use serde_json::{Value, json};

    use super::support::{ANY_MATCHER, hooks_of, run_hook};

    const PROMPT_BYTES: usize = 1 << 20;

    #[test]
    fn when_the_hook_is_run_then_it_prints_the_briefing() {
        let prompt = "a".repeat(PROMPT_BYTES);
        let start = json!({ "hook_event_name": "SubagentStart", "prompt": prompt });
        let input = start.to_string();
        let hooks = hooks_of("SubagentStart", ANY_MATCHER);
        assert_eq!(hooks.len(), 1);

        for hook in hooks {
            let run = run_hook(&hook, &input);

            assert_eq!((run.code, run.stderr.as_str()), (0, ""), "{run:?}");
            let answer: Value = serde_json::from_str(&run.stdout).unwrap();
            let context = &answer["hookSpecificOutput"]["additionalContext"];
            assert_eq!(*context, subagent_brief());
        }
    }
}

mod given_the_plugin_and_the_binary_built_beside_it {
    use super::support::{Run, built_binary_folder, check_binary, in_repository};

    #[test]
    fn when_the_binary_is_checked_then_nothing_is_printed() {
        let plugin = in_repository("claude-code/excerpt");

        let run = check_binary(&plugin, built_binary_folder().as_os_str());

        assert_eq!(run, Run::silent());
    }
}

mod given_a_binary_as_new_as_the_plugin_or_newer {
    use super::support::{Binary, Directory, Pair, Run};

    #[test]
    fn when_the_binary_is_checked_then_nothing_is_printed() {
        let directory = Directory::new("new-enough");
        let pairs = [
            Pair {
                plugin: "1.2.3",
                binary: Binary::Answering("1.2.3"),
            },
            Pair {
                plugin: "1.2.3",
                binary: Binary::Answering("2.0.0"),
            },
            Pair {
                plugin: "0.9.0",
                binary: Binary::Answering("0.10.0"),
            },
        ];

        for pair in pairs {
            let run = directory.check(&pair);

            assert_eq!(run, Run::silent(), "{pair:?}");
        }
    }
}

mod given_a_binary_that_is_older_than_the_plugin_or_gives_no_version {
    use serde_json::Value;

    use super::support::{Binary, Directory, Pair};

    #[test]
    fn when_the_binary_is_checked_then_the_user_is_told_the_version_needed() {
        let directory = Directory::new("too-old");
        let pairs = [
            Pair {
                plugin: "2.0.0",
                binary: Binary::Answering("1.2.3"),
            },
            Pair {
                plugin: "0.10.0",
                binary: Binary::Answering("0.9.0"),
            },
            Pair {
                plugin: "1.2.3",
                binary: Binary::Answering("1.2.2"),
            },
            Pair {
                plugin: "1.2.3",
                binary: Binary::Answering("2.0.0.0"),
            },
            Pair {
                plugin: "1.2.3",
                binary: Binary::Failing,
            },
            Pair {
                plugin: "1.2.3",
                binary: Binary::Missing,
            },
        ];

        for pair in pairs {
            let run = directory.check(&pair);

            assert_ne!(run.stdout, "", "{pair:?}");
            let answer: Value = serde_json::from_str(&run.stdout).unwrap();
            let message = answer["systemMessage"].as_str().unwrap();
            let needed = format!("excerpt {} or newer", pair.plugin);
            assert!(message.contains(&needed), "{pair:?} {message}");
            assert_eq!((run.code, run.stderr.as_str()), (0, ""), "{pair:?}");
        }
    }
}
