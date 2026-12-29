use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::clock::civil::{DateTime, Duration, Utc};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use horch_core::telemetry::query::run_board::types::BoardParams;
use horch_core::telemetry::query::run_board::{
    query_resource_dive, query_run_board, query_run_list, query_task_dive,
};
use serde_json::{json, Value};

const SLUG: &str = "board";
const RUN_BRANCH: &str = "fleet/board";

struct Project {
    dir: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    run: Run,
}

fn t0() -> DateTime<Utc> {
    horch_core::clock::parse("2026-12-01T10:00:00Z").unwrap()
}

fn at(minutes: i64) -> DateTime<Utc> {
    t0() + Duration::minutes(minutes)
}

fn stamp(minutes: i64) -> String {
    horch_core::clock::stamp(at(minutes))
}

fn project() -> Project {
    project_with(SLUG, Some(RUN_BRANCH))
}

fn project_with(slug: &str, run_branch: Option<&str>) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical_dir(dir.path().join("repo"));
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                &root,
                &NewRun {
                    slug: slug.into(),
                    run_branch: run_branch.map(String::from),
                    remote: Some("https://example.invalid/never-contacted.git".into()),
                    workspace_id: Some("ws1".into()),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    let project = Project {
        dir,
        root,
        store,
        run,
    };
    project.sql("UPDATE runs SET started_at = ?1", &[&stamp(0)]);
    project
}

fn canonical_dir(path: PathBuf) -> PathBuf {
    std::fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}

impl Project {
    fn sql(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) {
        self.store.conn().execute(sql, params).unwrap();
    }

    fn add(&mut self, title: &str, task_file: &str, spec_ref: Option<&str>) -> String {
        let new = NewTask {
            spec_ref: spec_ref.map(String::from),
            ..NewTask::work(title, task_file, "dev")
        };
        let run = self.run.clone();
        let task = self
            .store
            .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        self.sql(
            "UPDATE tasks SET created_at = ?2 WHERE task_id = ?1",
            &[&task.task_id, &stamp(1)],
        );
        task.task_id
    }

    fn finish(&self, task: &str) {
        self.sql(
            "UPDATE tasks SET status = 'done', finished_at = ?2 WHERE task_id = ?1",
            &[&task, &stamp(30)],
        );
    }

    fn land(&self, task: &str, commit: &str, minute: i64) {
        self.sql(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, landed_commit, origin, created_at, landed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'landed', ?7, 'native', ?8, ?8)",
            &[
                &format!("wt-{task}"),
                &task,
                &self.root.to_string_lossy().as_ref(),
                &self.root.join(format!(".worktrees/{task}")).to_string_lossy().as_ref(),
                &format!("{RUN_BRANCH}-{task}"),
                &RUN_BRANCH,
                &commit,
                &stamp(minute),
            ],
        );
    }

    fn close_run(&self, remote: Option<&str>, pr_number: Option<i64>) {
        self.sql(
            "UPDATE runs SET status = 'done', ended_at = ?1, remote = ?2, pr_number = ?3",
            &[&stamp(60), &remote, &pr_number],
        );
    }

    fn plan_file(&self, rel: &str) {
        let path = self.root.join("ai_docs/plans").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "# plan\n").unwrap();
    }

    fn read_only(&self) -> Store {
        Store::open_read_only(&self.dir.path().join("ledger.sqlite3")).unwrap()
    }

    fn cancel(&self, task: &str) {
        self.sql(
            "UPDATE tasks SET status = 'cancelled', finished_at = ?2 WHERE task_id = ?1",
            &[&task, &stamp(20)],
        );
    }

    fn board(&self) -> Value {
        self.board_of(SLUG)
    }

    fn board_of(&self, slug: &str) -> Value {
        let store = self.read_only();
        let board = query_run_board(store.conn(), slug, &BoardParams::live(at(600))).unwrap();
        serde_json::to_value(board).unwrap()
    }

    fn changed_files(&self, task: &str) -> Value {
        let store = self.read_only();
        let dive = query_task_dive(store.conn(), SLUG, task, &BoardParams::live(at(600))).unwrap();
        serde_json::to_value(dive).unwrap()["changed_files"].clone()
    }

    fn ideas(&self) -> Value {
        let store = self.read_only();
        let list = query_run_list(store.conn(), None, at(600)).unwrap();
        serde_json::to_value(list).unwrap()["pre_run_ideas"].clone()
    }
}

