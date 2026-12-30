use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;

use excerpt::report::{LISTED_MATCHES_MAX, OUTLINE_ITEMS_MAX, USES_LINES_MAX};
use excerpt::uses::USE_LINE_BYTES_MAX;
use support::{Scratch, bash_call, lines, read_call, run, run_in_shell, run_with_input};

#[cfg(test)]
mod support {
    use std::fmt::Write as _;
    use std::fs;
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::process::{Command, Output, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

    /// A directory of its own for one case, removed when the case ends.
    pub struct Scratch {
        pub root: PathBuf,
    }

    impl Scratch {
        pub fn new() -> Self {
            let index = NEXT_DIRECTORY.fetch_add(1, Ordering::SeqCst);
            let name = format!("excerpt-cli-{}-{index}", std::process::id());
            let root = std::env::temp_dir().join(name);
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        pub fn write(&self, name: &str, text: &str) {
            let path = self.root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    /// Runs the binary from the scratch directory: its exit code, stdout, and stderr.
    pub fn run(scratch: &Scratch, arguments: &[&str]) -> (i32, String, String) {
        let output: Output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .args(arguments)
            .current_dir(&scratch.root)
            .output()
            .unwrap();
        (
            output.status.code().unwrap(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    pub fn run_in_shell(scratch: &Scratch, command_line: &str) -> (i32, String, String) {
        let binary = PathBuf::from(env!("CARGO_BIN_EXE_excerpt"));
        let directory = binary.parent().unwrap();
        let inherited = std::env::var("PATH").unwrap();
        let search_path = format!("{}:{inherited}", directory.display());
        let output: Output = Command::new("sh")
            .arg("-c")
            .arg(command_line)
            .env("PATH", search_path)
            .current_dir(&scratch.root)
            .output()
            .unwrap();
        (
            output.status.code().unwrap(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    /// Runs the binary from the scratch directory with `input` on stdin: its exit code,
    /// stdout, and stderr.
    pub fn run_with_input(
        scratch: &Scratch,
        arguments: &[&str],
        input: &[u8],
    ) -> (i32, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .args(arguments)
            .current_dir(&scratch.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        (
            output.status.code().unwrap(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    /// The input Claude Code hands a `PreToolUse` hook for a Bash call running `command`.
    pub fn bash_call(command: &str) -> Vec<u8> {
        let input = serde_json::json!({
            "session_id": "session",
            "hook_event_name": "PreToolUse",
            "tool_name": "Bash",
            "tool_input": { "command": command, "description": "a call" },
        });
        serde_json::to_vec(&input).unwrap()
    }

    /// A file of `line_count` lines, each one item's worth of text.
    pub fn lines(line_count: usize) -> String {
        let mut text = String::new();
        for index in 0..line_count {
            writeln!(text, "const LINE_{index}: u8 = 0;").unwrap();
        }
        text
    }

    /// The input Claude Code hands a `PreToolUse` hook for a Read of `path` naming no
    /// `offset` or `limit`, made inside the subagent `agent_id` names or on the main thread.
    pub fn read_call(path: &str, agent_id: Option<&str>) -> Vec<u8> {
        let mut input = serde_json::json!({
            "session_id": "session",
            "hook_event_name": "PreToolUse",
            "tool_name": "Read",
            "tool_input": { "file_path": path },
        });
        if let Some(agent_id) = agent_id {
            input["agent_id"] = serde_json::json!(agent_id);
            input["agent_type"] = serde_json::json!("Explore");
        }
        serde_json::to_vec(&input).unwrap()
    }
}

const PLAN: &str = "\
/// A plan.
pub struct Plan;

impl Plan {
    pub fn new() -> Self {
        Self
    }
}

pub fn apply(plan: &Plan) {}
";

/// The largest file the binary reads, 2 MiB.
const FILE_BYTES_MAX: usize = 2_097_152;
const HOOK_INPUT_BYTES_MAX: usize = 4_194_304;
const FILES_MAX: usize = 20_000;
const WORKERS_MAX: usize = 16;
const ATTEMPT_INPUT_BYTES_MAX: usize = 262_144;

const EXIT_USAGE: i32 = 64;

mod given_outline {
    use super::*;

    #[test]
    fn when_run_on_a_file_then_its_items_are_printed_and_it_exits_0() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["outline", "src/plan.rs"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            "src/plan.rs\n  1-2 struct Plan\n  4-8 impl Plan\n    5-7 fn Plan::new\n  10-10 fn apply\n"
        );
    }

    #[test]
    fn when_run_on_a_directory_then_source_files_are_outlined_in_name_order() {
        let scratch = Scratch::new();
        scratch.write("src/b.rs", "fn b() {}\n");
        scratch.write("src/a.ts", "export function a() {}\n");
        scratch.write("src/notes.md", "# Notes\n");

        let (code, stdout, _) = run(&scratch, &["outline", "src"]);

        assert_eq!(code, 0);
        assert_eq!(stdout, "src/a.ts\n  1-1 function a\nsrc/b.rs\n  1-1 fn b\n");
    }

    #[test]
    fn when_run_on_a_directory_holding_a_method_missing_its_name_then_every_file_is_outlined() {
        let scratch = Scratch::new();
        scratch.write("src/a.ts", "class A {\n  () {}\n  ok() {}\n}\n");
        scratch.write("src/b.rs", "fn b() {}\n");

        let (code, stdout, stderr) = run(&scratch, &["outline", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            "src/a.ts\n  1-4 class A\n    3-3 method A.ok\n  (a syntax error at line 1; items past it may be missing)\nsrc/b.rs\n  1-1 fn b\n"
        );
    }

    #[test]
    fn when_run_on_more_files_than_workers_then_they_are_outlined_in_name_order() {
        let scratch = Scratch::new();
        let file_count = WORKERS_MAX.checked_mul(3).unwrap();
        let mut expected = String::new();
        for file in 0..file_count {
            let name = format!("src/file_{file:02}.rs");
            scratch.write(&name, &format!("fn item_{file}() {{}}\n"));
            writeln!(expected, "{name}\n  1-1 fn item_{file}").unwrap();
        }

        let (code, stdout, stderr) = run(&scratch, &["outline", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, expected);
    }

    #[test]
    fn when_run_on_a_file_an_attempt_defers_then_it_keeps_its_place_in_name_order() {
        let scratch = Scratch::new();
        scratch.write("src/a.rs", "fn a() {}\n");
        scratch.write("src/c.rs", "fn c() {}\n");
        let filler = "    // filler\n";
        let filler_count = (ATTEMPT_INPUT_BYTES_MAX / filler.len())
            .checked_add(1)
            .unwrap();
        let mut large = String::from("fn b() {\n");
        for _ in 0..filler_count {
            large.push_str(filler);
        }
        large.push_str("}\n");
        scratch.write("src/b.rs", &large);
        let last_line = filler_count.checked_add(2).unwrap();

        let (code, stdout, stderr) = run(&scratch, &["outline", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            format!("src/a.rs\n  1-1 fn a\nsrc/b.rs\n  1-{last_line} fn b\nsrc/c.rs\n  1-1 fn c\n")
        );
    }

    #[test]
    fn when_run_on_the_working_directory_then_ignored_and_hidden_files_are_skipped() {
        let scratch = Scratch::new();
        scratch.write(".gitignore", "target/\n");
        scratch.write("target/debug/build.rs", "fn generated() {}\n");
        scratch.write(".hidden/secret.rs", "fn hidden() {}\n");
        scratch.write("src/lib.rs", "fn kept() {}\n");

        let (code, stdout, _) = run(&scratch, &["outline"]);

        assert_eq!(code, 0);
        assert_eq!(stdout, "src/lib.rs\n  1-1 fn kept\n");
    }

    #[test]
    fn when_run_on_more_items_than_the_bound_then_it_stops_in_the_file_reaching_it() {
        let scratch = Scratch::new();
        let items_per_file: usize = 300;
        assert!(
            OUTLINE_ITEMS_MAX > items_per_file,
            "the first file fits the bound"
        );
        assert!(
            OUTLINE_ITEMS_MAX < items_per_file.checked_mul(2).unwrap(),
            "the second file reaches the bound"
        );
        let second_listed = OUTLINE_ITEMS_MAX.checked_sub(items_per_file).unwrap();
        let second_left_out = items_per_file.checked_sub(second_listed).unwrap();
        let mut expected = String::new();
        for (file, listed) in [("a", items_per_file), ("b", second_listed), ("c", 0)] {
            let mut text = String::new();
            for line in 1..=items_per_file {
                writeln!(text, "fn {file}_{line}() {{}}").unwrap();
            }
            scratch.write(&format!("src/{file}.rs"), &text);
            if listed > 0 {
                writeln!(expected, "src/{file}.rs").unwrap();
            }
            for line in 1..=listed {
                writeln!(expected, "  {line}-{line} fn {file}_{line}").unwrap();
            }
        }
        writeln!(expected, "  ({second_left_out} more items left out)").unwrap();
        writeln!(expected, "1 more file left out; outline a narrower path").unwrap();

        let (code, stdout, stderr) = run(&scratch, &["outline", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, expected);
    }

    #[test]
    fn when_run_on_a_file_that_is_not_utf8_then_it_is_named_as_skipped() {
        let scratch = Scratch::new();
        fs::write(scratch.root.join("binary.rs"), [0xff_u8, 0xfe, 0x00]).unwrap();

        let (code, stdout, _) = run(&scratch, &["outline", "binary.rs"]);

        assert_eq!(code, 0);
        assert_eq!(stdout, "binary.rs\n  (skipped: not UTF-8 text)\n");
    }

    #[test]
    fn when_run_on_a_file_larger_than_the_read_bound_then_it_is_named_as_skipped() {
        let scratch = Scratch::new();
        let filler = "// generated\n";
        let filler_count = (FILE_BYTES_MAX / filler.len()).checked_add(1).unwrap();
        let large = filler.repeat(filler_count);
        scratch.write("src/generated.rs", &large);
        let bytes = large.len();

        let (code, stdout, stderr) = run(&scratch, &["outline", "src/generated.rs"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            format!(
                "src/generated.rs\n  (skipped: {bytes} bytes, more than the {FILE_BYTES_MAX} excerpt reads)\n"
            )
        );
    }

    #[test]
    fn when_run_on_a_directory_and_one_beneath_it_then_each_file_is_outlined_once() {
        let scratch = Scratch::new();
        scratch.write("a.rs", "fn a() {}\n");
        scratch.write("sub/b.rs", "fn b() {}\n");

        let (code, stdout, stderr) = run(&scratch, &["outline", ".", "sub"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, "a.rs\n  1-1 fn a\nsub/b.rs\n  1-1 fn b\n");
    }

    #[test]
    fn when_run_on_a_file_and_its_directory_then_the_file_is_outlined_once_as_first_named() {
        let scratch = Scratch::new();
        scratch.write("src/a.rs", "fn a() {}\n");
        scratch.write("src/b.rs", "fn b() {}\n");

        let (code, stdout, stderr) = run(&scratch, &["outline", "src/a.rs", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, "src/a.rs\n  1-1 fn a\nsrc/b.rs\n  1-1 fn b\n");
    }

    #[test]
    fn when_run_on_a_directory_and_a_symbolic_link_to_it_then_each_file_is_outlined_once() {
        let scratch = Scratch::new();
        scratch.write("src/a.rs", "fn a() {}\n");
        std::os::unix::fs::symlink(scratch.root.join("src"), scratch.root.join("link")).unwrap();

        let (code, stdout, stderr) = run(&scratch, &["outline", "src", "link"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, "src/a.rs\n  1-1 fn a\n");
    }
}

mod given_show {
    use super::*;

    #[test]
    fn when_one_item_answers_then_it_is_printed_whole_with_numbered_lines() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "Plan::new", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            "src/plan.rs:5-7 fn Plan::new\n     5\t    pub fn new() -> Self {\n     6\t        Self\n     7\t    }\n"
        );
    }

    #[test]
    fn when_one_item_answers_under_a_directory_and_one_beneath_it_then_it_is_printed_once() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "Plan::new", ".", "src"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            "src/plan.rs:5-7 fn Plan::new\n     5\t    pub fn new() -> Self {\n     6\t        Self\n     7\t    }\n"
        );
    }

    #[test]
    fn when_several_items_answer_then_each_is_listed_on_stderr_and_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "Plan", "src"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert!(
            stderr.contains("  src/plan.rs:1-2 struct Plan\n"),
            "{stderr}"
        );
        assert!(stderr.contains("  src/plan.rs:4-8 impl Plan\n"), "{stderr}");
    }

    #[test]
    fn when_several_items_answer_under_all_then_each_is_printed() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, _) = run(&scratch, &["show", "--all", "Plan", "src"]);

        assert_eq!(code, 0);
        assert!(
            stdout.starts_with("src/plan.rs:1-2 struct Plan\n"),
            "{stdout}"
        );
        assert!(
            stdout.contains("\n\nsrc/plan.rs:4-8 impl Plan\n"),
            "{stdout}"
        );
    }

    #[test]
    fn when_no_item_answers_then_it_exits_1_naming_the_paths() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "absent", "src"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert!(
            stderr.contains("no item answers `absent` under src"),
            "{stderr}"
        );
    }

    #[test]
    fn when_items_in_more_files_than_workers_answer_then_they_are_listed_in_name_order() {
        let scratch = Scratch::new();
        let file_count = WORKERS_MAX.checked_mul(3).unwrap();
        // Each file holds the item on a line of its own, so a file listed with another
        // file's outcome shows the wrong lines.
        for file in 0..file_count {
            let text = format!("{}fn shared() {{}}\n", "\n".repeat(file));
            scratch.write(&format!("src/file_{file:02}.rs"), &text);
        }

        let (code, _, stderr) = run(&scratch, &["show", "shared", "src"]);

        assert_eq!(code, 1);
        let listed: Vec<&str> = stderr
            .lines()
            .filter(|line| line.starts_with("  src/"))
            .collect();
        let expected: Vec<String> = (0..LISTED_MATCHES_MAX)
            .map(|file| {
                let line = file.checked_add(1).unwrap();
                format!("  src/file_{file:02}.rs:{line}-{line} fn shared")
            })
            .collect();
        assert_eq!(listed, expected);
    }

    #[test]
    fn when_more_items_answer_than_are_listed_then_every_one_is_counted() {
        let scratch = Scratch::new();
        let file_count = LISTED_MATCHES_MAX.checked_add(10).unwrap();
        for file in 0..file_count {
            scratch.write(&format!("src/file_{file:02}.rs"), "fn shared() {}\n");
        }

        let (code, _, stderr) = run(&scratch, &["show", "shared", "src"]);

        assert_eq!(code, 1);
        assert!(
            stderr.starts_with(&format!("excerpt: {file_count} items answer `shared`;")),
            "{stderr}"
        );
        assert!(stderr.ends_with("\n  and 10 more\n"), "{stderr}");
    }

    #[test]
    fn when_the_item_is_too_long_to_print_then_its_members_are_offered_and_it_exits_1() {
        let scratch = Scratch::new();
        let mut text = String::from("impl Huge {\n    fn first() {}\n");
        for line in 0..1_000 {
            writeln!(text, "    // line {line}").unwrap();
        }
        text.push_str("    fn last() {}\n}\n");
        scratch.write("huge.rs", &text);

        let (code, stdout, stderr) = run(&scratch, &["show", "impl Huge", "huge.rs"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert!(stderr.contains("spans 1004 lines"), "{stderr}");
        assert!(
            stderr.contains("  huge.rs:2-2 fn Huge::first\n"),
            "{stderr}"
        );
    }
}

mod given_show_by_place {
    use super::*;

    const NEW_PRINTED: &str = "src/plan.rs:5-7 fn Plan::new\n     5\t    pub fn new() -> Self {\n     6\t        Self\n     7\t    }\n";

    #[test]
    fn when_the_line_is_in_a_method_then_the_method_is_printed() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "src/plan.rs:6"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, NEW_PRINTED);
    }

    #[test]
    fn when_the_place_carries_a_compiler_s_column_then_the_method_is_printed() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "src/plan.rs:6:9"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, NEW_PRINTED);
    }

    #[test]
    fn when_the_place_is_a_header_s_line_range_then_the_item_is_printed() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "src/plan.rs:5-7"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(stdout, NEW_PRINTED);
    }

    #[test]
    fn when_the_line_is_an_attribute_above_an_item_then_the_item_is_printed() {
        let scratch = Scratch::new();
        scratch.write("plan.rs", "#[derive(Debug)]\npub struct Plan;\n");

        let (code, stdout, stderr) = run(&scratch, &["show", "plan.rs:1"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            "plan.rs:1-2 struct Plan\n     1\t#[derive(Debug)]\n     2\tpub struct Plan;\n"
        );
    }

    #[test]
    fn when_the_line_is_in_a_one_line_impl_then_its_method_is_printed() {
        let scratch = Scratch::new();
        scratch.write("a.rs", "impl A { fn new() {} }\n");

        let (code, stdout, stderr) = run(&scratch, &["show", "a.rs:1"]);

        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            stdout,
            "a.rs:1-1 fn A::new\n     1\timpl A { fn new() {} }\n"
        );
    }

    #[test]
    fn when_the_line_is_a_use_then_no_item_holds_it_and_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("a.rs", "use std::fs;\n\nfn a() {}\n");

        let (code, stdout, stderr) = run(&scratch, &["show", "a.rs:1"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert_eq!(
            stderr,
            "excerpt: no item holds line 1 of a.rs; `excerpt outline a.rs` lists the items there\n"
        );
    }

    #[test]
    fn when_the_line_is_past_the_file_s_end_then_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "src/plan.rs:11"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert_eq!(
            stderr,
            "excerpt: line 11 is past the end of src/plan.rs, which holds 10 lines\n"
        );
    }

    #[test]
    fn when_items_side_by_side_hold_the_line_then_each_is_listed_and_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("s.rs", "struct A; struct B;\n");

        let (code, stdout, stderr) = run(&scratch, &["show", "s.rs:1"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert_eq!(
            stderr,
            "excerpt: 2 items side by side hold line 1 of s.rs; name one by its kind or a qualified name:\n  s.rs:1-1 struct A\n  s.rs:1-1 struct B\n"
        );
    }

    #[test]
    fn when_the_item_holding_the_line_is_too_long_then_its_members_are_offered_and_it_exits_1() {
        let scratch = Scratch::new();
        let mut text = String::from("impl Huge {\n    fn first() {}\n");
        text.push_str(&"\n".repeat(1_000));
        text.push_str("    fn last() {}\n}\n");
        scratch.write("huge.rs", &text);

        let (code, stdout, stderr) = run(&scratch, &["show", "huge.rs:500"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert!(stderr.contains("spans 1004 lines"), "{stderr}");
        assert!(
            stderr.contains("  huge.rs:2-2 fn Huge::first\n"),
            "{stderr}"
        );
    }

    #[test]
    fn when_the_path_is_a_directory_then_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("src/plan.rs", PLAN);

        let (code, stdout, stderr) = run(&scratch, &["show", "src:6"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert_eq!(
            stderr,
            "excerpt: a place names a line of one .rs, .ts, .mts, .cts, or .tsx file, and src is not one\n"
        );
    }

    #[test]
    fn when_the_path_is_a_file_in_another_language_then_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("tool.py", "def run(): pass\n");

        let (code, stdout, stderr) = run(&scratch, &["show", "tool.py:1"]);

        assert_eq!(code, 1);
        assert_eq!(stdout, "");
        assert_eq!(
            stderr,
            "excerpt: a place names a line of one .rs, .ts, .mts, .cts, or .tsx file, and tool.py is not one\n"
        );
    }

    #[test]
    fn when_the_path_does_not_exist_then_it_exits_3() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run(&scratch, &["show", "missing.rs:1"]);

        assert_eq!(code, 3);
        assert_eq!(stdout, "");
        assert!(stderr.contains("could not read missing.rs"), "{stderr}");
    }
}

mod given_paths_it_cannot_read {
    use super::*;
    use std::process::Command;

    use excerpt::guard::{Verdict, verdict};

    #[test]
    fn when_a_read_the_guard_replaces_fails_or_succeeds_then_its_replacement_does_the_same() {
        let scratch = Scratch::new();
        scratch.write("imports.rs", "use std::fs;\n\n\n");
        scratch.write("empty.rs", "");
        fs::write(scratch.root.join("latin.rs"), b"// \xe9\nfn a() {}\n").unwrap();
        scratch.write("large.rs", &"// x\n".repeat(500_000));
        let paths = [
            "imports.rs",
            "empty.rs",
            "latin.rs",
            "large.rs",
            "missing.rs",
        ];
        let reads = [
            ("cat", "outline ", ""),
            ("sed -n 1,5p", "show ", ":1-5"),
            ("sed -n 3,3p", "show ", ":3-3"),
            ("sed -n 900,950p", "show ", ":900-950"),
            ("head -5", "show ", ":1-5"),
            ("tail -5", "show ", ":-5"),
            ("tail -n +5", "show ", ":5-"),
        ];

        for path in paths {
            for (read, subcommand, range) in reads {
                let read = format!("{read} {path}");
                let place = format!("{path}{range}");
                let Verdict::Rewrite(rewrite) = verdict(&read) else {
                    panic!("{read} is replaced");
                };
                assert_eq!(rewrite.command, format!("excerpt {subcommand}{place}"));
                let shell_code = Command::new("sh")
                    .args(["-c", &format!("{read} > /dev/null 2>&1")])
                    .current_dir(&scratch.root)
                    .status()
                    .unwrap();

                let (code, stdout, stderr) = run(&scratch, &[subcommand.trim(), &place]);

                assert_eq!(code == 0, shell_code.success(), "{read}: {stderr}");
                assert_ne!(
                    (stdout.as_str(), stderr.as_str()),
                    ("", ""),
                    "{read}: the replacement says what it found"
                );
            }
        }
    }

    #[test]
    fn when_a_named_path_does_not_exist_then_it_exits_3() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run(&scratch, &["outline", "missing.rs"]);

        assert_eq!(code, 3);
        assert_eq!(stdout, "");
        assert!(stderr.contains("could not read missing.rs"), "{stderr}");
    }

    #[test]
    fn when_a_named_file_is_in_another_language_then_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("tool.py", "def run(): pass\n");

        let (code, _, stderr) = run(&scratch, &["show", "run", "tool.py"]);

        assert_eq!(code, 1);
        assert!(
            stderr.contains("tool.py is not a file excerpt reads"),
            "{stderr}"
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn when_a_walked_file_s_name_is_not_utf8_then_it_exits_3_beside_the_files_it_read() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt as _;

        let scratch = Scratch::new();
        scratch.write("a.rs", "fn plan() {}\n");
        let source_name = OsStr::from_bytes(b"b\xff.rs");
        let other_name = OsStr::from_bytes(b"c.rs\xff");
        for name in [source_name, other_name] {
            fs::write(scratch.root.join(name), "fn plan() {}\n").unwrap();
        }
        let commands: [&[&str]; 3] = [&["outline"], &["show", "plan"], &["uses", "plan"]];

        for arguments in commands {
            let (code, _, stderr) = run(&scratch, arguments);
            let failures: Vec<&str> = stderr
                .lines()
                .filter(|line| line.starts_with("excerpt: could not read "))
                .collect();

            assert_eq!(code, 3, "{arguments:?}: {stderr}");
            assert_eq!(failures.len(), 1, "{arguments:?}: {stderr}");
            assert!(
                failures[0].starts_with("excerpt: could not read b\u{fffd}.rs: "),
                "{arguments:?}: {stderr}"
            );
        }
    }

    #[test]
    fn when_a_directory_holds_no_source_file_then_it_exits_1() {
        let scratch = Scratch::new();
        scratch.write("docs/guide.md", "# Guide\n");

        let (code, _, stderr) = run(&scratch, &["outline", "docs"]);

        assert_eq!(code, 1);
        assert!(
            stderr.contains("no .rs, .ts, .mts, .cts, or .tsx file under docs"),
            "{stderr}"
        );
    }

    #[test]
    fn when_its_only_source_file_sits_in_a_directory_it_cannot_read_then_it_exits_3_naming_the_read_failure()
     {
        let scratch = Scratch::new();
        scratch.write("docs/guide.md", "# Guide\n");
        scratch.write("locked/x.rs", "fn plan() {}\n");
        let locked = scratch.root.join("locked");
        let commands: [&[&str]; 3] = [
            &["outline", "."],
            &["show", "plan", "."],
            &["uses", "plan", "."],
        ];
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let mut results = Vec::new();
        for arguments in commands {
            let result = run(&scratch, arguments);
            results.push((arguments, result));
        }
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        for (arguments, (code, stdout, stderr)) in results {
            assert_eq!((code, stdout.as_str()), (3, ""), "{arguments:?}: {stderr}");
            assert!(
                stderr.starts_with("excerpt: could not read "),
                "{arguments:?}: {stderr}"
            );
            assert!(stderr.contains("locked"), "{arguments:?}: {stderr}");
            assert!(
                stderr.contains("no .rs, .ts, .mts, .cts, or .tsx file under ."),
                "{arguments:?}: {stderr}"
            );
        }
    }

    #[test]
    fn when_more_source_files_than_a_call_reads_follow_a_directory_it_cannot_read_then_it_exits_3_naming_the_read_failure()
     {
        let scratch = Scratch::new();
        scratch.write("a/x.rs", "fn plan() {}\n");
        for index in 0..=FILES_MAX {
            let name = format!("b/f{index}.rs");
            scratch.write(&name, "fn plan() {}\n");
        }
        let locked = scratch.root.join("a");
        let commands: [&[&str]; 3] = [
            &["outline", "."],
            &["show", "plan", "."],
            &["uses", "plan", "."],
        ];
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let mut results = Vec::new();
        for arguments in commands {
            let result = run(&scratch, arguments);
            results.push((arguments, result));
        }
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        for (arguments, (code, stdout, stderr)) in results {
            assert_eq!((code, stdout.as_str()), (3, ""), "{arguments:?}: {stderr}");
            assert!(
                stderr.starts_with("excerpt: could not read "),
                "{arguments:?}: {stderr}"
            );
            assert!(
                stderr.contains("Permission denied"),
                "{arguments:?}: {stderr}"
            );
            assert!(
                stderr.ends_with("more than 20000 source files; name a narrower path\n"),
                "{arguments:?}: {stderr}"
            );
        }
    }
}

mod given_the_command_line {
    use super::*;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    use std::process::Command;

    const UNPRINTED: &str = "excerpt: could not print the answer: ";

    #[test]
    fn when_the_arguments_are_malformed_then_it_exits_64_pointing_at_the_help() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run(&scratch, &["find", "plan"]);

        assert_eq!(code, EXIT_USAGE);
        assert_eq!(stdout, "");
        assert!(stderr.contains("'find'"), "{stderr}");
        assert!(stderr.contains("--help"), "{stderr}");
    }

    #[test]
    fn when_a_command_is_handed_an_unknown_argument_then_it_exits_64_naming_it() {
        let scratch = Scratch::new();

        for command in ["outline", "guard"] {
            let (code, stdout, stderr) = run(&scratch, &[command, "--unknown"]);

            assert_eq!(code, EXIT_USAGE, "{command}");
            assert_eq!(stdout, "", "{command}");
            assert!(stderr.contains("'--unknown'"), "{command}: {stderr}");
        }
    }

    #[test]
    fn when_its_reader_leaves_before_the_end_then_it_exits_0_saying_nothing() {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);

        let output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .arg("--help")
            .stdout(writer)
            .output()
            .unwrap();

        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!((output.status.code(), stderr.as_str()), (Some(0), ""));
    }

    #[test]
    fn when_no_argument_is_given_then_it_exits_64_with_a_message() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run(&scratch, &[]);

        assert_eq!((code, stdout.as_str()), (EXIT_USAGE, ""));
        assert!(stderr.contains("--help"), "{stderr}");
    }

    #[test]
    fn when_an_argument_is_not_utf8_then_it_exits_64_with_a_message() {
        let output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .arg("outline")
            .arg(OsStr::from_bytes(b"\xff.rs"))
            .output()
            .unwrap();

        assert_eq!(output.status.code(), Some(EXIT_USAGE));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.stdout.len(), 0);
        assert!(stderr.contains("--help"), "{stderr}");
    }

    #[test]
    fn when_asked_for_its_help_then_it_exits_0_printing_it() {
        let scratch = Scratch::new();

        for words in [["--help"], ["-h"], ["help"]] {
            let (code, stdout, stderr) = run(&scratch, &words);

            assert_eq!((code, stderr.as_str()), (0, ""), "{words:?}");
            assert!(stdout.contains("Usage: excerpt"), "{words:?}: {stdout}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn when_its_answer_cannot_be_written_then_it_exits_3_saying_so() {
        for word in ["--help", "--version", "brief"] {
            let full = fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
                .arg(word)
                .stdout(full)
                .output()
                .unwrap();

            let stderr = String::from_utf8(output.stderr).unwrap();
            assert_eq!(output.status.code(), Some(3), "{word}");
            assert!(stderr.starts_with(UNPRINTED), "{word}: {stderr}");
        }
    }

    #[test]
    fn when_a_name_is_malformed_then_it_exits_64_naming_it() {
        let scratch = Scratch::new();

        for command in ["show", "uses"] {
            let (code, stdout, stderr) = run(&scratch, &[command, "Plan::"]);

            assert_eq!(code, EXIT_USAGE, "{command}");
            assert_eq!(stdout, "", "{command}");
            assert!(stderr.contains("`Plan::`"), "{command}: {stderr}");
        }
    }

    #[test]
    fn when_asked_for_its_version_then_it_prints_the_crate_version() {
        let scratch = Scratch::new();

        let (code, stdout, _) = run(&scratch, &["--version"]);

        assert_eq!(code, 0);
        assert_eq!(stdout, format!("excerpt {}\n", env!("CARGO_PKG_VERSION")));
    }
}

#[cfg(target_env = "musl")]
mod given_musl {
    use std::process::Command;

    use super::*;

    /// Items in the generated file: enough that its parse holds most of the process's
    /// memory.
    const ITEM_COUNT: usize = 15_000;
    /// The least share of the process's peak memory mimalloc must have committed: most of
    /// it, which holds only when the parse's allocations are mimalloc's.
    const COMMITTED_SHARE_MIN: f64 = 0.5;

    #[test]
    fn when_a_large_file_is_parsed_then_mimalloc_commits_most_of_the_memory() {
        let scratch = Scratch::new();
        let mut text = String::from("impl Items {\n");
        for index in 0..ITEM_COUNT {
            writeln!(
                text,
                "    /// Item {index}.\n    fn item_{index}() {{\n        let value = {index};\n    }}"
            )
            .unwrap();
        }
        text.push_str("}\n");
        scratch.write("items.rs", &text);

        let output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .args(["outline", "items.rs"])
            .env("MIMALLOC_SHOW_STATS", "1")
            .current_dir(&scratch.root)
            .output()
            .unwrap();

        let stderr = String::from_utf8(output.stderr).unwrap();
        let peak_rss = statistic(&stderr, "peak rss: ");
        let peak_commit = statistic(&stderr, "peak commit: ");
        assert!(peak_commit >= peak_rss * COMMITTED_SHARE_MIN, "{stderr}");
    }

    /// The size mimalloc's statistics print after `label`, such as `46.7 MiB`, in bytes.
    #[cfg(test)]
    fn statistic(stderr: &str, label: &str) -> f64 {
        let (_, after) = stderr
            .split_once(label)
            .unwrap_or_else(|| panic!("mimalloc prints `{label}`:\n{stderr}"));
        let mut words = after.split_whitespace();
        let number: f64 = words.next().unwrap().parse().unwrap();
        let unit = words.next().unwrap().trim_end_matches(',');
        let scale = match unit {
            "B" => 1.0,
            "KiB" => 1_024.0,
            "MiB" => 1_048_576.0,
            "GiB" => 1_073_741_824.0,
            other => panic!("`{other}` is a unit mimalloc prints"),
        };
        number * scale
    }
}

#[cfg(not(target_env = "musl"))]
mod given_another_c_library {
    use std::process::Command;

    use super::*;

    #[test]
    fn when_run_asking_mimalloc_for_statistics_then_none_print() {
        let scratch = Scratch::new();
        scratch.write("plan.rs", PLAN);

        let output = Command::new(env!("CARGO_BIN_EXE_excerpt"))
            .args(["outline", "plan.rs"])
            .env("MIMALLOC_SHOW_STATS", "1")
            .current_dir(&scratch.root)
            .output()
            .unwrap();

        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    }
}

mod given_guard {
    use super::*;
    use excerpt::guard::SUBAGENT_READ_LINES_MAX;

    #[test]
    fn when_the_command_prints_source_lines_then_it_exits_2_with_the_refusal_on_stderr() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run_with_input(
            &scratch,
            &["guard"],
            &bash_call("sed -n 1,40p src/plan.rs | sort"),
        );

        assert_eq!(code, 2);
        assert_eq!(stdout, "");
        assert!(
            stderr
                .starts_with("excerpt guard: blocked a `sed -n` line-range read of src/plan.rs.\n"),
            "{stderr}"
        );
    }

    #[test]
    fn when_each_source_read_has_a_replacement_then_it_exits_0_with_the_rewritten_call() {
        let scratch = Scratch::new();
        scratch.write("src/my plan.rs", PLAN);
        let command = "echo start; sed -n 9,10p 'src/my plan.rs' && echo end";

        let (code, stdout, stderr) = run_with_input(&scratch, &["guard"], &bash_call(command));

        assert_eq!((code, stderr.as_str()), (0, ""));
        let output: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        let specific = &output["hookSpecificOutput"];
        assert_eq!(specific["hookEventName"], "PreToolUse");
        assert_eq!(specific.get("permissionDecision"), None);
        assert_eq!(specific["updatedInput"]["description"], "a call");
        let context = specific["additionalContext"].as_str().unwrap();
        assert!(
            context.contains(
                "`sed -n 9,10p 'src/my plan.rs'` with `excerpt show 'src/my plan.rs:9-10'`"
            ),
            "{context}"
        );
        let rewritten = specific["updatedInput"]["command"].as_str().unwrap();
        let (code, stdout, stderr) = run_in_shell(&scratch, rewritten);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            "start\nsrc/my plan.rs:10-10 fn apply\n    10\tpub fn apply(plan: &Plan) {}\nend\n"
        );
    }

    #[test]
    fn when_the_command_reads_by_item_then_it_exits_0_printing_nothing() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run_with_input(
            &scratch,
            &["guard"],
            &bash_call("excerpt show plan src/plan.rs"),
        );

        assert_eq!((code, stdout.as_str(), stderr.as_str()), (0, "", ""));
    }

    #[test]
    fn when_the_call_is_another_tool_s_then_it_exits_0_printing_nothing() {
        let scratch = Scratch::new();
        let inputs: [&[u8]; 3] = [
            br#"{"tool_name":"Grep","tool_input":{"pattern":"plan","path":"src/plan.rs"}}"#,
            br#"{"tool_name":"Monitor","tool_input":{"command":"tail -f src/plan.rs"}}"#,
            br#"{"tool_name":"Monitor","tool_input":{"ws":{"url":"wss://a.b"}}}"#,
        ];

        for input in inputs {
            let (code, stdout, stderr) = run_with_input(&scratch, &["guard"], input);

            assert_eq!((code, stdout.as_str(), stderr.as_str()), (0, "", ""));
        }
    }

    #[test]
    fn when_a_monitor_command_prints_source_lines_then_it_exits_2_with_the_refusal() {
        let scratch = Scratch::new();
        let input = br#"{"tool_name":"Monitor","tool_input":{"command":"ls; cat src/plan.rs"}}"#;

        let (code, stdout, stderr) = run_with_input(&scratch, &["guard"], input);

        assert_eq!((code, stdout.as_str()), (2, ""));
        assert!(
            stderr.starts_with("excerpt guard: blocked a `cat` read of src/plan.rs.\n"),
            "{stderr}"
        );
    }

    #[test]
    fn when_a_subagent_reads_a_code_file_past_the_bound_whole_then_it_exits_2_with_the_refusal() {
        let scratch = Scratch::new();
        scratch.write("long.rs", &lines(SUBAGENT_READ_LINES_MAX + 1));
        let path = scratch.root.join("long.rs").to_string_lossy().into_owned();

        let (code, stdout, stderr) =
            run_with_input(&scratch, &["guard"], &read_call(&path, Some("agent")));

        assert_eq!(code, 2);
        assert_eq!(stdout, "");
        let headline = format!("excerpt guard: blocked a subagent's whole-file Read of {path}.\n");
        assert!(stderr.starts_with(&headline), "{stderr}");
    }

    #[test]
    fn when_a_whole_read_is_one_the_bound_lets_through_then_it_exits_0_printing_nothing() {
        let scratch = Scratch::new();
        scratch.write("short.rs", &lines(SUBAGENT_READ_LINES_MAX));
        scratch.write("long.rs", &lines(SUBAGENT_READ_LINES_MAX + 1));
        let short = scratch.root.join("short.rs").to_string_lossy().into_owned();
        let long = scratch.root.join("long.rs").to_string_lossy().into_owned();
        let missing = scratch
            .root
            .join("missing.rs")
            .to_string_lossy()
            .into_owned();
        let calls = [
            read_call(&short, Some("agent")),
            read_call(&long, None),
            read_call(&missing, Some("agent")),
        ];

        for call in calls {
            let (code, stdout, stderr) = run_with_input(&scratch, &["guard"], &call);

            assert_eq!(
                (code, stdout.as_str(), stderr.as_str()),
                (0, "", ""),
                "{}",
                String::from_utf8_lossy(&call)
            );
        }
    }

    #[test]
    fn when_the_input_is_malformed_then_it_exits_1_without_blocking() {
        let scratch = Scratch::new();

        let (code, _, stderr) = run_with_input(&scratch, &["guard"], b"sed -n 1,40p a.rs");

        assert_eq!(code, 1);
        assert!(
            stderr.starts_with(
                "excerpt guard: the hook input is not what Claude Code sends: it is not JSON"
            ),
            "{stderr}"
        );
    }

    #[test]
    fn when_the_input_is_past_the_read_bound_then_it_exits_1_without_blocking() {
        let scratch = Scratch::new();
        let input_bytes = HOOK_INPUT_BYTES_MAX + 1;

        let (code, _, stderr) = run_with_input(&scratch, &["guard"], &vec![b' '; input_bytes]);

        assert_eq!(code, 1);
        assert!(
            stderr.starts_with("excerpt guard: could not read the hook input"),
            "{stderr}"
        );
    }
}

mod given_brief {
    use super::*;

    #[test]
    fn when_run_then_it_prints_the_subagent_start_context_and_exits_0() {
        let scratch = Scratch::new();

        let (code, stdout, stderr) = run(&scratch, &["brief"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        let output: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(
            output["hookSpecificOutput"]["hookEventName"],
            "SubagentStart"
        );
        assert_eq!(
            output["hookSpecificOutput"]["additionalContext"],
            excerpt::report::subagent_brief()
        );
    }
}

mod given_uses {
    use super::*;

    const NO_TEXT_MATCH: &str = "(0 text matches of `plan` in comments, strings, and the like)";
    const NEXT_PAGE_PREFIX: &str = "more uses stand; the next page is: ";

    fn calls(count: usize) -> String {
        let mut text = String::from("fn run() {\n");
        for _ in 0..count {
            text.push_str("    plan();\n");
        }
        text.push_str("}\n");
        text
    }

    fn use_line_count(stdout: &str) -> usize {
        stdout.lines().filter(|line| line.contains('\t')).count()
    }

    #[test]
    fn when_a_method_uses_the_name_then_the_line_is_printed_under_the_method() {
        let scratch = Scratch::new();
        scratch.write(
            "fold.rs",
            "pub struct Fold;\n\nimpl Fold {\n    pub fn new() -> Self {\n        plan();\n        Self\n    }\n}\n",
        );

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            format!("fold.rs:4-7 fn Fold::new\n     5\t        plan();\n{NO_TEXT_MATCH}\n")
        );
    }

    #[test]
    fn when_an_impl_s_own_lines_surround_its_method_then_each_stretch_is_headed_by_its_item() {
        let scratch = Scratch::new();
        scratch.write(
            "fold.rs",
            "impl From<Plan> for Fold {\n    fn from(plan: Plan) -> Self {\n        Fold\n    }\n    delegate!(Plan);\n}\n",
        );

        let (code, stdout, stderr) = run(&scratch, &["uses", "Plan"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            "fold.rs:1-6 impl From for Fold\n     1\timpl From<Plan> for Fold {\nfold.rs:2-4 fn Fold::from\n     2\t    fn from(plan: Plan) -> Self {\nfold.rs:1-6 impl From for Fold\n     5\t    delegate!(Plan);\n(0 text matches of `Plan` in comments, strings, and the like)\n"
        );
    }

    #[test]
    fn when_an_import_names_the_name_then_the_line_is_printed_under_the_file_s_path() {
        let scratch = Scratch::new();
        scratch.write("fold.rs", "use crate::plan::Plan;\n");

        let (code, stdout, stderr) = run(&scratch, &["uses", "Plan"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            "fold.rs\n     1\tuse crate::plan::Plan;\n(0 text matches of `Plan` in comments, strings, and the like)\n"
        );
    }

    #[test]
    fn when_exactly_the_bound_of_lines_holds_uses_then_the_page_says_nothing_more_stands() {
        let scratch = Scratch::new();
        scratch.write("run.rs", &calls(USES_LINES_MAX));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(use_line_count(&stdout), USES_LINES_MAX);
        assert_eq!(stdout.lines().last(), Some(NO_TEXT_MATCH));
    }

    #[test]
    fn when_the_page_breaks_then_its_next_command_resumes_on_the_next_line_exactly() {
        let scratch = Scratch::new();
        let line_count = USES_LINES_MAX.checked_add(1).unwrap();
        scratch.write("run.rs", &calls(line_count));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan"]);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(use_line_count(&stdout), USES_LINES_MAX);
        let last = stdout.lines().last().unwrap();
        let next_command = last.strip_prefix(NEXT_PAGE_PREFIX).unwrap();
        assert_eq!(next_command, "excerpt uses plan . --after run.rs:101");

        let (code, stdout, stderr) = run_in_shell(&scratch, next_command);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            format!("run.rs:1-103 fn run\n   102\t    plan();\n{NO_TEXT_MATCH}\n")
        );
    }

    #[test]
    fn when_the_path_follows_two_hyphens_and_starts_with_one_then_the_next_command_runs_as_printed()
    {
        let scratch = Scratch::new();
        let line_count = USES_LINES_MAX.checked_add(1).unwrap();
        scratch.write("-x.rs", &calls(line_count));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan", "--", "-x.rs"]);
        assert_eq!((code, stderr.as_str()), (0, ""));
        let last = stdout.lines().last().unwrap();
        let next_command = last.strip_prefix(NEXT_PAGE_PREFIX).unwrap();

        let (code, stdout, stderr) = run_in_shell(&scratch, next_command);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            format!("-x.rs:1-103 fn run\n   102\t    plan();\n{NO_TEXT_MATCH}\n")
        );
    }

    #[test]
    fn when_one_line_is_held_by_more_items_than_the_bound_then_the_rest_are_counted_and_the_next_page_resumes_past_it()
     {
        let scratch = Scratch::new();
        let item_count = USES_LINES_MAX.checked_add(5).unwrap();
        let mut crowded = String::new();
        for index in 0..item_count {
            write!(crowded, "fn f{index}() {{ plan(); }} ").unwrap();
        }
        scratch.write("run.rs", &format!("{crowded}\nfn last() {{ plan(); }}\n"));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan"]);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(use_line_count(&stdout), USES_LINES_MAX);
        let lines: Vec<&str> = stdout.lines().collect();
        let mark_index = lines.len().checked_sub(3).unwrap();
        assert_eq!(
            lines.get(mark_index).copied(),
            Some("  (5 more items holding uses on line 1, left out at the page's bound of 100)")
        );
        let last = lines.last().unwrap();
        let next_command = last.strip_prefix(NEXT_PAGE_PREFIX).unwrap();
        assert_eq!(next_command, "excerpt uses plan . --after run.rs:1");

        let (code, stdout, stderr) = run_in_shell(&scratch, next_command);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            format!("run.rs:2-2 fn last\n     2\tfn last() {{ plan(); }}\n{NO_TEXT_MATCH}\n")
        );
    }

    #[test]
    fn when_resumed_into_a_file_walked_before_one_sorting_ahead_of_it_then_the_later_file_is_printed()
     {
        let scratch = Scratch::new();
        scratch.write("a/x.rs", "use plan;\n");
        scratch.write("a-b.rs", "use plan;\n");

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan", "--after", "a/x.rs:1"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            format!("a-b.rs\n     1\tuse plan;\n{NO_TEXT_MATCH}\n")
        );
    }

    #[test]
    fn when_a_line_runs_past_the_byte_bound_then_it_is_printed_cut_and_marked() {
        let scratch = Scratch::new();
        let line = format!("    plan(\"{}\");", "x".repeat(USE_LINE_BYTES_MAX));
        scratch.write("run.rs", &format!("fn run() {{\n{line}\n}}\n"));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        let kept = line.get(..USE_LINE_BYTES_MAX).unwrap();
        assert_eq!(
            stdout,
            format!("run.rs:1-3 fn run\n     2\t{kept} [cut at 200 bytes]\n{NO_TEXT_MATCH}\n")
        );
    }

    #[test]
    fn when_no_use_stands_then_it_exits_1_naming_the_paths_and_the_text_matches() {
        let scratch = Scratch::new();
        scratch.write("src/run.rs", "// plan the run\nfn run() {}\n");

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan", "src"]);

        assert_eq!((code, stdout.as_str()), (1, ""));
        assert_eq!(
            stderr,
            "excerpt: no use of `plan` under src; 1 text match of `plan` in comments, strings, and the like\n"
        );
    }

    #[test]
    fn when_no_use_stands_past_the_resume_point_then_it_exits_1_naming_it() {
        let scratch = Scratch::new();
        scratch.write("run.rs", &calls(1));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan", "--after", "run.rs:2"]);

        assert_eq!((code, stdout.as_str()), (1, ""));
        assert_eq!(
            stderr,
            "excerpt: no use of `plan` under . past run.rs:2; 0 text matches of `plan` in comments, strings, and the like\n"
        );
    }

    #[test]
    fn when_the_resume_file_is_not_walked_then_it_exits_1_naming_it() {
        let scratch = Scratch::new();
        scratch.write("run.rs", &calls(1));

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan", "--after", "gone.rs:2"]);

        assert_eq!((code, stdout.as_str()), (1, ""));
        assert_eq!(
            stderr,
            "excerpt: --after names gone.rs, which the walk of . does not reach; pass a path as uses printed it\n"
        );
    }

    #[test]
    fn when_resumed_into_a_directory_it_cannot_read_then_it_exits_3_naming_the_read_failure() {
        let scratch = Scratch::new();
        scratch.write("run.rs", &calls(1));
        scratch.write("locked/x.rs", &calls(1));
        let locked = scratch.root.join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let result = run(&scratch, &["uses", "plan", ".", "--after", "locked/x.rs:1"]);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let (code, stdout, stderr) = result;

        assert_eq!((code, stdout.as_str()), (3, ""));
        assert!(stderr.starts_with("excerpt: could not read "), "{stderr}");
        assert!(stderr.contains("locked"), "{stderr}");
    }

    #[test]
    fn when_a_qualified_name_is_asked_for_then_uses_through_other_paths_are_counted() {
        let scratch = Scratch::new();
        scratch.write(
            "run.rs",
            "fn run() {\n    Plan::new();\n    other.new();\n}\n",
        );

        let (code, stdout, stderr) = run(&scratch, &["uses", "Plan::new"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            "run.rs:1-4 fn run\n     2\t    Plan::new();\n(1 use of `new` not tied to `Plan::new`, and 0 text matches of `new` in comments, strings, and the like)\n"
        );
    }

    #[test]
    fn when_a_file_holds_a_syntax_error_then_its_uses_are_printed_beside_a_note_of_it() {
        let scratch = Scratch::new();
        scratch.write(
            "run.rs",
            "fn run() {\n    plan();\n}\n\nfn broken( {\n}\n\nfn after() {\n    plan();\n}\n",
        );

        let (code, stdout, stderr) = run(&scratch, &["uses", "plan"]);

        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            format!(
                "run.rs:1-3 fn run\n     2\t    plan();\nrun.rs:8-10 fn after\n     9\t    plan();\n  (a syntax error at line 5; uses past it may be misread)\n{NO_TEXT_MATCH}\n"
            )
        );
    }
}
