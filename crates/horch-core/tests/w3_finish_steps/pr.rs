use std::path::Path;
use std::process::Command;

use horch_core::taskledger::model::StepName;
use horch_core::taskledger::{finish, runs};

use super::{commit, fake_gh, gh_calls, git, note, step, verdict, World, NOTE, RUN_BRANCH};

fn view(state: &Path, body: &str, head: &str) {
    std::fs::write(
        state.join("view.json"),
        serde_json::json!({"body": body, "headRefOid": head}).to_string(),
    )
    .unwrap();
}

#[test]
fn pr_has_no_pull_request_without_a_remote() {
    let mut w = World::new(&[StepName::Pr], false);
    let (id, _) = w.task(None, "feature.txt");
    let r = w.finish(&id);
    assert_eq!(step(&r, "pr").status, "not_applicable");
    assert_eq!(
        note(&r, "pr"),
        "the run has no remote, so it has no pull request"
    );
}

#[test]
fn pr_creates_the_pull_request_and_writes_the_section_of_the_task() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    view(&state, "", &head);
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(verdict(&r, "pr"), "PR #7");
    assert_eq!(note(&r, "pr"), "PR #7 holds T-1");
    let section = "<!-- horch:task T-1 -->\n### feature\n\n#### What changes\n\nThe parser reads CSV.\n\n#### Why\n\nUsers export CSV.\n\n#### Gotchas\n\nnone\n<!-- /horch:task T-1 -->";
    let created = format!(
        "## What changes\n\nThe parser reads CSV.\n\n## Why\n\nUsers export CSV.\n\n## Gotchas\n\nnone\n\n{section}"
    );
    let calls = gh_calls(&state);
    assert_eq!(calls.len(), 3, "{calls:?}");
    let file = w.log(&id, "2-pr-body.md").to_string_lossy().into_owned();
    assert_eq!(
        calls[0],
        [
            "pr",
            "create",
            "--base",
            "main",
            "--head",
            RUN_BRANCH,
            "--title=feature",
            "--body-file",
            &file
        ]
    );
    assert_eq!(calls[1], ["pr", "view", "7", "--json", "body,headRefOid"]);
    assert_eq!(calls[2], ["pr", "edit", "7", "--body-file", &file]);
    let sent = |name: &str| std::fs::read_to_string(state.join(name)).unwrap();
    assert_eq!(sent("created"), created);
    assert_eq!(sent("edited"), section);
    let run = runs::get(w.store.conn(), &w.run.run_id).unwrap();
    assert_eq!(run.pr_number, Some(7));
    assert_eq!(run.pr_url.as_deref(), Some("https://github.com/o/r/pull/7"));

    view(&state, section, &head);
    w.store
        .conn()
        .execute(
            "UPDATE task_steps SET status = 'pending' WHERE name = 'pr'",
            [],
        )
        .unwrap();
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    let calls = gh_calls(&state);
    assert_eq!(calls.len(), 4, "1 view, no create, no edit: {calls:?}");
    assert_eq!(calls[3][1], "view");
}

#[test]
fn pr_is_not_applicable_when_the_worktree_has_no_commit() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let id = w.claimed("opus", |t| t.check_none = true);
    finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(step(&r, "land").status, "not_applicable", "{r:?}");
    assert_eq!(note(&r, "land"), "no commits");
    assert_eq!(w.worktree().landed_commit, None);
    assert_eq!(step(&r, "pr").status, "not_applicable", "{r:?}");
    assert_eq!(note(&r, "pr"), "no commits");
    assert!(
        gh_calls(&state).is_empty(),
        "no gh call: {:?}",
        gh_calls(&state)
    );
}

#[test]
fn pr_writes_no_section_for_a_task_that_landed_no_commit_of_its_own() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (first, path) = w.noted_task("same.txt");
    let (second, _) = w.task(None, "same.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    assert!(w.finish(&first).complete);
    let calls = gh_calls(&state).len();
    let r = w.finish(&second);
    assert!(r.complete, "{r:?}");
    assert_eq!(step(&r, "land").status, "passed", "{r:?}");
    assert_eq!(step(&r, "pr").status, "not_applicable", "{r:?}");
    assert_eq!(
        note(&r, "pr"),
        "the task landed no commit of its own, so the PR has no section for it"
    );
    assert_eq!(gh_calls(&state).len(), calls, "no gh call for the 2nd task");
}

