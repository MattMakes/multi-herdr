use std::path::{Path, PathBuf};

use horch_core::{execution::SessionMode, prompts, roster::Roster};
use serde_json::json;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn quota_captures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet18-quota")
}

fn worker() -> String {
    let r = Roster::builtin().unwrap();
    crate::common::worker_prompt(
        &r,
        r.require("sonnet").unwrap(),
        "s-1",
        "test",
        &SessionMode::Fresh(None),
    )
    .unwrap()
}

#[test]
fn g57_orchestrator_resume_has_command_card() {
    let r = Roster::builtin().unwrap();
    let p = prompts::context_message(
        &r,
        "resume-orchestrator",
        &[("handoff", "handoff.md")].into(),
    )
    .unwrap();
    assert!(p.contains("horch note --fact"));
    assert!(!p.contains('\n'));
}

#[test]
fn g58_codex_description_states_current_boundaries() {
    let r = Roster::builtin().unwrap();
    let mut codex = 0;
    for n in r.names() {
        let t = r.require(n).unwrap();
        if t.agent.as_str() == "codex" {
            codex += 1;
            assert!(t.brief_description.contains(".git"), "{n}");
        }
    }
    assert!(codex > 0, "the roster has no codex teammate");
}

#[test]
fn g63_worker_has_questions_background_and_one_done() {
    let p = worker();
    for s in [
        "reversible",
        "waiting: <what>",
        "[crushed]",
        "exact command",
        "every ticket step",
        "NOTE: The report",
    ] {
        assert!(p.contains(s), "missing {s}");
    }
    assert!(!p.contains("or background tasks"));
}

#[test]
fn g64_orchestrator_delegates_verification() {
    let r = Roster::builtin().unwrap();
    let p = prompts::agent_prompt(&r, r.require("orchestrator").unwrap(), "orchestrator").unwrap();
    assert!(p.contains("verified"));
    assert!(p.contains("horch ledger steps"));
    assert!(!p.contains("Run the\n   tests the plan names"));
}

