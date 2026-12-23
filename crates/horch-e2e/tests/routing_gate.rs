use std::path::PathBuf;

use horch_e2e::harness::Harness;
use serde_json::Value;

use crate::e2e::{corpus, json, stderr, stdout, stored_records, NOW};
use crate::quota::quota_fixture;

fn ledger_path(h: &Harness, slug: &str) -> PathBuf {
    h.state.join(format!("{slug}.json"))
}

fn gated(name: &str, fixture: &str) -> Harness {
    let mut h = corpus(name);
    h.set("HORCH_QUOTA_FILE", quota_fixture(fixture));
    h.set("HORCH_PROJECT_DIR", "/work/alpha");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", "alpha", 1)]);
    h
}

#[test]
fn bal_04_gate_before_side_effects() {
    let h = gated("bal04", "all-exhausted");
    let ledger = ledger_path(&h, "-work-alpha");
    let before = std::fs::read(&ledger).unwrap();
    let stored = stored_records(&h, "-work-alpha");
    let out = h.run(&["spawn", "opus", "--from-pane", "w1:p1"]);
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    assert!(
        stdout(&out).starts_with("REFUSED: opus cannot start."),
        "{}",
        stdout(&out)
    );
    assert_eq!(
        std::fs::read(&ledger).unwrap(),
        before,
        "ledger byte-identical"
    );
    assert_eq!(
        stored_records(&h, "-work-alpha"),
        stored,
        "session records unchanged"
    );
    assert!(
        !h.calls_of("herdr").iter().any(|c| c["argv"][1] == "split"),
        "no pane split"
    );
    assert!(!h
        .state
        .join("herdr-orchestration-w1")
        .join("opus-1.brief.json")
        .exists());
}

#[test]
fn bal_04_exit_code_3() {
    let h = gated("bal04b", "all-exhausted");
    assert_eq!(h.run(&["route", "opus"]).status.code(), Some(3));
    let mut forced = gated("bal04c", "all-exhausted");
    forced.set("HORCH_BALANCE", "advise");
    assert_eq!(
        forced.run(&["route", "opus"]).status.code(),
        Some(0),
        "advise never refuses"
    );
    let out = h.run(&[
        "spawn",
        "opus",
        "--from-pane",
        "w1:p1",
        "--force",
        "--no-tile",
    ]);
    assert!(out.status.success(), "--force spawns: {}", stderr(&out));
    assert!(
        stdout(&out).starts_with("NOTE: claude pool exhausted"),
        "{}",
        stdout(&out)
    );
}

fn records(h: &Harness) -> Vec<Value> {
    stored_records(h, "-work-alpha").unwrap()
}

