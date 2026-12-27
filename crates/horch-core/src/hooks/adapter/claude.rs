use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};

use super::native_commands;
use crate::hooks::{HookInput, Verdict};
use crate::roster::hooks::{HookEvent, HookTool};

const HOOK_LIMIT_S: u32 = 15;

pub(crate) fn settings_hooks(horch: &Path, spec_path: &Path) -> Result<Map<String, Value>> {
    let commands = native_commands(horch, spec_path)?;
    let entry = |command| json!({"hooks": [{"type": "command", "command": command, "timeout": HOOK_LIMIT_S}]});
    Ok(commands
        .into_iter()
        .filter_map(|(event, command)| Some((native_name(event)?.to_string(), entry(command))))
        .collect())
}

pub(super) fn read(event: HookEvent, native: &Value) -> Result<HookInput> {
    if event == HookEvent::TurnEnd {
        return Ok(HookInput {
            already_refused_stop: native["stop_hook_active"]
                .as_bool()
                .context("the input of Claude has no stop_hook_active")?,
            ..HookInput::default()
        });
    }
    let name = native["tool_name"]
        .as_str()
        .context("the input of Claude has no tool_name")?;
    let input = &native["tool_input"];
    let text = |key: &str| input[key].as_str().map(str::to_string);
    let tool = tool_of(name);
    Ok(HookInput {
        tool: Some(tool),
        command: text("command").filter(|_| tool == HookTool::Shell),
        paths: ["file_path", "notebook_path"]
            .into_iter()
            .filter_map(text)
            .collect(),
        already_refused_stop: false,
    })
}

pub(super) fn answer(event: HookEvent, verdict: &Verdict) -> Option<String> {
    let reason = verdict.block.as_ref().map(|block| block.reason.clone());
    let is_blocked = reason.is_some();
    let lines: Vec<String> = verdict.messages.iter().cloned().chain(reason).collect();
    if lines.is_empty() {
        return None;
    }
    let text = lines.join("\n");
    let name = native_name(event)?;
    let answer = match (event, is_blocked) {
        (HookEvent::TurnEnd, true) => json!({"decision": "block", "reason": text}),
        (HookEvent::TurnEnd, false) => json!({"systemMessage": text}),
        (HookEvent::PreTool, true) => json!({"hookSpecificOutput": {
            "hookEventName": name,
            "permissionDecision": "deny",
            "permissionDecisionReason": text,
        }}),
        _ => json!({"hookSpecificOutput": {"hookEventName": name, "additionalContext": text}}),
    };
    Some(answer.to_string())
}

fn native_name(event: HookEvent) -> Option<&'static str> {
    match event {
        HookEvent::PreTool => Some("PreToolUse"),
        HookEvent::PostTool => Some("PostToolUse"),
        HookEvent::TurnEnd => Some("Stop"),
        _ => None,
    }
}

fn tool_of(name: &str) -> HookTool {
    match name {
        "Bash" => HookTool::Shell,
        "Edit" | "Write" | "NotebookEdit" => HookTool::Edit,
        "Read" => HookTool::Read,
        _ if name.starts_with("mcp__") => HookTool::Mcp,
        _ => HookTool::Other,
    }
}