#[test]
fn g57_overlay_missing_orchestrator_resume_fails_check() {
    let dir = tempfile::tempdir().unwrap();
    let bases = dir.path().join("_base");
    std::fs::create_dir(&bases).unwrap();
    let original =
        std::fs::read_to_string(repo_root().join("teammates/_base/context-messages.md")).unwrap();
    let without = original
        .lines()
        .filter(|l| !l.starts_with("  resume-orchestrator:"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(bases.join("context-messages.md"), without).unwrap();
    let r = Roster::load_layered(None, None, dir.path().to_str()).unwrap();
    assert!(
        r.check().iter().any(|s| s.contains("resume-orchestrator")),
        "{:?}",
        r.check()
    );
}

#[test]
fn g56_facts_expire_oldest_and_refuse_multiline() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let state = dir.path().join("state");
    for i in 0..105 {
        assert!(horch_core::project_notes::record(&state, &project, &format!("fact {i}")).unwrap());
    }
    let facts = horch_core::project_notes::read(&state, &project).unwrap();
    assert_eq!(facts.len(), 100);
    assert_eq!(facts.first().unwrap(), "fact 5");
    assert_eq!(facts.last().unwrap(), "fact 104");
    assert!(horch_core::project_notes::record(&state, &project, "two\nlines").is_err());
}

#[test]
fn g64_skill_states_each_delegation_and_reporting_rule_within_budget() {
    let s = std::fs::read_to_string(repo_root().join("skills/orchestrate/SKILL.md")).unwrap();
    assert!(s.len() <= 12288);
    for required in [
        "verified (with evidence) or not verified",
        "failed commands and deliveries as failed",
        "Your own checks only read",
        "Delegate landing, installs, cleanup",
        "Do not re-run the tests",
        "give `horch ledger run gate` to 1 worker",
        "1 unit per item",
        "active runs",
        "live orchestrators",
        "open project PRs",
        "horch peek",
        "only DONE path",
    ] {
        assert!(s.contains(required), "missing {required}");
    }
    for forbidden in [
        "Land the branch, or",
        "Run the full verification yourself",
        "when to send `horch tell orchestrator`",
        "Send DONE: when the tests pass",
    ] {
        assert!(!s.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn g63_warning_is_one_line_and_offers_finish_when_done() {
    let r = Roster::builtin().unwrap();
    let vars = [
        ("role", "s-1"),
        ("tokens", "100"),
        ("threshold", "90"),
        ("handoff", "handoff.md"),
    ]
    .into();
    let p = prompts::context_message(&r, "warning", &vars).unwrap();
    assert!(!p.contains('\n'));
    assert!(p.contains("If DONE WHEN is met, run horch ledger finish, then horch ledger done (or horch done) instead."));
}

fn claude_workers_in_the_teammate_files() -> Vec<String> {
    let folder = repo_root().join("teammates");
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .filter(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            let front_matter: Vec<&str> =
                text.lines().skip(1).take_while(|l| *l != "---").collect();
            front_matter.contains(&"agent: claude")
                && ["base: fleet-worker", "base: report-worker"]
                    .iter()
                    .any(|base| front_matter.contains(base))
        })
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('_'))
        .collect();
    names.sort();
    names
}

#[test]
fn g58_claude_workers_share_read_only_preapprovals() {
    let r = Roster::builtin().unwrap();
    let expected = &r.require("sonnet").unwrap().allowed_tools;
    assert!(expected.iter().any(|p| p == "Bash(git status *)"));
    let mut names = Vec::new();
    for name in r.names() {
        let t = r.require(name).unwrap();
        if t.agent.as_str() == "claude"
            && matches!(t.base.as_deref(), Some("fleet-worker" | "report-worker"))
        {
            let report = t.horch_access == horch_core::roster::HorchAccess::Report;
            let want: Vec<String> = expected
                .iter()
                .filter(|p| !(report && p.starts_with("Bash(horch ")))
                .cloned()
                .collect();
            assert_eq!(t.allowed_tools, want, "{name}");
            names.push(name);
        }
    }
    assert_eq!(names, claude_workers_in_the_teammate_files());
    assert!(names.contains(&"sound-engineer"), "{names:?}");
    assert!(!names.contains(&"audio-reviewer"), "{names:?}");
    for new in ["app-recreator", "intake-observer"] {
        assert!(names.contains(&new), "{new}: {names:?}");
    }
    for pattern in expected {
        assert!(
            matches!(pattern.as_str(), "Read" | "Grep" | "Glob") || pattern.starts_with("Bash(")
        );
        for forbidden in [
            " push",
            " install",
            " commit",
            " checkout",
            " reset",
            " clean",
            " delete",
            " remove",
            " apply",
            "&&",
            ";",
            "|",
            ">",
            "<",
            "`",
        ] {
            assert!(!pattern.contains(forbidden), "{pattern}");
        }
    }
}

#[test]
fn g50_machine_fixture_accepts_pinned_load() {
    let fixture = json!({"os":"linux","arch":"x86_64","cpus":2,"load_average_1m":3.5,"mem_total_bytes":null,"mem_available_bytes":null,"disk_free_bytes":null,"disk_total_bytes":null,"gpu":"unknown","max_open_files":null,"max_processes":null});
    let machine: horch_core::runtime::machine::MachineSnapshot =
        serde_json::from_value(fixture).expect("load fixture accepted");
    assert_eq!(
        serde_json::to_value(machine).unwrap()["load_average_1m"],
        3.5
    );
    let mut windows = serde_json::to_value(horch_core::runtime::machine::probe(
        std::path::Path::new("."),
        &Default::default(),
        Some(std::path::Path::new("/missing-fixture")),
    ))
    .unwrap();
    windows["os"] = json!("windows");
    let parsed: horch_core::runtime::machine::MachineSnapshot =
        serde_json::from_value(windows).unwrap();
    assert!(serde_json::to_value(parsed)
        .unwrap()
        .get("load_average_1m")
        .is_none());
}

struct CodexHome {
    _root: tempfile::TempDir,
    sessions: PathBuf,
    project: PathBuf,
}

fn codex_home() -> CodexHome {
    let root = tempfile::tempdir().unwrap();
    let sessions = root.path().join("home/.codex/sessions");
    let project = root.path().join("work/alpha");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    CodexHome {
        _root: root,
        sessions,
        project,
    }
}

#[test]
fn g52_same_folder_rollouts_require_own_first_prompt_token() {
    use horch_core::harness::codex::{find_launch_rollouts, launch_token};
    let h = codex_home();
    let since = std::time::SystemTime::now() - std::time::Duration::from_secs(1);
    for (id, record) in [
        ("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa", "r1"),
        ("bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb", "r2"),
    ] {
        std::fs::write(h.sessions.join(format!("rollout-stamp-{id}.jsonl")),format!("{}\n{}\n",json!({"type":"session_meta","payload":{"cwd":h.project}}),json!({"type":"response_item","payload":{"role":"user","content":[{"type":"input_text","text":launch_token(record)}]}}))).unwrap();
    }
    for (record, id) in [
        ("r1", "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"),
        ("r2", "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"),
    ] {
        let found = find_launch_rollouts(&h.sessions, &h.project.to_string_lossy(), since, record);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].session_id, id);
    }
    assert!(
        find_launch_rollouts(&h.sessions, &h.project.to_string_lossy(), since, "other").is_empty()
    );
}

