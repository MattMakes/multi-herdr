use std::path::PathBuf;
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(proj.join("tickets")).unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["commit", "-q", "--allow-empty", "-m", "init"][..],
        ] {
            let st = Command::new("git")
                .args(args)
                .current_dir(&proj)
                .env_clear()
                .env("PATH", PATH)
                .env("HOME", tmp.path().join("home"))
                .env("GIT_AUTHOR_NAME", "n")
                .env("GIT_AUTHOR_EMAIL", "a@b")
                .env("GIT_COMMITTER_NAME", "n")
                .env("GIT_COMMITTER_EMAIL", "a@b")
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?}");
        }
        World { tmp }
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn ticket(&self, name: &str, check: &str) {
        let text = format!(
            "# 01: {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n**Kind:** quality\n**Check:** {check}\n**Own:** `src/a.rs`\n\n## Goal\n\nDo {name}.\n"
        );
        std::fs::write(self.proj().join("tickets").join(name), text).unwrap();
    }

    fn ok(&self, args: &[&str]) -> String {
        let (ok, out) = self.run(args);
        assert!(ok, "{args:?}: {out}");
        out
    }

    fn run(&self, args: &[&str]) -> (bool, String) {
        self.run_as("", args)
    }

    fn ok_as(&self, worker: &str, args: &[&str]) -> String {
        let (ok, out) = self.run_as(worker, args);
        assert!(ok, "{args:?}: {out}");
        out
    }

    fn run_as(&self, worker: &str, args: &[&str]) -> (bool, String) {
        let root = self.tmp.path();
        let o = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_WORKER_ID", worker)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let out = String::from_utf8(o.stdout).unwrap();
        let err = String::from_utf8(o.stderr).unwrap();
        (o.status.success(), format!("{out}{err}"))
    }

    fn tasks(&self) -> Vec<serde_json::Value> {
        let root = self.tmp.path();
        let o = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(["ledger", "status", "--json"])
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .output()
            .unwrap();
        let st: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        st["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["task"].clone())
            .collect()
    }
}

#[test]
fn check_none_flag_on_add_stores_no_check() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.ticket("a.md", "none");
    w.ticket("b.md", "`cargo test`");
    w.ok(&[
        "ledger",
        "add",
        "--file",
        "tickets/a.md",
        "--primary",
        "dev",
        "--check",
        "none",
        "--run",
        "r1",
    ]);
    w.ok(&[
        "ledger",
        "add",
        "--file",
        "tickets/b.md",
        "--primary",
        "dev",
        "--check",
        " none ",
        "--run",
        "r1",
    ]);
    let tasks = w.tasks();
    for t in &tasks {
        assert_eq!(t["check_none"], true, "{t}");
        assert_eq!(
            t["land_check"],
            serde_json::Value::Null,
            "none is not a command: {t}"
        );
    }
}

#[test]
fn check_none_in_ticket_on_add_without_flag_stores_no_check() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.ticket("a.md", "none");
    w.ticket("b.md", "`cargo test`");
    w.ok(&[
        "ledger",
        "add",
        "--file",
        "tickets/a.md",
        "--primary",
        "dev",
        "--run",
        "r1",
    ]);
    w.ok(&[
        "ledger",
        "add",
        "--file",
        "tickets/b.md",
        "--primary",
        "dev",
        "--run",
        "r1",
    ]);
    let tasks = w.tasks();
    assert_eq!(tasks[0]["check_none"], true, "{}", tasks[0]);
    assert_eq!(tasks[0]["land_check"], serde_json::Value::Null);
    assert_eq!(tasks[1]["check_none"], false, "{}", tasks[1]);
    assert_eq!(tasks[1]["land_check"], "cargo test");
}

const STEP_LOGIC: &str = "schema_version: 1
skill: alpha
source_digest: DIGEST
kind: procedure
category: general
intent: Do the alpha work.
triggers:
  - phrase: alpha work
    when: a ticket names alpha
    depth: 0
    source: {file: SKILL.md, section: Alpha}