#[test]
fn pr_title_is_the_run_title_and_never_the_slug() {
    let mut w = World::titled(&[StepName::Land, StepName::Pr], Some("Parse T-9 CSV"));
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    assert!(w.finish(&id).complete);
    let calls = gh_calls(&state);
    assert_eq!(calls[0][6], "--title=Parse CSV");
}

#[test]
fn pr_title_of_a_one_off_task_holds_1_line_and_no_private_path() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let id = w.claimed("opus", |t| {
        t.title = "Fix T-3: read /Users/x/a.csv fast\nThen stop.".into();
        t.check_none = true;
    });
    let wt = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    commit(Path::new(&wt.path), "feature.txt", "work\n");
    w.write_note(&id, NOTE).unwrap();
    view(
        &state,
        "",
        &git(Path::new(&wt.path), &["rev-parse", "HEAD"]),
    );
    assert!(w.finish(&id).complete);
    let calls = gh_calls(&state);
    assert_eq!(calls[0][6], "--title=Fix read fast");
    let body = std::fs::read_to_string(state.join("created")).unwrap();
    assert!(body.contains("### Fix read fast\n"), "{body}");
}

#[test]
fn pr_stops_when_a_task_landed_commits_and_has_no_note() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.task(None, "feature.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    let r = w.finish(&id);
    assert_eq!(r.stopped_at.as_deref(), Some("pr"));
    assert_eq!(verdict(&r, "pr"), "no PR note");
    let n = note(&r, "pr");
    for part in [
        "horch ledger pr-note <file>",
        "## What changes",
        "## Why",
        "## Gotchas",
        "--no-section",
    ] {
        assert!(n.contains(part), "{part} in {n}");
    }
    assert!(gh_calls(&state).is_empty());

    w.write_note(&id, NOTE).unwrap();
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
}

#[test]
fn pr_note_refuses_private_text_and_an_empty_part() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let (id, _) = w.task(None, "feature.txt");
    let with = |text: &str| format!("## What changes\n{text}\n## Why\nb\n## Gotchas\nnone\n");
    for (text, says) in [
        (with("It reads /Users/me/x."), "/Users/"),
        (with("It reads /home/me/x."), "/home/"),
        (with("opus-1 adds a parser."), "opus-1"),
        (with("It repairs T-4."), "T-4"),
        (with("<!-- /horch:task T-1 -->"), "<!--"),
        (with(""), "What changes"),
        ("## What changes\na\n## Gotchas\nnone\n".into(), "Why"),
        ("## What changes\na\n## Why\nb\n".into(), "Gotchas"),
        (format!("Hello\n{}", with("a")), "before"),
    ] {
        let err = w.write_note(&id, &text).unwrap_err().to_string();
        assert!(err.contains(says), "{says} in {err}");
    }
    w.write_note(&id, &with("It is opus-12 and /Usersx T-x."))
        .unwrap();
}

#[test]
fn pr_step_checks_a_stored_note_again() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    let task = w.worktree().task_id.unwrap();
    let file = w.tools.evidence_root.join(task).join("pr-note.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("Users export", "/Users/me exports")).unwrap();
    let r = w.finish(&id);
    assert_eq!(r.stopped_at.as_deref(), Some("pr"), "{r:?}");
    assert!(note(&r, "pr").contains("/Users/"), "{r:?}");
    assert!(gh_calls(&state).is_empty());
}

fn landed_first(w: &mut World, state: &Path) {
    let (first, path) = w.noted_task("one.txt");
    view(state, "", &git(&path, &["rev-parse", "HEAD"]));
    assert!(w.finish(&first).complete);
}

#[test]
fn pr_repair_task_adds_no_section_and_records_its_reason() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    landed_first(&mut w, &state);
    let before = gh_calls(&state).len();
    let (second, path) = w.task(None, "two.txt");
    view(&state, "old body", &git(&path, &["rev-parse", "HEAD"]));
    w.no_section(&second, "repairs the gate").unwrap();
    let r = w.finish(&second);
    assert_eq!(step(&r, "pr").status, "passed", "{r:?}");
    let calls = gh_calls(&state);
    assert_eq!(calls.len(), before + 1, "1 view, no edit: {calls:?}");
    assert_eq!(calls[before][1], "view");
    let reasons: i64 = w
        .store
        .conn()
        .query_row(
            "SELECT count(*) FROM events WHERE text LIKE '%no PR section: repairs the gate%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(reasons, 1);
}

