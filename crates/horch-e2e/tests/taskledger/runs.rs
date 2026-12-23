use std::path::{Path, PathBuf};
use std::process::Output;

use horch_e2e::harness::{wait_for, Harness};

use super::support::*;

fn world_with_unfinished_past_work() -> (Harness, PathBuf, PathBuf) {
    let h = world("tl-import");
    let proj = h.project.clone();
    let wtdir = proj.join(".worktrees");
    std::fs::create_dir_all(&wtdir).unwrap();
    let mk = |name: &str| {
        let p = wtdir.join(name);
        git_in(
            &h,
            &proj,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                name,
                &p.to_string_lossy(),
                "main",
            ],
        );
        p
    };
    let un = mk("w-unlanded");
    for n in 0..2 {
        std::fs::write(un.join(format!("f{n}.txt")), "x\n").unwrap();
        git_in(&h, &un, &["add", "."]);
        git_in(
            &h,
            &un,
            &["commit", "--quiet", "--no-gpg-sign", "-m", &format!("c{n}")],
        );
    }
    let dirty = mk("w-dirty");
    std::fs::write(dirty.join("wip.txt"), "wip\n").unwrap();
    mk("w-orphan");
    let landed = wtdir.join("w-landed");
    let link = h.root.join("proj-link");
    std::os::unix::fs::symlink(&proj, &link).unwrap();
    let p = link.to_string_lossy();
    let ledger = format!(
        r#"[
 {{"record_id":"r1","session_id":null,"agent":"claude","tier":"opus","model":"opus","role":"opus-1","status":"done","task":"Old done work","history":[{{"at":"2026-10-01T00:00:00Z","event":"done","text":"Did it"}}],"created_at":"2026-10-01T00:00:00Z","updated_at":"2026-10-01T00:00:00Z","project":"{p}"}},
 {{"record_id":"r2","agent":"codex","tier":"codex-terra","model":"gpt","role":"codex-terra-1","status":"working","task":"Crashed work","history":[],"created_at":"2026-10-02T00:00:00Z","updated_at":"2026-10-02T00:00:00Z","project":"{p}","workspace_id":"w9"}},
 {{"record_id":"r3","agent":"claude","tier":"opus","model":"opus","role":"opus-2","status":"done","task":"No project field","history":[],"created_at":"x","updated_at":"x"}}
]"#
    );
    std::fs::write(h.state.join("old-project.json"), ledger).unwrap();
    std::fs::create_dir_all(h.state.join("worktrees")).unwrap();
    let claim = |id: &str, path: &Path, branch: &str, state: &str, record: &str| {
        let path = link.join(path.strip_prefix(&proj).unwrap());
        serde_json::json!({
            "id": id, "name": id, "role": "x", "record_id": record,
            "path": path.display().to_string(), "branch": branch, "base": "main",
            "base_commit": "0", "created_at": "2026-10-01T00:00:00Z", "state": state,
            "landed_commit": null, "reason": null,
        })
    };
    std::fs::write(
        h.state.join("worktrees/repo.json"),
        serde_json::json!([
            claim("c1", &landed, "w-landed", "landed", "r1"),
            claim("c2", &un, "w-unlanded", "open", "r1"),
            claim("c3", &dirty, "w-dirty", "open", "r2"),
        ])
        .to_string(),
    )
    .unwrap();
    (h, un, link)
}

