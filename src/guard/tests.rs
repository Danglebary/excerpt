//! The hook's verdict over commands shaped like the ones agents ran: each row is one Bash
//! command and the verdict it must get. The denied rows print lines of a source file the
//! way the transcripts show agents reading code, in a form no excerpt command stands in
//! for exactly; `rewrite`'s tests hold the reads that are replaced. The allowed rows read
//! standard input or another kind of file, print by pattern, write rather than print, or
//! only mention a reader in text, and the verdict must never touch them.

use super::*;

/// A denial of `reader` naming `path` as the command wrote it.
fn denied(reader: Reader, path: &str) -> Verdict {
    Verdict::Deny(Denial {
        reader,
        path: path.to_owned(),
    })
}

/// A Read call naming `path`, over `span`, made by `caller`.
fn read_call(path: &str, span: ReadSpan, caller: Caller) -> ReadCall {
    ReadCall {
        path: path.to_owned(),
        span,
        caller,
    }
}

/// Holds each command to its verdict, naming the command that broke.
fn assert_rows(rows: &[(&str, Verdict)]) {
    for (command, expected) in rows {
        assert_eq!(&verdict(command), expected, "{command}");
    }
}

/// Holds each command to being let through.
fn assert_allowed(commands: &[&str]) {
    for command in commands {
        assert_eq!(verdict(command), Verdict::Allow, "{command}");
    }
}

mod given_a_sed_line_range_read {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_denied_naming_the_file() {
        assert_rows(&[
            ("sed -n 1,5p a.txt b.rs", denied(Reader::SedRange, "b.rs")),
            (
                "sed -n '1,5p;9p' src/plan.rs",
                denied(Reader::SedRange, "src/plan.rs"),
            ),
            (
                "sed -n '1,5p;9p' 'my file.rs'",
                denied(Reader::SedRange, "'my file.rs'"),
            ),
            (
                "/usr/bin/sed -n 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("gsed -n '1,5p;9p' a.rs", denied(Reader::SedRange, "a.rs")),
            ("sed -n 1,5p src/*.rs", denied(Reader::SedRange, "src/*.rs")),
        ]);
    }

    #[test]
    fn when_judged_spelling_its_flags_another_way_then_it_is_denied() {
        assert_rows(&[
            (
                "sed -n -e 1,5p -e 9p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("sed -ne 1,5p a.rs", denied(Reader::SedRange, "a.rs")),
            ("sed -En 1,5p a.rs", denied(Reader::SedRange, "a.rs")),
            ("sed --quiet -e 1,5p a.rs", denied(Reader::SedRange, "a.rs")),
            (
                "sed --silent -e 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n --expression=1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("sed -n 1,5p -- a.rs", denied(Reader::SedRange, "a.rs")),
        ]);
    }

    #[test]
    fn when_judged_printing_a_range_a_pattern_bounds_then_it_is_denied() {
        assert_rows(&[
            (
                "sed -n '/fn plan/,/^}/p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n '/^struct Cursor/,/^}/p' src/main.rs",
                denied(Reader::SedRange, "src/main.rs"),
            ),
            (
                "sed -n '/match shape.kind {/,/^        }$/p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n '/let total/,+2p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            (
                "sed -n '/fn plan/,$p' a.ts",
                denied(Reader::SedRange, "a.ts"),
            ),
            ("sed -n '10,/^}/p' a.rs", denied(Reader::SedRange, "a.rs")),
            (
                "sed -n '/a,b/,/c\\/d/p' a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
        ]);
    }

    #[test]
    fn when_judged_reading_a_source_file_through_a_redirect_then_it_is_denied() {
        assert_rows(&[("sed -n 1,5p < a.rs", denied(Reader::SedRange, "a.rs"))]);
    }

    #[test]
    fn when_judged_reading_no_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "rg -n plan src | sed -n 1,40p",
            "git show HEAD:src/plan.rs | sed -n 1,40p",
            "sed -n 1,5p Cargo.toml",
            "sed -n 1,5p \"$F\"",
            "sed -n 1,5p $file",
            "sed -n 1,5p",
        ]);
    }

