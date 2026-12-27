mod antigravity;
pub(crate) mod claude;
mod codex;
mod pi;

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use super::levels::merged;
use super::spec::Session;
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
    let failed = spec_path.with_file_name("runner-failed");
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
}