#[test]
fn the_import_finds_work_that_never_landed() {
    let (h, un, link) = world_with_unfinished_past_work();
    let proj = h.project.clone();
    let wtdir = proj.join(".worktrees");

    let dry = json_of(&h, &["ledger", "import", "--dry-run", "--json"]);
    assert_eq!(dry["dry_run"], true);
    assert_eq!(
        json_of(&h, &["ledger", "unfinished", "--json"])
            .as_array()
            .unwrap()
            .len(),
        0,
        "a dry run keeps nothing"
    );

    let r = json_of(&h, &["ledger", "import", "--json"]);
    assert_eq!(r["raw_added"], 6, "{r}");
    assert_eq!(
        r["map_errors"], 1,
        "the record with no project keeps its raw row: {r}"
    );
    let f = &r["findings"];
    assert_eq!(f["worktree_unlanded"], 1, "{r}");
    assert_eq!(
        f["done_not_landed"], 1,
        "r1 is done but its claim c2 did not land: {r}"
    );
    assert_eq!(f["dirty_worktree"], 1, "{r}");
    assert_eq!(f["worktree_orphan"], 1, "{r}");
    assert_eq!(f["ended_without_done"], 1, "{r}");

    let again = json_of(&h, &["ledger", "import", "--json"]);
    assert_eq!(again["raw_added"], 0);
    assert_eq!(again["raw_skipped"], 6);
    assert!(again["findings"].as_object().unwrap().is_empty(), "{again}");

    let list = json_of(&h, &["ledger", "unfinished", "--json"]);
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 5);
    let orphan = list
        .iter()
        .find(|f| f["kind"] == "worktree_orphan")
        .unwrap();
    let o = h.run(&[
        "ledger",
        "dismiss",
        &orphan["finding_id"].to_string(),
        "x",
        "--cleanup",
    ]);
    assert!(
        !o.status.success() && text(&o).contains("no recorded worktree"),
        "{}",
        text(&o)
    );
    assert!(
        wtdir.join("w-orphan").exists(),
        "an orphan is never removed"
    );
    let unl = list
        .iter()
        .find(|f| f["kind"] == "worktree_unlanded")
        .unwrap();
    let o = h.run(&[
        "ledger",
        "dismiss",
        &unl["finding_id"].to_string(),
        "x",
        "--cleanup",
    ]);
    assert!(
        !o.status.success() && text(&o).contains("not on main"),
        "{}",
        text(&o)
    );
    assert!(un.exists());

    ok(&h, &["ledger", "run", "new", "again"]);
    let t = ticket(&h, "finish-it", "# Finish the unlanded work\n");
    ok(
        &h,
        &[
            "ledger",
            "reopen",
            &unl["finding_id"].to_string(),
            "--file",
            &t.to_string_lossy(),
            "--primary",
            "opus",
        ],
    );
    let w = worker_new(&h, "opus");
    let c = ok_as(&h, &w, &["ledger", "claim"]);
    assert!(c.contains("Reopened from unfinished past work"), "{c}");
    let un_claimed = link.join(un.strip_prefix(&proj).unwrap());
    assert!(
        c.contains(&format!("Worktree: {}", un_claimed.display())),
        "{c}"
    );
    let ticket = ticket_line(&c);
    assert!(Path::new(&ticket).is_absolute(), "{c}");
    assert!(ticket.ends_with("tickets/finish-it.md"), "{c}");
}

fn shows_run(o: &Output, slug: &str) -> bool {
    out(o).starts_with(&format!("Run {slug} (active)."))
}

#[test]
fn a_command_means_the_run_it_names_before_the_run_of_its_worker() {
    let h = world("tl-which-run");
    ok(&h, &["ledger", "run", "new", "a"]);
    ok(&h, &["ledger", "run", "new", "b"]);
    let in_b = ok(
        &h,
        &["ledger", "worker", "new", "--persona", "opus", "--run", "b"],
    )
    .trim()
    .to_string();

    let o = h.run(&["ledger", "status"]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("2 active runs"), "{}", text(&o));

    let o = h.run(&["ledger", "status", "--run", "a"]);
    assert!(shows_run(&o, "a"), "{}", text(&o));
    let o = run_env(&h, &[("HORCH_RUN_ID", "b")], &["ledger", "status"]);
    assert!(shows_run(&o, "b"), "{}", text(&o));
    let o = run_env(
        &h,
        &[("HORCH_RUN_ID", "b")],
        &["ledger", "status", "--run", "a"],
    );
    assert!(shows_run(&o, "a"), "{}", text(&o));

    let as_worker = |extra: &[(&str, &str)], args: &[&str]| {
        let mut env = vec![("HORCH_WORKER_ID", in_b.as_str())];
        env.extend_from_slice(extra);
        run_env(&h, &env, args)
    };
    let o = as_worker(&[], &["ledger", "status"]);
    assert!(shows_run(&o, "b"), "{}", text(&o));
    let o = as_worker(&[("HORCH_RUN_ID", "")], &["ledger", "status"]);
    assert!(shows_run(&o, "b"), "{}", text(&o));
    let o = as_worker(&[], &["ledger", "status", "--run", "a"]);
    assert!(shows_run(&o, "a"), "{}", text(&o));
    let o = as_worker(&[("HORCH_RUN_ID", "a")], &["ledger", "status"]);
    assert!(shows_run(&o, "a"), "{}", text(&o));

    let o = run_env(
        &h,
        &[("HORCH_WORKER_ID", "no-such-worker")],
        &["ledger", "status"],
    );
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("2 active runs"), "{}", text(&o));
}

