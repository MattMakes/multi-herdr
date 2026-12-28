use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

pub(super) fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

pub(super) fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

pub(super) fn world(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h
}

pub(super) fn fleet(name: &str, scenario: &str) -> Harness {
    let mut h = world(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_FAKE_SCENARIO", scenario);
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    h
}

pub(super) fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

pub(super) fn ok_as(h: &Harness, worker: &str, args: &[&str]) -> String {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_WORKER_ID", worker);
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "horch {}: {}", args.join(" "), text(&o));
    out(&o)
}

pub(super) fn json_of(h: &Harness, args: &[&str]) -> Value {
    let o = h.run(args);
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)))
}

pub(super) fn ticket(h: &Harness, name: &str, body: &str) -> PathBuf {
    let dir = h.project.join("tickets");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.md"));
    std::fs::write(&p, body).unwrap();
    p
}

pub(super) fn worker_new(h: &Harness, persona: &str) -> String {
    ok(h, &["ledger", "worker", "new", "--persona", persona])
        .trim()
        .to_string()
}

pub(super) fn project_file(h: &Harness, rel: &str, body: &str) {
    let p = h.project.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

pub(super) fn git_commit_all(h: &Harness, message: &str) {
    for args in [&["add", "-A"][..], &["commit", "-q", "-m", message][..]] {
        let o = h.git_cmd(args).current_dir(&h.project).output().unwrap();
        assert!(o.status.success(), "git {}: {}", args.join(" "), text(&o));
    }
}

pub(super) fn ticket_line(claim: &str) -> String {
    let line = claim
        .lines()
        .find_map(|l| l.strip_prefix("Ticket: "))
        .unwrap_or_else(|| panic!("no Ticket line: {claim}"));
    line.strip_suffix(". Read it in full and follow it exactly.")
        .or_else(|| {
            line.strip_suffix(
                ". The snapshot above is the ticket. Follow it exactly. The file can differ from it.",
            )
        })
        .unwrap_or(line)
        .to_string()
}

pub(super) fn worker_json(h: &Harness, id: &str) -> Value {
    json_of(h, &["ledger", "show", id, "--json"])["worker"].clone()
}

pub(super) const FAKE_GH: &str = r#"#!/bin/sh
if [ "$1" = warm ]; then exit 0; fi
st="$FAKE_GH_DIR"
cmd="$1 $2"
shift 2
echo "$cmd $*" >> "$st/calls"
case "$cmd" in
"pr create")
  while [ $# -gt 0 ]; do
    case "$1" in
      --body-file) /bin/cat "$2" > "$st/body"; shift 2;;
      *) shift;;
    esac
  done
  echo "https://github.com/o/r/pull/7";;
"pr view")
  head=$("$HORCH_GIT_BIN" rev-parse "refs/remotes/origin/$FAKE_GH_BRANCH")
  b=$(/usr/bin/sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' "$st/body" | /usr/bin/awk 'BEGIN{ORS="\\n"}{print}')
  printf '{"body":"%s","headRefOid":"%s"}\n' "$b" "$head";;
"pr edit")
  shift
  if [ "$1" = "--body-file" ]; then /bin/cat "$2" > "$st/body"; fi;;
esac
"#;

pub(crate) fn git_in(h: &Harness, dir: &Path, args: &[&str]) -> String {
    let mut c = h.git_cmd(args);
    c.current_dir(dir);
    let o = c.output().unwrap();
    assert!(o.status.success(), "git {}: {}", args.join(" "), text(&o));
    out(&o).trim().to_string()
}