fn git_available() -> bool {
    let found = Command::new("git").arg("--version").output().is_ok();
    if !found {
        assert!(
            std::env::var_os("HORCH_REQUIRE_GIT").is_none_or(|v| v != "1"),
            "HORCH_REQUIRE_GIT=1 is set but git is not on PATH"
        );
    }
    found
}

fn git(root: &Path, args: &[&str], minute: i64) -> String {
    let date = stamp(minute);
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn commit(root: &Path, files: &[&str], minute: i64) -> String {
    for file in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("{file} at {minute}\n")).unwrap();
        git(root, &["add", file], minute);
    }
    git(
        root,
        &["commit", "-q", "-m", &format!("change at {minute}")],
        minute,
    );
    git(root, &["rev-parse", "HEAD"], minute)
}

struct LandedRun {
    project: Project,
    alpha: String,
    beta: String,
    gamma: String,
}

fn landed_run() -> LandedRun {
    let mut project = project();
    let root = project.root.clone();
    git(&root, &["init", "-q", "-b", "main"], -60);
    commit(&root, &["base.rs"], -60);
    git(&root, &["checkout", "-q", "-b", RUN_BRANCH], -60);
    let alpha = project.add("alpha", "tickets/alpha.md", None);
    let beta = project.add("beta", "tickets/beta.md", None);
    let gamma = project.add("gamma", "tickets/gamma.md", None);
    let alpha_tip = commit(&root, &["src/a.rs", "src/b.rs"], 5);
    project.land(&alpha, &alpha_tip, 5);
    commit(&root, &["src/c.rs"], 10);
    let beta_tip = commit(&root, &["src/a.rs"], 11);
    project.land(&beta, &beta_tip, 11);
    LandedRun {
        project,
        alpha,
        beta,
        gamma,
    }
}

fn recorded(fact: &Value) -> Value {
    assert_eq!(fact["recorded"], json!(true), "{fact}");
    fact["value"].clone()
}

fn reason(fact: &Value) -> String {
    assert_eq!(fact["recorded"], json!(false), "{fact}");
    fact["reason"].as_str().unwrap().to_string()
}

fn stage<'a>(board: &'a Value, name: &str) -> &'a Value {
    board["stage_line"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .map(|s| &s["state"])
        .unwrap_or_else(|| panic!("no stage {name}: {}", board["stage_line"]))
}