#[test]
fn g52_first_prompt_event_wins_over_context_and_later_turns_never_match() {
    use horch_core::harness::codex::{find_launch_rollouts, launch_token};
    let h = codex_home();
    let rows = [
        json!({"type":"session_meta","payload":{"cwd":h.project}}),
        json!({"type":"response_item","payload":{"role":"user","content":[{"type":"input_text","text":"AGENTS/environment context"}]}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":launch_token("r1")}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":launch_token("r2")}}),
    ];
    let body = rows
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(
        h.sessions
            .join("rollout-stamp-aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa.jsonl"),
        body,
    )
    .unwrap();
    let since = std::time::SystemTime::now() - std::time::Duration::from_secs(1);
    assert_eq!(
        find_launch_rollouts(&h.sessions, &h.project.to_string_lossy(), since, "r1").len(),
        1
    );
    assert!(
        find_launch_rollouts(&h.sessions, &h.project.to_string_lossy(), since, "r2").is_empty()
    );
    assert!(find_launch_rollouts(&h.sessions, &h.project.to_string_lossy(), since, "r").is_empty());
}

#[test]
fn g55_real_logged_in_replies_have_known_expected_windows() {
    use horch_core::routing::quota::{parse_agy_usage, parse_claude_usage, parse_codex_limits};
    let root = quota_captures();
    for (name, parser) in [
        (
            "claude-2.1.312",
            parse_claude_usage as fn(&serde_json::Value) -> _,
        ),
        ("codex-0.165.0", parse_codex_limits),
        ("agy-1.4.10", parse_agy_usage),
    ] {
        let value =
            serde_json::from_slice(&std::fs::read(root.join(format!("{name}.json"))).unwrap())
                .unwrap();
        let parsed = parser(&value).unwrap_or_else(|e| panic!("{name}: {e}"));
        let provenance: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join(format!("{name}-provenance.json"))).unwrap(),
        )
        .unwrap();
        assert!(provenance["source"]
            .as_str()
            .unwrap()
            .contains("real installed CLI"));
        assert!(provenance["version"].is_string());
        assert!(!parsed.windows.is_empty(), "{name}");
        if name.starts_with("claude") {
            assert_eq!(parsed.windows.len(), 3);
            assert!(parsed
                .windows
                .iter()
                .any(|w| w.name == "5h" && w.used == 0.0));
            assert!(parsed
                .windows
                .iter()
                .any(|w| w.name == "7d" && w.used == 1.0 && w.scope_model.is_none()));
            assert!(parsed
                .windows
                .iter()
                .any(|w| w.scope_model.as_deref() == Some("fable") && w.used == 0.0));
        } else if name.starts_with("codex") {
            assert_eq!(parsed.windows.len(), 1);
            assert_eq!(parsed.windows[0].name, "7d");
            assert_eq!(parsed.windows[0].used, 0.85);
            assert_eq!(parsed.ordinary_usage_allowed, Some(true));
        } else {
            assert_eq!(parsed.windows.len(), 9);
            assert!(parsed.windows.iter().all(|w| w.used == 0.0));
            assert!(parsed
                .windows
                .iter()
                .any(|w| w.scope_model.as_deref() == Some("argon")));
        }
    }
}

#[test]
fn g55_real_captures_scrub_personal_identifiers_preserve_functional_limits() {
    fn has_reset_credit_id(text: &str) -> bool {
        text.split("RateLimitResetCredit_")
            .skip(1)
            .any(|suffix| suffix.bytes().take_while(u8::is_ascii_hexdigit).count() >= 16)
    }
    assert!(has_reset_credit_id(
        "id: RateLimitResetCredit_0123456789abcdef0123456789abcdef"
    ));
    let root = quota_captures();
    for entry in std::fs::read_dir(&root).unwrap().flatten() {
        let body = std::fs::read_to_string(entry.path()).unwrap();
        assert!(
            !has_reset_credit_id(&body),
            "unscrubbed identifier in {}",
            entry.path().display()
        );
    }
    let reply: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("codex-0.165.0.json")).unwrap()).unwrap();
    assert_eq!(reply["result"]["rateLimits"]["limitId"], "codex");
    assert!(reply["result"]["rateLimitsByLimitId"]["codex"].is_object());
    assert_eq!(
        reply["result"]["rateLimitResetCredits"]["credits"][0]["id"],
        "scrubbed-reset-credit-1"
    );
    assert_eq!(
        reply["result"]["rateLimitResetCredits"]["credits"][1]["id"],
        "scrubbed-reset-credit-2"
    );
}