pub(crate) fn add_remote_and_gh(h: &mut Harness, run_branch: &str) {
    let remote = h.root.join("remote.git");
    let root = h.root.clone();
    git_in(
        h,
        &root,
        &["init", "--quiet", "--bare", &remote.to_string_lossy()],
    );
    git_in(
        h,
        &h.project.clone(),
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git_in(
        h,
        &h.project.clone(),
        &["push", "--quiet", "origin", "main"],
    );
    let gh_dir = h.root.join("gh");
    std::fs::create_dir_all(&gh_dir).unwrap();
    h.write_warmed("gh", FAKE_GH.as_bytes());
    h.set("HORCH_GH_BIN", h.bin.join("gh").to_string_lossy());
    h.set("FAKE_GH_DIR", gh_dir.to_string_lossy());
    h.set("FAKE_GH_BRANCH", run_branch);
}

pub(super) fn finish_world(name: &str) -> Harness {
    let mut h = world(name);
    add_remote_and_gh(&mut h, "fleet/alpha");
    let cli = h.write_warmed(
        "fake-complexity",
        b"#!/bin/sh\necho '{\"files\":[],\"violations\":[]}'\n",
    );
    h.set("HORCH_COMPLEXITY_CLI", cli.to_string_lossy());
    let sweep = h.root.join("code-sweep");
    std::fs::create_dir_all(sweep.join("reviewers")).unwrap();
    for r in [
        "bug-hunter",
        "clarity-checker",
        "coverage-analyst",
        "vulnerability-scanner",
        "structure-inspector",
        "efficiency-auditor",
        "contract-guardian",
        "waste-detector",
        "reliability-auditor",
        "dependency-examiner",
        "power-of-ten-reviewer",
        "interface-auditor",
    ] {
        std::fs::write(
            sweep.join("reviewers").join(format!("{r}.md")),
            format!("You are {r}.\n"),
        )
        .unwrap();
    }
    h.set("HORCH_CODE_SWEEP_DIR", sweep.to_string_lossy());
    h
}

pub(super) fn finish_json(h: &Harness, worker: &str) -> (Option<i32>, Value) {
    let mut cmd = h.horch(&["ledger", "finish", "--json"]);
    cmd.env("HORCH_WORKER_ID", worker);
    let o = cmd.output().unwrap();
    let v: Value =
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o)));
    (o.status.code(), v)
}

pub(super) fn pr_note(h: &Harness, worker: &str) {
    let file = h.root.join("note.md");
    std::fs::write(
        &file,
        "## What changes\nA feature.\n## Why\nUsers asked.\n## Gotchas\nnone\n",
    )
    .unwrap();
    ok_as(h, worker, &["ledger", "pr-note", &file.to_string_lossy()]);
}

pub(super) fn review_all(h: &Harness, n: usize, findings: &str) -> String {
    review_all_as(h, "codex-reviewer", n, findings)
}

pub(super) fn review_all_as(h: &Harness, persona: &str, n: usize, findings: &str) -> String {
    let mut last = String::new();
    for _ in 0..n {
        let rw = worker_new(h, persona);
        let c: Value =
            serde_json::from_str(&ok_as(h, &rw, &["ledger", "claim", "--json"])).unwrap();
        assert_eq!(c["outcome"], "claimed", "{c}");
        let f = c["task"]["spec_ref"].as_str().unwrap().to_string();
        std::fs::write(&f, findings).unwrap();
        ok_as(h, &rw, &["ledger", "done", "reviewed"]);
        last = rw;
    }
    last
}

pub(super) fn comment_sweep(h: &Harness, w: &str) {
    let (code, r) = finish_json(h, w);
    assert_eq!(code, Some(1), "{r}");
    assert_eq!(r["stopped_at"], "comment-sweep", "{r}");
    assert_eq!(r["queued_reviews"].as_array().unwrap().len(), 1, "{r}");
    review_all_as(
        h,
        "comment-remover",
        1,
        "Files changed: none\nDeletions: 0\nFlags:\nSkipped: none\n",
    );
}

pub(super) fn as_worker(h: &Harness, worker: &str, args: &[&str]) -> Output {
    let mut cmd = h.horch(args);
    cmd.env("HORCH_WORKER_ID", worker);
    cmd.output().unwrap()
}

