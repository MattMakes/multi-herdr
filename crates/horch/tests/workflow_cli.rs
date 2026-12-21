use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const WORKFLOW: &str = "<!-- horch-workflow: 1 -->

# Workflow: wf-fixture

## Intake

1. Does the project build? [gates: 01]
2. Which modules are in scope? [gates: all]

**Skip heuristics:**
- Skip 03 for a single-module project.

## Phases

| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |
|---|---|---|---|---|---|---|---|---|---|---|
| 01 | Map the hotspots | general | `opus`, `sonnet` | `code-review` | `docs/HOTSPOTS.md` | scope | `{repo_check}` | | | always |
| 02 | Fix the hotspots | general | `opus` | `tdd` | `docs/FIXES.md` | scope | `{repo_check} && test -s docs/FIXES.md` | 01 | operator: Approve the hotspot map? | always |
| 03 | Write the design notes | design | `design-critic` | `check` | `docs/NOTES.md` | artifact | none | 02 | | the project has 2 or more modules |

## Phase briefs

### 01: Map the hotspots
- Purpose: Find the hotspots.
- Rule: Change no behavior.
- Done when: `docs/HOTSPOTS.md` lists them and {repo_check} passes.

### 02: Fix the hotspots
- Purpose: Fix the hotspots.
- Rule: 1 fix per commit.
- Done when: `docs/FIXES.md` records each fix.

