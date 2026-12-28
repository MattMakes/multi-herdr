use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn quota_fixture(name: &str) -> String {
    fixtures()
        .join("quota")
        .join(format!("{name}.json"))
        .to_string_lossy()
        .into_owned()
}

fn gated(name: &str, fixture: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    h.set(
        "HORCH_PROBE_TIMEOUT_MS",
        horch_e2e::harness::DEADLINE.as_millis().to_string(),
    );
    h.set("HORCH_QUOTA_FILE", quota_fixture(fixture));
    h.set("HORCH_PROJECT_DIR", "/work/alpha");
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.seed_workspaces(&[("w1", "alpha", 1)]);
    h
}

fn records(h: &Harness) -> Vec<Value> {
    let text = h.stored_ledger("-work-alpha").unwrap();
    serde_json::from_str(&text).unwrap()
}

fn record(h: &Harness, role: &str) -> Value {
    records(h)
        .into_iter()
        .find(|r| r["role"] == role)
        .unwrap_or_else(|| panic!("no record with role {role}"))
}

fn spawn(h: &Harness, args: &[&str]) -> Output {
    let mut argv = vec!["spawn"];
    argv.extend_from_slice(args);
    argv.extend_from_slice(&["--from-pane", "w1:p1", "--no-tile"]);
    let out = h.run(&argv);
    assert!(
        out.status.success(),
        "{argv:?}\n{}\n{}",
        stdout(&out),
        stderr(&out)
    );
    out
}

#[test]
fn arc_14_provenance_on_spawn_substitute_resume() {
    let mut h = gated("arc14", "claude-exhausted-codex-ok");

    spawn(&h, &["codex-sol"]);
    let plain = record(&h, "codex-sol-1");
    let p = &plain["routing"];
    assert_eq!(p["requested"], "codex-sol", "{plain:#}");
    assert_eq!(p["resolved"], "codex-sol");
    assert_eq!(p["mode"], "auto");
    assert_eq!(p["pool"], "codex");
    assert_eq!(p["pool_state"], "ok");
    assert!(p["fallback_index"].is_null());
    assert!(plain.get("via").is_none(), "no via on a plain spawn");

    let out = spawn(&h, &["researcher"]);
    assert!(stdout(&out).starts_with("SUBSTITUTED: researcher runs on codex-sol."));
    let sub = record(&h, "researcher-1");
    let p = &sub["routing"];
    assert_eq!(p["requested"], "researcher", "{sub:#}");
    assert_eq!(p["resolved"], "codex-sol");
    assert_eq!(p["mode"], "auto");
    assert_eq!(p["pool"], "codex");
    assert_eq!(p["pool_state"], "ok");
    assert_eq!(p["reason"], "claude 7d 100%, resets 2026-10-02T14:00Z");
    assert!(p["fallback_index"].is_u64());
    assert_eq!(sub["via"], "codex-sol");
    assert_eq!(
        sub["substitution_reason"],
        "claude 7d 100%, resets 2026-10-02T14:00Z"
    );

    let id = sub["record_id"].as_str().unwrap().to_string();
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
    spawn(&h, &["--resume", &id, "--role", "researcher-9"]);
    let resumed = record(&h, "researcher-9");
    assert_eq!(resumed["record_id"], sub["record_id"]);
    let p = &resumed["routing"];
    assert_eq!(p["requested"], "researcher", "{resumed:#}");
    assert_eq!(p["resolved"], "codex-sol");
    assert_eq!(p["mode"], "resume");
    assert_eq!(p["pool_state"], sub["routing"]["pool_state"]);
    assert_eq!(p["fallback_index"], sub["routing"]["fallback_index"]);
    assert_eq!(resumed["via"], "codex-sol");
}

#[cfg(unix)]
mod hooks_unsupported {
    use std::path::PathBuf;
    use std::process::Command;

    use horch_core::hooks::spec::{Session, Spec};
    use horch_core::hooks::{run_event, HookInput, Host};
    use horch_core::roster::hooks::HookEvent;
    use horch_core::telemetry::hook_runs::{read_all, HookOutcome};
    use horch_e2e::harness::wait_for_or;

    use super::*;

    #[test]
    fn opencode_pane_shows_the_note_and_the_runner_runs_pre_finish() {
        let h = pane_world("hooksoc", "all-ok");
        write_hooked_teammate(&h, "free-mate", "opencode", "opencode/big-pickle", "[]");

        let screen = spawn_in_the_first_pane(&h, "free-mate", "opencode");

        assert_eq!(
            notes(&screen),
            [note("opencode", "free-mate-1")],
            "{screen}"
        );
        assert_pre_finish_runs_after_the_unsupported_turn_end(&h, "free-mate");
    }

