use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use horch_e2e::harness::{fixtures, wait_for, Harness};
use serde_json::Value;

use super::support::*;

fn claimed_feature(h: &Harness) -> (String, PathBuf) {
    ok(
        h,
        &[
            "ledger",
            "run",
            "new",
            "alpha",
            "--verify",
            "full",
            "--title",
            "Add the feature",
        ],
    );
    let p = ticket(h, "01-a", "# 01: Feature\n");
    ok(
        h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
            "--check",
            "test -f worker.txt",
            "--issue",
            "https://github.com/o/r/issues/29",
        ],
    );
    let w = worker_new(h, "opus");
    ok_as(h, &w, &["ledger", "claim"]);
    let wt = ok_as(h, &w, &["ledger", "worktree", "new", "feature"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    assert!(path.ends_with(".worktrees/T1-feature"), "{wt}");
    (w, path)
}

fn assert_feature_pr(h: &Harness) {
    let body = std::fs::read_to_string(h.root.join("gh/body")).unwrap();
    assert!(body.contains("<!-- horch:task T-1 -->"), "{body}");
    assert!(body.contains("Closes #29"), "{body}");
    assert!(body.starts_with("## What changes\n\nA feature."), "{body}");
    let gh_calls = std::fs::read_to_string(h.root.join("gh/calls")).unwrap();
    assert!(
        gh_calls.contains("--title=Add the feature --body-file"),
        "{gh_calls}"
    );
}

#[test]
fn a_task_finishes_through_review_land_pr_and_cleanup() {
    let h = finish_world("tl-finish");
    let (w, path) = claimed_feature(&h);

    std::fs::write(path.join("worker.txt"), "work\n").unwrap();
    let mut cmd = h.horch(&["ledger", "finish"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let o = cmd.output().unwrap();
    assert!(!o.status.success());
    assert!(text(&o).contains("uncommitted"), "{}", text(&o));
    let mut cmd = h.horch(&["ledger", "done", "early"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let o = cmd.output().unwrap();
    assert!(
        !o.status.success() && text(&o).contains("is not finished"),
        "{}",
        text(&o)
    );

    std::fs::write(path.join(".gitignore"), "target/\n").unwrap();
    std::fs::create_dir_all(path.join("target")).unwrap();
    std::fs::write(path.join("target/big.bin"), vec![0u8; 50 * 1024 * 1024]).unwrap();
    std::fs::write(
        path.join("lib.ts"),
        "export function feature(): number {\n  return 1;\n}\n",
    )
    .unwrap();
    git_in(&h, &path, &["add", "worker.txt", ".gitignore", "lib.ts"]);
    git_in(
        &h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "feature"],
    );

    comment_sweep(&h, &w);
    pr_note(&h, &w);

    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(r["stopped_at"], "code-sweep", "{r}");
    let reviews = r["queued_reviews"].as_array().unwrap().clone();
    assert!(reviews.len() >= 2, "bugs and clarity at least: {r}");
    let plan = json_of(&h, &["ledger", "plan-workers", "--json"]);
    assert_eq!(plan[0]["persona"], "codex-reviewer", "{plan}");

    for _ in &reviews {
        let rw = worker_new(&h, "codex-reviewer");
        let c: Value =
            serde_json::from_str(&ok_as(&h, &rw, &["ledger", "claim", "--json"])).unwrap();
        let findings = c["task"]["spec_ref"].as_str().unwrap().to_string();
        std::fs::write(
            &findings,
            "## Critical\n- none\n## Important\n- none\n## Minor\n- worker.txt:1 name it better\n",
        )
        .unwrap();
        ok_as(
            &h,
            &rw,
            &["ledger", "done", "0 critical, 0 important, 1 minor"],
        );
    }

    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    let names: Vec<(&str, &str)> = r["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["name"].as_str().unwrap(), s["status"].as_str().unwrap()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("check", "passed"),
            ("comment-sweep", "passed"),
            ("code-sweep", "passed"),
            ("complexity-sweep", "passed"),
            ("recheck", "passed"),
            ("land", "passed"),
            ("pr", "passed"),
            ("cleanup", "passed"),
        ]
    );
    assert!(!path.exists(), "the worktree is gone");
    let st = json_of(&h, &["ledger", "status", "--json"]);
    let wtl = &st["worktrees"][0];
    assert_eq!(wtl["status"], "cleaned");
    assert!(
        wtl["bytes_on_disk"].as_i64().unwrap() >= 50 * 1024 * 1024,
        "{wtl}"
    );
    let remote = h.root.join("remote.git");
    let log = git_in(&h, &remote, &["log", "--oneline", "fleet/alpha"]);
    assert!(log.contains("feature"), "{log}");
    assert_feature_pr(&h);
    assert_eq!(st["run"]["pr_number"], 7);

    ok_as(
        &h,
        &w,
        &["ledger", "done", "Feature landed. worker.txt added."],
    );
    let o = h.run(&["ledger", "status"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

fn work_and_finish(h: &Harness, w: &str, name: &str) -> Value {
    let wt = ok_as(h, w, &["ledger", "worktree", "new", name]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    std::fs::write(
        path.join(format!("{name}.ts")),
        format!("fn {name}() {{}}\n"),
    )
    .unwrap();
    git_in(h, &path, &["add", "."]);
    git_in(
        h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", name],
    );
    comment_sweep(h, w);
    pr_note(h, w);
    let (code, r) = finish_json(h, w);
    assert_eq!(code, Some(1), "round 1 waits for reviews: {r}");
    let n = r["queued_reviews"].as_array().unwrap().len();
    review_all(
        h,
        n,
        "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n",
    );
    let (code, r) = finish_json(h, w);
    assert_eq!(code, Some(0), "{r}");
    assert!(!path.exists(), "{name}: the worktree is gone");
    r
}

fn finish_fleet_on_the_fake_herdr() -> Harness {
    let mut h = finish_world("tl-e2e");
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", "exec,stay");
    h.set("HORCH_STOP_GRACE_MS", "2000");
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    assert!(create
        .args(["workspace", "create", "--label", "e2e"])
        .output()
        .unwrap()
        .status
        .success());
    h
}

fn queue_a_map_where_c_waits_for_a(h: &Harness) {
    ok(
        h,
        &[
            "ledger",
            "run",
            "new",
            "alpha",
            "--heartbeat-every",
            "1",
            "--verify",
            "full",
        ],
    );
    for (n, t, persona) in [
        ("a", "A", "opus"),
        ("b", "B", "codex-terra"),
        ("c", "C", "opus"),
    ] {
        ticket(
            h,
            n,
            &format!("# {t}\n\n**Persona:** primary `{persona}`\n**Check:** none\n"),
        );
    }
    std::fs::write(
        h.project.join("tickets/MAP.md"),
        "| # | Title | Blocked by |\n|---|---|---|\n| [1](a.md) | A | - |\n| [2](b.md) | B | - |\n| [3](c.md) | C | 1 |\n",
    )
    .unwrap();
    ok(h, &["ledger", "auto-spawn", "pause"]);
    ok(h, &["ledger", "add-map", "tickets/MAP.md"]);

    let plan = json_of(h, &["ledger", "plan-workers", "--json"]);
    let spawn: i64 = plan
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["spawn"].as_i64().unwrap())
        .sum();
    assert_eq!(spawn, 2, "{plan}");
}

fn spawn_worker_with_a_live_agent(h: &Harness) -> (String, u32, u64) {
    let o = h.run(&[
        "spawn",
        "codex-terra",
        "--from-pane",
        "w1:p1",
        "--no-tile",
        "--force",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let st = json_of(h, &["ledger", "status", "--json"]);
    let wb = st["workers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["worker"]["persona"] == "codex-terra")
        .unwrap()["worker"]["worker_id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = wait_for("B's agent PID", || {
        let w = worker_json(h, &wb);
        w["agent_started"].is_i64().then_some(w)
    });
    (
        wb,
        b["agent_pid"].as_i64().unwrap() as u32,
        b["agent_started"].as_i64().unwrap() as u64,
    )
}

fn assert_woken_for_c(h: &Harness) {
    let events = json_of(h, &["ledger", "events", "--json"]);
    assert!(
        events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "woke"
                && e["text"].as_str().unwrap().contains("Tasks can start: T-3")),
        "the orchestrator is woken for C: {events}"
    );
}

fn verdict_after_3_forced_checks(h: &Harness, worker: &str) -> String {
    let mut last = String::new();
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(1100));
        let v = json_of(h, &["ledger", "watch", "--once", "--force", "--json"]);
        last = v
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["worker_id"] == worker)
            .map(|c| c["verdict"].as_str().unwrap().to_string())
            .unwrap_or(last);
    }
    last
}

fn replacement_that_takes_over_t_2(h: &Harness, dead: &str) -> String {
    let rb = ok(
        h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "codex-terra",
            "--replaces",
            dead,
        ],
    )
    .trim()
    .to_string();
    let claim: Value =
        serde_json::from_str(&ok_as(h, &rb, &["ledger", "claim", "--json"])).unwrap();
    assert_eq!(claim["task"]["seq"], 2);
    assert_eq!(claim["prior"][0]["worker_id"], dead);
    assert!(
        claim["prior"][0]["transcript_path"].is_string(),
        "the old transcript path is handed over: {claim}"
    );
    rb
}

fn assert_a_spare_worker_is_told_to_exit(h: &Harness) {
    let spare = worker_new(h, "opus");
    ok(
        h,
        &[
            "ledger",
            "worker",
            "pid",
            &spare,
            "--supervisor",
            &std::process::id().to_string(),
        ],
    );
    let none: Value =
        serde_json::from_str(&ok_as(h, &spare, &["ledger", "claim", "--json"])).unwrap();
    assert_eq!(none["outcome"], "no_task", "{none}");
    assert!(
        none["tell"].as_str().unwrap().contains(&format!(
            "No task for opus. I exit. PID {}.",
            std::process::id()
        )),
        "{none}"
    );
}

fn assert_all_3_tasks_landed(h: &Harness) {
    let o = h.run(&["ledger", "status"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let st = json_of(h, &["ledger", "status", "--json"]);
    assert!(
        st["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w["status"] == "cleaned"),
        "{st}"
    );
    let body = std::fs::read_to_string(h.root.join("gh/body")).unwrap();
    for t in ["T-1", "T-2", "T-3"] {
        assert!(
            body.contains(&format!("<!-- horch:task {t} -->")),
            "{t} in the PR: {body}"
        );
    }
}

fn assert_each_stop_names_its_target(h: &Harness, worker: &str) {
    let shown = json_of(h, &["ledger", "show", worker, "--json"]);
    for s in shown["stops"].as_array().unwrap() {
        assert!(s["pid"].is_i64() || s["pane_id"].is_string(), "{s}");
    }
}

#[test]
fn the_whole_flow_on_the_fake_herdr() {
    let h = finish_fleet_on_the_fake_herdr();
    queue_a_map_where_c_waits_for_a(&h);
    let wa = worker_new(&h, "opus");
    assert!(ok_as(&h, &wa, &["ledger", "claim"]).contains("Claimed T-1"));
    let (wb, bpid, bstart) = spawn_worker_with_a_live_agent(&h);
    assert!(ok_as(&h, &wb, &["ledger", "claim"]).contains("Claimed T-2"));

    work_and_finish(&h, &wa, "alpha_a");
    ok_as(&h, &wa, &["ledger", "done", "A done."]);
    assert_woken_for_c(&h);
    assert_eq!(verdict_after_3_forced_checks(&h, &wb), "dead");
    assert!(!horch_core::procid::alive(bpid, Some(bstart)));
    let wc = worker_new(&h, "opus");
    assert!(ok_as(&h, &wc, &["ledger", "claim"]).contains("Claimed T-3"));
    let rb = replacement_that_takes_over_t_2(&h, &wb);
    assert_a_spare_worker_is_told_to_exit(&h);

    work_and_finish(&h, &rb, "alpha_b");
    ok_as(&h, &rb, &["ledger", "done", "B done by the replacement."]);
    work_and_finish(&h, &wc, "alpha_c");
    ok_as(&h, &wc, &["ledger", "done", "C done."]);
    assert_all_3_tasks_landed(&h);
    assert_each_stop_names_its_target(&h, &wb);
}

#[test]
fn an_outer_git_dir_reaches_no_child_of_finish() {
    let mut h = finish_world("tl-scrub");
    let other = h.root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    git_in(&h, &other, &["init", "--quiet", "-b", "main"]);
    std::fs::write(other.join("o.txt"), "o\n").unwrap();
    git_in(&h, &other, &["add", "o.txt"]);
    git_in(
        &h,
        &other,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "other"],
    );
    let dumps = h.root.join("env");
    std::fs::create_dir_all(&dumps).unwrap();
    let gh = h.bin.join("gh").to_string_lossy().into_owned();
    let gh_env = h.write_warmed(
        "gh-env",
        format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n/usr/bin/env > {}/gh.env\nexec {gh} \"$@\"\n",
            dumps.display()
        )
        .as_bytes(),
    );
    h.set("HORCH_GH_BIN", gh_env.to_string_lossy());
    let cli = h.write_warmed(
        "complexity-env",
        format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n/usr/bin/env > {}/complexity.env\necho '{{\"files\":[],\"violations\":[]}}'\n",
            dumps.display()
        )
        .as_bytes(),
    );
    h.set("HORCH_COMPLEXITY_CLI", cli.to_string_lossy());
    let check = format!("/usr/bin/env > {}/check.env", dumps.display());
    let (w, _) = claimed_with_commit(&h, "check,complexity-sweep,land,pr", Some(&check), "a.ts");
    pr_note(&h, &w);
    h.set("GIT_DIR", other.join(".git").to_string_lossy());
    h.set("GIT_WORK_TREE", other.to_string_lossy());
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    let project = h.project.clone();
    assert_eq!(git_in(&h, &project, &["show", "fleet/alpha:a.ts"]), "a.ts");
    let branches = git_in(&h, &other, &["branch", "--list"]);
    assert_eq!(
        branches.trim(),
        "* main",
        "the other repository is untouched"
    );
    for name in ["check", "complexity", "gh"] {
        let env = std::fs::read_to_string(dumps.join(format!("{name}.env")))
            .unwrap_or_else(|e| panic!("{name} ran: {e}"));
        for var in ["GIT_DIR=", "GIT_WORK_TREE="] {
            assert!(
                !env.lines().any(|l| l.starts_with(var)),
                "{name} got {var}: {env}"
            );
        }
    }
}

fn pane_world(name: &str, check: &str, timeout: Option<&str>) -> (Harness, String) {
    pane_world_in(finish_world(name), "check", check, timeout)
}

fn pane_world_in(
    mut h: Harness,
    steps: &str,
    check: &str,
    timeout: Option<&str>,
) -> (Harness, String) {
    h.set("HORCH_WORKSPACE_ID", "w1");
    let herdr = |args: &[&str]| {
        let mut cmd = std::process::Command::new(h.bin.join("herdr"));
        h.seal(&mut cmd);
        let o = cmd.args(args).output().unwrap();
        assert!(o.status.success(), "{}", text(&o));
    };
    herdr(&["workspace", "create", "--label", "author"]);
    herdr(&[
        "pane",
        "test-state",
        "w1:p1",
        "--status",
        "idle",
        "--agent",
        "claude",
    ]);
    let mailbox = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("opus-1.id"), "w1:p1").unwrap();
    ok(&h, &["ledger", "run", "new", "alpha", "--steps", steps]);
    let p = ticket(&h, "01-a", "# 01: Feature\n");
    let p = p.to_string_lossy();
    let mut add = vec![
        "ledger",
        "add",
        "--file",
        &p,
        "--primary",
        "opus",
        "--check",
        check,
    ];
    if let Some(t) = timeout {
        add.extend(["--check-timeout", t]);
    }
    ok(&h, &add);
    let w = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "opus",
            "--role",
            "opus-1",
        ],
    )
    .trim()
    .to_string();
    ok_as(&h, &w, &["ledger", "claim"]);
    let wt = ok_as(&h, &w, &["ledger", "worktree", "new", "f"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_file(&h, &path, "a.txt");
    (h, w)
}

fn finish_in_pane(h: &Harness, w: &str) -> Output {
    finish_in_pane_with(h, w, &[])
}

fn finish_in_pane_with(h: &Harness, w: &str, env: &[(&str, &str)]) -> Output {
    let mut cmd = h.horch(&["ledger", "finish"]);
    cmd.env("HORCH_WORKER_ID", w)
        .env("HERDR_PANE_ID", "w1:p1")
        .env("HORCH_ROLE", "opus-1")
        .envs(env.iter().copied());
    cmd.output().unwrap()
}

fn write_env_of(h: &Harness, bin: &str, args: &str, dump: &Path) -> PathBuf {
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\ncase \" $* \" in {args}) /usr/bin/env > {};; esac\nexec {bin} \"$@\"\n",
        dump.display()
    );
    let name = dump.file_name().unwrap().to_string_lossy();
    h.write_warmed(&name, script.as_bytes())
}

fn detached_pid(o: &Output) -> String {
    let s = out(o);
    s.split("finish runs (PID ")
        .nth(1)
        .and_then(|r| r.split(')').next())
        .unwrap_or_else(|| panic!("no detached finish: {}", text(o)))
        .to_string()
}

fn finish_mail(h: &Harness) -> Option<String> {
    use horch_core::messaging::mail::Mail;
    Mail::to_role(&h.state, "w1", "opus-1")
        .pending()
        .ok()?
        .into_iter()
        .map(|m| m.text)
        .find(|t| t.contains("The finish of T-1 ended."))
}

#[test]
fn a_detached_finish_returns_at_once_and_mails_the_result() {
    let tmp = tempfile::tempdir().unwrap();
    let go = tmp.path().join("go");
    let gave_up = tmp.path().join("gave-up");
    let check = format!(
        "n=0; until test -f {go}; do test $n -lt 600 || {{ /usr/bin/touch {gave_up}; exit 1; }}; n=$((n+1)); /bin/sleep 0.1; done",
        go = go.display(),
        gave_up = gave_up.display()
    );
    let (h, w) = pane_world("tl-detach", &check, None);
    let o = finish_in_pane(&h, &w);
    assert!(
        !gave_up.exists(),
        "finish returned only after its check ended: {}",
        text(&o)
    );
    std::fs::write(&go, "").unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    detached_pid(&o);
    let mail = wait_for("the finish mail", || finish_mail(&h));
    assert!(mail.contains("every finish step passed"), "{mail}");
}

#[test]
fn a_detached_finish_pushes_without_the_proxy_of_its_codex_pane() {
    let mut h = finish_world("tl-detach-proxy");
    let (push_env, gh_env) = (h.root.join("push.env"), h.root.join("gh.env"));
    let git = h.git_bin().unwrap().to_string_lossy().into_owned();
    let git = write_env_of(&h, &git, "*\" push \"*", &push_env);
    let gh = h.bin.join("gh").to_string_lossy().into_owned();
    let gh = write_env_of(&h, &gh, "*", &gh_env);
    h.set("HORCH_GIT_BIN", git.to_string_lossy());
    h.set("HORCH_GH_BIN", gh.to_string_lossy());
    let (h, w) = pane_world_in(h, "check,land,pr", "/usr/bin/true", None);
    pr_note(&h, &w);

    let proxy = [
        ("CODEX_NETWORK_PROXY_ACTIVE", "1"),
        ("HTTPS_PROXY", "http://127.0.0.1:9"),
        ("https_proxy", "http://127.0.0.1:9"),
        ("ALL_PROXY", "socks5h://127.0.0.1:9"),
        (
            "GIT_SSH_COMMAND",
            "CODEX_PROXY_GIT_SSH_COMMAND=1 ssh -o ProxyCommand=false",
        ),
    ];
    let o = finish_in_pane_with(&h, &w, &proxy);
    detached_pid(&o);
    let mail = wait_for("the finish mail", || finish_mail(&h));
    assert!(mail.contains("every finish step passed"), "{mail}");

    let remote = h.root.join("remote.git");
    assert_eq!(
        git_in(&h, &remote, &["show", "fleet/alpha:a.txt"]),
        "a.txt",
        "the work is on the remote"
    );
    for dump in [push_env, gh_env] {
        let env = std::fs::read_to_string(&dump)
            .unwrap_or_else(|e| panic!("{} was not written: {e}", dump.display()));
        for (key, _) in proxy {
            assert!(
                !env.lines().any(|l| l.starts_with(&format!("{key}="))),
                "{key} is in {}:\n{env}",
                dump.display()
            );
        }
    }
}

#[test]
fn a_detached_finish_mails_that_its_check_timed_out() {
    let (h, w) = pane_world("tl-detach-timeout", "/bin/sleep 20", Some("3"));
    let o = finish_in_pane(&h, &w);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        out(&o).contains("horch tells you the result. End your turn now"),
        "{}",
        text(&o)
    );
    detached_pid(&o);
    let mail = wait_for("the finish mail", || finish_mail(&h));
    assert!(
        mail.starts_with("[horch] NOTE: The finish of T-1 ended."),
        "{mail}"
    );
    assert!(mail.contains("timed out after 3 s"), "{mail}");
    assert!(mail.ends_with("Steps: check failed."), "{mail}");
    let st = json_of(&h, &["ledger", "steps", "T-1", "--json"]);
    assert_eq!(st[0]["verdict"], "timed out", "{st}");

    let mut cmd = h.horch(&["ledger", "finish"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let o = cmd.output().unwrap();
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        text(&o).contains(
            "finish runs in the foreground: this command does not run in the registered pane of opus-1"
        ),
        "{}",
        text(&o)
    );
}

#[test]
fn a_killed_detached_finish_is_reported_by_the_next_finish() {
    let tmp = tempfile::tempdir().unwrap();
    let started = tmp.path().join("started");
    let go = tmp.path().join("go");
    let check = format!(
        "/usr/bin/touch {}; test -f {} || /bin/sleep 20",
        started.display(),
        go.display()
    );
    let (h, w) = pane_world("tl-detach-killed", &check, None);
    let o = finish_in_pane(&h, &w);
    let pid = detached_pid(&o);
    wait_for("the check to start", || started.exists().then_some(()));
    let kill = |args: &[&str]| {
        std::process::Command::new("kill")
            .args(args)
            .status()
            .unwrap()
            .success()
    };
    assert!(kill(&["-TERM", &pid]), "the detached finish runs");
    wait_for("the detached finish to end", || {
        (!kill(&["-0", &pid])).then_some(())
    });
    assert_eq!(finish_mail(&h), None, "a killed run sends no result");

    std::fs::write(&go, "").unwrap();
    let o = finish_in_pane(&h, &w);
    assert!(
        out(&o).contains(&format!(
            "the detached finish (PID {pid}) ended without a result; finish runs again"
        )),
        "{}",
        text(&o)
    );
    assert_ne!(detached_pid(&o), pid, "a new run starts");
    let mail = wait_for("the finish mail", || finish_mail(&h));
    assert!(mail.contains("every finish step passed"), "{mail}");
}

#[test]
fn a_finish_names_each_step_that_did_not_repeat_the_check() {
    let tmp = tempfile::tempdir().unwrap();
    let runs = tmp.path().join("runs");
    let check = format!("echo run >> '{}'", runs.display());
    let steps = "check,recheck,land";
    let (h, w) = pane_world_in(finish_world("tl-1-check"), steps, &check, None);

    let shown = ok_as(&h, &w, &["ledger", "finish", "--wait"]);

    assert_eq!(std::fs::read_to_string(runs).unwrap(), "run\n");
    let line = |step: &str| shown.lines().find(|l| l.contains(step)).unwrap();
    assert!(line(" check ").ends_with("exit 0"), "{shown}");
    for step in [" recheck ", " land "] {
        let text = line(step);
        assert!(text.contains(" passed "), "{shown}");
        assert!(text.contains("passed on the same code at 20"), "{shown}");
    }
}
