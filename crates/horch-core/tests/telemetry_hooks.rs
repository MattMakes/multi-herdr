use std::path::{Path, PathBuf};

use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::telemetry::hooks::{self, Hints, HookEvent, HookHarness, HookKind};
use serde_json::{json, Value};

fn at(stamp: &str) -> DateTime<Utc> {
    clock::parse(stamp).unwrap()
}

fn now() -> DateTime<Utc> {
    at("2026-12-10T12:00:00.250Z")
}

fn month(state: &Path, name: &str) -> PathBuf {
    horch_core::telemetry::dir(state).join(format!("hooks-{name}.jsonl"))
}

fn record(state: &Path, harness: HookHarness, payload: &Value) -> Option<HookEvent> {
    record_at(state, harness, None, payload, now())
}

fn record_at(
    state: &Path,
    harness: HookHarness,
    kind: Option<HookKind>,
    payload: &Value,
    when: DateTime<Utc>,
) -> Option<HookEvent> {
    let bytes = serde_json::to_vec(payload).unwrap();
    hooks::record(state, harness, kind, &bytes, &Hints::default(), when).unwrap()
}

fn all(state: &Path) -> Vec<HookEvent> {
    hooks::read_between(
        state,
        at("2026-01-01T00:00:00Z"),
        at("2027-12-31T00:00:00Z"),
    )
}

fn disk(state: &Path) -> String {
    std::fs::read_to_string(month(state, "2026-12")).unwrap()
}

fn secrets() -> Value {
    json!({
        "email": "operator@example.com",
        "account_id": "acct-77-secret",
        "accountUuid": "uuid-secret-1",
        "token": "sk-ant-secret-token",
        "tool_input": {"command": "cat /etc/secret-input"},
        "tool_response": {"stdout": "secret-output-text"},
        "transcript_path": "/home/op/secret-transcript.jsonl",
    })
}

fn with_secrets(mut payload: Value) -> Value {
    let extra = secrets();
    for (k, v) in extra.as_object().unwrap() {
        payload[k] = v.clone();
    }
    payload
}

fn assert_no_secret(text: &str) {
    for needle in [
        "example.com",
        "acct-77",
        "uuid-secret",
        "sk-ant",
        "secret-input",
        "secret-output",
        "secret-transcript",
    ] {
        assert!(!text.contains(needle), "{needle} reached disk: {text}");
    }
}

#[test]
fn a_claude_tool_event_keeps_only_the_allowlisted_fields() {
    let dir = tempfile::tempdir().unwrap();
    let payload = with_secrets(json!({
        "hook_event_name": "PostToolUseFailure",
        "session_id": "s-claude",
        "cwd": "/no/such/project/../project",
        "model": "claude-opus-5-5",
        "tool_name": "B".repeat(120),
        "tool_use_id": "toolu_01",
    }));
    let hints = Hints {
        record_id: Some("rec-1".into()),
        worker_id: Some("w-1".into()),
        role: Some("backend-developer-2".into()),
    };
    let bytes = serde_json::to_vec(&payload).unwrap();
    let got = hooks::record(dir.path(), HookHarness::Claude, None, &bytes, &hints, now())
        .unwrap()
        .unwrap();
    let text = disk(dir.path());
    assert_no_secret(&text);
    let line: Value = serde_json::from_str(text.trim_end()).unwrap();
    let mut keys: Vec<&str> = line
        .as_object()
        .unwrap()
        .keys()
        .map(|k| k.as_str())
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "event_id",
            "harness",
            "kind",
            "model",
            "project",
            "record_id",
            "role",
            "session_id",
            "tool_error",
            "tool_name",
            "ts",
            "worker_id"
        ]
    );
    assert_eq!(line["harness"], "claude");
    assert_eq!(line["kind"], "tool_end");
    assert_eq!(line["tool_error"], true);
    assert_eq!(line["ts"], "2026-12-10T12:00:00.250Z");
    assert_eq!(line["project"], "/no/such/project/../project");
    assert_eq!(got.tool_name.as_deref().unwrap().chars().count(), 80);
    assert_eq!(got.event_id.len(), 24);
    assert!(got
        .event_id
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
}