scenes:
  - id: act
    type: ACT
    goal: Do it.
    steps:
      - id: do-it
        when: the task starts
        do: do the work
        check: the work exists
        source: {file: SKILL.md, section: Alpha}
      - id: check-it
        when: the work exists
        do: check the work
        check: the check passes
        source: {file: SKILL.md, section: Alpha}
";

impl World {
    fn skilled_ticket(&self, name: &str) {
        let text = format!(
            "# 01: {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n**Kind:** quality\n**Check:** none\n**Skills:** `tdd`\n**Own:** `src/a.rs`\n\n## Goal\n\nDo {name}.\n"
        );
        std::fs::write(self.proj().join("tickets").join(name), text).unwrap();
    }

    fn claimed_worker(&self, steps: &[&str]) -> String {
        let mut args = vec!["ledger", "run", "new", "r1"];
        args.extend_from_slice(steps);
        self.ok(&args);
        self.skilled_ticket("a.md");
        self.ok(&[
            "ledger",
            "add",
            "--file",
            "tickets/a.md",
            "--primary",
            "dev",
        ]);
        let id = self
            .ok(&["ledger", "worker", "new", "--persona", "dev"])
            .trim()
            .to_string();
        self.ok_as(&id, &["ledger", "claim"]);
        id
    }

    fn show_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.ok(&["ledger", "show", "T-1", "--json"])).unwrap()
    }

    fn install_alpha(&self) {
        let dir = self.tmp.path().join("src/alpha");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: alpha\ndescription: The alpha skill for step tests.\n---\n# Alpha\n",
        )
        .unwrap();
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(
            dir.join("graph/logic.yaml"),
            STEP_LOGIC.replace("DIGEST", &digest),
        )
        .unwrap();
        self.ok(&["skills", "install", dir.to_str().unwrap()]);
    }
}

