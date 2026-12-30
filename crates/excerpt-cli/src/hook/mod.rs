use excerpt::guard::{Caller, ReadCall, Rewrite, read_span};
use excerpt::report::ADDITIONAL_CONTEXT_CHARACTERS_MAX;

/// The most bytes of hook input the shell reads. A Bash command carrying a heredoc that
/// creates a large file fits under it; an input past it is a non-blocking error.
pub const HOOK_INPUT_BYTES_MAX: u64 = 4_194_304;

const PRE_TOOL_USE_EVENT: &str = "PreToolUse";

/// The event the output answers, which Claude Code matches against the hook that ran.
const SUBAGENT_START_EVENT: &str = "SubagentStart";

/// What a `PreToolUse` hook input carries for the verdict.
#[derive(Debug, PartialEq, Eq)]
pub enum HookInput {
    Bash(BashCall),
    Monitor(String),
    Read(ReadCall),
    OtherTool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BashCall {
    pub command: String,
    pub tool_input: serde_json::Map<String, serde_json::Value>,
}

/// Every way a hook input fails to be what Claude Code sends.
#[derive(Debug, PartialEq, Eq)]
pub enum HookInputFault {
    NotJson(String),
    NoToolName,
    NoCommand,
    NoFilePath,
}

/// # Errors
///
/// Returns the fault when the input is not JSON or lacks the fields a Bash or Read call
/// carries.
pub fn hook_input(input: &[u8]) -> Result<HookInput, HookInputFault> {
    let value: serde_json::Value = serde_json::from_slice(input)
        .map_err(|error| HookInputFault::NotJson(error.to_string()))?;
    let Some(tool) = value.get("tool_name").and_then(serde_json::Value::as_str) else {
        return Err(HookInputFault::NoToolName);
    };
    match tool {
        "Bash" => bash_call(&value).map(HookInput::Bash),
        "Monitor" => Ok(monitor_call(&value)),
        "Read" => read_call(&value).map(HookInput::Read),
        _ => Ok(HookInput::OtherTool),
    }
}

fn monitor_call(value: &serde_json::Value) -> HookInput {
    let command = value
        .get("tool_input")
        .and_then(|tool_input| tool_input.get("command"))
        .and_then(serde_json::Value::as_str);
    match command {
        Some(command) => HookInput::Monitor(command.to_owned()),
        None => HookInput::OtherTool,
    }
}

fn bash_call(value: &serde_json::Value) -> Result<BashCall, HookInputFault> {
    let Some(tool_input) = value
        .get("tool_input")
        .and_then(serde_json::Value::as_object)
    else {
        return Err(HookInputFault::NoCommand);
    };
    let command = tool_input.get("command");
    match command.and_then(serde_json::Value::as_str) {
        Some(command) => Ok(BashCall {
            command: command.to_owned(),
            tool_input: tool_input.clone(),
        }),
        None => Err(HookInputFault::NoCommand),
    }
}

/// The file a Read call's input names, how much of it, and whether a subagent makes it.
fn read_call(value: &serde_json::Value) -> Result<ReadCall, HookInputFault> {
    let Some(tool_input) = value.get("tool_input") else {
        return Err(HookInputFault::NoFilePath);
    };
    let Some(path) = tool_input
        .get("file_path")
        .and_then(serde_json::Value::as_str)
    else {
        return Err(HookInputFault::NoFilePath);
    };
    let span = read_span(tool_input);
    let caller = match value.get("agent_id").and_then(serde_json::Value::as_str) {
        Some(_) => Caller::Subagent,
        None => Caller::MainThread,
    };
    Ok(ReadCall {
        path: path.to_owned(),
        span,
        caller,
    })
}

pub fn hook_input_unreadable(detail: &str) -> String {
    format!("excerpt guard: could not read the hook input: {detail}\n")
}

pub fn hook_input_fault(fault: &HookInputFault) -> String {
    let detail = match fault {
        HookInputFault::NotJson(message) => format!("it is not JSON: {message}"),
        HookInputFault::NoToolName => "it holds no `tool_name`".to_owned(),
        HookInputFault::NoCommand => "a Bash call holds no `tool_input.command`".to_owned(),
        HookInputFault::NoFilePath => "a Read call holds no `tool_input.file_path`".to_owned(),
    };
    format!("excerpt guard: the hook input is not what Claude Code sends: {detail}\n")
}

pub struct RewrittenCall<'call> {
    pub call: &'call BashCall,
    pub rewrite: &'call Rewrite,
    pub context: &'call str,
}

/// # Panics
///
/// When `context` is longer than `ADDITIONAL_CONTEXT_CHARACTERS_MAX`.
pub fn rewritten_call_output(rewritten: &RewrittenCall<'_>) -> String {
    let RewrittenCall {
        call,
        rewrite,
        context,
    } = *rewritten;
    assert_added_whole(context);
    let mut updated_input = call.tool_input.clone();
    let command = serde_json::Value::from(rewrite.command.as_str());
    let replaced = updated_input.insert("command".to_owned(), command);
    assert!(
        replaced.is_some(),
        "a rewritten command takes the place of the call's own"
    );
    let output = serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": PRE_TOOL_USE_EVENT,
            "updatedInput": updated_input,
            "additionalContext": context,
        }
    });
    output_line(&output)
}

/// # Panics
///
/// When `context` is empty, or longer than `ADDITIONAL_CONTEXT_CHARACTERS_MAX`.
pub fn subagent_start_output(context: &str) -> String {
    assert!(
        !context.is_empty(),
        "a SubagentStart hook adds some context"
    );
    assert_added_whole(context);
    let output = serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": SUBAGENT_START_EVENT,
            "additionalContext": context,
        }
    });
    output_line(&output)
}

fn assert_added_whole(context: &str) {
    let characters = context.chars().count();
    assert!(
        characters <= ADDITIONAL_CONTEXT_CHARACTERS_MAX,
        "the context runs to {characters} characters, past what Claude Code adds whole"
    );
}

fn output_line(output: &serde_json::Value) -> String {
    let line = output.to_string();
    assert!(!line.contains('\n'), "the output is one line of JSON");
    format!("{line}\n")
}

#[cfg(test)]
mod tests;