#[test]
fn a_successful_tool_end_does_not_write_the_error_key() {
    let dir = tempfile::tempdir().unwrap();
    let got = record(
        dir.path(),
        HookHarness::Codex,
        &json!({"hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "c1"}),
    )
    .unwrap();
    assert_eq!(got.kind, HookKind::ToolEnd);
    assert!(!got.tool_error);
    assert!(!disk(dir.path()).contains("tool_error"));
}

#[test]
fn a_prompt_preview_is_one_clean_line_of_200_characters() {
    let dir = tempfile::tempdir().unwrap();
    let prompt = format!("fix\n\n  the\tbug\u{7}\u{1b}[31m now {}", "é".repeat(400));
    let got = record(
        dir.path(),
        HookHarness::Claude,
        &with_secrets(
            json!({"hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": prompt}),
        ),
    )
    .unwrap();
    let preview = got.prompt_preview.unwrap();
    assert!(preview.starts_with("fix the bug[31m now éé"), "{preview}");
    assert_eq!(preview.chars().count(), 200);
    assert!(!preview.chars().any(|c| c.is_control()));
    assert_no_secret(&disk(dir.path()));
}

#[test]
fn an_existing_project_path_is_canonicalized_like_the_task_ledger() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("repo");
    std::fs::create_dir_all(project.join("sub")).unwrap();
    let raw = project.join("sub").join("..");
    let got = record(
        dir.path(),
        HookHarness::Codex,
        &json!({"hook_event_name": "SessionStart", "session_id": "s", "cwd": raw}),
    )
    .unwrap();
    assert_eq!(
        got.project.as_deref(),
        Some(horch_core::taskledger::runs::root_key(&project).as_str())
    );
}

#[test]
fn an_explicit_kind_wins_over_the_payload_event_name() {
    let dir = tempfile::tempdir().unwrap();
    let got = record_at(
        dir.path(),
        HookHarness::Claude,
        Some(HookKind::TurnEnd),
        &json!({"hook_event_name": "SessionEnd", "session_id": "s"}),
        now(),
    )
    .unwrap();
    assert_eq!(got.kind, HookKind::TurnEnd);
}

#[test]
fn every_native_event_name_maps_to_its_kind() {
    use HookHarness::*;
    use HookKind::*;
    let cases = [
        (Claude, "SessionStart", SessionStart),
        (Claude, "UserPromptSubmit", Prompt),
        (Claude, "PreToolUse", ToolStart),
        (Claude, "PostToolUse", ToolEnd),
        (Claude, "PostToolUseFailure", ToolEnd),
        (Claude, "Stop", TurnEnd),
        (Claude, "SessionEnd", SessionEnd),
        (Codex, "SessionStart", SessionStart),
        (Codex, "UserPromptSubmit", Prompt),
        (Codex, "PreToolUse", ToolStart),
        (Codex, "PostToolUse", ToolEnd),
        (Codex, "Stop", TurnEnd),
        (Codex, "SessionEnd", SessionEnd),
    ];
    for (harness, name, kind) in cases {
        let dir = tempfile::tempdir().unwrap();
        let got = record(
            dir.path(),
            harness,
            &json!({"hook_event_name": name, "session_id": "s", "prompt": "p"}),
        );
        assert_eq!(got.map(|e| e.kind), Some(kind), "{name}");
    }
    let antigravity = [
        ("SessionStart", SessionStart),
        ("PreInvocation", Prompt),
        ("PreToolUse", ToolStart),
        ("PostToolUse", ToolEnd),
        ("Stop", TurnEnd),
    ];
    for (name, kind) in antigravity {
        let dir = tempfile::tempdir().unwrap();
        let got = record(
            dir.path(),
            Antigravity,
            &json!({"hookEventName": name, "conversationId": "c", "invocationNum": 0}),
        );
        assert_eq!(got.map(|e| e.kind), Some(kind), "{name}");
    }
    let pi = [
        ("session_start", SessionStart),
        ("input", Prompt),
        ("tool_execution_start", ToolStart),
        ("tool_execution_end", ToolEnd),
        ("agent_settled", TurnEnd),
        ("session_shutdown", SessionEnd),
    ];
    for (name, kind) in pi {
        let dir = tempfile::tempdir().unwrap();
        let got = record(dir.path(), Pi, &json!({"event": name, "session_id": "s"}));
        assert_eq!(got.map(|e| e.kind), Some(kind), "{name}");
    }
}

#[test]
fn antigravity_reads_its_camel_case_payload() {
    let dir = tempfile::tempdir().unwrap();
    let tool = record(
        dir.path(),
        HookHarness::Antigravity,
        &with_secrets(json!({
            "hookEventName": "PostToolUse",
            "conversationId": "conv-1",
            "toolCall": {"name": "run_command", "id": "call-9", "args": {"cmd": "secret-input"}},
            "error": "exit 1",
        })),
    )
    .unwrap();
    assert_eq!(tool.session_id, "conv-1");
    assert_eq!(tool.tool_name.as_deref(), Some("run_command"));
    assert!(tool.tool_error);
    let prompt = record(
        dir.path(),
        HookHarness::Antigravity,
        &json!({"hookEventName": "PreInvocation", "conversationId": "conv-1", "invocationNum": 0, "lastUserInput": "hello  there"}),
    )
    .unwrap();
    assert_eq!(prompt.prompt_preview.as_deref(), Some("hello there"));
    assert_no_secret(&disk(dir.path()));
}

#[test]
fn a_later_antigravity_invocation_is_not_a_prompt() {
    let dir = tempfile::tempdir().unwrap();
    for num in [json!(1), Value::Null] {
        let got = record(
            dir.path(),
            HookHarness::Antigravity,
            &json!({"hookEventName": "PreInvocation", "conversationId": "c", "invocationNum": num, "lastUserInput": "x"}),
        );
        assert_eq!(got, None, "{num}");
    }
    assert!(!month(dir.path(), "2026-12").exists());
}

#[test]
fn pi_drops_a_reload_shutdown_and_an_extension_input() {
    let dir = tempfile::tempdir().unwrap();
    for payload in [
        json!({"event": "session_shutdown", "session_id": "s", "reason": "reload"}),
        json!({"event": "input", "session_id": "s", "source": "extension", "text": "x"}),
    ] {
        assert_eq!(record(dir.path(), HookHarness::Pi, &payload), None);
    }
    let end = record(
        dir.path(),
        HookHarness::Pi,
        &json!({"event": "session_shutdown", "session_id": "s", "reason": "quit"}),
    );
    assert_eq!(end.map(|e| e.kind), Some(HookKind::SessionEnd));
    let tool = record(
        dir.path(),
        HookHarness::Pi,
        &with_secrets(json!({"event": "tool_execution_end", "session_id": "s", "tool_name": "bash", "tool_call_id": "t1", "is_error": true, "cwd": "/p", "model": "m"})),
    )
    .unwrap();
    assert!(tool.tool_error);
    assert_eq!(tool.model.as_deref(), Some("m"));
    let input = record(
        dir.path(),
        HookHarness::Pi,
        &json!({"event": "input", "session_id": "s", "source": "interactive", "text": "go"}),
    )
    .unwrap();
    assert_eq!(input.prompt_preview.as_deref(), Some("go"));
    assert_no_secret(&disk(dir.path()));
}

#[test]
fn a_payload_without_a_session_or_kind_or_json_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let bad: [&[u8]; 4] = [
        b"",
        b"not json",
        br#"{"hook_event_name":"Stop"}"#,
        br#"{"hook_event_name":"Stop","session_id":""}"#,
    ];
    for bytes in bad {
        let got = hooks::record(
            dir.path(),
            HookHarness::Claude,
            None,
            bytes,
            &Hints::default(),
            now(),
        );
        assert!(got.is_err(), "{}", String::from_utf8_lossy(bytes));
    }
    let unknown = br#"{"hook_event_name":"Notification","session_id":"s"}"#;
    assert!(hooks::record(
        dir.path(),
        HookHarness::Claude,
        None,
        unknown,
        &Hints::default(),
        now()
    )
    .is_err());
    assert!(!month(dir.path(), "2026-12").exists());
}

