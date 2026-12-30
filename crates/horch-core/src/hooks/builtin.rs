use std::time::{Duration, Instant};

use super::{check_ran_tests, keep_landed_work, rust_format, turn_gate, Call, Ended};
use crate::roster::hooks::{BuiltinHook, HookEntry, HookEvent};

pub fn about(hook: BuiltinHook) -> (HookEvent, &'static str) {
    match hook {
        BuiltinHook::TurnGate => (
            HookEvent::TurnEnd,
            "a worker does not end its turn while its task is working and nothing wakes it",
        ),
        BuiltinHook::KeepLandedWork => (
            HookEvent::PreFinish,
            "a branch does not revert files that other tasks landed",
        ),
        BuiltinHook::CheckRanTests => (
            HookEvent::PostCheck,
            "a check that passed ran at least 1 test",
        ),
        BuiltinHook::RustFormat => (HookEvent::PreFinish, "the changed Rust files are formatted"),
    }
}

pub(super) fn run(hook: BuiltinHook, call: &Call<'_>, entry: &HookEntry) -> Ended {
    let limit = Instant::now() + Duration::from_secs(u64::from(entry.timeout_s));
    let deadline = call.ends_at.map_or(limit, |end| limit.min(end));
    match hook {
        BuiltinHook::TurnGate => turn_gate::run(call, deadline),
        BuiltinHook::KeepLandedWork => keep_landed_work::run(call, deadline),
        BuiltinHook::CheckRanTests => check_ran_tests::run(call, deadline),
        BuiltinHook::RustFormat => rust_format::run(call, deadline),
    }
}