#[test]
fn mut_67_step_records_a_done_report_that_show_prints() {
    let w = World::new();
    let id = w.claimed_worker(&[]);
    let out = w.ok_as(&id, &["ledger", "step", "horch:tdd", "see-red"]);
    assert!(out.contains("tdd see-red: done"), "{out}");
    let json: serde_json::Value = serde_json::from_str(&w.ok_as(
        &id,
        &[
            "ledger",
            "step",
            "tdd",
            "implement",
            "--status",
            "blocked",
            "--note",
            "no fixture",
            "--json",
        ],
    ))
    .unwrap();
    assert_eq!(json["status"], "blocked", "{json}");
    assert_eq!(json["note"], "no fixture", "{json}");
    assert_eq!(json["attempt"], 1, "{json}");

    let show = w.show_json();
    let steps = show["skill_steps"].as_array().expect("skill_steps");
    let got: Vec<(&str, &str, &str)> = steps
        .iter()
        .map(|s| {
            (
                s["skill_id"].as_str().unwrap(),
                s["step_id"].as_str().unwrap(),
                s["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![("tdd", "see-red", "done"), ("tdd", "implement", "blocked")]
    );
    let text = w.ok(&["ledger", "show", "T-1"]);
    assert!(text.contains("Step tdd see-red: done"), "{text}");
    assert!(
        text.contains("Step tdd implement: blocked (no fixture)"),
        "{text}"
    );
}

#[test]
fn mut_67_step_refuses_an_unknown_skill_and_a_bad_status() {
    let w = World::new();
    let id = w.claimed_worker(&[]);
    let (ok, out) = w.run_as(&id, &["ledger", "step", "no-such-skill", "red"]);
    assert!(!ok, "{out}");
    assert!(
        out.contains("'no-such-skill' is not in the skill catalog"),
        "{out}"
    );
    let (ok, out) = w.run_as(
        &id,
        &["ledger", "step", "tdd", "see-red", "--status", "half"],
    );
    assert!(!ok, "{out}");
    assert!(out.contains("done, skipped, blocked"), "{out}");
    assert_eq!(w.show_json()["skill_steps"], serde_json::json!([]));
}

#[test]
fn mut_67_step_checks_the_step_id_against_the_logic_graph_of_the_skill() {
    let w = World::new();
    w.install_alpha();
    let id = w.claimed_worker(&[]);
    let (ok, out) = w.run_as(&id, &["ledger", "step", "alpha", "nope"]);
    assert!(!ok, "{out}");
    assert!(out.contains("'nope' is not a step"), "{out}");
    assert!(out.contains("do-it, check-it"), "{out}");
    w.ok_as(&id, &["ledger", "step", "alpha", "check-it"]);
    assert_eq!(w.show_json()["skill_steps"][0]["step_id"], "check-it");
}

#[test]
fn mut_67_a_later_report_of_a_step_replaces_the_earlier_one() {
    let w = World::new();
    let id = w.claimed_worker(&[]);
    w.ok_as(
        &id,
        &[
            "ledger",
            "step",
            "tdd",
            "see-red",
            "--status",
            "blocked",
            "--note",
            "no fixture",
        ],
    );
    w.ok_as(&id, &["ledger", "step", "tdd", "see-red"]);
    let steps = w.show_json()["skill_steps"].clone();
    let got: Vec<(&str, &str, &str, bool)> = steps
        .as_array()
        .expect("skill_steps")
        .iter()
        .map(|s| {
            (
                s["skill_id"].as_str().unwrap(),
                s["step_id"].as_str().unwrap(),
                s["status"].as_str().unwrap(),
                s["note"].is_null(),
            )
        })
        .collect();
    assert_eq!(got, vec![("tdd", "see-red", "done", true)], "{steps}");
    let text = w.ok(&["ledger", "show", "T-1"]);
    let step_lines: Vec<&str> = text.lines().filter(|l| l.starts_with("Step ")).collect();
    assert_eq!(step_lines.len(), 1, "{text}");
    assert!(
        step_lines[0].starts_with("Step tdd see-red: done."),
        "{text}"
    );
}

#[test]
fn finish_passes_with_steps_of_a_loaded_skill_unreported() {
    let w = World::new();
    let id = w.claimed_worker(&["--steps", "check,cleanup"]);
    w.ok_as(&id, &["ledger", "worktree", "new", "feat"]);
    w.ok_as(&id, &["ledger", "finish"]);
    assert_eq!(w.show_json()["skill_steps"], serde_json::json!([]));
}

impl World {
    fn claim_text_as(&self, persona: &str, skills: &str, title: &str) -> String {
        self.ok(&["ledger", "run", "new", "r1"]);
        let text = format!(
            "# 01: {title}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `{persona}`\n**Kind:** quality\n**Check:** none\n{skills}**Own:** `src/a.rs`\n\n## Goal\n\n{title}.\n"
        );
        std::fs::write(self.proj().join("tickets/a.md"), text).unwrap();
        self.ok(&[
            "ledger",
            "add",
            "--file",
            "tickets/a.md",
            "--primary",
            persona,
        ]);
        let id = self
            .ok(&["ledger", "worker", "new", "--persona", persona])
            .trim()
            .to_string();
        self.ok_as(&id, &["ledger", "claim"])
    }
}

fn trigger_block(claim: &str) -> Vec<&str> {
    claim
        .lines()
        .filter(|l| l.starts_with("when ") || l.starts_with("...and "))
        .collect()
}

#[test]
fn claim_prints_a_capped_trigger_list_and_the_explicit_load_first_skills() {
    let w = World::new();
    let claim = w.claim_text_as(
        "blender-builder",
        "**Skills:** `tdd`\n",
        "Rename a variable",
    );
    assert!(
        claim.contains("LOAD FIRST: run horch skills read <id> for each of: tdd, book-clean-code. Do this before your first edit.\n"),
        "{claim}"
    );
    let block = trigger_block(&claim);
    let (cues, elision) = block.split_at(block.len() - 1);
    assert!(cues.len() <= 12 && !cues.is_empty(), "{claim}");
    assert!(cues.iter().all(|l| l.contains(" -> horch skills read ")));
    let bytes: usize = cues.iter().map(|l| l.len() + 1).sum();
    assert!(bytes <= 1600, "{bytes} bytes:\n{claim}");
    assert!(
        elision[0].ends_with("horch skills search \"<topic>\" --persona blender-builder"),
        "{claim}"
    );
}

#[test]
fn claim_appends_a_confident_skill_match_to_load_first() {
    let w = World::new();
    let claim = w.claim_text_as(
        "blender-builder",
        "**Skills:** `tdd`\n",
        "Scatter rocks with blender geometry nodes",
    );
    let line = claim
        .lines()
        .find(|l| l.starts_with("LOAD FIRST: "))
        .unwrap_or_else(|| panic!("no LOAD FIRST:\n{claim}"));
    let listed = line
        .trim_start_matches("LOAD FIRST: run horch skills read <id> for each of: ")
        .trim_end_matches(". Do this before your first edit.");
    let skills: Vec<&str> = listed.split(", ").collect();
    assert_eq!(skills[0], "tdd", "{line}");
    assert!(skills.len() > 1 && skills.len() <= 3, "{line}");
}

#[test]
fn claim_without_a_known_persona_prints_no_trigger_list() {
    let w = World::new();
    let claim = w.claim_text_as("dev", "", "Rename a variable");
    assert!(trigger_block(&claim).is_empty(), "{claim}");
    assert!(!claim.contains("LOAD FIRST: "), "{claim}");
}

const UNKNOWN_PERSONA_NOTE: &str = "NOTE: the confident skill match failed: no teammate 'dev' in the roster. LOAD FIRST names only the skills of the ticket.\n";

#[test]
fn claim_prints_the_reason_of_a_failed_confident_match_and_keeps_the_ticket_skills() {
    let w = World::new();
    let claim = w.claim_text_as(
        "dev",
        "**Skills:** `tdd`\n",
        "Add mutation tests to the ledger parser",
    );
    let load_first = "LOAD FIRST: run horch skills read <id> for each of: tdd. Do this before your first edit.\n";
    let at = claim
        .find(load_first)
        .unwrap_or_else(|| panic!("no LOAD FIRST line:\n{claim}"));
    assert_eq!(
        &claim[at + load_first.len()..at + load_first.len() + UNKNOWN_PERSONA_NOTE.len()],
        UNKNOWN_PERSONA_NOTE,
        "{claim}"
    );
}

#[test]
fn claim_names_the_confident_matches_of_the_title_in_load_first() {
    let w = World::new();
    let claim = w.claim_text_as(
        "rust-developer",
        "",
        "Review the unsafe block in the FFI layer",
    );
    let line = claim
        .lines()
        .find(|l| l.starts_with("LOAD FIRST: "))
        .unwrap_or_else(|| panic!("no LOAD FIRST:\n{claim}"));
    assert_eq!(
        line,
        "LOAD FIRST: run horch skills read <id> for each of: rust-unsafe-review, security-review. Do this before your first edit.",
        "{claim}"
    );
    assert!(!claim.contains("NOTE: the confident"), "{claim}");
}

impl World {
    fn with_gate(cell: &str) -> World {
        let w = World::new();
        w.ok(&["ledger", "run", "new", "r1"]);
        let ticket = "# 01: demo\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer`\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`\n";
        std::fs::write(w.proj().join("tickets/a.md"), ticket).unwrap();
        let map = format!(
            "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n| 01 | [demo](a.md) | | {cell} |\n"
        );
        std::fs::write(w.proj().join("tickets/MAP.md"), map).unwrap();
        w.ok(&["ledger", "add-map", "tickets/MAP.md", "--run", "r1"]);
        w
    }

    fn gate(&self, args: &[&str]) -> (bool, String) {
        self.run(&[&["ledger", "gate"], args, &["--run", "r1"]].concat())
    }
}

const DEFAULT_YES: &str = "operator (default yes after 600s): Create a video?";

#[test]
fn gate_ask_prints_the_question_the_default_and_the_time() {
    let w = World::with_gate(DEFAULT_YES);
    let (ok, out) = w.gate(&["ask", "T-1"]);
    assert!(ok, "{out}");
    for part in [
        "T-1 asks: Create a video?",
        "Default: yes.",
        "With no answer in 600 s",
        "horch ledger gate answer T-1 yes|no",
    ] {
        assert!(out.contains(part), "{part}: {out}");
    }
    let (ok, again) = w.gate(&["ask", "T-1"]);
    assert!(ok && again.contains("was asked before"), "{again}");
}

#[test]
fn gate_answer_yes_queues_the_task_and_a_repeat_changes_nothing() {
    let w = World::with_gate(DEFAULT_YES);
    let (ok, out) = w.gate(&["answer", "T-1", "yes"]);
    assert!(ok && out.contains("T-1 is queued"), "{out}");
    assert_eq!(w.tasks()[0]["status"], "queued");
    assert_eq!(w.tasks()[0]["held_reason"], serde_json::Value::Null);
    let (ok, again) = w.gate(&["answer", "T-1", "yes"]);
    assert!(ok && again.contains("Nothing changed"), "{again}");
}

#[test]
fn gate_answer_no_cancels_the_task_and_a_later_yes_names_the_replaced_answer() {
    let w = World::with_gate(DEFAULT_YES);
    let (ok, out) = w.gate(&["answer", "T-1", "no"]);
    assert!(ok && out.contains("T-1 is cancelled"), "{out}");
    assert_eq!(w.tasks()[0]["status"], "cancelled");
    let (ok, out) = w.gate(&["answer", "T-1", "yes"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("The earlier answer was no, from the operator."),
        "{out}"
    );
    assert_eq!(w.tasks()[0]["status"], "queued");
}

#[test]
fn gate_commands_refuse_a_worker_and_change_nothing() {
    let w = World::with_gate(DEFAULT_YES);
    let worker = w.ok(&["ledger", "worker", "new", "--persona", "dev", "--run", "r1"]);
    let worker = worker.trim();
    for args in [&["ask", "T-1"][..], &["answer", "T-1", "yes"]] {
        let line = [&["ledger", "gate"], args].concat();
        let (ok, out) = w.run_as(worker, &line);
        assert!(!ok, "{out}");
        assert!(
            out.contains("is for the orchestrator, not a worker"),
            "{out}"
        );
    }
    assert_eq!(w.tasks()[0]["held_reason"], "gate: Create a video?");
}

#[test]
fn gate_answer_to_a_gate_without_a_default_names_requeue() {
    let w = World::with_gate("operator: Create a video?");
    let (ok, out) = w.gate(&["answer", "T-1", "yes"]);
    assert!(!ok && out.contains("horch ledger requeue T-1"), "{out}");
}

#[test]
fn gate_answer_no_stops_the_worker_of_the_running_task() {
    let w = World::with_gate(DEFAULT_YES);
    let (ok, out) = w.gate(&["answer", "T-1", "yes"]);
    assert!(ok, "{out}");
    let new = [
        "ledger",
        "worker",
        "new",
        "--persona",
        "rust-developer",
        "--run",
        "r1",
    ];
    let worker = w.ok(&new);
    let worker = worker.trim();
    w.ok_as(worker, &["ledger", "claim"]);
    assert_eq!(w.tasks()[0]["status"], "running");
    let (ok, out) = w.gate(&["answer", "T-1", "no"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("The earlier answer was yes, from the operator."),
        "{out}"
    );
    assert_eq!(w.tasks()[0]["status"], "cancelled");
    let shown = w.ok(&["ledger", "show", worker, "--run", "r1", "--json"]);
    let shown: serde_json::Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(shown["worker"]["status"], "stopped", "{out}\n{shown}");
}