fn stage_names(board: &Value) -> Vec<String> {
    board["stage_line"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn landed_tasks_get_the_files_of_their_own_commits_on_the_run_branch() {
    if !git_available() {
        return;
    }
    let run = landed_run();
    assert_eq!(
        recorded(&run.project.changed_files(&run.alpha)),
        json!(["src/a.rs", "src/b.rs"])
    );
    assert_eq!(
        recorded(&run.project.changed_files(&run.beta)),
        json!(["src/a.rs", "src/c.rs"])
    );
}

#[test]
fn an_unlanded_task_has_no_recorded_changed_files() {
    if !git_available() {
        return;
    }
    let run = landed_run();
    assert!(reason(&run.project.changed_files(&run.gamma)).contains("not landed"));
}

#[test]
fn a_landed_commit_is_read_by_its_id_after_the_run_branch_is_deleted() {
    if !git_available() {
        return;
    }
    let run = landed_run();
    let root = &run.project.root;
    git(root, &["checkout", "-q", "main"], 20);
    git(root, &["branch", "-q", "-D", RUN_BRANCH], 20);
    assert_eq!(
        recorded(&run.project.changed_files(&run.alpha)),
        json!(["src/a.rs", "src/b.rs"])
    );
}

#[test]
fn a_landed_commit_that_git_does_not_have_makes_changed_files_not_recorded() {
    if !git_available() {
        return;
    }
    let mut project = project();
    git(&project.root, &["init", "-q", "-b", "main"], -60);
    commit(&project.root, &["base.rs"], -60);
    let task = project.add("alpha", "tickets/alpha.md", None);
    project.land(&task, "0123456789abcdef0123456789abcdef01234567", 5);
    assert!(reason(&project.changed_files(&task)).contains("not in the project repository"));
}

fn run_that_appends_to_the_changelog() -> Project {
    let mut project = project();
    let root = project.root.clone();
    git(&root, &["init", "-q", "-b", "main"], -60);
    commit(&root, &["base.rs"], -60);
    for (task, minute) in [("alpha", 5), ("beta", 10), ("gamma", 15)] {
        let id = project.add(task, "tickets/task.md", None);
        project.sql(
            "INSERT INTO task_files (task_id, path, mode) VALUES (?1, 'CHANGELOG.md', 'own')",
            &[&id],
        );
        let log = std::fs::read_to_string(root.join("CHANGELOG.md")).unwrap_or_default();
        std::fs::write(
            root.join("CHANGELOG.md"),
            format!("{log}{task} 1\n{task} 2\n"),
        )
        .unwrap();
        git(&root, &["add", "CHANGELOG.md"], minute);
        let files = ["a", "b", "c"].map(|file| format!("{task}/{file}.rs"));
        let tip = commit(&root, &files.each_ref().map(String::as_str), minute);
        project.land(&id, &tip, minute);
    }
    project
}

fn changelog_causes(project: &Project, state_root: Option<&Path>) -> Value {
    let store = project.read_only();
    let params = BoardParams {
        state_root: state_root.map(Path::to_path_buf),
        ..BoardParams::live(at(600))
    };
    let dive = query_resource_dive(store.conn(), SLUG, "CHANGELOG.md", &params).unwrap();
    serde_json::to_value(dive).unwrap()["causes"].clone()
}

const APPENDED: &str =
    "3 owners; median per task: 4 files changed, 2 lines changed and 0 lines deleted in this file";

#[test]
fn a_resource_dive_counts_the_lines_each_landed_task_changed_in_the_file() {
    if !git_available() {
        return;
    }
    let causes = changelog_causes(&run_that_appends_to_the_changelog(), None);
    assert_eq!(causes[0]["name"], "append_collision");
    assert_eq!(causes[0]["evidence"], APPENDED);
}

#[cfg(unix)]
mod git_without_a_log {
    use super::*;
    use crate::warm::write_warmed;

    const DIR: &str = "HORCH_TEST_RUN_BOARD_PROJECT";

    fn state_root(dir: &Path) -> PathBuf {
        dir.join("state")
    }

    fn path_with_a_git_that_refuses_log(project: &Project) -> std::ffi::OsString {
        let path = std::env::var_os("PATH").unwrap();
        let real = std::env::split_paths(&path)
            .map(|dir| dir.join("git"))
            .find(|bin| bin.is_file())
            .unwrap();
        let bin = project.dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = format!(
            "#!/bin/sh\ncase \" $* \" in *' log '*) exit 1 ;; esac\nexec '{}' \"$@\"\n",
            real.display()
        );
        assert!(write_warmed(&bin.join("git"), &script, &["--version"])
            .status
            .success());
        std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path))).unwrap()
    }

    fn causes_in_a_new_process(project: &Project, path: &std::ffi::OsStr) -> Value {
        let test = "run_board::git_plan_folder::git_without_a_log::write_the_causes";
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--ignored"])
            .env(DIR, project.dir.path())
            .env("PATH", path)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("1 passed"),
            "{stdout}"
        );
        let answer = std::fs::read(project.dir.path().join("causes.json")).unwrap();
        serde_json::from_slice(&answer).unwrap()
    }

    #[test]
    #[ignore = "run by the test of this module in a new process"]
    fn write_the_causes() {
        let dir = PathBuf::from(std::env::var_os(DIR).unwrap());
        let store = Store::open_read_only(&dir.join("ledger.sqlite3")).unwrap();
        let params = BoardParams {
            state_root: Some(state_root(&dir)),
            ..BoardParams::live(at(600))
        };
        let dive = query_resource_dive(store.conn(), SLUG, "CHANGELOG.md", &params).unwrap();
        let causes = serde_json::to_value(dive).unwrap()["causes"].to_string();
        std::fs::write(dir.join("causes.json"), causes).unwrap();
    }

    #[test]
    fn a_new_process_reads_the_churn_of_a_landed_run_from_disk() {
        if !git_available() {
            return;
        }
        let project = run_that_appends_to_the_changelog();
        let path = path_with_a_git_that_refuses_log(&project);
        let uncached = causes_in_a_new_process(&project, &path);
        assert_ne!(uncached[0]["evidence"], APPENDED);

        changelog_causes(&project, Some(&state_root(project.dir.path())));

        let cached = causes_in_a_new_process(&project, &path);
        assert_eq!(cached[0]["evidence"], APPENDED);
    }
}