#[cfg(unix)]
#[test]
fn the_month_file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    record(
        dir.path(),
        HookHarness::Claude,
        &json!({"hook_event_name": "Stop", "session_id": "s"}),
    );
    let mode = std::fs::metadata(month(dir.path(), "2026-12"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn only_the_hook_month_file_receives_a_prompt_preview() {
    let dir = tempfile::tempdir().unwrap();
    record(
        dir.path(),
        HookHarness::Claude,
        &json!({"hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": "private words"}),
    );
    let names: Vec<String> = std::fs::read_dir(horch_core::telemetry::dir(dir.path()))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["hooks-2026-12.jsonl"]);
}

#[test]
fn every_line_is_under_4096_bytes_and_an_oversized_line_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for wide in ["x", "\"", "\u{1}", "😀", "\\"] {
        record(
            dir.path(),
            HookHarness::Claude,
            &json!({
                "hook_event_name": "UserPromptSubmit",
                "session_id": "s",
                "prompt": wide.repeat(5000),
                "tool_name": wide.repeat(5000),
            }),
        )
        .unwrap();
    }
    let text = disk(dir.path());
    assert_eq!(text.lines().count(), 5);
    for line in text.split_inclusive('\n') {
        assert!(line.len() < 4096, "{}", line.len());
    }
    let huge = serde_json::to_vec(
        &json!({"hook_event_name": "Stop", "session_id": "s", "cwd": "/p".repeat(3000)}),
    )
    .unwrap();
    assert!(hooks::record(
        dir.path(),
        HookHarness::Claude,
        None,
        &huge,
        &Hints::default(),
        now()
    )
    .is_err());
    assert_eq!(disk(dir.path()).lines().count(), 5);
}

