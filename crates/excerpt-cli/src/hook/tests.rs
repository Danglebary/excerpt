use excerpt::guard::{ReadSpan, Verdict, verdict};
use excerpt::report::guard_rewrite;

use super::*;

fn parsed(output: &str) -> serde_json::Value {
    serde_json::from_str(output).unwrap()
}

/// A Read call naming `path`, over `span`, made by `caller`.
fn read_call(path: &str, span: ReadSpan, caller: Caller) -> ReadCall {
    ReadCall {
        path: path.to_owned(),
        span,
        caller,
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

mod given_the_bound_the_program_s_tests_state_for_themselves {
    use super::*;

    #[test]
    fn when_read_then_it_is_the_number_those_tests_state() {
        assert_eq!(HOOK_INPUT_BYTES_MAX, 4_194_304);
    }
}

mod given_a_hook_input_it_cannot_use {
    use super::*;

    #[test]
    fn when_unreadable_then_the_message_says_why() {
        assert_eq!(
            hook_input_unreadable("broken pipe"),
            "excerpt guard: could not read the hook input: broken pipe\n"
        );
    }

    #[test]
    fn when_malformed_then_the_message_names_what_it_lacks() {
        let rows = [
            (
                HookInputFault::NotJson("expected value at line 1 column 1".to_owned()),
                "it is not JSON: expected value at line 1 column 1",
            ),
            (HookInputFault::NoToolName, "it holds no `tool_name`"),
            (
                HookInputFault::NoCommand,
                "a Bash call holds no `tool_input.command`",
            ),
            (
                HookInputFault::NoFilePath,
                "a Read call holds no `tool_input.file_path`",
            ),
        ];
        for (fault, detail) in rows {
            assert_eq!(
                hook_input_fault(&fault),
                format!("excerpt guard: the hook input is not what Claude Code sends: {detail}\n")
            );
        }
    }
}

mod given_a_rewritten_call {
    use super::*;

    fn rewrite_of(command: &str) -> Rewrite {
        let Verdict::Rewrite(rewrite) = verdict(command) else {
            panic!("the command is rewritten");
        };
        rewrite
    }

    fn output_of(tool_input: &serde_json::Value, context: &str) -> String {
        let input = serde_json::json!({ "tool_name": "Bash", "tool_input": tool_input });
        let Ok(HookInput::Bash(call)) = hook_input(input.to_string().as_bytes()) else {
            panic!("the input is a Bash call");
        };
        rewritten_call_output(&RewrittenCall {
            call: &call,
            rewrite: &rewrite_of(&call.command),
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

        assert_eq!(
            parsed(&output),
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
    fn when_rendered_replacing_more_reads_than_the_context_names_then_the_context_is_carried_whole()
    {
        let command = "sed -n 1,5p a.rs\n".repeat(1_000);
        let context = guard_rewrite(&rewrite_of(&command));
        assert!(context.contains(" more\n"), "{context}");

        let output = output_of(&serde_json::json!({ "command": command }), &context);

        assert_eq!(
            parsed(&output)["hookSpecificOutput"]["additionalContext"],
            context
        );
    }

    #[test]
    #[should_panic(expected = "past what Claude Code adds whole")]
    fn when_rendered_past_the_context_s_bound_then_it_crashes() {
        let context = "x".repeat(ADDITIONAL_CONTEXT_CHARACTERS_MAX + 1);

        let _ = output_of(&serde_json::json!({ "command": "cat a.rs" }), &context);
    }
}

mod given_a_context {
    use super::*;

    #[test]
    fn when_rendered_then_it_answers_the_subagent_start_event() {
        let output = parsed(&subagent_start_output("Read code by item."));

        assert_eq!(
            output["hookSpecificOutput"]["hookEventName"],
            "SubagentStart"
        );
    }

    #[test]
    fn when_rendered_then_the_context_is_carried_verbatim() {
        let context = "Read code by item:\n  excerpt outline PATH\n\"quoted\" and `ticked`.\n";

        let output = parsed(&subagent_start_output(context));

        assert_eq!(output["hookSpecificOutput"]["additionalContext"], context);
    }

    #[test]
    fn when_rendered_then_it_is_one_line_of_json() {
        let output = subagent_start_output("Read code by item:\n  excerpt outline PATH\n");

        assert_eq!(output.lines().count(), 1, "{output}");
        assert!(output.ends_with('\n'), "{output}");
    }

    #[test]
    fn when_rendered_at_the_bound_then_it_is_carried_whole() {
        let context = "x".repeat(ADDITIONAL_CONTEXT_CHARACTERS_MAX);

        let output = parsed(&subagent_start_output(&context));

        assert_eq!(output["hookSpecificOutput"]["additionalContext"], context);
    }
}

mod given_a_context_claude_code_cannot_add_whole {
    use super::*;

    #[test]
    #[should_panic(expected = "past what Claude Code adds whole")]
    fn when_rendered_past_the_bound_then_it_crashes() {
        let context = "x".repeat(ADDITIONAL_CONTEXT_CHARACTERS_MAX + 1);

        let _ = subagent_start_output(&context);
    }

    #[test]
    #[should_panic(expected = "a SubagentStart hook adds some context")]
    fn when_rendered_empty_then_it_crashes() {
        let _ = subagent_start_output("");
    }
}
