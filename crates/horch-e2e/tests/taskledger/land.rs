use std::path::{Path, PathBuf};

use horch_e2e::harness::{wait_for, Harness};

use super::support::*;

#[test]
fn a_shared_task_claims_on_the_run_branch_and_lands_only_new_clean_commits() {
    let h = finish_world("tl-shared");
    let p = ticket(&h, "01-a", "# 01: Doc\n");
    git_commit_all(&h, "ticket");
    ok(
        &h,
        &["ledger", "run", "new", "alpha", "--steps", "check,land"],
    );
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
            "--shared",
            "--check",
            "true",
        ],
    );
    let w = worker_new(&h, "opus");
    let o = as_worker(&h, &w, &["ledger", "claim"]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("git switch fleet/alpha"), "{}", text(&o));
    let st = json_of(&h, &["ledger", "status", "--json"]);
    assert_eq!(
        st["tasks"][0]["task"]["status"], "queued",
        "the refusal claims nothing: {st}"
    );

    let project = h.project.clone();
    git_in(&h, &project, &["switch", "--quiet", "fleet/alpha"]);
    ok_as(&h, &w, &["ledger", "claim"]);

    std::fs::write(&p, "# 01: Doc, edited\n").unwrap();
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(r["stopped_at"], "check", "{r}");
    assert!(
        r["message"].as_str().unwrap().contains("uncommitted"),
        "{r}"
    );
    let rel = p.strip_prefix(&project).unwrap().to_string_lossy();
    git_in(&h, &project, &["checkout", "--", &rel]);

    std::fs::write(project.join("doc.md"), "draft\n").unwrap();
    let (code, r) = finish_json(&h, &w);
    assert_eq!(step_of(&r, "check").0, "passed", "{r}");
    assert_eq!(code, Some(1));
    assert_eq!(r["stopped_at"], "land", "{r}");
    assert!(
        r["message"]
            .as_str()
            .unwrap()
            .contains("no commit since the claim"),
        "{r}"
    );

    std::fs::write(project.join("doc.md"), "done\n").unwrap();
    git_in(&h, &project, &["add", "doc.md"]);
    git_in(
        &h,
        &project,
        &["commit", "--quiet", "--no-gpg-sign", "-m", "doc"],
    );
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    let remote = h.root.join("remote.git");
    let log = git_in(&h, &remote, &["log", "--oneline", "fleet/alpha"]);
    assert!(log.contains("doc"), "{log}");
}

fn lock_worktree(h: &Harness, path: &Path, on: bool) {
    let project = h.project.clone();
    let p = path.to_string_lossy();
    let verb = if on { "lock" } else { "unlock" };
    git_in(h, &project, &["worktree", verb, &p]);
}

fn reject_pushes(h: &Harness, on: bool) {
    let hook = h.root.join("remote.git/hooks/pre-receive");
    if on {
        std::fs::write(
            &hook,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\necho rejected >&2\nexit 1\n",
        )
        .unwrap();
        horch_core::runtime::process::make_executable(&hook).unwrap();
        let warmed =
            horch_e2e::harness::warm(std::process::Command::new(&hook).arg("warm")).unwrap();
        assert!(
            warmed.status.success(),
            "warming the pre-receive hook failed"
        );
    } else {
        let _ = std::fs::remove_file(&hook);
    }
}

#[test]
fn a_failed_push_after_a_land_is_retried_by_the_next_finish() {
    let h = finish_world("tl-push-retry");
    let (w, _) = claimed_with_commit(&h, "land,cleanup", None, "a.txt");
    reject_pushes(&h, true);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(
        step_of(&r, "land"),
        ("failed".into(), "landed, not pushed".into()),
        "{r}"
    );
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(
        step_of(&r, "land"),
        ("failed".into(), "landed, not pushed".into()),
        "{r}"
    );
    reject_pushes(&h, false);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    let project = h.project.clone();
    let remote = h.root.join("remote.git");
    assert_eq!(
        git_in(&h, &remote, &["rev-parse", "fleet/alpha"]),
        git_in(&h, &project, &["rev-parse", "fleet/alpha"])
    );
    assert_eq!(step_of(&r, "cleanup").0, "passed");
}

