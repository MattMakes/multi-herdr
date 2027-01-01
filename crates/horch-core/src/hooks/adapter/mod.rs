pub(crate) mod antigravity;
pub(crate) mod claude;
mod codex;
mod pi;

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use super::levels::merged;
use super::spec::{Session, RUNNER_FAILED};
use super::text::quoted;
use super::{HookInput, Verdict};
use crate::harness::HarnessKind;
use crate::roster::hooks::HookEvent;

pub(crate) fn native_commands(horch: &Path, spec_path: &Path) -> Result<Vec<(HookEvent, String)>> {
    let session = Session::read(spec_path)?;
    let mut events: Vec<HookEvent> = merged(&session.levels())
        .into_iter()
        .map(|hook| hook.event)
        .filter(|event| event.is_native())
        .collect();
    events.dedup();
    let failed = spec_path.with_file_name(RUNNER_FAILED);
    let (horch, spec, failed) = (quoted(horch), quoted(spec_path), quoted(&failed));
    let command = |event: HookEvent| {
        let event = event.as_str();
        format!(
            "{horch} hook run --spec {spec} --event {event} 2>/dev/null \
             || touch {failed} 2>/dev/null || true"
        )
    };
    Ok(events.into_iter().map(|e| (e, command(e))).collect())
}

pub(crate) fn session_start_command(
    horch: &Path,
    worker_id: Option<&str>,
    record_id: Option<&str>,
) -> String {
    let mut command = format!("{} hook session-start", quoted(horch));
    for (flag, id) in [("--worker-id", worker_id), ("--record-id", record_id)] {
        if let Some(id) = id {
            command.push_str(&format!(" {flag} {}", quoted(Path::new(id))));
        }
    }
    command.push_str(" 2>/dev/null || true");
    command
}

struct Adapter {
    harness: HarnessKind,
    read: fn(HookEvent, &Value) -> Result<HookInput>,
    answer: fn(HookEvent, &Verdict) -> Option<String>,
}

const ADAPTERS: [Adapter; 4] = [
    Adapter {
        harness: HarnessKind::Claude,
        read: claude::read,
        answer: claude::answer,
    },
    Adapter {
        harness: HarnessKind::Codex,
        read: codex::read,
        answer: codex::answer,
    },
    Adapter {
        harness: HarnessKind::Antigravity,
        read: antigravity::read,
        answer: antigravity::answer,
    },
    Adapter {
        harness: HarnessKind::Pi,
        read: pi::read,
        answer: pi::answer,
    },
];

pub(super) fn read_input(
    harness: HarnessKind,
    event: HookEvent,
    bytes: &[u8],
) -> Result<HookInput> {
    let adapter = of(harness).with_context(|| format!("{harness} has no native hooks"))?;
    let native = serde_json::from_slice(bytes).context("the input of the harness is not JSON")?;
    (adapter.read)(event, &native)
}

pub(super) fn answer(harness: HarnessKind, event: HookEvent, verdict: &Verdict) -> Option<String> {
    (of(harness)?.answer)(event, verdict)
}

fn of(harness: HarnessKind) -> Option<&'static Adapter> {
    ADAPTERS.iter().find(|adapter| adapter.harness == harness)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_harness_with_native_hooks_has_an_adapter() {
        for harness in HarnessKind::ALL {
            assert_eq!(
                of(*harness).is_some(),
                harness.capabilities().native_hooks,
                "{harness}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_runner_that_does_not_start_exits_0_and_leaves_a_mark_beside_the_spec() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("it's a $HOME `x`");
        std::fs::create_dir(&folder).unwrap();
        let spec = folder.join("spec.json");
        let hooks = json!({"turn_end": [{"use": "turn-gate"}]});
        let text = json!({
            "version": 1, "harness": "claude", "persona": "opus", "role": "opus-1",
            "record_id": "r", "worker_id": null, "ledger": "/l", "workdir": "/w",
            "run_limit": "unlimited", "levels": {"base": hooks, "teammate": hooks},
        });
        std::fs::write(&spec, text.to_string()).unwrap();
        let commands = native_commands(&folder.join("no horch"), &spec).unwrap();
        let [(HookEvent::TurnEnd, command)] = commands.as_slice() else {
            panic!("{commands:?}");
        };
        let ran = std::process::Command::new("/bin/sh")
            .args(["-c", command])
            .output()
            .unwrap();
        assert!(ran.status.success(), "{ran:?}");
        assert!(ran.stdout.is_empty() && ran.stderr.is_empty(), "{ran:?}");
        assert!(folder.join("runner-failed").exists());
    }
}
