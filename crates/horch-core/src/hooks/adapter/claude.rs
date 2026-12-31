use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};

use super::{native_commands, session_start_command};
use crate::hooks::{HookInput, Verdict};
use crate::roster::hooks::{HookEvent, HookTool};

const HOOK_LIMIT_S: u32 = 15;

pub(crate) fn settings_hooks(horch: &Path, spec_path: &Path) -> Result<Map<String, Value>> {
    let commands = native_commands(horch, spec_path)?;
    Ok(commands
        .into_iter()
        .filter_map(|(event, command)| Some((native_name(event)?.to_string(), hook_entry(command))))
        .collect())
}

pub(crate) fn session_start_hook_entry(
    horch: &Path,
    worker_id: Option<&str>,
    record_id: Option<&str>,
) -> Value {
    hook_entry(session_start_command(horch, worker_id, record_id))
}

fn hook_entry(command: String) -> Value {
    json!({"hooks": [{"type": "command", "command": command, "timeout": HOOK_LIMIT_S}]})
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
    let known = tool_of(name);
    let tool = known.unwrap_or(HookTool::Other);
    Ok(HookInput {
        tool: Some(tool),
        unknown_tool: known.is_none().then(|| name.to_string()),
        command: text("command").filter(|_| tool == HookTool::Shell),
        paths: ["file_path", "notebook_path"]
            .into_iter()
            .filter_map(text)
            .collect(),
        ..HookInput::default()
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

fn tool_of(name: &str) -> Option<HookTool> {
    const OTHER: [&str; 32] = [
        "Agent",
        "AskUserQuestion",
        "CronCreate",
        "CronDelete",
        "CronList",
        "EndConversation",
        "EnterPlanMode",
        "EnterWorktree",
        "ExitPlanMode",
        "ExitWorktree",
        "Glob",
        "Grep",
        "ListAgents",
        "McpTaskCheck",
        "Monitor",
        "PushNotification",
        "RemoteTrigger",
        "ReportFindings",
        "SavePlugin",
        "ScheduleWakeup",
        "SendMessage",
        "SendToProject",
        "SendToProjectContext",
        "SendUserFile",
        "Skill",
        "StructuredOutput",
        "Task",
        "TaskStop",
        "TodoWrite",
        "ToolSearch",
        "WebFetch",
        "WebSearch",
    ];
    match name {
        "Bash" => Some(HookTool::Shell),
        "Edit" | "Write" | "NotebookEdit" => Some(HookTool::Edit),
        "Read" => Some(HookTool::Read),
        _ if name.starts_with("mcp__") => Some(HookTool::Mcp),
        _ => OTHER.contains(&name).then_some(HookTool::Other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::Block;

    macro_rules! recorded {
        ($name:literal) => {
            serde_json::from_str::<Value>(include_str!(concat!(
                "../../../tests/oracles/hooks/claude/",
                $name
            )))
            .unwrap()
        };
    }

    fn tool_input(tool: HookTool, command: Option<&str>, path: Option<&str>) -> HookInput {
        HookInput {
            tool: Some(tool),
            command: command.map(str::to_string),
            paths: path.into_iter().map(str::to_string).collect(),
            ..HookInput::default()
        }
    }

    fn verdict(messages: &[&str], reason: Option<&str>) -> Verdict {
        Verdict {
            messages: messages.iter().map(|text| text.to_string()).collect(),
            block: reason.map(|reason| Block {
                hook: "guard".into(),
                reason: reason.into(),
            }),
        }
    }

    fn answered(event: HookEvent, verdict: &Verdict) -> Value {
        serde_json::from_str(&answer(event, verdict).unwrap()).unwrap()
    }

    #[test]
    fn a_shell_call_gives_the_command() {
        let input = read(HookEvent::PreTool, &recorded!("pre-bash.json")).unwrap();
        let command = Some("echo x > '/work/project/ran.txt'");
        assert_eq!(input, tool_input(HookTool::Shell, command, None));
    }

    #[test]
    fn each_edit_tool_gives_edit_and_the_path() {
        let rust = "/work/project/src/a.rs";
        let notebook = "/work/project/n.ipynb";
        for (event, native, path) in [
            (HookEvent::PreTool, recorded!("pre-write.json"), rust),
            (HookEvent::PreTool, recorded!("pre-edit.json"), rust),
            (
                HookEvent::PreTool,
                recorded!("pre-notebook-edit.json"),
                notebook,
            ),
            (HookEvent::PostTool, recorded!("post-edit.json"), rust),
        ] {
            let expected = tool_input(HookTool::Edit, None, Some(path));
            assert_eq!(read(event, &native).unwrap(), expected, "{native}");
        }
    }

    #[test]
    fn a_read_an_mcp_tool_and_another_known_tool_keep_their_kind() {
        let mut native = recorded!("pre-read.json");
        let path = Some("/work/project/n.ipynb");
        for (name, tool) in [
            ("Read", HookTool::Read),
            ("mcp__docs__find", HookTool::Mcp),
            ("Skill", HookTool::Other),
        ] {
            native["tool_name"] = name.into();
            let input = read(HookEvent::PreTool, &native).unwrap();
            assert_eq!(input, tool_input(tool, None, path));
        }
    }

    #[test]
    fn a_tool_with_a_name_that_horch_does_not_know_is_reported() {
        let mut native = recorded!("pre-read.json");
        native["tool_name"] = "ApplyDiff".into();
        let input = read(HookEvent::PreTool, &native).unwrap();
        assert_eq!(input.tool, Some(HookTool::Other));
        assert_eq!(input.unknown_tool.as_deref(), Some("ApplyDiff"));
    }

    #[test]
    fn only_the_stop_after_a_refusal_has_the_flag() {
        for (native, is_again) in [
            (recorded!("stop-first.json"), false),
            (recorded!("stop-again.json"), true),
        ] {
            let input = read(HookEvent::TurnEnd, &native).unwrap();
            assert_eq!(input.already_refused_stop, is_again);
        }
    }

    #[test]
    fn an_input_without_the_expected_key_is_an_error() {
        for (event, mut native, key) in [
            (HookEvent::PreTool, recorded!("pre-bash.json"), "tool_name"),
            (
                HookEvent::TurnEnd,
                recorded!("stop-first.json"),
                "stop_hook_active",
            ),
        ] {
            native.as_object_mut().unwrap().remove(key);
            let e = read(event, &native).unwrap_err();
            assert!(e.to_string().ends_with(key), "{e}");
        }
    }

    #[test]
    fn a_block_denies_the_tool_and_refuses_the_stop_with_the_whole_text() {
        let blocked = verdict(&["note"], Some("no"));
        assert_eq!(
            answered(HookEvent::PreTool, &blocked),
            json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": "note\nno",
            }})
        );
        assert_eq!(
            answered(HookEvent::TurnEnd, &blocked),
            json!({"decision": "block", "reason": "note\nno"})
        );
    }

    #[test]
    fn a_message_alone_decides_nothing_and_no_text_gives_no_answer() {
        let told = verdict(&["a", "b"], None);
        for (event, name) in [
            (HookEvent::PreTool, "PreToolUse"),
            (HookEvent::PostTool, "PostToolUse"),
        ] {
            let context = json!({"hookEventName": name, "additionalContext": "a\nb"});
            let expected = json!({"hookSpecificOutput": context});
            assert_eq!(answered(event, &told), expected);
            assert_eq!(answer(event, &Verdict::default()), None);
        }
        assert_eq!(
            answered(HookEvent::TurnEnd, &told),
            json!({"systemMessage": "a\nb"})
        );
    }
}