#[test]
fn a_project_root_without_a_repository_makes_changed_files_not_recorded() {
    let mut project = project();
    let task = project.add("alpha", "tickets/alpha.md", None);
    project.land(&task, "0123456789abcdef0123456789abcdef01234567", 5);
    assert!(!reason(&project.changed_files(&task)).is_empty());
}

#[test]
fn the_plan_folder_resolves_by_the_run_slug_first() {
    let mut project = project();
    project.plan_file("board/brief.md");
    project.plan_file("board/spec.md");
    project.plan_file("other/spec.md");
    project.add(
        "alpha",
        "tickets/alpha.md",
        Some("ai_docs/plans/other/spec.md"),
    );
    let folder = recorded(&project.board()["plan_folder"]);
    assert_eq!(
        folder["plan_dir"],
        json!(project.root.join("ai_docs/plans/board").to_string_lossy())
    );
    assert_eq!(folder["has_brief"], json!(true));
    assert_eq!(folder["has_map"], json!(false));
}

#[test]
fn the_plan_folder_falls_back_to_the_one_folder_that_every_task_file_names() {
    let mut project = project();
    project.plan_file("other/spec.md");
    let absolute = project.root.join("ai_docs/plans/other/spec.md");
    project.add("alpha", "ai_docs/plans/other/tickets/01.md", None);
    project.add(
        "beta",
        "ai_docs/plans/other/tickets/02.md",
        Some(&absolute.to_string_lossy()),
    );
    let folder = recorded(&project.board()["plan_folder"]);
    assert!(folder["plan_dir"]
        .as_str()
        .unwrap()
        .ends_with("ai_docs/plans/other"));
}

#[test]
fn task_files_in_2_plan_folders_give_no_plan_folder() {
    let mut project = project();
    project.plan_file("zeta/spec.md");
    project.plan_file("alpha/spec.md");
    project.add("first", "ai_docs/plans/zeta/tickets/01.md", None);
    project.add("second", "ai_docs/plans/zeta/tickets/02.md", None);
    project.add("third", "ai_docs/plans/alpha/tickets/01.md", None);
    assert!(
        reason(&project.board()["plan_folder"]).contains("no plan folder found for run `board`")
    );
}

#[test]
fn a_task_file_outside_every_plan_folder_gives_no_plan_folder() {
    let mut project = project();
    project.plan_file("other/spec.md");
    project.add("alpha", "ai_docs/plans/other/tickets/01.md", None);
    project.add("beta", "tickets/beta.md", None);
    assert!(
        reason(&project.board()["plan_folder"]).contains("no plan folder found for run `board`")
    );
}

