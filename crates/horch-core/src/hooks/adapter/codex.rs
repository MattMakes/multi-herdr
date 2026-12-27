use anyhow::Result;
use serde_json::Value;

use crate::hooks::{HookInput, Verdict};
use crate::roster::hooks::HookEvent;

pub(super) fn read(_event: HookEvent, _native: &Value) -> Result<HookInput> {
    Ok(HookInput::default())
}

pub(super) fn answer(_event: HookEvent, _verdict: &Verdict) -> Option<String> {
    None
}
