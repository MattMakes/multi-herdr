use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const WORKFLOW: &str = r#"version: 1
id: wf-fixture
title: Fix the hotspots
category: general
intent: Find and fix the hotspots of a project.
triggers:
  - fix the hotspots
  - find the slow parts
toolchain: []
web: false
questions:
  - id: notes
    ask: Do you want design notes?
    type: yes_no
    default: no
phases:
  - id: "01"
    title: Map the hotspots
    category: general
    teammate: { primary: opus, fallback: sonnet }
    skills: [code-review]
    inputs: []
    artifact: [docs/hotspots/01-map.md, docs/hotspots/parts/]
    edits: artifact
    checks: [artifacts]
    goal: Find the hotspots.
    rule: Change no behavior.
    done_when: docs/hotspots/01-map.md lists them.
  - id: "02"
    title: Write the design notes
    category: design
    teammate: { primary: design-critic, fallback: opus }
    skills: [check]
    after: ["01"]
    when: notes = yes
    inputs: [docs/hotspots/01-map.md, docs/hotspots/parts/]
    artifact: docs/NOTES.md
    edits: artifact
    checks: [artifacts]
    goal: Write the notes.
    rule: Write only the notes.
    done_when: docs/NOTES.md exists.
  - id: "03"
    title: Fix the hotspots
    category: general
    teammate: { primary: opus, fallback: sonnet }
    skills: [tdd]
    after: ["01", "02"]
    inputs: [docs/hotspots/01-map.md, docs/NOTES.md]
    artifact: docs/hotspots/03-fixes.md
    edits: scope
    review: light
    checks: [artifacts, repo]
    goal: Fix the hotspots.
    rule: 1 fix per commit.
    done_when: docs/hotspots/03-fixes.md records each fix.
  - id: "04"
    title: Review the fixes
    category: general
    teammate: { primary: qa-engineer, fallback: opus }
    skills: [check]
    after: ["03"]
    inputs: [docs/hotspots/03-fixes.md]
    artifact: docs/REVIEW.md
    edits: artifact
    checks: [artifacts, verdict]
    loop: { fix: ["03"], max_rounds: 2 }
    goal: Prove each fix.
    rule: Change no code.
    done_when: The last line is the verdict.
final_review: "04"
deliverables: [docs/REVIEW.md]
final:
  - run-pr
fire:
  fixture: tiny-notes
  request: Fix the slow parts.
  answers: { notes: no }
"#;

const FINAL: &str = r#"run-pr:
  title: Open the run pull request
  runs_as: orchestrator
  skills: [ship-run]
  goal: Open the run pull request.
"#;

const GUIDE: &str = "# Fix the hotspots

## When to use it

## What you get

## Before you start

## The phases

## Questions and gates

## When it goes wrong

## Next workflow
";

