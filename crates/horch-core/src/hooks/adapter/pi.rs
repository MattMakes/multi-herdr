use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::hooks::{HookInput, Verdict};
use crate::roster::hooks::{HookEvent, HookTool};

pub(super) fn read(event: HookEvent, native: &Value) -> Result<HookInput> {
    if event == HookEvent::TurnEnd {
        return Ok(HookInput {
            already_refused_stop: native["stopHookActive"]
                .as_bool()
                .context("the input of pi has no stopHookActive")?,
            ..HookInput::default()
        });
    }
    let name = native["toolName"]
        .as_str()
        .context("the input of pi has no toolName")?;
    let text = |key: &str| native["input"][key].as_str().map(str::to_string);
    let known = tool_of(name);
    let tool = known.unwrap_or(HookTool::Other);
    Ok(HookInput {
        tool: Some(tool),
        unknown_tool: known.is_none().then(|| name.to_string()),
        command: text("command").filter(|_| tool == HookTool::Shell),
        paths: text("path").into_iter().collect(),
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
    let entry = json!({
        "type": "custom_message",
        "customType": "horch-hook",
        "content": text,
        "display": true,
    });
    let answer = match (event, is_blocked) {
        (HookEvent::PreTool, true) => json!({"block": true, "reason": text}),
        (HookEvent::TurnEnd, true) => json!({"continue": true, "entries": [entry]}),
        _ => json!({"entries": [entry]}),
    };
    Some(answer.to_string())
}

fn tool_of(name: &str) -> Option<HookTool> {
    match name {
        "bash" => Some(HookTool::Shell),
        "edit" | "write" => Some(HookTool::Edit),
        "read" => Some(HookTool::Read),
        "find" | "grep" | "ls" => Some(HookTool::Other),
        _ if name.starts_with("mcp__") => Some(HookTool::Mcp),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::Block;
    use crate::roster::hooks::HookTool;

    macro_rules! recorded {
        ($name:literal) => {
            serde_json::from_str::<Value>(include_str!(concat!(
                "../../../tests/oracles/hooks/pi/",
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
        serde_json::from_str(&answer(event, verdict).expect("an answer")).unwrap()
    }

    #[test]
    fn a_bash_call_gives_the_command() {
        let input = read(HookEvent::PreTool, &recorded!("pre-bash.json")).unwrap();
        let command = Some("echo x > ran.txt");
        assert_eq!(input, tool_input(HookTool::Shell, command, None));
    }

    #[test]
    fn edit_and_write_give_edit_and_the_path() {
        let (a, b) = ("/work/project/src/a.rs", "/work/project/src/b.rs");
        for (event, native, path) in [
            (HookEvent::PreTool, recorded!("pre-edit.json"), a),
            (HookEvent::PreTool, recorded!("pre-write.json"), b),
            (HookEvent::PostTool, recorded!("post-edit.json"), a),
        ] {
            let expected = tool_input(HookTool::Edit, None, Some(path));
            assert_eq!(read(event, &native).unwrap(), expected, "{native}");
        }
    }

    #[test]
    fn a_read_an_mcp_tool_and_another_known_tool_keep_their_kind() {
        let mut native = recorded!("pre-read.json");
        let path = Some("/work/project/src/a.rs");
        for (name, tool) in [
            ("read", HookTool::Read),
            ("mcp__docs__find", HookTool::Mcp),
            ("grep", HookTool::Other),
        ] {
            native["toolName"] = name.into();
            let input = read(HookEvent::PreTool, &native).unwrap();
            assert_eq!(input, tool_input(tool, None, path));
        }
    }

    #[test]
    fn a_tool_with_a_name_that_horch_does_not_know_is_reported() {
        let mut native = recorded!("pre-read.json");
        native["toolName"] = "apply_diff".into();
        let input = read(HookEvent::PreTool, &native).unwrap();
        assert_eq!(input.tool, Some(HookTool::Other));
        assert_eq!(input.unknown_tool.as_deref(), Some("apply_diff"));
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
            (HookEvent::PreTool, "toolName"),
            (HookEvent::TurnEnd, "stopHookActive"),
        ] {
            let e = read(event, &serde_json::json!({})).unwrap_err();
            assert!(e.to_string().ends_with(key), "{e}");
        }
    }

    #[test]
    fn a_block_denies_the_tool_and_refuses_the_stop_with_the_whole_text() {
        let blocked = verdict(&["note"], Some("no"));
        assert_eq!(
            answered(HookEvent::PreTool, &blocked),
            recorded!("answer-deny.json")
        );
        assert_eq!(
            answered(HookEvent::TurnEnd, &blocked),
            recorded!("answer-refuse.json")
        );
    }

    #[test]
    fn a_message_alone_decides_nothing_and_no_text_gives_no_answer() {
        let told = verdict(&["a", "b"], None);
        for event in [HookEvent::PreTool, HookEvent::PostTool, HookEvent::TurnEnd] {
            assert_eq!(answered(event, &told), recorded!("answer-tell.json"));
            assert_eq!(answer(event, &Verdict::default()), None);
        }
    }
}