#[test]
fn a_replacement_commit_after_the_land_lands_and_is_pushed() {
    let h = finish_world("tl-reland");
    let (w1, path) = claimed_with_commit(&h, "land,cleanup", None, "a.txt");
    lock_worktree(&h, &path, true);
    let (code, r) = finish_json(&h, &w1);
    assert_eq!(code, Some(1));
    assert_eq!(step_of(&r, "land").0, "passed", "{r}");
    assert_eq!(step_of(&r, "cleanup").0, "failed", "{r}");
    ok(&h, &["ledger", "stop", &w1, "reaped in the test"]);
    let w2 = ok(
        &h,
        &[
            "ledger",
            "worker",
            "new",
            "--persona",
            "opus",
            "--replaces",
            &w1,
        ],
    )
    .trim()
    .to_string();
    let claim = ok_as(&h, &w2, &["ledger", "claim"]);
    assert!(claim.contains("already landed"), "{claim}");
    assert!(claim.contains("cleanup"), "the steps left: {claim}");
    lock_worktree(&h, &path, false);
    commit_file(&h, &path, "b.txt");
    let (code, r) = finish_json(&h, &w2);
    assert_eq!(code, Some(0), "{r}");
    let project = h.project.clone();
    assert_eq!(
        git_in(&h, &project, &["show", "fleet/alpha:b.txt"]),
        "b.txt"
    );
    let remote = h.root.join("remote.git");
    assert_eq!(git_in(&h, &remote, &["show", "fleet/alpha:b.txt"]), "b.txt");
    assert!(!path.exists(), "cleanup removed the worktree");
}

#[test]
fn a_commit_after_the_land_is_checked_and_reviewed_again() {
    let h = finish_world("tl-reland-review");
    let (w, path) = claimed_with_commit(&h, "check,code-sweep,land,cleanup", Some("true"), "a.txt");
    let clean = "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n";
    let (_, r) = finish_json(&h, &w);
    review_all(&h, r["queued_reviews"].as_array().unwrap().len(), clean);
    lock_worktree(&h, &path, true);
    let (_, r) = finish_json(&h, &w);
    assert_eq!(step_of(&r, "land").0, "passed", "{r}");
    assert_eq!(r["stopped_at"], "cleanup", "{r}");
    let check_rounds = r["steps"][0]["rounds"].as_i64().unwrap();

    lock_worktree(&h, &path, false);
    commit_file(&h, &path, "b.txt");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(r["stopped_at"], "code-sweep", "a new round: {r}");
    assert!(
        r["steps"][0]["rounds"].as_i64().unwrap() > check_rounds,
        "check ran again: {r}"
    );
    review_all_as(
        &h,
        "codex-reviewer-light",
        r["queued_reviews"].as_array().unwrap().len(),
        clean,
    );
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    let remote = h.root.join("remote.git");
    assert_eq!(git_in(&h, &remote, &["show", "fleet/alpha:b.txt"]), "b.txt");
}

#[test]
fn a_commit_in_a_second_worktree_after_the_land_goes_through_every_step() {
    let h = finish_world("tl-second-worktree");
    let steps = "check,code-sweep,land,pr,cleanup";
    let (w, first) = claimed_with_commit(&h, steps, Some("true"), "a.txt");
    pr_note(&h, &w);
    let (_, r) = finish_json(&h, &w);
    review_all(&h, r["queued_reviews"].as_array().unwrap().len(), CLEAN);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    assert!(!first.exists(), "cleanup removed the first worktree");

    let made = ok_as(&h, &w, &["ledger", "worktree", "new", "more"]);
    let second = PathBuf::from(made.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_file(&h, &second, "b.txt");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1), "the new commit has no review: {r}");
    assert_eq!(r["stopped_at"], "code-sweep", "{r}");
    review_all_as(
        &h,
        "codex-reviewer-light",
        r["queued_reviews"].as_array().unwrap().len(),
        CLEAN,
    );
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    for step in r["steps"].as_array().unwrap() {
        assert!(step["rounds"].as_i64().unwrap() > 1, "ran again: {step}");
    }
    let remote = h.root.join("remote.git");
    assert_eq!(git_in(&h, &remote, &["show", "fleet/alpha:b.txt"]), "b.txt");
    assert!(!second.exists(), "cleanup removed the second worktree");
}