const REPORTS: [&str; 4] = [
    "docs/hotspots/01-map.md",
    "docs/hotspots/parts/search.md",
    "docs/hotspots/03-fixes.md",
    "docs/REVIEW.md",
];

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new() -> World {
        World::with_workflow(WORKFLOW)
    }

    fn with_workflow(workflow: &str) -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        write(&w.flows().join("_final.yaml"), FINAL);
        write(&w.flows().join("wf-fixture/workflow.yaml"), workflow);
        write(&w.flows().join("wf-fixture/guide.md"), GUIDE);
        w.report(".gitignore", "ai_docs/\n");
        w.sh("git init -q -b main && git add . && git commit -q -m init");
        w
    }

    fn after_an_earlier_run() -> World {
        let w = World::new();
        for report in REPORTS {
            w.report(report, "Verdict: accept\n");
        }
        w.commit_all();
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn flows(&self) -> PathBuf {
        self.tmp.path().join("flows")
    }

    fn report(&self, path: &str, text: &str) {
        write(&self.proj().join(path), text);
    }

    fn commit_all(&self) {
        self.sh("git add . && git commit -q -m reports");
    }

    fn command(&self, program: &str) -> Command {
        let root = self.tmp.path();
        let mut command = Command::new(program);
        command
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .stdin(std::process::Stdio::null());
        command
    }

    fn sh(&self, script: &str) {
        let out = self.command("sh").args(["-ec", script]).output().unwrap();
        assert!(out.status.success(), "{script}\n{}", text(&out));
    }

    fn plan(&self, extra: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_horch"))
            .args(["workflow", "plan", "wf-fixture", "--check", "true"])
            .arg("--dir")
            .arg(self.flows())
            .args(extra)
            .output()
            .unwrap()
    }

    fn write_plan(&self, extra: &[&str]) -> Output {
        let out = ["--out", "ai_docs/plan", "--request", "Fix the slow parts."];
        self.plan(&[&out, extra].concat())
    }

    fn plans(&self, extra: &[&str]) -> String {
        let out = self.write_plan(extra);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        assert!(self.has_a_plan());
        stderr(&out)
    }

    fn refuses(&self, extra: &[&str]) -> String {
        let had_a_plan = self.has_a_plan();
        let out = self.write_plan(extra);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        assert_eq!(self.has_a_plan(), had_a_plan, "{}", text(&out));
        has(&stderr(&out), "the report of an earlier run");
        stderr(&out)
    }

    fn has_a_plan(&self) -> bool {
        self.proj().join("ai_docs/plan/MAP.md").exists()
    }

    fn check_of(&self, ticket: &str) -> String {
        let ticket = self.proj().join("ai_docs/plan").join(ticket);
        let ticket = std::fs::read_to_string(ticket).unwrap();
        let check = ticket.lines().find_map(|l| l.strip_prefix("**Check:** `"));
        check.unwrap().trim_end_matches('`').to_string()
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), stderr(out))
}

fn has(text: &str, part: &str) {
    assert!(text.contains(part), "no '{part}' in:\n{text}");
}

fn commands_of(refusal: &str) -> String {
    let commands: Vec<&str> = refusal
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .collect();
    assert!(!commands.is_empty(), "no command in:\n{refusal}");
    commands.join("\n")
}

#[test]
fn a_plan_stops_when_the_reports_of_an_earlier_run_are_on_the_base() {
    let refusal = World::after_an_earlier_run().refuses(&[]);
    has(&refusal, "docs/hotspots/01-map.md (phase 01)");
    has(&refusal, "docs/hotspots/parts/ (phase 01)");
    has(&refusal, "docs/hotspots/03-fixes.md (phase 03)");
    has(&refusal, "docs/REVIEW.md (phase 04)");
}

#[test]
fn force_replaces_the_map_and_does_not_accept_the_old_reports() {
    World::after_an_earlier_run().refuses(&["--force"]);
}

#[test]
fn the_printed_commands_move_the_old_reports_and_the_next_plan_passes() {
    let w = World::after_an_earlier_run();
    for number in 1..=2 {
        w.sh(&commands_of(&w.refuses(&[])));
        for report in REPORTS {
            assert!(!w.proj().join(report).exists(), "{report}");
        }
        let kept = format!("docs/earlier-runs/wf-fixture-{number}/hotspots/parts/search.md");
        assert!(w.proj().join(&kept).exists(), "{kept}");
        w.sh("test -z \"$(git status --porcelain)\"");
        assert_eq!(w.plans(&["--force"]), "");
        for report in REPORTS {
            w.report(report, "Verdict: accept\n");
        }
        w.commit_all();
    }
}

#[test]
fn a_report_that_is_deleted_and_not_committed_is_still_on_the_base() {
    let w = World::after_an_earlier_run();
    w.sh("rm -r docs");
    let refusal = w.refuses(&[]);
    has(&refusal, "docs/REVIEW.md (phase 04)");
    w.sh(&commands_of(&refusal));
    w.plans(&[]);
}

#[test]
fn a_report_that_is_not_committed_is_an_old_report() {
    let w = World::new();
    w.report("docs/REVIEW.md", "Verdict: accept\n");
    w.sh(&commands_of(&w.refuses(&[])));
    w.report("docs/hotspots/01-map.md", "old\n");
    w.sh("git add docs/hotspots");
    w.sh(&commands_of(&w.refuses(&[])));
    w.plans(&[]);
}