    #[test]
    fn when_judged_printing_other_than_a_line_range_then_it_is_allowed() {
        assert_allowed(&[
            "sed -n '/^use /p' a.rs",
            "sed -n '/fn plan/p' a.rs",
            "sed -n '/unterminated,5p' a.rs",
            "sed -n '/fn plan/,p' a.rs",
            "sed -n p a.rs",
            "sed 's/a/b/' a.rs",
            "sed '1,5p' a.rs",
            "sed -i 's/a/b/' a.rs",
            "sed -n -i 1,5p a.rs",
            "sed -n -f lines.sed a.rs",
            "sed -n \"$range\" a.rs",
        ]);
    }

    #[test]
    fn when_judged_writing_its_output_to_a_file_then_it_is_allowed() {
        assert_allowed(&[
            "sed -n 1,40p a.rs > slice.rs",
            "sed -n 1,40p a.rs >> slice.rs",
            "sed -n 1,40p a.rs 1> slice.rs",
            "sed -n 1,40p a.rs &> slice.rs",
        ]);
    }
}

mod given_an_awk_line_number_read {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_denied_naming_the_file() {
        assert_rows(&[
            (
                "awk 'NR>=30 && NR<=42' src/plan/tests.rs | head",
                denied(Reader::AwkRange, "src/plan/tests.rs"),
            ),
            (
                "awk 'NR < 5 || NR > 90' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            (
                "awk 'NR>=10 || NR==5 {print NR\": \"$0}' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            (
                "awk 'NR>=5 { print; exit }' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            (
                "awk 'NR!=9 {print $0}' a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            ("gawk 'NR!=20' a.rs", denied(Reader::AwkRange, "a.rs")),
            ("awk -F: 'NR<=20' a.rs", denied(Reader::AwkRange, "a.rs")),
            (
                "awk -v total=0 'NR<=20' n=1 a.rs",
                denied(Reader::AwkRange, "a.rs"),
            ),
            ("awk -- 'NR<=20' a.rs", denied(Reader::AwkRange, "a.rs")),
        ]);
    }

    #[test]
    fn when_judged_reading_a_source_file_through_a_redirect_then_it_is_denied() {
        assert_rows(&[("awk 'NR<=20' < a.rs", denied(Reader::AwkRange, "a.rs"))]);
    }

    #[test]
    fn when_judged_reading_no_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "cargo test 2>&1 | awk 'NR<=20'",
            "awk 'NR<=20' Cargo.toml",
            "awk 'NR<=20' \"$F\"",
            "awk 'NR<=20'",
        ]);
    }

    #[test]
    fn when_judged_selecting_other_than_by_line_number_then_it_is_allowed() {
        assert_allowed(&[
            "awk '/fn plan/' a.rs",
            "awk '{print $1}' a.rs",
            "awk 'NR<=n' a.rs",
            "awk 'NR>=10 {sum += $1} END {print sum}' a.rs",
            "awk 'NR<=20 {print $2}' a.rs",
            "awk 'NR<=20 {print NR}' a.rs",
            "awk 'NR<=20 {}' a.rs",
            "awk '{sub(/pub /, \"pub(crate) \"); print}' a.rs",
            "awk -f lines.awk a.rs",
            "awk \"$program\" a.rs",
        ]);
    }

    #[test]
    fn when_judged_writing_its_output_to_a_file_then_it_is_allowed() {
        assert_allowed(&["awk 'NR<63' a.rs > head.rs", "awk 'NR<=20' a.rs >> part.rs"]);
    }
}

mod given_head_tail_or_cat {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_denied_as_that_reader() {
        assert_rows(&[
            (
                "head -40 src/main.rs | sort",
                denied(Reader::Head, "src/main.rs"),
            ),
            ("head -c 100 a.ts", denied(Reader::Head, "a.ts")),
            (
                "tail -n 20 src/lib.rs | sort",
                denied(Reader::Tail, "src/lib.rs"),
            ),
            ("tail -c 100 a.rs", denied(Reader::Tail, "a.rs")),
            ("cat a.rs b.rs | sort", denied(Reader::Cat, "a.rs")),
            ("cat README.md src/*.rs", denied(Reader::Cat, "src/*.rs")),
            ("cat < a.rs", denied(Reader::Cat, "a.rs")),
            (
                "cat src/'plan'.rs | sort",
                denied(Reader::Cat, "src/'plan'.rs"),
            ),
        ]);
    }