#[test]
fn done_refuses_a_commit_after_a_passed_finish_until_the_next_finish_lands_it() {
    let h = finish_world("tl-done-late-commit");
    let (w, path) = claimed_with_commit(&h, "check,land", Some("true"), "a.txt");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    commit_file(&h, &path, "b.txt");

    let refused = as_worker(&h, &w, &["ledger", "done", "all done"]);

    let said = text(&refused);
    assert!(!refused.status.success(), "{said}");
    assert!(said.contains("1 commit "), "{said}");
    assert!(said.contains(&*path.to_string_lossy()), "{said}");
    assert!(said.contains("Run horch ledger finish"), "{said}");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
    ok_as(&h, &w, &["ledger", "done", "all done"]);
    let remote = h.root.join("remote.git");
    assert_eq!(git_in(&h, &remote, &["show", "fleet/alpha:b.txt"]), "b.txt");
}

fn joined_group_member(h: &Harness, file: &str) -> (String, PathBuf) {
    let w = worker_new(h, "opus");
    ok_as(h, &w, &["ledger", "claim"]);
    let made = ok_as(h, &w, &["ledger", "worktree", "new", "pair"]);
    let path = PathBuf::from(made.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_file(h, &path, file);
    (w, path)
}

fn queue_a_group_of_2(h: &Harness) {
    let map = "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n\
         | 01 | [A](a.md) | | 1 |\n| 02 | [B](b.md) | | 1 |\n";
    let map_file = ticket(h, "MAP", map);
    for name in ["a", "b"] {
        let body = format!(
            "# Write {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus`\n\
             **Kind:** feature\n**Category:** rust\n**Check:** `true`\n\
             **Own:** `{name}.txt`\n**Worktree:** pair\n\n## Goal\n\nWrite {name}.\n"
        );
        ticket(h, name, &body);
    }
    let steps = ["--steps", "check,land"];
    ok(
        h,
        &[&["ledger", "run", "new", "alpha"][..], &steps].concat(),
    );
    ok(h, &["ledger", "add-map", &map_file.to_string_lossy()]);
}

#[test]
fn done_refuses_the_last_member_of_a_group_with_a_commit_after_the_group_landed() {
    let h = finish_world("tl-group-late-commit");
    queue_a_group_of_2(&h);
    let (first, path) = joined_group_member(&h, "a.txt");
    let (last, _) = joined_group_member(&h, "b.txt");
    for member in [&first, &last] {
        let (code, r) = finish_json(&h, member);
        assert_eq!(code, Some(0), "{r}");
    }
    std::fs::write(path.join("b.txt"), "late\n").unwrap();
    git_in(
        &h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-am", "late"],
    );

    let refused = as_worker(&h, &last, &["ledger", "done", "all done"]);

    let said = text(&refused);
    assert!(!refused.status.success(), "{said}");
    assert!(said.contains("1 commit in the worktree"), "{said}");
    let (code, r) = finish_json(&h, &last);
    assert_eq!(code, Some(0), "{r}");
    let remote = h.root.join("remote.git");
    assert_eq!(git_in(&h, &remote, &["show", "fleet/alpha:b.txt"]), "late");
    ok_as(&h, &last, &["ledger", "done", "all done"]);
}

#[test]
fn a_landed_worktree_with_no_new_commit_passes_land_without_a_push() {
    let h = finish_world("tl-landed-again");
    let (w, path) = claimed_with_commit(&h, "land,cleanup", None, "a.txt");
    lock_worktree(&h, &path, true);
    let (_, r) = finish_json(&h, &w);
    let (_, landed) = step_of(&r, "land");
    reject_pushes(&h, true);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1));
    assert_eq!(step_of(&r, "land"), ("passed".into(), landed), "{r}");
    assert_eq!(r["stopped_at"], "cleanup", "{r}");
}