### 03: Write the design notes
- Purpose: Write the notes.
- Rule: Write only the notes.
- Done when: `docs/NOTES.md` exists.
";

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new() -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj()).unwrap();
        std::fs::create_dir_all(w.skills()).unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w
    }

    fn with_workflow(text: &str) -> World {
        let w = World::new();
        w.skill("wf-fixture", "The fixture workflow. It has 3 phases.");
        for id in ["code-review", "tdd", "check"] {
            w.skill(id, "A phase skill.");
        }
        let refs = w.skills().join("wf-fixture/references");
        std::fs::create_dir_all(&refs).unwrap();
        std::fs::write(refs.join("workflow.md"), text).unwrap();
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn skills(&self) -> PathBuf {
        self.tmp.path().join("skills")
    }

    fn skill(&self, id: &str, description: &str) {
        let dir = self.skills().join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {id}\ndescription: {description}\n---\n# {id}\n"),
        )
        .unwrap();
    }

    fn git(&self, args: &[&str]) {
        let st = Command::new("git")
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.tmp.path().join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?}");
    }

    fn horch(&self, args: &[&str]) -> Output {
        let root = self.tmp.path();
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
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
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    }

    fn workflow(&self, args: &[&str]) -> Output {
        let skills = self.skills();
        let mut all = vec!["workflow"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--skills-dir", skills.to_str().unwrap()]);
        self.horch(&all)
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.workflow(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    fn fails(&self, args: &[&str], code: i32) -> String {
        let out = self.workflow(args);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {}", text(&out));
        String::from_utf8(out.stderr).unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.proj().join(rel)).unwrap()
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

const PLAN: [&str; 4] = ["plan", "wf-fixture", "--check", "cargo test"];

fn plan_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut all = PLAN.to_vec();
    all.extend_from_slice(extra);
    all
}

#[test]
fn list_prints_0_workflows_when_no_skill_ships_a_workflow_file() {
    let w = World::new();
    w.skill("tdd", "A skill without a workflow.");
    assert_eq!(w.ok(&["list"]), "0 workflows.\n");
    assert_eq!(
        serde_json::from_str::<Value>(&w.ok(&["list", "--json"])).unwrap(),
        serde_json::json!([])
    );
}

#[test]
fn list_prints_an_aligned_table_and_json() {
    let w = World::with_workflow(WORKFLOW);
    let out = w.ok(&["list"]);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(
        lines[0].starts_with("ID          CATEGORY  PHASES  GATES  SUMMARY"),
        "{out}"
    );
    assert!(
        lines[1].starts_with("wf-fixture  general   3       1      The fixture workflow."),
        "{out}"
    );
    let json: Value = serde_json::from_str(&w.ok(&["list", "--json"])).unwrap();
    assert_eq!(
        json,
        serde_json::json!([{"id": "wf-fixture", "category": "general", "phases": 3, "gates": 1, "summary": "The fixture workflow."}])
    );
}

#[test]
fn plan_dry_run_prints_the_intake_and_the_phases_and_writes_nothing() {
    let w = World::with_workflow(WORKFLOW);
    let out = w.ok(&plan_args(&["--out", "plan", "--dry-run"]));
    assert!(
        out.contains("## Intake\n\n1. Does the project build? [gates: 01]\n"),
        "{out}"
    );
    assert!(
        out.contains("- Skip 03 for a single-module project."),
        "{out}"
    );
    assert!(
        out.contains("| 02 | Fix the hotspots | opus | no | docs/FIXES.md | cargo test && test -s docs/FIXES.md | 01 | Approve the hotspot map? |"),
        "{out}"
    );
    assert!(
        out.ends_with("Dry run: 2 phases (1 gates). Nothing was written.\n"),
        "{out}"
    );
    assert!(!w.proj().join("plan").exists());
    assert_eq!(w.ok(&PLAN), out);
}

#[test]
fn plan_dry_run_json_lists_the_resolved_phases() {
    let w = World::with_workflow(WORKFLOW);
    let json: Value =
        serde_json::from_str(&w.ok(&plan_args(&["--include", "03", "--json"]))).unwrap();
    let ids: Vec<&str> = json["phases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["01", "02", "03"]);
    assert_eq!(json["phases"][0]["check"], "cargo test");
    assert_eq!(json["gates"], 1);
    assert_eq!(json["written"], false);
}

#[test]
fn plan_out_writes_the_map_and_1_ticket_per_phase() {
    let w = World::with_workflow(WORKFLOW);
    let out = w.ok(&plan_args(&["--out", "plan"]));
    assert_eq!(
        out,
        "Wrote plan/MAP.md and 2 tickets (1 gates). Run next: horch ledger add-map --dry-run plan/MAP.md\n"
    );
    let map = w.read("plan/MAP.md");
    assert!(
        map.contains("Spec: `skills/wf-fixture/references/workflow.md`"),
        "{map}"
    );
    assert!(
        map.contains("| # | Title | Blocked by | Wave | Gate |"),
        "{map}"
    );
    assert!(
        map.contains("| 02 | [Fix the hotspots](02-fix-the-hotspots.md) | 01 | 2 | operator: Approve the hotspot map? |"),
        "{map}"
    );
    let ticket = w.read("plan/01-map-the-hotspots.md");
    assert!(
        ticket.starts_with("# 01: Map the hotspots\n\n<!-- horch-ticket: 1 -->\n"),
        "{ticket}"
    );
    assert!(
        ticket.contains("**Persona:** primary `opus`, fallback `sonnet` · **Parallel:** no\n"),
        "{ticket}"
    );
    assert!(ticket.contains("**Category:** general\n**Check:** `cargo test`\n**Skills:** `code-review`\n**Own:** `docs/HOTSPOTS.md`\n"), "{ticket}");
    assert!(
        ticket.contains("## Goal\n\nFind the hotspots.\n"),
        "{ticket}"
    );
    assert!(
        ticket.contains("## Done when\n\n`docs/HOTSPOTS.md` lists them and cargo test passes.\n"),
        "{ticket}"
    );
    assert!(!w.proj().join("plan/03-write-the-design-notes.md").exists());
}

#[test]
fn plan_scope_paths_make_scope_phases_parallel_and_owned() {
    let w = World::with_workflow(WORKFLOW);
    w.ok(&plan_args(&[
        "--out",
        "plan",
        "--scope",
        "./src",
        "--scope",
        "lib/",
        "--scope",
        "src",
        "--include",
        "03",
    ]));
    let first = w.read("plan/01-map-the-hotspots.md");
    assert!(first.contains("· **Parallel:** yes\n"), "{first}");
    assert!(
        first.contains("**Own:** `docs/HOTSPOTS.md`, `src`, `lib/` (workflow --scope)\n"),
        "{first}"
    );
    let notes = w.read("plan/03-write-the-design-notes.md");
    assert!(notes.contains("· **Parallel:** yes\n"), "{notes}");
    assert!(
        notes.contains("**Check:** none\n**Skills:** `check`\n**Own:** `docs/NOTES.md`\n"),
        "{notes}"
    );
}

#[test]
fn a_plan_with_a_folder_scope_passes_the_add_map_dry_run() {
    let w = World::with_workflow(WORKFLOW);
    w.ok(&plan_args(&["--out", "plan", "--scope", "lib/"]));
    let checked = w.horch(&["ledger", "add-map", "--dry-run", "plan/MAP.md"]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked));
}

#[test]
fn plan_skip_drops_a_phase_and_keeps_the_blockers_in_order() {
    let w = World::with_workflow(WORKFLOW);
    let json: Value =
        serde_json::from_str(&w.ok(&plan_args(&["--include", "03", "--skip", "02", "--json"])))
            .unwrap();
    let phases = json["phases"].as_array().unwrap();
    assert_eq!(phases.len(), 2);
    assert_eq!(phases[1]["id"], "03");
    assert_eq!(phases[1]["blocked_by"], serde_json::json!(["01"]));
}

#[test]
fn plan_refuses_to_replace_a_map_without_force() {
    let w = World::with_workflow(WORKFLOW);
    w.ok(&plan_args(&["--out", "plan"]));
    std::fs::write(w.proj().join("plan/MAP.md"), "mine").unwrap();
    let err = w.fails(&plan_args(&["--out", "plan"]), 1);
    assert!(
        err.contains("plan/MAP.md exists: pass --force to replace it"),
        "{err}"
    );
    assert_eq!(w.read("plan/MAP.md"), "mine");
    w.ok(&plan_args(&["--out", "plan", "--force"]));
    assert!(w.read("plan/MAP.md").starts_with("# Map: wf-fixture"));
}

#[test]
fn plan_exits_1_on_an_unknown_workflow_or_phase_id() {
    let w = World::with_workflow(WORKFLOW);
    let err = w.fails(&["plan", "wf-missing"], 1);
    assert!(err.contains("'wf-missing' is not a workflow"), "{err}");
    let err = w.fails(&plan_args(&["--include", "09"]), 1);
    assert!(
        err.contains("--include names '09', which is not a phase id"),
        "{err}"
    );
    let err = w.fails(&plan_args(&["--skip", "1"]), 1);
    assert!(err.contains("--skip names '1'"), "{err}");
}

#[test]
fn plan_exits_1_on_an_invalid_workflow_file() {
    let w = World::with_workflow(&WORKFLOW.replacen("| artifact | none |", "| writes | none |", 1));
    let err = w.fails(&PLAN, 1);
    assert!(
        err.contains("skills/wf-fixture/references/workflow.md is not a valid workflow"),
        "{err}"
    );
    assert!(
        err.contains("Edits 'writes' is not artifact or scope"),
        "{err}"
    );
    let w = World::with_workflow(&WORKFLOW.replacen("`design-critic`", "`architect-reviewer`", 1));
    let err = w.fails(&plan_args(&["--include", "03"]), 1);
    assert!(
        err.contains("phase 03: persona 'architect-reviewer' cannot use Write"),
        "{err}"
    );
    let err = w.fails(&["list"], 0);
    assert!(err.is_empty(), "{err}");
}

#[test]
fn workflow_usage_errors_exit_2() {
    let w = World::with_workflow(WORKFLOW);
    w.fails(&["plan"], 2);
    w.fails(&plan_args(&["--no-such-flag"]), 2);
    w.fails(&plan_args(&["--next", "--out", "plan"]), 2);
}

#[test]
fn plan_next_prints_the_state_of_each_phase_in_the_active_run() {
    let w = World::with_workflow(WORKFLOW);
    let none = w.ok(&plan_args(&["--next"]));
    assert!(none.starts_with("No active run in "), "{none}");
    assert!(
        none.contains("01  unqueued  -     Map the hotspots"),
        "{none}"
    );
    w.ok(&plan_args(&["--out", "plan"]));
    let run = w.horch(&["ledger", "run", "new", "wf"]);
    assert!(run.status.success(), "{}", text(&run));
    let added = w.horch(&["ledger", "add-map", "plan/MAP.md"]);
    assert!(added.status.success(), "{}", text(&added));
    let out = w.ok(&plan_args(&["--next", "--include", "03"]));
    assert_eq!(
        out,
        "Run wf:\n\
         ID  STATE         TASK  TITLE\n\
         01  queued        T-1   Map the hotspots\n\
         02  gate-waiting  T-2   Fix the hotspots\n\
         03  unqueued      -     Write the design notes\n"
    );
    let json: Value = serde_json::from_str(&w.ok(&plan_args(&["--next", "--json"]))).unwrap();
    assert_eq!(json[1]["task"], "T-2");
    assert_eq!(json[1]["state"], "gate-waiting");
}

#[test]
fn plan_skip_moves_the_gate_to_the_next_phase_and_warns_about_missing_output() {
    let w = World::with_workflow(WORKFLOW);
    w.ok(&plan_args(&[
        "--out",
        "plan",
        "--include",
        "03",
        "--skip",
        "02",
    ]));
    let map = w.read("plan/MAP.md");
    assert!(
        map.contains("| 03 | [Write the design notes](03-write-the-design-notes.md) | 01 | 2 | operator: Approve the hotspot map? |"),
        "{map}"
    );
    let gated = WORKFLOW.replacen(
        "operator: Approve the hotspot map?",
        "operator: Approve docs/HOTSPOTS.md?",
        1,
    );
    let w = World::with_workflow(&gated);
    let out = w.workflow(&plan_args(&["--skip", "01"]));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "warning: the gate 'Approve docs/HOTSPOTS.md?' names docs/HOTSPOTS.md, which phase 01 writes, and phase 01 is not in the plan\n"
    );
}

#[test]
fn plan_force_removes_only_the_files_of_the_earlier_plan() {
    let w = World::with_workflow(WORKFLOW);
    w.ok(&plan_args(&["--out", "plan", "--include", "03"]));
    std::fs::write(w.proj().join("plan/notes.md"), "mine").unwrap();
    w.ok(&plan_args(&["--out", "plan", "--force"]));
    let mut names: Vec<String> = std::fs::read_dir(w.proj().join("plan"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "01-map-the-hotspots.md",
            "02-fix-the-hotspots.md",
            "MAP.md",
            "notes.md"
        ]
    );
    assert_eq!(w.read("plan/notes.md"), "mine");
}

fn entries(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn plan_that_fails_the_map_check_leaves_no_file_behind() {
    let broken = WORKFLOW.replacen(
        "| 01 | Map the hotspots |",
        "| 01 | Map the hotspots](x) |",
        1,
    );
    let w = World::with_workflow(&broken);
    let err = w.fails(&plan_args(&["--out", "plan"]), 1);
    assert!(err.contains("the written map fails the map check"), "{err}");
    assert_eq!(entries(&w.proj()), vec![".git"]);
    let w = World::with_workflow(WORKFLOW);
    w.ok(&plan_args(&["--out", "plan"]));
    let before = w.read("plan/MAP.md");
    let spec = w.skills().join("wf-fixture/references/workflow.md");
    std::fs::write(&spec, &broken).unwrap();
    w.fails(&plan_args(&["--out", "plan", "--force"]), 1);
    assert_eq!(entries(&w.proj()), vec![".git", "plan"]);
    assert_eq!(
        entries(&w.proj().join("plan")),
        vec!["01-map-the-hotspots.md", "02-fix-the-hotspots.md", "MAP.md"]
    );
    assert_eq!(w.read("plan/MAP.md"), before);
}
