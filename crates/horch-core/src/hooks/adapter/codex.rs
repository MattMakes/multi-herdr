use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use super::claude;
use crate::hooks::{text, Block, HookInput, Verdict};
use crate::roster::hooks::{HookEvent, HookTool};

pub(super) fn read(event: HookEvent, native: &Value) -> Result<HookInput> {
    if event == HookEvent::TurnEnd {
        return Ok(HookInput {
            already_refused_stop: native["stop_hook_active"]
                .as_bool()
                .context("the input of Codex has no stop_hook_active")?,
            ..HookInput::default()
        });
    }
    let name = text_of(native, "tool_name")?;
    let known = tool_of(name);
    let tool = known.unwrap_or(HookTool::Other);
    let command = native["tool_input"]["command"].as_str();
    Ok(HookInput {
        tool: Some(tool),
        unknown_tool: known.is_none().then(|| name.to_string()),
        command: command
            .filter(|_| tool == HookTool::Shell)
            .map(str::to_string),
        paths: match command {
            Some(patch) if tool == HookTool::Edit => {
                patched_files(patch, Path::new(text_of(native, "cwd")?))
            }
            _ => Vec::new(),
        },
        ..HookInput::default()
    })
}

pub(super) fn answer(event: HookEvent, verdict: &Verdict) -> Option<String> {
    claude::answer(event, &with_a_reason(verdict))
}

fn with_a_reason(verdict: &Verdict) -> Verdict {
    let mut verdict = verdict.clone();
    if let Some(Block { hook, reason }) = &mut verdict.block {
        if reason.trim().is_empty() {
            *reason = text::line(hook, "it gave no reason");
        }
    }
    verdict
}

fn text_of<'a>(native: &'a Value, key: &str) -> Result<&'a str> {
    native[key]
        .as_str()
        .with_context(|| format!("the input of Codex has no {key}"))
}

fn tool_of(name: &str) -> Option<HookTool> {
    const OTHER: [&str; 18] = [
        "close_agent",
        "get_context_remaining",
        "image_generation",
        "list_agents",
        "list_mcp_resource_templates",
        "list_mcp_resources",
        "read_mcp_resource",
        "request_permissions",
        "request_user_input",
        "send_input",
        "send_message",
        "sleep",
        "spawn_agent",
        "tool_search",
        "update_plan",
        "view_image",
        "wait",
        "web_search",
    ];
    match name {
        "Bash" | "exec_command" => Some(HookTool::Shell),
        "apply_patch" => Some(HookTool::Edit),
        _ if name.starts_with("mcp__") => Some(HookTool::Mcp),
        _ => OTHER.contains(&name).then_some(HookTool::Other),
    }
}

fn patched_files(patch: &str, cwd: &Path) -> Vec<String> {
    const FILE_LINES: [&str; 4] = [
        "*** Add File: ",
        "*** Update File: ",
        "*** Delete File: ",
        "*** Move to: ",
    ];
    patch
        .lines()
        .filter_map(|line| FILE_LINES.iter().find_map(|start| line.strip_prefix(start)))
        .map(|file| cwd.join(file.trim()).to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::hooks::Block;
    use crate::roster::hooks::HookTool;

    macro_rules! recorded {
        ($name:literal) => {
            serde_json::from_str::<Value>(include_str!(concat!(
                "../../../tests/oracles/hooks/codex/",
                $name
            )))
            .unwrap()
        };
    }

    fn shell(command: &str) -> HookInput {
        HookInput {
            tool: Some(HookTool::Shell),
            command: Some(command.into()),
            ..HookInput::default()
        }
    }

    fn edit(paths: &[&str]) -> HookInput {
        HookInput {
            tool: Some(HookTool::Edit),
            paths: paths.iter().map(|path| path.to_string()).collect(),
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
    fn a_shell_call_gives_the_command_under_both_tool_names() {
        for (event, mut native) in [
            (HookEvent::PreTool, recorded!("pre-bash.json")),
            (HookEvent::PostTool, recorded!("post-bash.json")),
        ] {
            assert_eq!(read(event, &native).unwrap(), shell("echo hi"));
            native["tool_name"] = "exec_command".into();
            assert_eq!(read(event, &native).unwrap(), shell("echo hi"));
        }
    }

    #[test]
    fn a_patch_is_an_edit_of_each_file_that_it_names_and_not_a_command() {
        let files = edit(&["/work/project/a.rs", "/work/project/src/b.rs"]);
        for (event, native) in [
            (HookEvent::PreTool, recorded!("pre-apply-patch.json")),
            (HookEvent::PostTool, recorded!("post-apply-patch.json")),
        ] {
            assert_eq!(read(event, &native).unwrap(), files);
        }
    }

    #[test]
    fn a_patch_names_deleted_and_moved_files_and_no_file_of_its_content() {
        let mut native = recorded!("pre-apply-patch.json");
        native["tool_input"]["command"] = "*** Begin Patch\n*** Delete File: /other/gone.rs\n\
             *** Update File: old.rs\n*** Move to: new name.rs\n@@\n+*** Add File: text.rs\n\
             *** End Patch"
            .into();
        let input = read(HookEvent::PreTool, &native).unwrap();
        let named = [
            "/other/gone.rs",
            "/work/project/old.rs",
            "/work/project/new name.rs",
        ];
        assert_eq!(input, edit(&named));
    }

    #[test]
    fn a_tool_with_a_name_that_horch_does_not_know_is_reported() {
        let mut native = recorded!("pre-bash.json");
        native["tool_name"] = "edit_file".into();
        let input = read(HookEvent::PreTool, &native).unwrap();
        assert_eq!(input.tool, Some(HookTool::Other));
        assert_eq!(input.unknown_tool.as_deref(), Some("edit_file"));
    }

    #[test]
    fn an_mcp_tool_and_an_unknown_tool_give_no_command() {
        let mut native = recorded!("pre-bash.json");
        for (name, tool) in [
            ("mcp__docs__find", HookTool::Mcp),
            ("update_plan", HookTool::Other),
        ] {
            native["tool_name"] = name.into();
            let input = read(HookEvent::PreTool, &native).unwrap();
            assert_eq!((input.tool, input.command), (Some(tool), None));
        }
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
            (HookEvent::PreTool, recorded!("pre-apply-patch.json"), "cwd"),
            (
                HookEvent::TurnEnd,
                recorded!("stop-first.json"),
                "stop_hook_active",
            ),
        ] {
            native.as_object_mut().unwrap().remove(key);
            let e = read(event, &native).unwrap_err();
            assert_eq!(e.to_string(), format!("the input of Codex has no {key}"));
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
    fn a_block_without_a_text_still_gives_the_reason_that_codex_requires() {
        let blocked = verdict(&[], Some(" "));
        let denied = answered(HookEvent::PreTool, &blocked);
        let reason = "hook guard: it gave no reason";
        assert_eq!(
            denied["hookSpecificOutput"]["permissionDecisionReason"],
            reason
        );
        assert_eq!(answered(HookEvent::TurnEnd, &blocked)["reason"], reason);
    }

    #[test]
    fn a_message_alone_decides_nothing_and_no_text_gives_no_answer() {
        let told = verdict(&["a", "b"], None);
        let context = json!({"hookEventName": "PostToolUse", "additionalContext": "a\nb"});
        assert_eq!(
            answered(HookEvent::PostTool, &told),
            json!({"hookSpecificOutput": context})
        );
        assert_eq!(
            answered(HookEvent::TurnEnd, &told),
            json!({"systemMessage": "a\nb"})
        );
        assert_eq!(answer(HookEvent::TurnEnd, &Verdict::default()), None);
    }
}