#[test]
fn an_old_report_in_ai_docs_moves_and_stays_out_of_git() {
    let workflow = WORKFLOW.replace("docs/REVIEW.md", "ai_docs/REVIEW.md");
    let w = World::with_workflow(&workflow);
    w.report("ai_docs/REVIEW.md", "Verdict: accept\n");
    let refusal = w.refuses(&[]);
    has(&refusal, "ai_docs/REVIEW.md (phase 04)");
    w.sh(&commands_of(&refusal));
    w.sh("test -s ai_docs/earlier-runs/wf-fixture-1/REVIEW.md && test -z \"$(git status --porcelain)\"");
    w.plans(&[]);
}

#[test]
fn the_operator_keeps_each_old_report_by_its_path() {
    let w = World::after_an_earlier_run();
    let fixes = ["--keep-report", "./docs/hotspots/03-fixes.md"];
    let review = ["--keep-report", "docs/REVIEW.md"];
    let refusal = w.refuses(&[fixes, review].concat());
    has(&refusal, "docs/hotspots/01-map.md");
    assert!(!refusal.contains("docs/REVIEW.md"), "{refusal}");
    let map = ["--keep-report", "docs/hotspots/01-map.md"];
    let parts = ["--keep-report", "docs/hotspots/parts/"];
    w.plans(&[fixes, review, map, parts].concat());
}

#[test]
fn the_report_of_a_complete_phase_that_is_skipped_is_no_error() {
    let w = World::new();
    w.report("docs/hotspots/01-map.md", "map\n");
    w.report("docs/hotspots/parts/search.md", "part\n");
    w.commit_all();
    has(&w.refuses(&["--scope", "src"]), "--skip");
    assert_eq!(w.plans(&["--skip", "01", "--scope", "src"]), "");
}

#[test]
fn an_output_that_a_skipped_phase_also_writes_is_no_error() {
    let shared = "artifact: [docs/hotspots/03-fixes.md, docs/hotspots/01-map.md]";
    let workflow = WORKFLOW
        .replace("artifact: docs/hotspots/03-fixes.md", shared)
        .replace(
            "inputs: [docs/hotspots/03-fixes.md]",
            "inputs: [docs/hotspots/03-fixes.md, docs/hotspots/01-map.md]",
        );
    let w = World::with_workflow(&workflow);
    w.report("docs/hotspots/01-map.md", "map\n");
    w.commit_all();
    w.plans(&["--skip", "01"]);
}

#[test]
fn the_old_report_of_a_phase_that_is_switched_off_gives_a_warning() {
    let w = World::new();
    w.report("docs/NOTES.md", "old notes\n");
    w.commit_all();
    has(&w.plans(&[]), "warning: docs/NOTES.md exists, and phase 02");
    has(
        &w.refuses(&["--force", "--answer", "notes=yes"]),
        "docs/NOTES.md (phase 02)",
    );
    assert_eq!(w.plans(&["--force", "--skip", "02"]), "");
}

#[test]
fn a_dry_run_shows_the_plan_and_warns_about_the_old_reports() {
    let out = World::after_an_earlier_run().plan(&["--dry-run"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    has(&text(&out), "Dry run: 3 phases");
    has(&stderr(&out), "docs/REVIEW.md (phase 04)");
}

#[test]
fn a_review_loop_writes_its_report_again_in_the_same_run() {
    let w = World::new();
    w.plans(&[]);
    let check = w.check_of("04-review-the-fixes.md");
    w.report("docs/REVIEW.md", "- [ ] open\nVerdict: changes\n");
    w.sh(&check);
    w.commit_all();
    w.report("docs/REVIEW.md", "- [x] closed\nVerdict: accept\n");
    w.sh(&check);
    let next = w.plan(&["--next"]);
    assert_eq!(next.status.code(), Some(0), "{}", text(&next));
}

#[test]
fn a_project_with_no_commit_or_no_git_is_checked_on_disk() {
    for remove_git in ["rm -rf .git", "rm -rf .git && git init -q -b main"] {
        let w = World::after_an_earlier_run();
        w.sh(remove_git);
        w.sh(&commands_of(&w.refuses(&[])));
        w.plans(&[]);
    }
}