#[test]
fn bal_05_substituted_record_fields() {
    let h = gated("bal05", "claude-exhausted-codex-ok");
    let out = h.run(&["spawn", "researcher", "--from-pane", "w1:p1", "--no-tile"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let first = stdout(&out).lines().next().unwrap().to_string();
    assert_eq!(
        first,
        "SUBSTITUTED: researcher runs on codex-sol. Reason: claude 7d 100%, resets 2026-10-02T14:00Z."
    );
    let r = records(&h)
        .into_iter()
        .find(|r| r["tier"] == "researcher")
        .unwrap();
    assert_eq!(r["agent"], "codex");
    assert_eq!(r["model"], "gpt-6.2-sol");
    assert_eq!(r["via"], "codex-sol");
    assert_eq!(
        r["substitution_reason"],
        "claude 7d 100%, resets 2026-10-02T14:00Z"
    );
    assert_eq!(
        r["role"], "researcher-1",
        "the role keeps the original's name"
    );
    let brief: Value = serde_json::from_str(
        &std::fs::read_to_string(
            h.state
                .join("herdr-orchestration-w1/researcher-1.brief.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(brief["resolved"]["agent"], "codex");
    assert_eq!(
        brief["resolved"]["phase"], "research",
        "the persona's phase stays"
    );
}

#[test]
fn bal_05_resume_uses_via() {
    let mut h = gated("bal05r", "claude-exhausted-codex-ok");
    assert!(h
        .run(&["spawn", "researcher", "--from-pane", "w1:p1", "--no-tile"])
        .status
        .success());
    let r = records(&h)
        .into_iter()
        .find(|r| r["tier"] == "researcher")
        .unwrap();
    let id = r["record_id"].as_str().unwrap().to_string();
    assert!(h
        .run(&[
            "ledger",
            "legacy",
            "set-session",
            &id,
            "01d0e61c-d73e-74a3-837c-b5aade8b1c38"
        ])
        .status
        .success());
    assert!(h
        .run(&["ledger", "legacy", "done", &id, "finished"])
        .status
        .success());
    h.set("HORCH_QUOTA_FILE", quota_fixture("all-ok"));
    let out = h.run(&[
        "spawn",
        "--resume",
        &id,
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--role",
        "researcher-9",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        !stdout(&out).contains("SUBSTITUTED"),
        "a resume is not gated"
    );
    let brief: Value = serde_json::from_str(
        &std::fs::read_to_string(
            h.state
                .join("herdr-orchestration-w1/researcher-9.brief.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(brief["resolved"]["agent"], "codex");
    assert_eq!(brief["resume"], true);
}

#[test]
fn bal_06_route_matches_gate() {
    for fixture in [
        "all-ok",
        "all-exhausted",
        "claude-exhausted-codex-ok",
        "claude-tight-codex-ok",
        "claude-tight-codex-close",
        "claude-unknown-codex-ok",
        "claude-refused",
    ] {
        for teammate in ["opus", "sonnet", "codex-sol"] {
            let h = gated(&format!("bal06-{fixture}-{teammate}"), fixture);
            let route = h.run(&["route", teammate, "--json"]);
            let r = json(&route);
            let spawn = h.run(&["spawn", teammate, "--from-pane", "w1:p1", "--no-tile"]);
            let gate_line = stdout(&spawn)
                .lines()
                .next()
                .filter(|l| {
                    l.starts_with("NOTE:")
                        || l.starts_with("SUBSTITUTED:")
                        || l.starts_with("REFUSED:")
                })
                .map(str::to_owned);
            assert_eq!(
                r["line"].as_str().map(str::to_owned),
                gate_line,
                "{fixture} {teammate}"
            );
            assert_eq!(
                route.status.code() == Some(3),
                spawn.status.code() == Some(3),
                "{fixture} {teammate}"
            );
        }
    }
}

fn bal_08_fleet_auto_choice(fixture: &str, flavor: &str, kind: &str) {
    let mut h = Harness::new(&format!("bal08-{fixture}"));
    h.set("HORCH_QUOTA_FILE", quota_fixture(fixture));
    h.set("HORCH_NOW", NOW);
    let project = h.project.to_string_lossy().into_owned();
    let out = h.run(&["fleet", "auto", "--cwd", &project]);
    assert!(out.status.success(), "{}", stderr(&out));
    let line = stdout(&out)
        .lines()
        .find(|l| l.starts_with("fleet: auto chose"))
        .unwrap()
        .to_string();
    assert!(
        line.starts_with(&format!("fleet: auto chose {flavor} - claude ")),
        "{fixture}: {line}"
    );
    assert!(line.contains(", codex "), "{line}");
    let ran = h
        .calls_of("herdr")
        .into_iter()
        .find(|c| c["argv"][1] == "run")
        .unwrap();
    assert!(
        ran["ran"].as_str().unwrap().contains(kind),
        "{fixture}: {ran}"
    );
}

#[test]
fn bal_08_fleet_auto_choice_all_ok() {
    bal_08_fleet_auto_choice("all-ok", "opus", "fleet-orchestrator");
}

#[test]
fn bal_08_fleet_auto_choice_claude_exhausted_codex_ok() {
    bal_08_fleet_auto_choice(
        "claude-exhausted-codex-ok",
        "sol",
        "fleet-codex-orchestrator",
    );
}

#[test]
fn bal_08_fleet_auto_choice_claude_unknown_codex_ok() {
    bal_08_fleet_auto_choice("claude-unknown-codex-ok", "sol", "fleet-codex-orchestrator");
}

#[test]
fn bal_08_fleet_auto_choice_all_exhausted() {
    bal_08_fleet_auto_choice("all-exhausted", "opus", "fleet-orchestrator");
}