    #[test]
    fn when_judged_following_a_file_then_it_is_allowed() {
        assert_allowed(&[
            "tail -f a.rs",
            "tail -F a.rs",
            "tail -fn 20 a.rs",
            "tail --follow=name a.rs",
        ]);
    }

    #[test]
    fn when_judged_reading_no_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "head -5 README.md",
            "cat flake.nix Cargo.toml",
            "cargo test 2>&1 | tail -20",
            "cat",
            "cat -",
            "cat \"$S/plan.rs\"",
            "cat $k/mod.rs",
            "cat ${k}/mod.rs",
            "tail -5 $b/$k/events/mod.rs",
        ]);
    }

    #[test]
    fn when_judged_writing_its_output_to_a_file_then_it_is_allowed() {
        assert_allowed(&[
            "cat a.rs > b.rs",
            "cat a.rs >> b.rs",
            "cat a.rs > /dev/null",
            "{ head -n 3 $f; cat parts.rs; tail -n +9 $f; } > $f.new",
            "for f in a; do cat a.rs; done > out",
            "cat a.rs | sort > out",
            "{ a && cat b.rs; } > out",
            "b && cat a.rs > out",
            "cat > a.rs <<'EOF'\nfn main() {}\nEOF",
            "cat >> a.rs <<'EOF'\nfn main() {}\nEOF",
        ]);
    }
}

mod given_a_reader_inside_a_larger_command {
    use super::*;

    #[test]
    fn when_judged_then_it_is_denied_wherever_it_stands() {
        assert_rows(&[
            (
                "cd ~/projects/excerpt && sed -n 1,5p src/main.rs | head -3",
                denied(Reader::SedRange, "src/main.rs"),
            ),
            (
                "for f in x; do head -3 a.rs; done | sort",
                denied(Reader::Head, "a.rs"),
            ),
            (
                "case x in x) cat a.ts 2>/dev/null;; esac",
                denied(Reader::Cat, "a.ts"),
            ),
            ("echo $(cat a.rs)", denied(Reader::Cat, "a.rs")),
            ("cat <<EOF\n$(head a.rs)\nEOF", denied(Reader::Head, "a.rs")),
            ("cat a.rs | sort && b > out", denied(Reader::Cat, "a.rs")),
        ]);
    }

    #[test]
    fn when_only_a_later_read_has_no_replacement_then_the_first_read_is_named() {
        assert_rows(&[(
            "cat a.ts; sed -n '/x/,/y/p' b.rs",
            denied(Reader::Cat, "a.ts"),
        )]);
    }

    #[test]
    fn when_judged_behind_a_prefix_then_the_program_after_it_is_judged() {
        assert_rows(&[
            (
                "LC_ALL=C sed -n 1,5p a.rs",
                denied(Reader::SedRange, "a.rs"),
            ),
            ("sudo head -n 5 a.rs", denied(Reader::Head, "a.rs")),
            ("env LC_ALL=C cat a.rs", denied(Reader::Cat, "a.rs")),
            ("timeout 5 cat a.rs", denied(Reader::Cat, "a.rs")),
            ("command cat a.rs", denied(Reader::Cat, "a.rs")),
        ]);
    }
}

mod given_text_that_only_mentions_a_reader {
    use super::*;

    #[test]
    fn when_judged_then_it_is_allowed() {
        assert_allowed(&[
            "echo 'sed -n 1,5p a.rs'",
            "echo \"cat a.rs\"",
            "# head a.rs\nls",
            "git commit -m \"Stop running head a.rs\"",
            "cat > notes.md <<'EOF'\nsed -n 1,5p a.rs\nEOF",
            "git commit -F - <<'EOF'\nRead cat a.rs no more\nEOF",
            "rg 'sed -n 1,5p a.rs' tests",
        ]);
    }
}

mod given_other_programs {
    use super::*;

    #[test]
    fn when_judged_naming_a_source_file_then_it_is_allowed() {
        assert_allowed(&[
            "excerpt show plan src/plan.rs",
            "excerpt outline src/plan.rs",
            "wc -l src/plan.rs",
            "rg -n plan src/plan.rs",
            "git diff src/plan.rs",
            "rustfmt src/plan.rs",
            "ls src/*.rs | xargs head -5",
        ]);
    }

