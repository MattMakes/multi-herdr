use std::time::Duration;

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
    match hook {
        BuiltinHook::TurnGate => turn_gate::run(call),
        BuiltinHook::KeepLandedWork => keep_landed_work::run(call),
        BuiltinHook::CheckRanTests => check_ran_tests::run(call),
        BuiltinHook::RustFormat => {
            rust_format::run(call, Duration::from_secs(u64::from(entry.timeout_s)))
        }
    }
}