#[test]
fn a_reread_and_a_duplicate_delivery_add_no_record() {
    let dir = tempfile::tempdir().unwrap();
    let payload = json!({"hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "toolu_9"});
    let first = record(dir.path(), HookHarness::Claude, &payload).unwrap();
    let later = record_at(
        dir.path(),
        HookHarness::Claude,
        None,
        &payload,
        at("2026-12-10T12:00:03Z"),
    )
    .unwrap();
    assert_eq!(first.event_id, later.event_id);
    assert_eq!(disk(dir.path()).lines().count(), 2);
    let once = all(dir.path());
    assert_eq!(once.len(), 1);
    assert_eq!(all(dir.path()), once);
    assert_eq!(once[0].event_id, first.event_id);
}

#[test]
fn a_same_millisecond_event_without_a_call_id_gets_a_distinct_id() {
    let dir = tempfile::tempdir().unwrap();
    let payload = json!({"hook_event_name": "Stop", "session_id": "s"});
    let a = record(dir.path(), HookHarness::Claude, &payload).unwrap();
    let b = record(dir.path(), HookHarness::Claude, &payload).unwrap();
    assert_ne!(a.event_id, b.event_id);
    assert_eq!(b.event_id.len(), 24);
    assert_eq!(all(dir.path()).len(), 2);
    let next_ms = record_at(
        dir.path(),
        HookHarness::Claude,
        None,
        &payload,
        at("2026-12-10T12:00:00.251Z"),
    )
    .unwrap();
    let other = tempfile::tempdir().unwrap();
    let alone = record_at(
        other.path(),
        HookHarness::Claude,
        None,
        &payload,
        at("2026-12-10T12:00:00.251Z"),
    )
    .unwrap();
    assert_eq!(next_ms.event_id, alone.event_id);
}

#[test]
fn eight_threads_that_append_at_once_leave_only_intact_lines() {
    const EACH: usize = 50;
    let dir = tempfile::tempdir().unwrap();
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|s| {
        for n in 0..8 {
            let (start, state) = (&start, dir.path());
            s.spawn(move || {
                start.wait();
                for i in 0..EACH {
                    let payload = json!({
                        "hook_event_name": "PreToolUse",
                        "session_id": format!("s{n}"),
                        "tool_name": "Bash",
                        "tool_use_id": format!("t{i}"),
                        "cwd": format!("/{}", "p".repeat(3000)),
                    });
                    record(state, HookHarness::Claude, &payload).unwrap();
                }
            });
        }
    });
    let text = disk(dir.path());
    assert_eq!(text.lines().count(), 8 * EACH);
    for line in text.lines() {
        serde_json::from_str::<HookEvent>(line).unwrap();
    }
    assert_eq!(all(dir.path()).len(), 8 * EACH);
}

#[test]
fn a_read_covers_the_overlapping_months_and_skips_broken_lines() {
    let dir = tempfile::tempdir().unwrap();
    let stop = json!({"hook_event_name": "Stop", "session_id": "s"});
    record_at(
        dir.path(),
        HookHarness::Claude,
        None,
        &stop,
        at("2026-11-30T23:59:59Z"),
    );
    record_at(
        dir.path(),
        HookHarness::Claude,
        None,
        &stop,
        at("2026-12-01T00:00:01Z"),
    );
    record_at(
        dir.path(),
        HookHarness::Claude,
        None,
        &stop,
        at("2027-01-02T00:00:00Z"),
    );
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(month(dir.path(), "2026-12"))
        .unwrap();
    std::io::Write::write_all(&mut file, b"{broken\n{\"event_id\":\"x\"}\n").unwrap();
    let got = hooks::read_between(
        dir.path(),
        at("2026-11-30T12:00:00Z"),
        at("2026-12-31T00:00:00Z"),
    );
    let stamps: Vec<&str> = got.iter().map(|e| e.ts.as_str()).collect();
    assert_eq!(
        stamps,
        ["2026-11-30T23:59:59.000Z", "2026-12-01T00:00:01.000Z"]
    );
}

#[test]
fn prune_deletes_each_month_whose_last_day_is_over_400_days_old() {
    let dir = tempfile::tempdir().unwrap();
    let telemetry = horch_core::telemetry::dir(dir.path());
    std::fs::create_dir_all(&telemetry).unwrap();
    for name in [
        "hooks-2025-10.jsonl",
        "hooks-2025-11.jsonl",
        "hooks-2026-12.jsonl",
        "invocations-2025-01.jsonl",
    ] {
        std::fs::write(telemetry.join(name), "").unwrap();
    }
    assert_eq!(hooks::HOOK_RETENTION_DAYS, 400);
    assert_eq!(hooks::prune(dir.path(), now()).unwrap(), 1);
    let mut left: Vec<String> = std::fs::read_dir(&telemetry)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "hooks-2025-11.jsonl",
            "hooks-2026-12.jsonl",
            "invocations-2025-01.jsonl"
        ]
    );
    assert_eq!(hooks::prune(&dir.path().join("missing"), now()).unwrap(), 0);
}