    #[test]
    fn when_judged_unparseable_then_it_is_allowed() {
        assert_allowed(&["", "   ", "((", "echo 'unterminated"]);
    }
}

mod given_a_read_call {
    use super::*;

    #[test]
    fn when_screened_then_only_a_subagents_whole_read_of_a_code_file_waits_on_its_line_count() {
        let rows = [
            (
                read_call("/p/a.rs", ReadSpan::Whole, Caller::Subagent),
                ReadScreen::LineCountDecides,
            ),
            (
                read_call("/p/a.tsx", ReadSpan::Whole, Caller::Subagent),
                ReadScreen::LineCountDecides,
            ),
            (
                read_call("/p/a.rs", ReadSpan::Whole, Caller::MainThread),
                ReadScreen::Allowed,
            ),
            (
                read_call("/p/a.rs", ReadSpan::Ranged, Caller::Subagent),
                ReadScreen::Allowed,
            ),
            (
                read_call("/p/README.md", ReadSpan::Whole, Caller::Subagent),
                ReadScreen::Allowed,
            ),
        ];
        for (call, screen) in rows {
            assert_eq!(read_screen(&call), screen, "{call:?}");
        }
    }

    #[test]
    fn when_judged_past_the_bound_then_it_is_denied_naming_the_file_as_one_shell_word() {
        let past_bound = SUBAGENT_READ_LINES_MAX + 1;
        let rows = [
            ("/p/a.rs", "/p/a.rs"),
            ("/p/my plan.rs", "'/p/my plan.rs'"),
            ("/p/it's.rs", "'/p/it'\\''s.rs'"),
            ("/p/$HOME.rs", "'/p/$HOME.rs'"),
        ];
        for (path, word) in rows {
            let call = read_call(path, ReadSpan::Whole, Caller::Subagent);

            let judged = read_verdict(&call, past_bound);

            assert_eq!(judged, denied(Reader::WholeFileRead, word), "{path}");
        }
    }

    #[test]
    fn when_judged_at_or_under_the_bound_then_it_is_allowed() {
        let call = read_call("/p/a.rs", ReadSpan::Whole, Caller::Subagent);
        for line_count in [0, 1, SUBAGENT_READ_LINES_MAX] {
            assert_eq!(
                read_verdict(&call, line_count),
                Verdict::Allow,
                "{line_count}"
            );
        }
    }

    #[test]
    fn when_its_span_is_read_then_a_named_offset_or_limit_ranges_it_and_a_null_names_none() {
        let rows = [
            (
                serde_json::json!({ "file_path": "/p/a.rs" }),
                ReadSpan::Whole,
            ),
            (
                serde_json::json!({ "file_path": "/p/a.rs", "offset": 10 }),
                ReadSpan::Ranged,
            ),
            (
                serde_json::json!({ "file_path": "/p/a.rs", "limit": 5 }),
                ReadSpan::Ranged,
            ),
            (
                serde_json::json!({ "file_path": "/p/a.rs", "offset": null, "limit": null }),
                ReadSpan::Whole,
            ),
        ];
        for (tool_input, span) in rows {
            assert_eq!(read_span(&tool_input), span, "{tool_input}");
        }
    }
}

mod given_file_bytes {
    use super::*;