#[test]
fn a_landed_worktree_passes_land_at_once_in_a_run_with_no_remote() {
    let h = world("tl-landed-local");
    let (w, path) = claimed_with_commit(&h, "land,cleanup", None, "a.txt");
    lock_worktree(&h, &path, true);
    let (_, r) = finish_json(&h, &w);
    let (_, landed) = step_of(&r, "land");
    assert_eq!(r["stopped_at"], "cleanup", "{r}");
    let (_, r) = finish_json(&h, &w);
    assert_eq!(step_of(&r, "land"), ("passed".into(), landed), "{r}");
    lock_worktree(&h, &path, false);
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(0), "{r}");
}

#[test]
fn a_check_past_its_timeout_is_killed_with_its_children() {
    let h = finish_world("tl-check-timeout");
    ok(&h, &["ledger", "run", "new", "alpha", "--steps", "check"]);
    let p = ticket(&h, "01-a", "# 01: Feature\n");
    let pidfile = h.root.join("sleep.pid");
    let check = format!("/bin/sleep 3600 & echo $! > {}; wait", pidfile.display());
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &p.to_string_lossy(),
            "--primary",
            "opus",
            "--check",
            &check,
            "--check-timeout",
            "2",
        ],
    );
    let w = worker_new(&h, "opus");
    ok_as(&h, &w, &["ledger", "claim"]);
    let wt = ok_as(&h, &w, &["ledger", "worktree", "new", "feat"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_file(&h, &path, "a.txt");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1), "{r}");
    assert_eq!(
        step_of(&r, "check"),
        ("failed".into(), "timed out".into()),
        "{r}"
    );
    assert!(
        r["message"]
            .as_str()
            .unwrap()
            .contains("timed out after 2 s"),
        "{r}"
    );
    let pid = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .to_string();
    wait_for("the check's sleep to be gone", || {
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid])
            .status()
            .unwrap()
            .success();
        (!alive).then_some(())
    });
}