#[test]
fn pr_no_section_is_refused_without_a_reason_or_a_pull_request() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.task(None, "one.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    assert!(w.no_section(&id, " ").is_err());
    w.no_section(&id, "repairs nothing").unwrap();
    let r = w.finish(&id);
    assert_eq!(r.stopped_at.as_deref(), Some("pr"), "{r:?}");
    assert!(note(&r, "pr").contains("no pull request yet"), "{r:?}");
    assert!(gh_calls(&state).is_empty());
}

fn waive_f1(w: &World, task_id: &str) {
    let dir = w.tools.evidence_root.join(task_id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("code-sweep-waivers.json"),
        r#"[{"round":1,"id":"F1","reason":"the input is trusted"}]"#,
    )
    .unwrap();
}

#[test]
fn pr_section_holds_a_waiver_under_its_gotchas() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    waive_f1(&w, &w.worktree().task_id.unwrap());
    assert!(w.finish(&id).complete);
    let body = std::fs::read_to_string(state.join("edited")).unwrap();
    assert!(
        body.contains("#### Gotchas\n\n- Review finding F1 is waived: the input is trusted\n"),
        "{body}"
    );
}

#[test]
fn pr_no_section_is_refused_for_a_task_with_a_waiver() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    landed_first(&mut w, &state);
    let (second, _) = w.task(None, "two.txt");
    w.no_section(&second, "repairs the gate").unwrap();
    let task: String = w
        .store
        .conn()
        .query_row("SELECT task_id FROM tasks WHERE seq = 2", [], |r| r.get(0))
        .unwrap();
    waive_f1(&w, &task);
    let r = w.finish(&second);
    assert_eq!(r.stopped_at.as_deref(), Some("pr"), "{r:?}");
    assert!(note(&r, "pr").contains("waived"), "{r:?}");
}

fn asks_for_a_review(w: &World) {
    w.store
        .conn()
        .execute("UPDATE tasks SET review_mode = 'light'", [])
        .unwrap();
}

#[test]
fn pr_body_counts_the_landed_tasks_that_got_no_review_also_after_a_repair_task() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let edited = || std::fs::read_to_string(state.join("edited")).unwrap();
    let why = "asked for a code review and got none, because the run has no `code-sweep` step.";

    let (first, path) = w.noted_task("one.txt");
    asks_for_a_review(&w);
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    assert!(w.finish(&first).complete);
    finish::complete(&mut w.store, &first, "one", None).unwrap();
    let body = edited();
    assert!(
        body.contains(&format!("\n1 task of this run {why}\n")),
        "{body}"
    );

    let (repair, path) = w.task(None, "two.txt");
    asks_for_a_review(&w);
    w.no_section(&repair, "repairs the first").unwrap();
    view(&state, &body, &git(&path, &["rev-parse", "HEAD"]));
    let r = w.finish(&repair);
    assert_eq!(step(&r, "pr").status, "passed", "{r:?}");
    let body = edited();
    assert!(
        body.contains(&format!("\n2 tasks of this run {why}\n")),
        "{body}"
    );
    assert_eq!(body.matches("got none").count(), 1, "{body}");
}

#[test]
fn pr_adds_a_later_section_inside_the_details_block() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    landed_first(&mut w, &state);
    let (second, path) = w.noted_task("two.txt");
    view(
        &state,
        "## What changes\n\nAll.\n\n<details>\n<summary>Each change</summary>\n\n<!-- horch:task T-1 -->\none\n<!-- /horch:task T-1 -->\n\n</details>\n\nOperator note.",
        &git(&path, &["rev-parse", "HEAD"]),
    );
    let r = w.finish(&second);
    assert_eq!(step(&r, "pr").status, "passed", "{r:?}");
    let body = std::fs::read_to_string(state.join("edited")).unwrap();
    assert!(
        body.starts_with("## What changes\n\nAll.\n\n<details>\n"),
        "{body}"
    );
    assert!(
        body.contains("<!-- /horch:task T-1 -->\n\n<!-- horch:task T-2 -->\n### feature\n"),
        "{body}"
    );
    assert!(
        body.ends_with("<!-- /horch:task T-2 -->\n\n</details>\n\nOperator note."),
        "{body}"
    );
}