    #[test]
    fn prime_fallback_pane_shows_the_note_and_the_runner_runs_pre_finish() {
        let h = pane_world("hookspr", "claude-exhausted-codex-ok");
        write_hooked_teammate(&h, "claude-mate", "claude", "opus", "[prime-mate]");
        write_hooked_teammate(&h, "prime-mate", "prime", "openai-codex/gpt-5.5", "[]");

        let screen = spawn_in_the_first_pane(&h, "claude-mate", "prime");

        assert!(
            screen.contains("SUBSTITUTED: claude-mate runs on prime-mate."),
            "{screen}"
        );
        assert_eq!(notes(&screen), [note("prime", "claude-mate-1")], "{screen}");
        assert_pre_finish_runs_after_the_unsupported_turn_end(&h, "claude-mate");
    }

    fn pane_world(name: &str, quota: &str) -> Harness {
        let mut h = gated(name, quota);
        let project = h.project.to_string_lossy().into_owned();
        h.set("HORCH_PROJECT_DIR", project);
        h.set("HORCH_FAKE_SCENARIO", "exec,stay");
        h
    }

    fn write_hooked_teammate(h: &Harness, name: &str, agent: &str, model: &str, fallbacks: &str) {
        let folder = h.home.join(".config/horch/teammates");
        std::fs::create_dir_all(&folder).unwrap();
        let marker = marker(h);
        let text = format!(
            "---\nname: {name}\nbrief_description: d\nbase: fleet-worker\nagent: {agent}\n\
         phase: implementation\nmodel: {model}\nfallbacks: {fallbacks}\nhooks:\n  \
         turn_end: [{{use: turn-gate}}]\n  pre_finish: [{{id: leave-marker, run: [/usr/bin/touch, {}]}}]\n---\nYou build.\n",
            marker.display()
        );
        std::fs::write(folder.join(format!("{name}.md")), text).unwrap();
    }

    fn marker(h: &Harness) -> PathBuf {
        h.root.join("pre-finish-ran")
    }

    fn spawn_in_the_first_pane(h: &Harness, teammate: &str, agent: &str) -> String {
        let command = format!(
            "'{}' spawn {teammate} --from-pane w1:p1 --no-tile",
            Harness::horch_bin().display()
        );
        herdr(h, &["pane", "run", "w1:p1", &command]);
        let screen = || herdr(h, &["pane", "read", "w1:p1"]);
        wait_for_or(
            "the spawned line and the agent",
            || {
                let is_up = screen().contains("spawned ") && !h.calls_of(agent).is_empty();
                is_up.then_some(())
            },
            screen,
        );
        screen()
    }

    fn herdr(h: &Harness, args: &[&str]) -> String {
        let mut command = Command::new(h.bin.join("herdr"));
        h.seal(&mut command);
        let out = command.args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}\n{}", stderr(&out));
        stdout(&out)
    }

    fn notes(screen: &str) -> Vec<&str> {
        let lines = screen.lines();
        lines.filter(|l| l.contains("no native hooks")).collect()
    }

    fn note(harness: &str, role: &str) -> String {
        format!(
            "horch spawn: NOTE: {harness} has no native hooks, so these hooks of {role} are off: \
         turn-gate (turn_end). The ledger hooks still run."
        )
    }

    fn assert_pre_finish_runs_after_the_unsupported_turn_end(h: &Harness, persona: &str) {
        let session = Session {
            spec: spec_of_the_pane(h),
            task: None,
        };
        assert_eq!(session.spec.persona, persona);
        assert!(!marker(h).exists());
        let host = host(h);
        let verdict = run_event(&host, HookEvent::PreFinish, &session, &HookInput::default());
        assert_eq!(verdict, Default::default());
        assert!(marker(h).exists());
        let runs: Vec<_> = read_all(&host.state_root)
            .unwrap()
            .into_iter()
            .map(|run| (run.hook, run.outcome))
            .collect();
        assert_eq!(
            runs,
            [
                ("turn-gate".to_string(), HookOutcome::Unsupported),
                ("keep-landed-work".to_string(), HookOutcome::Pass),
                ("rust-format".to_string(), HookOutcome::Pass),
                ("leave-marker".to_string(), HookOutcome::Pass),
            ]
        );
    }

    fn spec_of_the_pane(h: &Harness) -> Spec {
        let folders = std::fs::read_dir(host(h).data_root.join("hooks")).unwrap();
        let specs: Vec<_> = folders
            .map(|folder| folder.unwrap().path().join("spec.json"))
            .collect();
        assert_eq!(specs.len(), 1, "{specs:?}");
        serde_json::from_slice(&std::fs::read(&specs[0]).unwrap()).unwrap()
    }

    fn host(h: &Harness) -> Host {
        Host {
            data_root: h.home.join(".local/share/horch"),
            state_root: h.state.clone(),
            config_root: h.home.join(".config/horch"),
            ledger: h.home.join(".horch/ledger.sqlite3"),
            workdir: h.project.clone(),
            codex: h.bin.join("codex"),
            git: "git".into(),
            rustfmt: "rustfmt".into(),
            pane_check: None,
        }
    }
}