#[test]
fn cancelled_tasks_do_not_count_toward_the_plan_folder() {
    let mut project = project_with("solo-build-a-mockup", Some(RUN_BRANCH));
    project.plan_file("stale/spec.md");
    project.plan_file("live/spec.md");
    for title in ["one", "two", "three"] {
        let task = project.add(title, "ai_docs/plans/stale/tickets/01.md", None);
        project.cancel(&task);
    }
    project.add("kept", "ai_docs/plans/live/tickets/01.md", None);
    let board = project.board_of("solo-build-a-mockup");
    let folder = recorded(&board["plan_folder"]);
    assert!(folder["plan_dir"]
        .as_str()
        .unwrap()
        .ends_with("ai_docs/plans/live"));
}

#[test]
fn a_solo_run_whose_cancelled_tasks_name_a_folder_and_live_tasks_name_none_has_no_plan_folder() {
    let mut project = project_with("solo-build-a-mockup", Some(RUN_BRANCH));
    project.plan_file("stale/spec.md");
    let cancelled = project.add("old", "ai_docs/plans/stale/tickets/01.md", None);
    project.cancel(&cancelled);
    project.add("kept", "tickets/kept.md", None);
    let board = project.board_of("solo-build-a-mockup");
    assert!(reason(&board["plan_folder"]).contains("no plan folder found"));
    assert_eq!(stage(&board, "brief"), "not_found");
}

#[test]
fn a_task_path_that_climbs_out_of_the_plans_folder_is_ignored() {
    let mut project = project();
    std::fs::create_dir_all(project.root.join("outside")).unwrap();
    project.plan_file("../../outside/spec.md");
    project.add("alpha", "ai_docs/plans/../../outside/spec.md", None);
    assert!(
        reason(&project.board()["plan_folder"]).contains("no plan folder found for run `board`")
    );
}

#[cfg(unix)]
#[test]
fn a_plan_folder_symlink_that_escapes_the_plans_folder_is_rejected() {
    let project = project();
    let outside = project.dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("brief.md"), "# leaked\n").unwrap();
    std::fs::create_dir_all(project.root.join("ai_docs/plans")).unwrap();
    std::os::unix::fs::symlink(&outside, project.root.join("ai_docs/plans/board")).unwrap();
    assert!(reason(&project.board()["plan_folder"]).contains("no plan folder found"));
}

#[test]
fn without_a_plan_folder_pre_ledger_stages_are_not_found_and_the_rest_stay_truthful() {
    let mut project = project();
    let task = project.add("alpha", "tickets/alpha.md", None);
    project.finish(&task);
    let board = project.board();
    assert!(reason(&board["plan_folder"]).contains("no plan folder found for run `board`"));
    assert_eq!(stage(&board, "brief"), "not_found");
    assert_eq!(stage(&board, "spec"), "not_found");
    assert_eq!(stage(&board, "tickets"), "present");
    assert_eq!(stage(&board, "build"), "done");
    assert_eq!(stage(&board, "PR"), "pending");
    assert_eq!(stage(&board, "merged"), "pending");
}

#[test]
fn a_spec_ref_on_a_task_marks_the_spec_present_without_a_plan_folder() {
    let mut project = project();
    std::fs::create_dir_all(project.root.join("docs")).unwrap();
    std::fs::write(project.root.join("docs/spec.md"), "# spec\n").unwrap();
    project.add("alpha", "tickets/alpha.md", Some("docs/spec.md"));
    let board = project.board();
    assert_eq!(stage(&board, "brief"), "not_found");
    assert_eq!(stage(&board, "spec"), "present");
}