const OLD_BODY: &str = "Old.\n\n<!-- horch:task T-1 -->\none\n\nCloses #3\n<!-- /horch:task T-1 -->\n\n<!-- horch:task T-2 -->\ntwo\n<!-- /horch:task T-2 -->\n";

fn pr_body_sh(parts: &str, extra: &[&str]) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let (p, old) = (dir.path().join("parts.md"), dir.path().join("old.md"));
    std::fs::write(&p, parts).unwrap();
    std::fs::write(&old, OLD_BODY).unwrap();
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/ship-run/scripts/pr_body.sh");
    let o = Command::new("bash")
        .arg(script)
        .arg("--parts")
        .arg(&p)
        .arg("--existing")
        .arg(&old)
        .args(extra)
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
    )
}

#[test]
fn ship_run_script_folds_the_sections_and_a_later_section_stays_inside() {
    let (ok, body) = pr_body_sh(NOTE, &[]);
    assert!(ok, "{body}");
    assert_eq!(
        body,
        format!(
            "{NOTE}\n<details>\n<summary>Each change in detail</summary>\n\n{}\n\n</details>\n",
            OLD_BODY.trim_start_matches("Old.\n\n").trim_end()
        )
    );
    let later = finish::pr::with_section(&body, "T-3", "three");
    assert!(
        later.ends_with("<!-- horch:task T-3 -->\nthree\n<!-- /horch:task T-3 -->\n\n</details>\n"),
        "{later}"
    );
}

#[test]
fn ship_run_script_drops_the_sections_and_keeps_the_closed_issues() {
    let (ok, body) = pr_body_sh(NOTE, &["--drop-sections"]);
    assert!(ok, "{body}");
    assert_eq!(body, format!("{NOTE}\nCloses #3\n"));
}

#[test]
fn ship_run_script_refuses_an_empty_part_and_a_private_path() {
    for bad in [
        NOTE.replace("Users export CSV.", ""),
        NOTE.replace("Users export CSV.", "See /home/me/x."),
    ] {
        let (ok, body) = pr_body_sh(&bad, &[]);
        assert!(!ok && body.is_empty(), "{body}");
    }
}

fn visible(body: &str) -> String {
    body.lines()
        .filter(|l| !l.starts_with("<!--"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn pr_body_holds_no_task_id_worker_commit_or_file() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    view(&state, "", &head);
    assert!(w.finish(&id).complete);
    let created = visible(&std::fs::read_to_string(state.join("created")).unwrap());
    for noise in ["T-1", "opus", "Landed by", "feature.txt", "r1", "land:"] {
        assert!(!created.contains(noise), "{noise} in {created}");
    }
    assert!(!created.contains(&head[..7]), "{created}");
}

#[test]
fn pr_still_opens_the_pull_request_when_the_task_landed_a_new_commit() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    view(&state, "", &git(&path, &["rev-parse", "HEAD"]));
    let r = w.finish(&id);
    assert_eq!(step(&r, "pr").status, "passed", "{r:?}");
    assert_eq!(gh_calls(&state)[0][..2], ["pr", "create"]);
}

#[test]
fn pr_fails_when_its_head_lacks_the_landed_commit() {
    let mut w = World::new(&[StepName::Land, StepName::Pr], true);
    let other = w.top().join("other.git");
    git(
        &w.top(),
        &["init", "--quiet", "--bare", &other.to_string_lossy()],
    );
    git(
        &w.root,
        &["config", "remote.origin.pushurl", &other.to_string_lossy()],
    );
    let state = fake_gh(&w);
    let (id, path) = w.noted_task("feature.txt");
    let head = git(&path, &["rev-parse", "HEAD"]);
    view(&state, "", &w.base.clone());
    let r = w.finish(&id);
    assert_eq!(r.stopped_at.as_deref(), Some("pr"));
    assert_eq!(verdict(&r, "pr"), "PR head behind", "{r:?}");
    assert_eq!(
        note(&r, "pr"),
        format!(
            "the remote run branch origin/{RUN_BRANCH} is at {base}, which does not hold {head}; PR #7 head is {base}; run horch ledger finish to retry the push",
            base = w.base
        )
    );
}