    #[test]
    fn when_counted_then_a_last_line_without_a_newline_counts() {
        let rows: [(&[u8], usize); 6] = [
            (b"", 0),
            (b"a", 1),
            (b"a\n", 1),
            (b"a\nb", 2),
            (b"a\nb\n", 2),
            (b"\n\n", 2),
        ];
        for (bytes, count) in rows {
            assert_eq!(
                line_count(bytes),
                count,
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

mod given_a_hook_input {
    use super::*;

    #[test]
    fn when_read_from_a_bash_call_then_its_command_is_returned_beside_the_whole_tool_input() {
        let tool_input = serde_json::json!({ "command": "sed -n 1,5p a.rs", "timeout": 5_000 });
        let input = serde_json::json!({ "tool_name": "Bash", "tool_input": tool_input });
        let call = BashCall {
            command: "sed -n 1,5p a.rs".to_owned(),
            tool_input: tool_input.as_object().unwrap().clone(),
        };

        assert_eq!(
            hook_input(input.to_string().as_bytes()),
            Ok(HookInput::Bash(call))
        );
    }

    #[test]
    fn when_read_from_another_tool_then_it_is_passed_over() {
        let inputs: [&[u8]; 2] = [
            br#"{"tool_name":"Grep","tool_input":{"pattern":"plan","path":"a.rs"}}"#,
            br#"{"tool_name":"Monitor","tool_input":{"ws":{"url":"wss://a.b"}}}"#,
        ];
        for input in inputs {
            assert_eq!(
                hook_input(input),
                Ok(HookInput::OtherTool),
                "{}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn when_read_from_a_monitor_call_then_its_command_alone_is_returned() {
        let input = br#"{"tool_name":"Monitor","tool_input":{"command":"cat a.rs"}}"#;

        assert_eq!(
            hook_input(input),
            Ok(HookInput::Monitor("cat a.rs".to_owned()))
        );
    }

    #[test]
    fn when_read_from_a_read_call_then_its_file_span_and_caller_are_returned() {
        let rows: [(&[u8], ReadCall); 5] = [
            (
                br#"{"tool_name":"Read","tool_input":{"file_path":"/p/a.rs"},"agent_id":"a1","agent_type":"Explore"}"#,
                read_call("/p/a.rs", ReadSpan::Whole, Caller::Subagent),
            ),
            (
                br#"{"tool_name":"Read","tool_input":{"file_path":"/p/a.rs","offset":10}}"#,
                read_call("/p/a.rs", ReadSpan::Ranged, Caller::MainThread),
            ),
            (
                br#"{"tool_name":"Read","tool_input":{"file_path":"/p/a.rs","limit":40},"agent_id":"a1"}"#,
                read_call("/p/a.rs", ReadSpan::Ranged, Caller::Subagent),
            ),
            (
                br#"{"tool_name":"Read","tool_input":{"file_path":"/p/a.rs","offset":null,"limit":null},"agent_id":"a1"}"#,
                read_call("/p/a.rs", ReadSpan::Whole, Caller::Subagent),
            ),
            (
                br#"{"tool_name":"Read","tool_input":{"file_path":"/p/a.rs"},"agent_type":"reviewer"}"#,
                read_call("/p/a.rs", ReadSpan::Whole, Caller::MainThread),
            ),
        ];
        for (input, call) in rows {
            assert_eq!(
                hook_input(input),
                Ok(HookInput::Read(call)),
                "{}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn when_read_from_a_read_call_naming_no_file_then_the_missing_field_is_named() {
        let inputs: [&[u8]; 3] = [
            br#"{"tool_name":"Read"}"#,
            br#"{"tool_name":"Read","tool_input":{}}"#,
            br#"{"tool_name":"Read","tool_input":{"file_path":7}}"#,
        ];
        for input in inputs {
            assert_eq!(
                hook_input(input),
                Err(HookInputFault::NoFilePath),
                "{}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn when_read_lacking_a_field_then_the_missing_field_is_named() {
        let rows: [(&[u8], HookInputFault); 4] = [
            (
                br#"{"tool_input":{"command":"ls"}}"#,
                HookInputFault::NoToolName,
            ),
            (br#"{"tool_name":7}"#, HookInputFault::NoToolName),
            (br#"{"tool_name":"Bash"}"#, HookInputFault::NoCommand),
            (
                br#"{"tool_name":"Bash","tool_input":{"command":["ls"]}}"#,
                HookInputFault::NoCommand,
            ),
        ];
        for (input, fault) in rows {
            assert_eq!(
                hook_input(input),
                Err(fault),
                "{}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn when_read_holding_no_json_then_it_is_refused_as_not_json() {
        assert!(matches!(
            hook_input(b"sed -n 1,5p a.rs"),
            Err(HookInputFault::NotJson(_))
        ));
    }
}

mod given_a_command_line {
    use super::*;

    fn inherited(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::Inherited,
        }
    }

    fn piped(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::Piped,
        }
    }

    fn redirected(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::Redirected,
        }
    }

    fn null_device(program: &str, arguments: &[Option<&str>]) -> SimpleCommand {
        SimpleCommand {
            program: program.to_owned(),
            arguments: owned(arguments),
            standard_input: StandardInput::NullDevice,
        }
    }

    fn owned(arguments: &[Option<&str>]) -> Vec<Option<String>> {
        arguments
            .iter()
            .map(|argument| argument.map(str::to_owned))
            .collect()
    }

    fn assert_split(rows: &[(&str, Vec<SimpleCommand>)]) {
        for (command, expected) in rows {
            assert_eq!(&simple_commands(command), expected, "{command}");
        }
    }

    #[test]
    fn when_split_then_each_program_comes_with_its_argument_values() {
        assert_split(&[
            (
                "rg -n foo src",
                vec![inherited("rg", &[Some("-n"), Some("foo"), Some("src")])],
            ),
            (
                "rg 'fn plan' src/",
                vec![inherited("rg", &[Some("fn plan"), Some("src/")])],
            ),
            (
                "rg \"$name\" src",
                vec![inherited("rg", &[None, Some("src")])],
            ),
            ("/usr/bin/rg foo", vec![inherited("rg", &[Some("foo")])]),
        ]);
    }

    #[test]
    fn when_split_behind_a_prefix_then_the_program_after_it_is_returned() {
        assert_split(&[
            ("timeout 5 rg foo", vec![inherited("rg", &[Some("foo")])]),
            (
                "env A=1 grep -rn x .",
                vec![inherited("grep", &[Some("-rn"), Some("x"), Some(".")])],
            ),
        ]);
    }

    #[test]
    fn when_split_inside_a_pipeline_then_each_stage_after_the_first_is_piped() {
        assert_split(&[
            (
                "cargo test 2>&1 | rg FAILED",
                vec![
                    inherited("cargo", &[Some("test")]),
                    piped("rg", &[Some("FAILED")]),
                ],
            ),
            (
                "rg foo src | head -5",
                vec![
                    inherited("rg", &[Some("foo"), Some("src")]),
                    piped("head", &[Some("-5")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_outside_a_pipeline_then_commands_come_in_document_order_inherited() {
        assert_split(&[
            (
                "a && b; c",
                vec![
                    inherited("a", &[]),
                    inherited("b", &[]),
                    inherited("c", &[]),
                ],
            ),
            (
                "echo $(rg foo)",
                vec![inherited("echo", &[None]), inherited("rg", &[Some("foo")])],
            ),
        ]);
    }

    #[test]
    fn when_split_naming_no_program_then_no_command_is_returned() {
        assert_split(&[("$tool foo", vec![]), ("", vec![])]);
    }

    #[test]
    fn when_split_reading_a_redirect_then_its_standard_input_is_redirected() {
        assert_split(&[
            (
                "grep -q plan <<< \"$x\"",
                vec![redirected("grep", &[Some("-q"), Some("plan")])],
            ),
            (
                "grep plan < src/a.rs",
                vec![redirected("grep", &[Some("plan")])],
            ),
            (
                "grep plan <<'EOF'\nfoo\nEOF",
                vec![redirected("grep", &[Some("plan")])],
            ),
        ]);
    }

    #[test]
    fn when_split_redirecting_only_output_then_its_standard_input_is_inherited() {
        assert_split(&[
            (
                "rg plan src > out.txt",
                vec![inherited("rg", &[Some("plan"), Some("src")])],
            ),
            (
                "rg plan src 2> errors.txt",
                vec![inherited("rg", &[Some("plan"), Some("src")])],
            ),
        ]);
    }

    #[test]
    fn when_split_reading_the_null_device_then_its_standard_input_is_the_null_device() {
        assert_split(&[
            (
                "rg foo < /dev/null",
                vec![null_device("rg", &[Some("foo")])],
            ),
            (
                "grep -r foo 0</dev/null",
                vec![null_device("grep", &[Some("-r"), Some("foo")])],
            ),
            (
                "rg foo < /dev/null < list.txt",
                vec![redirected("rg", &[Some("foo")])],
            ),
            (
                "rg foo < list.txt < /dev/null",
                vec![null_device("rg", &[Some("foo")])],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_leading_a_pipeline_then_each_later_stage_is_piped() {
        assert_split(&[
            (
                "python3 - <<'EOF' | rg error\nprint(1)\nEOF",
                vec![redirected("python3", &[]), piped("rg", &[Some("error")])],
            ),
            (
                "cat <<'EOF' | rg -n 'fn \\w+'\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    piped("rg", &[Some("-n"), Some("fn \\w+")]),
                ],
            ),
            (
                "cat <<'EOF' | sort | rg foo\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    piped("sort", &[]),
                    piped("rg", &[Some("foo")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_and_a_list_operator_then_the_later_command_is_inherited() {
        assert_split(&[
            (
                "cat <<'EOF' && rg foo\nx\nEOF",
                vec![redirected("cat", &[]), inherited("rg", &[Some("foo")])],
            ),
            (
                "cat <<'EOF' | rg a && rg b\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    piped("rg", &[Some("a")]),
                    inherited("rg", &[Some("b")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_after_a_heredoc_and_a_list_operator_leading_a_pipeline_then_only_its_later_stages_are_piped()
     {
        assert_split(&[
            (
                "cat > f <<'EOF' && rg foo | head\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    inherited("rg", &[Some("foo")]),
                    piped("head", &[]),
                ],
            ),
            (
                "cat > f <<'EOF' || rg foo | head\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    inherited("rg", &[Some("foo")]),
                    piped("head", &[]),
                ],
            ),
            (
                "cat <<'EOF' && rg a | head && rg b | wc\nx\nEOF",
                vec![
                    redirected("cat", &[]),
                    inherited("rg", &[Some("a")]),
                    piped("head", &[]),
                    inherited("rg", &[Some("b")]),
                    piped("wc", &[]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_inside_a_group_then_the_groups_pipe_or_redirect_reaches_it() {
        assert_split(&[
            (
                "cat f | (rg foo)",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("foo")])],
            ),
            (
                "{ rg foo; } < list.txt",
                vec![redirected("rg", &[Some("foo")])],
            ),
            (
                "cat f | (a && rg foo)",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("a", &[]),
                    piped("rg", &[Some("foo")]),
                ],
            ),
            (
                "{ a | b; } < f",
                vec![redirected("a", &[]), piped("b", &[])],
            ),
        ]);
    }

    #[test]
    fn when_split_first_in_a_group_leading_a_pipeline_then_it_is_inherited() {
        assert_split(&[(
            "(cd x && rg foo) | head",
            vec![
                inherited("cd", &[Some("x")]),
                inherited("rg", &[Some("foo")]),
                piped("head", &[]),
            ],
        )]);
    }

    #[test]
    fn when_split_inside_a_loop_a_condition_or_a_negation_then_its_pipe_or_redirect_reaches_it() {
        assert_split(&[
            (
                "cat f | while read l; do rg \"$l\"; done",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("read", &[Some("l")]),
                    piped("rg", &[None]),
                ],
            ),
            (
                "while read l; do rg \"$l\"; done < f",
                vec![redirected("read", &[Some("l")]), redirected("rg", &[None])],
            ),
            (
                "cat f | until rg a; do rg b; done",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("rg", &[Some("a")]),
                    piped("rg", &[Some("b")]),
                ],
            ),
            (
                "cat f | for x in a; do rg x; done",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("x")])],
            ),
            (
                "cat f | for ((i=0;i<3;i++)); do rg x; done",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("x")])],
            ),
            (
                "cat f | if a; then rg b; elif c; then rg d; else rg e; fi",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("a", &[]),
                    piped("rg", &[Some("b")]),
                    piped("c", &[]),
                    piped("rg", &[Some("d")]),
                    piped("rg", &[Some("e")]),
                ],
            ),
            (
                "case x in a) rg a;; esac < f",
                vec![redirected("rg", &[Some("a")])],
            ),
            (
                "cat f | { ! rg a; }",
                vec![inherited("cat", &[Some("f")]), piped("rg", &[Some("a")])],
            ),
            ("! rg a < f", vec![redirected("rg", &[Some("a")])]),
            (
                "while read l; do a | rg x; done < f",
                vec![
                    redirected("read", &[Some("l")]),
                    redirected("a", &[]),
                    piped("rg", &[Some("x")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_first_in_a_loop_leading_a_pipeline_then_it_is_inherited() {
        assert_split(&[(
            "while read l; do rg x; done | head",
            vec![
                inherited("read", &[Some("l")]),
                inherited("rg", &[Some("x")]),
                piped("head", &[]),
            ],
        )]);
    }

    #[test]
    fn when_split_inside_a_substitution_inside_a_loop_then_it_is_inherited() {
        assert_split(&[
            (
                "cat f | while read l; do echo $(rg x); done",
                vec![
                    inherited("cat", &[Some("f")]),
                    piped("read", &[Some("l")]),
                    piped("echo", &[None]),
                    inherited("rg", &[Some("x")]),
                ],
            ),
            (
                "while read l; do diff <(rg x) b; done < f",
                vec![
                    redirected("read", &[Some("l")]),
                    redirected("diff", &[None, Some("b")]),
                    inherited("rg", &[Some("x")]),
                ],
            ),
        ]);
    }

    #[test]
    fn when_split_under_a_redirect_hung_on_a_list_or_a_pipeline_then_only_its_last_command_reads_it()
     {
        assert_split(&[
            (
                "a && rg foo < f",
                vec![inherited("a", &[]), redirected("rg", &[Some("foo")])],
            ),
            (
                "a | rg foo < f",
                vec![inherited("a", &[]), redirected("rg", &[Some("foo")])],
            ),
        ]);
    }

    #[test]
    fn when_split_with_a_descriptor_against_its_redirect_then_the_descriptor_is_no_argument() {
        assert_split(&[
            ("rg foo 0< list.txt", vec![redirected("rg", &[Some("foo")])]),
            ("rg foo 0<<< x", vec![redirected("rg", &[Some("foo")])]),
            (
                "rg foo 0< list.txt > out.txt",
                vec![redirected("rg", &[Some("foo")])],
            ),
            ("rg foo 2<<< x", vec![inherited("rg", &[Some("foo")])]),
            (
                "rg foo 0 < list.txt",
                vec![redirected("rg", &[Some("foo"), Some("0")])],
            ),
        ]);
    }
}

mod given_a_command_line_the_shell_grammar_cannot_parse {
    use super::*;

    const UNPARSABLE: [&str; 1] = [";;"];

    #[test]
    fn when_judged_then_it_is_allowed() {
        assert_allowed(&UNPARSABLE);
    }

    #[test]
    fn when_split_then_no_command_is_returned() {
        for command in UNPARSABLE {
            assert_eq!(simple_commands(command), Vec::new(), "{command}");
        }
    }
}

mod given_a_rewritten_call {
    use super::*;

    fn output_of(tool_input: &serde_json::Value, context: &str) -> String {
        let input = serde_json::json!({ "tool_name": "Bash", "tool_input": tool_input });
        let Ok(HookInput::Bash(call)) = hook_input(input.to_string().as_bytes()) else {
            panic!("the input is a Bash call");
        };
        let Verdict::Rewrite(rewrite) = verdict(&call.command) else {
            panic!("the command is rewritten");
        };
        hook_output(&RewrittenCall {
            call: &call,
            rewrite: &rewrite,
            context,
        })
    }

    #[test]
    fn when_rendered_then_it_updates_the_command_alone_and_decides_no_permission() {
        let tool_input = serde_json::json!({
            "command": "ls\nsed -n 1,5p a.rs",
            "description": "Read a",
            "timeout": 120_000,
            "run_in_background": false,
            "a_field_of_a_later_release": { "nested": [1, null] },
        });

        let output = output_of(&tool_input, "what was replaced");

        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "updatedInput": {
                        "command": "ls\nexcerpt show a.rs:1-5",
                        "description": "Read a",
                        "timeout": 120_000,
                        "run_in_background": false,
                        "a_field_of_a_later_release": { "nested": [1, null] },
                    },
                    "additionalContext": "what was replaced",
                }
            })
        );
    }

    #[test]
    #[should_panic(expected = "past what Claude Code adds whole")]
    fn when_rendered_past_the_context_s_bound_then_it_crashes() {
        let context = "x".repeat(ADDITIONAL_CONTEXT_CHARACTERS_MAX + 1);

        let _ = output_of(&serde_json::json!({ "command": "cat a.rs" }), &context);
    }
}