#[test]
fn an_active_run_with_open_work_is_at_build() {
    let mut project = project();
    project.plan_file("board/brief.md");
    project.add("alpha", "tickets/alpha.md", None);
    let board = project.board();
    assert_eq!(board["stage_line"]["current"], "build");
    assert_eq!(stage(&board, "brief"), "present");
    assert_eq!(stage(&board, "spec"), "pending");
    assert_eq!(stage(&board, "build"), "active");
    assert_eq!(board["stage_line"]["is_pre_build"], json!(false));
}

#[test]
fn an_active_pr_run_with_all_work_done_waits_at_pr_and_merged_is_not_recorded() {
    let mut project = project();
    let task = project.add("alpha", "tickets/alpha.md", None);
    project.finish(&task);
    project.sql("UPDATE runs SET pr_number = 7", &[]);
    let board = project.board();
    assert_eq!(board["stage_line"]["current"], "PR");
    assert_eq!(stage(&board, "PR"), "active");
    assert_eq!(stage(&board, "merged"), "not_recorded");
}

#[test]
fn a_closed_pr_run_is_merged() {
    let mut project = project();
    let task = project.add("alpha", "tickets/alpha.md", None);
    project.finish(&task);
    project.close_run(Some("origin"), Some(7));
    let board = project.board();
    assert_eq!(board["stage_line"]["current"], "merged");
    assert_eq!(stage(&board, "PR"), "done");
    assert_eq!(stage(&board, "merged"), "done");
}

#[test]
fn a_closed_local_only_run_ends_at_closed_and_has_no_pr_stage() {
    let mut project = project();
    let task = project.add("alpha", "tickets/alpha.md", None);
    project.finish(&task);
    project.close_run(None, None);
    let board = project.board();
    assert_eq!(
        stage_names(&board),
        ["brief", "spec", "tickets", "build", "PR", "closed"]
    );
    assert_eq!(board["stage_line"]["current"], "closed");
    assert_eq!(stage(&board, "PR"), "not_applicable");
    assert_eq!(stage(&board, "closed"), "done");
}

#[test]
fn an_abandoned_run_marks_its_furthest_stage_abandoned() {
    let mut project = project();
    project.add("alpha", "tickets/alpha.md", None);
    project.sql(
        "UPDATE runs SET status = 'abandoned', ended_at = ?1",
        &[&stamp(60)],
    );
    let board = project.board();
    assert_eq!(board["stage_line"]["current"], "abandoned");
    assert_eq!(stage(&board, "build"), "abandoned");
}

#[test]
fn a_run_with_a_spec_and_no_tasks_is_pre_build() {
    let project = project();
    project.plan_file("board/brief.md");
    project.plan_file("board/spec.md");
    let board = project.board();
    assert_eq!(board["stage_line"]["current"], "spec");
    assert_eq!(stage(&board, "tickets"), "pending");
    assert_eq!(stage(&board, "build"), "pending");
    assert_eq!(board["stage_line"]["is_pre_build"], json!(true));
}

#[test]
fn a_run_with_no_plan_folder_and_no_tasks_is_unknown() {
    let board = project().board();
    assert_eq!(board["stage_line"]["current"], "unknown");
    assert_eq!(board["stage_line"]["is_pre_build"], json!(true));
}

#[test]
fn plan_folders_that_no_run_matches_are_pre_run_ideas() {
    let mut project = project();
    project.plan_file("board/brief.md");
    project.plan_file("referenced/spec.md");
    project.plan_file("idea-b/tickets/MAP.md");
    project.plan_file("idea-a/brief.md");
    project.plan_file("notes-only/readme.md");
    project.add("alpha", "ai_docs/plans/referenced/tickets/01.md", None);
    let ideas = project.ideas();
    let slugs: Vec<&str> = ideas
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, ["idea-a", "idea-b"]);
    assert_eq!(ideas[0]["estimate"], "not estimated");
    assert_eq!(ideas[0]["stage_line"]["current"], "brief");
    assert_eq!(ideas[0]["stage_line"]["is_pre_build"], json!(true));
    assert_eq!(ideas[1]["stage_line"]["current"], "tickets");
}
