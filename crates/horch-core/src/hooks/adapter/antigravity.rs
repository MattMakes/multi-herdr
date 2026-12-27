use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};

use super::native_commands;
use crate::hooks::{HookInput, Verdict};
use crate::roster::hooks::{HookEvent, HookTool};

const HOOK_LIMIT_S: u32 = 15;

pub(crate) fn named_hook(horch: &Path, spec_path: &Path) -> Result<Option<(String, Value)>> {
    let events: Map<String, Value> = native_commands(horch, spec_path)?
        .into_iter()
        .filter_map(|(event, command)| {
            let handler = json!({"type": "command", "command": command, "timeout": HOOK_LIMIT_S});
            let entry = match event {
                HookEvent::TurnEnd => handler,
                _ => json!({"matcher": "*", "hooks": [handler]}),
            };
            Some((native_name(event)?.to_string(), json!([entry])))
        })
        .collect();
    Ok((!events.is_empty()).then(|| (new_name(), Value::Object(events))))
}

pub(super) fn read(event: HookEvent, native: &Value) -> Result<HookInput> {
    if event == HookEvent::TurnEnd {
        return Ok(HookInput {
            already_refused_stop: native["continuationActive"]
                .as_bool()
                .context("the input of agy has no continuationActive")?,
            ..HookInput::default()
        });
    }
    let call = &native["toolCall"];
    let name = call["name"]
        .as_str()
        .context("the input of agy has no toolCall.name")?;
    let text = |key: &str| call["args"][key].as_str().map(str::to_string);
    let tool = tool_of(name);
    Ok(HookInput {
        tool: Some(tool.unwrap_or(HookTool::Other)),
        unknown_tool: tool.is_none().then(|| name.to_string()),
        command: text("CommandLine").filter(|_| tool == Some(HookTool::Shell)),
        paths: ["Path", "TargetFile", "AbsolutePath"]
            .into_iter()
            .filter_map(text)
            .collect(),
        ..HookInput::default()
    })
}

pub(super) fn answer(event: HookEvent, verdict: &Verdict) -> Option<String> {
    let block = verdict.block.as_ref()?;
    let decision = match event {
        HookEvent::PreTool => "deny",
        HookEvent::TurnEnd => "continue",
        _ => return None,
    };
    let lines: Vec<&str> = verdict
        .messages
        .iter()
        .chain([&block.reason])
        .map(String::as_str)
        .collect();
    Some(json!({"decision": decision, "reason": lines.join("\n")}).to_string())
}

fn new_name() -> String {
    let random = uuid::Uuid::new_v4().simple().to_string();
    format!("horch-{}", &random[..8])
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
    match name {
        "run_command" => Some(HookTool::Shell),
        "write_file"
        | "edit_file"
        | "write_to_file"
        | "replace_file_content"
        | "multi_replace_file_content" => Some(HookTool::Edit),
        "read_file" | "view_file" => Some(HookTool::Read),
        "call_mcp_tool" => Some(HookTool::Mcp),
        "ask_question" | "define_subagent" | "invoke_subagent" | "list_resources"
        | "manage_subagents" | "manage_task" | "read_resource" | "run_workflow" | "schedule"
        | "search_web" | "send_message" | "swarm" | "update_steps" => Some(HookTool::Other),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Deserialize;

    use super::*;
    use crate::hooks::Block;

    macro_rules! recorded {
        ($name:literal) => {
            serde_json::from_str::<Value>(include_str!(concat!(
                "../../../tests/oracles/hooks/antigravity/",
                $name
            )))
            .unwrap()
        };
    }

    #[derive(Deserialize)]
    struct Offered {
        tools: BTreeMap<String, HookTool>,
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
        let input = read(HookEvent::PreTool, &recorded!("pre-run-command.json")).unwrap();
        let command = Some("echo x > '/work/project/ran.txt'");
        assert_eq!(input, tool_input(HookTool::Shell, command, None));
    }

    #[test]
    fn each_recorded_file_tool_gives_its_kind_and_the_path() {
        for (event, native, tool) in [
            (
                HookEvent::PreTool,
                recorded!("pre-write-file.json"),
                HookTool::Edit,
            ),
            (
                HookEvent::PreTool,
                recorded!("pre-edit-file.json"),
                HookTool::Edit,
            ),
            (
                HookEvent::PreTool,
                recorded!("pre-edit-file-list.json"),
                HookTool::Edit,
            ),
            (
                HookEvent::PostTool,
                recorded!("post-edit-file.json"),
                HookTool::Edit,
            ),
            (
                HookEvent::PreTool,
                recorded!("pre-read-file.json"),
                HookTool::Read,
            ),
        ] {
            let expected = tool_input(tool, None, Some("/work/project/src/a.rs"));
            assert_eq!(read(event, &native).unwrap(), expected, "{native}");
        }
    }

    #[test]
    fn each_edit_tool_of_the_older_set_gives_edit_and_the_target_file() {
        let mut native = recorded!("pre-write-file.json");
        native["toolCall"]["args"] = json!({"TargetFile": "/work/a.rs"});
        for name in [
            "write_to_file",
            "replace_file_content",
            "multi_replace_file_content",
        ] {
            native["toolCall"]["name"] = name.into();
            let input = read(HookEvent::PreTool, &native).unwrap();
            let expected = tool_input(HookTool::Edit, None, Some("/work/a.rs"));
            assert_eq!(input, expected, "{name}");
        }
    }

    #[test]
    fn an_mcp_call_gives_mcp() {
        let input = read(HookEvent::PreTool, &recorded!("pre-call-mcp-tool.json")).unwrap();
        assert_eq!(input, tool_input(HookTool::Mcp, None, None));
    }

    #[test]
    fn each_tool_that_agy_offers_has_the_recorded_kind() {
        let offered: Offered = serde_json::from_value(recorded!("offered-tools.json")).unwrap();
        for (name, kind) in offered.tools {
            assert_eq!(tool_of(&name), Some(kind), "{name}");
        }
    }

    #[test]
    fn a_tool_that_horch_does_not_know_is_named_and_keeps_its_path() {
        let mut native = recorded!("pre-write-file.json");
        native["toolCall"]["name"] = "patch_file".into();
        let expected = HookInput {
            unknown_tool: Some("patch_file".into()),
            ..tool_input(HookTool::Other, None, Some("/work/project/src/a.rs"))
        };
        assert_eq!(read(HookEvent::PreTool, &native).unwrap(), expected);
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
        for (event, key) in [
            (HookEvent::PreTool, "toolCall.name"),
            (HookEvent::PostTool, "toolCall.name"),
            (HookEvent::TurnEnd, "continuationActive"),
        ] {
            let e = read(event, &json!({"toolCall": {}})).unwrap_err();
            assert!(e.to_string().ends_with(key), "{e}");
        }
    }

    #[test]
    fn a_block_denies_the_tool_and_continues_the_turn_with_the_whole_text() {
        let blocked = verdict(&["note"], Some("no"));
        for (event, decision) in [
            (HookEvent::PreTool, "deny"),
            (HookEvent::TurnEnd, "continue"),
        ] {
            assert_eq!(
                answered(event, &blocked),
                json!({"decision": decision, "reason": "note\nno"})
            );
        }
    }

    #[test]
    fn a_message_alone_gives_no_answer_because_agy_has_no_field_for_it() {
        for event in [HookEvent::PreTool, HookEvent::PostTool, HookEvent::TurnEnd] {
            assert_eq!(answer(event, &verdict(&["a"], None)), None, "{event:?}");
        }
    }
}