#[test]
fn a_command_from_another_workspace_says_whose_run_it_uses() {
    let h = fleet("tl-which-ws", "default");
    ok(&h, &["ledger", "run", "new", "a"]);
    let note = "horch: NOTE: this command uses run a of workspace w1, not of this workspace w2. \
                Name a run with --run <slug>.";
    let o = run_env(&h, &[("HORCH_WORKSPACE_ID", "w2")], &["ledger", "status"]);
    assert!(shows_run(&o, "a"), "{}", text(&o));
    let stderr = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(stderr.lines().any(|l| l == note), "{}", text(&o));

    for (env, args) in [
        (&[][..], &["ledger", "status"][..]),
        (
            &[("HORCH_WORKSPACE_ID", "w2")][..],
            &["ledger", "status", "--run", "a"][..],
        ),
    ] {
        let o = run_env(&h, env, args);
        assert!(shows_run(&o, "a"), "{}", text(&o));
        assert!(
            !String::from_utf8_lossy(&o.stderr).contains("this command uses run"),
            "{}",
            text(&o)
        );
    }
}

#[test]
fn a_closed_run_frees_the_project_for_the_next_run() {
    let h = world("tl-close");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus", &[]);

    let o = h.run(&["ledger", "run", "close"]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("T-1 (queued)"), "{}", text(&o));

    ok(&h, &["ledger", "cancel", "T-1", "not needed"]);
    let closed = ok(&h, &["ledger", "run", "close"]);
    assert!(
        closed.contains("NOTE: no commits landed on fleet/a beyond main"),
        "{closed}"
    );
    assert!(closed.contains("Run a closed as done."), "{closed}");
    ok(&h, &["ledger", "run", "new", "b"]);
    let o = h.run(&["ledger", "status"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(out(&o).starts_with("Run b (active)."), "{}", text(&o));

    ok(
        &h,
        &["ledger", "run", "gate", "--run", "b", "--check", "true"],
    );
    ok(&h, &["ledger", "run", "close", "--run", "b"]);
    ok(&h, &["ledger", "run", "new", "a"]);
    let runs = json_of(&h, &["ledger", "run", "list", "--json"]);
    let status: Vec<(&str, &str)> = runs
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["slug"].as_str().unwrap(), r["status"].as_str().unwrap()))
        .collect();
    assert_eq!(status, [("a", "active"), ("b", "done"), ("a", "done")]);
}

fn world_with_bare_origin(name: &str) -> (Harness, PathBuf) {
    let h = world(name);
    let bare = h.root.join("origin.git");
    let root = h.root.clone();
    git_in(
        &h,
        &root,
        &["init", "--quiet", "--bare", &bare.to_string_lossy()],
    );
    git_in(
        &h,
        &h.project.clone(),
        &["remote", "add", "origin", &bare.to_string_lossy()],
    );
    (h, bare)
}