fn claimed_check(
    h: &Harness,
    persona: &str,
    check: &str,
    timeout: Option<&str>,
) -> (String, PathBuf) {
    ok(h, &["ledger", "run", "new", "alpha", "--steps", "check"]);
    let p = ticket(h, "01-a", "# 01: Feature\n");
    let p = p.to_string_lossy();
    let mut add = vec![
        "ledger",
        "add",
        "--file",
        &p,
        "--primary",
        persona,
        "--check",
        check,
    ];
    if let Some(t) = timeout {
        add.extend(["--check-timeout", t]);
    }
    ok(h, &add);
    let w = worker_new(h, persona);
    ok_as(h, &w, &["ledger", "claim"]);
    let wt = ok_as(h, &w, &["ledger", "worktree", "new", "feat"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_file(h, &path, "a.txt");
    (w, path)
}

#[cfg(target_os = "macos")]
#[test]
fn a_codex_workers_check_cannot_write_outside_its_worktree() {
    for (persona, sandboxed) in [("codex-sol", true), ("opus", false)] {
        let h = finish_world(&format!("tl-codex-check-{persona}"));
        let outside = h.root.join("outside.txt");
        let check = format!("echo in > inside.txt && echo out > {}", outside.display());
        let (w, path) = claimed_check(&h, persona, &check, None);
        let (code, r) = finish_json(&h, &w);
        let codex = h.calls_of("codex");
        if !sandboxed {
            assert_eq!(code, Some(0), "{r}");
            assert!(outside.is_file(), "the host allows the write");
            assert!(codex.is_empty(), "{codex:?}");
            continue;
        }
        assert_eq!(code, Some(1), "{r}");
        assert_eq!(step_of(&r, "check").0, "failed", "{r}");
        assert!(
            r["message"].as_str().unwrap().contains("codex sandbox"),
            "{r}"
        );
        assert!(!outside.exists(), "the check wrote outside its worktree");
        assert!(
            path.join("inside.txt").is_file(),
            "the worktree is writable"
        );
        assert_eq!(codex.len(), 1, "{codex:?}");
        assert_eq!(codex[0]["argv"][0], "sandbox", "{codex:?}");
        let writable: Vec<PathBuf> =
            serde_json::from_value(codex[0]["sandbox_writable"].clone()).unwrap();
        assert_eq!(writable, [h.state.clone(), path.clone()], "{codex:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_codex_workers_sandboxed_check_past_its_timeout_leaves_no_process() {
    let h = finish_world("tl-codex-check-timeout");
    let check = "echo $PPID > codex.pid; /bin/sleep 3600 & echo $! > sleep.pid; wait";
    let (w, path) = claimed_check(&h, "codex-sol", check, Some("2"));
    let warmed = std::process::Command::new(h.bin.join("codex"))
        .args(["debug", "models"])
        .output()
        .expect("warming the fake codex");
    assert!(warmed.status.success(), "warming the fake codex failed");
    let (code, r) = finish_json(&h, &w);
    assert_eq!(code, Some(1), "{r}");
    assert_eq!(
        step_of(&r, "check"),
        ("failed".into(), "timed out".into()),
        "{r}"
    );
    assert!(
        r["message"]
            .as_str()
            .unwrap()
            .contains("timed out after 2 s"),
        "{r}"
    );
    assert_eq!(h.calls_of("codex")[0]["argv"][0], "sandbox");
    for file in ["sleep.pid", "codex.pid"] {
        let pid = std::fs::read_to_string(path.join(file))
            .unwrap()
            .trim()
            .to_string();
        wait_for(&format!("the process in {file} to be gone"), || {
            let alive = std::process::Command::new("kill")
                .args(["-0", &pid])
                .status()
                .unwrap()
                .success();
            (!alive).then_some(())
        });
    }
}

#[test]
fn a_land_checks_outside_the_lock_and_lands_after_a_faster_task() {
    let h = finish_world("tl-land-race");
    ok(&h, &["ledger", "run", "new", "alpha", "--steps", "land"]);
    let started = h.root.join("a-started");
    let release = h.root.join("a-release");
    let slow = format!(
        "/usr/bin/touch {}; i=0; while [ $i -lt 6000 ]; do [ -e {} ] && exit 0; /bin/sleep 0.1; i=$((i + 1)); done; exit 1",
        started.display(),
        release.display()
    );
    for (name, check) in [("01-a", slow.as_str()), ("02-b", "true")] {
        let p = ticket(&h, name, &format!("# {name}\n"));
        ok(
            &h,
            &[
                "ledger",
                "add",
                "--file",
                &p.to_string_lossy(),
                "--primary",
                "opus",
                "--check",
                check,
            ],
        );
    }
    let wa = worker_new(&h, "opus");
    ok_as(&h, &wa, &["ledger", "claim"]);
    let wb = worker_new(&h, "opus");
    ok_as(&h, &wb, &["ledger", "claim"]);
    let mut paths = Vec::new();
    for (w, name, file) in [(&wa, "a", "a.txt"), (&wb, "b", "b.txt")] {
        let wt = ok_as(&h, w, &["ledger", "worktree", "new", name]);
        let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
        commit_file(&h, &path, file);
        paths.push(path);
    }
    let mut a = h.horch(&["ledger", "finish", "--json"]);
    a.env("HORCH_WORKER_ID", &wa)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut a = a.spawn().unwrap();
    wait_for("A's land check", || started.exists().then_some(()));
    let (code, r) = finish_json(&h, &wb);
    assert_eq!(code, Some(0), "B lands while A checks: {r}");
    assert!(a.try_wait().unwrap().is_none(), "A still checks");
    std::fs::write(&release, "").unwrap();
    let out = a.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    let project = h.project.clone();
    let log = git_in(&h, &project, &["log", "--format=%s", "fleet/alpha"]);
    let order: Vec<&str> = log.lines().take(2).collect();
    assert_eq!(order, vec!["a.txt", "b.txt"], "A lands after B: {log}");
}

#[test]
fn a_cancelled_task_does_not_land_or_turn_done() {
    let h = finish_world("tl-cancel-land");
    ok(
        &h,
        &["ledger", "run", "new", "r2", "--steps", "land,cleanup"],
    );
    queue(&h, "01-a", "opus", &[]);
    let (w, path) = claim_and_commit(&h, "opus", "canc", "c.txt");
    let before = (rev(&h, "fleet/r2"), rev(&h, "origin/fleet/r2"));

    let o = ok(&h, &["ledger", "cancel", "T-1", "operator dropped it"]);
    assert!(o.contains("T-1 cancelled."), "{o}");
    assert_eq!(worker_status(&h, &w).0, "stopped");

    let mut cmd = h.horch(&["ledger", "finish"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let o = cmd.output().unwrap();
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("T-1 was cancelled"), "{}", text(&o));
    let mut cmd = h.horch(&["ledger", "done", "finished anyway"]);
    cmd.env("HORCH_WORKER_ID", &w);
    let o = cmd.output().unwrap();
    assert!(!o.status.success(), "{}", text(&o));
    git_in(&h, &h.project.clone(), &["fetch", "--quiet", "origin"]);
    assert_eq!((rev(&h, "fleet/r2"), rev(&h, "origin/fleet/r2")), before);
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["status"], "cancelled", "{t}");

    let st = out(&h.run(&["ledger", "status"]));
    assert!(st.contains("T-1   abandoned"), "{st}");
    assert!(path.join("c.txt").exists());
    let unf = ok(&h, &["ledger", "unfinished"]);
    assert!(unf.contains("T-1 was cancelled with its worktree"), "{unf}");

    ok(&h, &["ledger", "requeue", "T-1", "wanted after all"]);
    let w2 = worker_new(&h, "opus");
    let claim = ok_as(&h, &w2, &["ledger", "claim"]);
    assert!(
        claim.contains(&path.to_string_lossy().into_owned()),
        "{claim}"
    );
    assert_eq!(
        ok(&h, &["ledger", "unfinished"]).trim(),
        "No unfinished work."
    );
}

#[test]
fn a_cancel_during_the_land_lands_nothing() {
    let h = finish_world("tl-cancel-lock");
    ok(
        &h,
        &["ledger", "run", "new", "r2", "--steps", "land,cleanup"],
    );
    let go = h.root.join("go");
    let hold = format!("while [ ! -f '{}' ]; do /bin/sleep 0.1; done", go.display());
    queue(&h, "01-a", "opus", &["--check", &hold]);
    let (w, _) = claim_and_commit(&h, "opus", "a", "a.txt");
    let before = rev(&h, "fleet/r2");
    let worktree_of = |seq: &str| -> String {
        let st = json_of(&h, &["ledger", "status", "--json"]);
        st["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["task"] == seq)
            .map(|w| w["status"].as_str().unwrap().to_string())
            .unwrap_or_default()
    };
    let mut cmd = h.horch(&["ledger", "finish"]);
    cmd.env("HORCH_WORKER_ID", &w)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let finish = cmd.spawn().unwrap();
    wait_for("T-1 to start its land", || {
        (worktree_of("T-1") == "landing").then_some(())
    });
    ok(&h, &["ledger", "cancel", "T-1", "dropped during the land"]);
    std::fs::write(&go, "").unwrap();
    let o = finish.wait_with_output().unwrap();
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains("T-1 was cancelled: dropped during the land. Stop work"),
        "{}",
        text(&o)
    );
    assert_eq!(rev(&h, "fleet/r2"), before);
    let t = json_of(&h, &["ledger", "show", "T-1", "--json"]);
    assert_eq!(t["task"]["status"], "cancelled", "{t}");
    assert_eq!(worktree_of("T-1"), "abandoned");
}

#[test]
fn two_finishes_that_wait_for_a_third_run_their_steps_1_at_a_time() {
    use horch_core::taskledger::finish::detach;

    let h = finish_world("tl-finish-turns");
    let alone = h.root.join("alone");
    let overlap = h.root.join("overlap");
    let check = format!(
        "/bin/mkdir '{alone}' || {{ echo x > '{overlap}'; exit 1; }}; /bin/sleep 1; /bin/rmdir '{alone}'",
        alone = alone.display(),
        overlap = overlap.display()
    );
    let (w, _) = claimed_check(&h, "opus", &check, None);
    let task = json_of(&h, &["ledger", "show", "T-1", "--json"])["task"]["task_id"].clone();
    let run = detach::run_path(&h.root.join("evidence"), task.as_str().unwrap(), &w);
    let mut third = std::process::Command::new("/bin/sleep")
        .arg((3 * horch_e2e::harness::DEADLINE).as_secs().to_string())
        .spawn()
        .unwrap();
    detach::record(&run, third.id()).unwrap();

    let waiting = ["one", "two"].map(|name| finish_that_waits(&h, &w, name));
    end_while_the_ledger_is_locked(&h, &mut third);
    let ended = waiting.map(|finish| finish.wait_with_output().unwrap());

    assert!(!overlap.exists(), "2 checks ran at the same time");
    for o in &ended {
        assert_eq!(o.status.code(), Some(0), "{}", text(o));
        let report: serde_json::Value = serde_json::from_slice(&o.stdout)
            .unwrap_or_else(|e| panic!("not JSON, {e}: {}", text(o)));
        assert_eq!(report["complete"], true, "{report}");
    }
    assert!(!run.exists(), "the last finish removes the run file");
}

fn finish_that_waits(h: &Harness, worker: &str, name: &str) -> std::process::Child {
    let said = h.root.join(name);
    let finish = h
        .horch(&["ledger", "finish", "--json"])
        .env("HORCH_WORKER_ID", worker)
        .stdout(std::process::Stdio::piped())
        .stderr(std::fs::File::create(&said).unwrap())
        .spawn()
        .unwrap();
    wait_for("the finish to wait for the third", || {
        let said = std::fs::read_to_string(&said).unwrap();
        said.contains("waits until it ends").then_some(())
    });
    finish
}

fn end_while_the_ledger_is_locked(h: &Harness, finish: &mut std::process::Child) {
    let mut store = horch_core::taskledger::Store::open(&h.root.join("ledger.sqlite3")).unwrap();
    let ended = store.immediate(|_| {
        finish.kill()?;
        finish.wait()?;
        std::thread::sleep(std::time::Duration::from_secs(1));
        Ok(())
    });
    ended.unwrap();
}

#[test]
fn a_finish_with_json_or_wait_waits_for_the_detached_finish_that_runs() {
    use horch_core::taskledger::finish::detach;

    for flag in ["--json", "--wait"] {
        let h = finish_world("tl-finish-waits");
        let (w, _) = claimed_check(&h, "opus", "true", None);
        let task = json_of(&h, &["ledger", "show", "T-1", "--json"])["task"]["task_id"].clone();
        let evidence = h.root.join("evidence");
        let run = detach::run_path(&evidence, task.as_str().unwrap(), &w);
        let mut detached = std::process::Command::new("/bin/sleep")
            .arg("2")
            .spawn()
            .unwrap();
        detach::record(&run, detached.id()).unwrap();
        let ends = std::thread::spawn(move || detached.wait().unwrap());

        let mut cmd = h.horch(&["ledger", "finish", flag]);
        let o = cmd.env("HORCH_WORKER_ID", &w).output().unwrap();

        assert!(ends.is_finished(), "{flag} did not wait: {}", text(&o));
        assert_eq!(o.status.code(), Some(0), "{flag}: {}", text(&o));
        if flag == "--json" {
            let report: serde_json::Value = serde_json::from_slice(&o.stdout)
                .unwrap_or_else(|e| panic!("not JSON, {e}: {}", text(&o)));
            assert_eq!(report["complete"], true, "{report}");
        }
        ends.join().unwrap();
    }
}