pub(super) fn claimed_with_commit(
    h: &Harness,
    steps: &str,
    check: Option<&str>,
    file: &str,
) -> (String, PathBuf) {
    ok(h, &["ledger", "run", "new", "alpha", "--steps", steps]);
    let body = match check {
        Some(_) => "# 01: Feature\n",
        None => "# 01: Feature\n\n**Check:** none\n",
    };
    let p = ticket(h, "01-a", body);
    let mut add = vec![
        "ledger".to_string(),
        "add".into(),
        "--file".into(),
        p.to_string_lossy().into_owned(),
        "--primary".into(),
        "opus".into(),
    ];
    if let Some(c) = check {
        add.extend(["--check".into(), c.to_string()]);
    }
    ok(h, &add.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let w = worker_new(h, "opus");
    ok_as(h, &w, &["ledger", "claim"]);
    let wt = ok_as(h, &w, &["ledger", "worktree", "new", "feat"]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    commit_file(h, &path, file);
    (w, path)
}

pub(super) fn commit_file(h: &Harness, dir: &Path, file: &str) {
    std::fs::write(dir.join(file), format!("{file}\n")).unwrap();
    git_in(h, dir, &["add", file]);
    git_in(h, dir, &["commit", "--quiet", "--no-gpg-sign", "-m", file]);
}

pub(super) fn step_of(r: &Value, name: &str) -> (String, String) {
    let s = r["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no step {name}: {r}"));
    (
        s["status"].as_str().unwrap_or("").to_string(),
        s["verdict"].as_str().unwrap_or("").to_string(),
    )
}

pub(super) const CLEAN: &str = "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n";

pub(super) fn run_env(h: &Harness, env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut cmd = h.horch(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

pub(super) fn queue(h: &Harness, name: &str, persona: &str, extra: &[&str]) {
    let p = ticket(h, name, &format!("# {name}\n"));
    let p = p.to_string_lossy().into_owned();
    let mut args = vec!["ledger", "add", "--file", &p, "--primary", persona];
    args.extend_from_slice(extra);
    ok(h, &args);
}

pub(super) fn spawn_args<'a>(pane: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["spawn"];
    v.extend_from_slice(extra);
    v.extend_from_slice(&["--from-pane", pane, "--no-tile", "--force"]);
    v
}

pub(super) fn worker_status(h: &Harness, id: &str) -> (String, String) {
    let w = worker_json(h, id);
    (
        w["status"].as_str().unwrap_or_default().to_string(),
        w["end_reason"].as_str().unwrap_or_default().to_string(),
    )
}

pub(super) fn wakes(h: &Harness) -> Vec<String> {
    json_of(h, &["ledger", "events", "--json"])
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "woke")
        .map(|e| e["text"].as_str().unwrap().to_string())
        .collect()
}

pub(super) fn later(seconds: u64) -> String {
    horch_core::clock::stamp(horch_core::clock::now() + Duration::from_secs(seconds))
}

pub(super) struct Stand(std::process::Child);

impl Stand {
    pub(super) fn new() -> Stand {
        Stand(
            std::process::Command::new("sleep")
                .arg("300")
                .spawn()
                .unwrap(),
        )
    }

    pub(super) fn pid(&self) -> String {
        self.0.id().to_string()
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) fn plan_line(h: &Harness) -> String {
    ok(h, &["ledger", "plan-workers"]).trim().to_string()
}

pub(super) fn claim_and_commit(
    h: &Harness,
    persona: &str,
    name: &str,
    file: &str,
) -> (String, PathBuf) {
    let w = worker_new(h, persona);
    ok_as(h, &w, &["ledger", "claim"]);
    let wt = ok_as(h, &w, &["ledger", "worktree", "new", name]);
    let path = PathBuf::from(wt.lines().find_map(|l| l.strip_prefix("path: ")).unwrap());
    std::fs::write(path.join(file), "x\n").unwrap();
    git_in(h, &path, &["add", file]);
    git_in(
        h,
        &path,
        &["commit", "--quiet", "--no-gpg-sign", "-m", file],
    );
    (w, path)
}

pub(super) fn rev(h: &Harness, what: &str) -> String {
    git_in(h, &h.project.clone(), &["rev-parse", what])
        .trim()
        .to_string()
}

pub(super) const REPORT_TICKET: &str = "# 01: Survey\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus`\n**Kind:** report\n**Check:** `just old`\n";

pub(super) fn refused(o: &Output, why: &str) {
    assert!(!o.status.success(), "{}", text(o));
    assert!(text(o).contains(why), "{}", text(o));
}
