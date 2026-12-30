# How excerpt talks to Claude Code's hooks

`hook` reads what Claude Code sends a command hook and writes what it reads back. The plugin declares three hooks in `claude-code/excerpt/hooks/hooks.json`. Two run the program: `excerpt guard` before each Bash, Monitor, and Read call, and `excerpt brief` as each subagent starts. The third runs a script as a session starts, which checks that the program is there.

What Claude Code does with a hook is documented at <https://code.claude.com/docs/en/hooks>, where Code Mode differs at <https://code.claude.com/docs/en/code-mode>, and what a Monitor call holds at <https://code.claude.com/docs/en/tools-reference#monitor-tool>, all read on 2026-12-30. No hook needs authentication or configuration, and the first two need an `excerpt` program on the `PATH`.

## `excerpt guard`, before each Bash, Monitor, and Read call

- **Matcher:** `Bash|Monitor|Read`, by name. A matcher holding `Bash` and not `Monitor` runs on a Monitor's command too, and hands it over as a Bash call whose `updatedInput` has no effect, so the original read would run beside a note claiming it was replaced. Naming `Monitor` gives the call its own `tool_name`, and a hook's `updatedInput` then applies to it. The guard still rewrites a call named exactly `Bash` alone and refuses a Monitor's blocked read.
- **Input:** one JSON object on standard input, read up to `HOOK_INPUT_BYTES_MAX`. `tool_name` names the tool. `tool_input.command` holds the command of a `Bash` call, and of a `Monitor` call unless it watches a WebSocket, which has `ws` in its place. For `Read`, `tool_input.file_path` names the file and an optional `offset` or `limit` the lines. A call made inside a subagent or by an in-process teammate carries `agent_id`, and the main thread's carries none, so a teammate's Read is judged as a subagent's. `agent_type` can't tell them apart, since the main thread carries it under `--agent`. `hook_input` reads these fields alone, and keeps a Bash call's `tool_input` whole because a rewritten call hands every field of it back.
- **Answer:** exit code 0 lets the call go ahead, changed where standard output holds JSON that changes it. Exit code 2 blocks it, and Claude reads standard error as the reason. After any other code, with no JSON on standard output, the call goes ahead and the user sees an error, so an input excerpt can't read never stops every call. The program's `Exit::HookBlock` and `Exit::HookError` stand for the two codes it uses, and no other ending exits 2.
- **Rewritten call:** `rewritten_call_output` prints a `hookSpecificOutput` of `hookEventName`, `updatedInput`, which replaces the tool's entire input, and `additionalContext`, which the model reads beside the tool's result. It holds no `permissionDecision`: Claude Code evaluates its permission rules against the updated input, and an `allow` would skip the prompt they ask for.
- **Auto mode:** Claude Code can deny a call that a hook changed without a `permissionDecision`. In an interactive terminal or VS Code session on a direct connection to the Anthropic API, a command hook in a plugin's hooks file is exempt. Even there the denial can appear, such as when a hook changed an earlier call in the same response or a Bash command asks to run outside the sandbox. After a denial that says a hook changed the input, Claude can send the changed call again, and an `updatedInput` returned for an exact repeat is dropped.
- **Failure:** the call goes ahead as it was sent where the program is missing, fails, or runs out of time.
- **Verdict:** `excerpt::guard`, in the library, takes values and decides, and the `AGENTS.md` beside it says how. `main.rs` counts the lines of a Read's file under `FILE_BYTES_MAX` only where `read_screen` says the count decides, and lets an unreadable file through so the Read reports it.

## `excerpt brief`, as each subagent starts

- **When:** as a subagent is spawned, when one is resumed, and each time an in-process teammate handles a new message. The hook has no matcher, so it runs for every agent type, except that Claude Code runs this event's hooks for the built-in `web-fetch` subagent from managed settings only. On a repeat, Claude Code adds the context only where the subagent's own no longer holds it.
- **Input:** one JSON object naming `agent_id` and `agent_type`. It stays unread, since every subagent gets the same context.
- **Answer:** `{"hookSpecificOutput":{"hookEventName":"SubagentStart","additionalContext":"..."}}` alone on standard output, with exit code 0. Claude Code adds the context at the start of the subagent's conversation, before its first prompt. Plain text on standard output is not added for this event.
- **Failure:** the subagent starts without the briefing. No exit code can stop it, and what exit code 2 prints to standard error is shown to the user alone.

## `hooks/check-binary.sh`, as a session starts

- **When:** as a session starts or is resumed, by the matcher `startup|resume`.
- **Answer:** it compares what `excerpt --version` prints with the version in the plugin's `plugin.json`. Where the program is missing, fails, or is older, it prints a `systemMessage`, which Claude Code shows the user, naming the version needed and where to install it. Otherwise it prints nothing.
- **Why a script:** it has to run where the program can't.

## When a hook takes too long

Each hook has a `timeout` of 10 seconds, where Claude Code would give a command hook 600. A hook that runs past it is canceled and its output dropped, and the call, the subagent, or the session goes on. In a session that uses Code Mode, a `PreToolUse` hook that runs out of time blocks the call instead, unless its `onFailure` is `"continue"`, so the guard's is.

## The bound on added context

Claude Code saves an `additionalContext` past 10,000 characters to a file and shows the agent its path and a preview. `excerpt::report` words both contexts, so `ADDITIONAL_CONTEXT_CHARACTERS_MAX` stands there: `guard_rewrite` counts the replacements it has no room to name, and `subagent_brief` crashes on a text past the bound. Both outputs here check it again before writing.