fn prompt_at(state: &Path, session: &str, when: &str) -> HookEvent {
    let payload =
        json!({"hook_event_name": "UserPromptSubmit", "session_id": session, "prompt": "go"});
    record_at(state, HookHarness::Claude, None, &payload, at(when)).unwrap()
}

fn ids(tail: &hooks::HookTail) -> Vec<&str> {
    tail.rows().iter().map(|e| e.event_id.as_str()).collect()
}

#[test]
fn a_restarted_tail_reads_each_event_once() {
    let dir = tempfile::tempdir().unwrap();
    let first = prompt_at(dir.path(), "s-1", "2026-12-10T10:00:00Z");
    let second = prompt_at(dir.path(), "s-1", "2026-12-10T11:00:00Z");
    let line = serde_json::to_string(&first).unwrap() + "\n";
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(month(dir.path(), "2026-12"))
        .unwrap();
    std::io::Write::write_all(&mut f, line.as_bytes()).unwrap();
    let mut tail = hooks::HookTail::default();
    assert!(tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), [first.event_id.as_str(), &second.event_id]);
    assert!(!tail.tick(dir.path(), now()), "no new byte, no change");
    let mut restarted = hooks::HookTail::default();
    restarted.tick(dir.path(), now());
    assert_eq!(ids(&restarted), ids(&tail));
}

#[test]
fn a_line_written_after_the_last_tick_shows_on_the_next_tick() {
    let dir = tempfile::tempdir().unwrap();
    let first = prompt_at(dir.path(), "s-1", "2026-12-10T10:00:00Z");
    let mut tail = hooks::HookTail::default();
    tail.tick(dir.path(), now());
    let later = prompt_at(dir.path(), "s-2", "2026-12-10T11:00:00Z");
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(month(dir.path(), "2026-12"))
        .unwrap();
    std::io::Write::write_all(&mut f, b"{\"event_id\":\"half").unwrap();
    assert!(tail.tick(dir.path(), now()));
    assert_eq!(ids(&tail), [first.event_id.as_str(), &later.event_id]);
    std::io::Write::write_all(&mut f, b"\"}\n").unwrap();
    assert!(!tail.tick(dir.path(), now()), "a broken line adds no row");
}

#[test]
fn an_event_older_than_35_days_leaves_memory_and_stays_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let old = prompt_at(dir.path(), "s-old", "2026-11-04T11:00:00Z");
    let kept = prompt_at(dir.path(), "s-new", "2026-11-06T11:00:00Z");
    assert_eq!(hooks::HOOK_MEMORY_DAYS, 35);
    let mut tail = hooks::HookTail::default();
    tail.tick(dir.path(), at("2026-12-01T12:00:00Z"));
    assert_eq!(ids(&tail), [old.event_id.as_str(), &kept.event_id]);
    assert!(tail.tick(dir.path(), now()), "the eviction is a change");
    assert_eq!(ids(&tail), [kept.event_id.as_str()]);
    let on_disk: Vec<String> = all(dir.path()).into_iter().map(|e| e.event_id).collect();
    assert_eq!(on_disk, [old.event_id, kept.event_id]);
}