fn land_a_local_task(h: &Harness, name: &str) {
    queue(h, name, "opus", &["--check", "true"]);
    let w = worker_new(h, "opus");
    ok_as(h, &w, &["ledger", "claim"]);
    let wt = ok_as(h, &w, &["ledger", "worktree", "new", name]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    std::fs::write(path.join(format!("{name}.txt")), "work\n").unwrap();
    git_in(h, &path, &["add", "."]);
    git_in(
        h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", name],
    );
    pr_note(h, &w);
    let (code, r) = finish_json(h, &w);
    assert_eq!(code, Some(0), "{r}");
    assert!(!path.exists(), "{name}: cleanup removed the worktree");
    ok_as(h, &w, &["ledger", "done", &format!("{name} landed.")]);
}

#[test]
fn fu_a08_a_no_push_run_lands_and_closes_without_a_push() {
    let (h, bare) = world_with_bare_origin("tl-no-push");
    ok(
        &h,
        &[
            "ledger",
            "run",
            "new",
            "local",
            "--no-push",
            "--steps",
            "check,land,cleanup",
        ],
    );
    let status = ok(&h, &["ledger", "status"]);
    assert!(status.contains("Remote: none (local only)."), "{status}");
    land_a_local_task(&h, "01-a");
    land_a_local_task(&h, "02-b");
    assert_eq!(git_in(&h, &bare, &["for-each-ref"]), "");

    let tip = git_in(&h, &h.project.clone(), &["rev-parse", "fleet/local"]);
    ok(&h, &["ledger", "run", "gate", "--check", "true"]);
    let closed = ok(&h, &["ledger", "run", "close"]);
    assert!(
        closed.contains(&format!(
            "NOTE: run local is local only and pushed nothing. Its result is the local branch fleet/local at {tip}."
        )),
        "{closed}"
    );
    assert!(closed.contains("Run local closed as done."), "{closed}");
    assert_eq!(git_in(&h, &bare, &["for-each-ref"]), "");
}

#[test]
fn fu_a09_run_new_refuses_a_remote_that_is_a_path() {
    let (h, bare) = world_with_bare_origin("tl-bad-remote");
    let o = h.run(&[
        "ledger",
        "run",
        "new",
        "r",
        "--remote",
        &bare.to_string_lossy(),
    ]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains("git remote add <name> <url>"),
        "{}",
        text(&o)
    );
}

#[test]
fn close_abandon_cancels_the_open_tasks() {
    let h = world("tl-abandon");
    ok(&h, &["ledger", "run", "new", "a"]);
    queue(&h, "01-a", "opus", &[]);
    let o = ok(
        &h,
        &["ledger", "run", "close", "--abandon", "operator dropped it"],
    );
    assert!(o.contains("T-1 cancelled."), "{o}");
    assert!(o.contains("Run a closed as abandoned."), "{o}");
    let t = json_of(&h, &["ledger", "show", "T-1", "--run", "a", "--json"]);
    assert_eq!(t["task"]["status"], "cancelled", "{t}");
}

#[test]
fn run_new_refuses_an_old_run_branch_behind_the_main_branch() {
    let h = world("tl-oldbranch");
    ok(&h, &["ledger", "run", "new", "a"]);
    ok(&h, &["ledger", "run", "gate", "--check", "true"]);
    ok(&h, &["ledger", "run", "close"]);
    project_file(&h, "new.txt", "x");
    git_commit_all(&h, "main moves on");
    let o = h.run(&["ledger", "run", "new", "a"]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("branch fleet/a exists"), "{}", text(&o));
}

#[test]
fn the_watchdog_of_a_closed_run_exits() {
    let h = world("tl-close-watch");
    ok(&h, &["ledger", "run", "new", "a", "--check-every", "10"]);
    let mut child = h
        .horch(&["ledger", "watch", "--run", "a"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let run_id = json_of(&h, &["ledger", "status", "--json"])["run"]["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    wait_for("the watchdog to hold its lock", || {
        horch_core::taskledger::watchdog::holder(&h.root.join("locks"), &run_id)
            .filter(|w| w.pid == child.id())
    });
    assert!(child.try_wait().unwrap().is_none(), "the watchdog runs");
    ok(&h, &["ledger", "run", "gate", "--check", "true"]);
    ok(&h, &["ledger", "run", "close"]);
    let status = wait_for("the watchdog of a closed run to exit", || {
        child.try_wait().unwrap()
    });
    assert!(status.success());
}
