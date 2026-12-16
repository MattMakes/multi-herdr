use std::path::PathBuf;
use std::process::Command;

struct Out {
    code: i32,
    out: String,
    err: String,
}

struct World {
    tmp: tempfile::TempDir,
}

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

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

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.proj().join("tickets").join(name), text).unwrap();
    }

    fn run_as(&self, worker: Option<&str>, args: &[&str]) -> Out {
        let root = self.tmp.path();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1");
        if let Some(w) = worker {
            cmd.env("HORCH_WORKER_ID", w);
        }
        let o = cmd.output().unwrap();
        Out {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_as(None, args)
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.code, 0, "{args:?}: {}{}", o.out, o.err);
        o.out
    }

    fn task_count(&self) -> usize {
        let o = self.run(&["ledger", "status", "--json"]);
        let v: serde_json::Value = serde_json::from_str(&o.out).unwrap();
        v["tasks"].as_array().unwrap().len()
    }
}

fn c1(title: &str, fields: &str) -> String {
    format!("# 01: {title}\n\n<!-- horch-ticket: 1 -->\n{fields}\n\n## Goal\n\nDo {title}.\n")
}

const FIELDS: &str = "**Persona:** primary `dev` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

const MAP: &str =
    "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n| 01 | [A](a.md) | | 1 |\n";

#[test]
fn trf_11_dry_run_names_each_problem_and_writes_nothing() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write("a.md", &c1("A", &FIELDS.replace("feature", "chore")));
    w.write(
        "MAP.md",
        &format!("{MAP}| 02 | [B](b.md) | 01 | 2 |\n| 03 | [C](a.md) | 07 | 2 |\n"),
    );
    w.write("b.md", "# 02: B\n\n**Persona:** primary `dev`\n");
    let o = w.run(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    let lines: Vec<&str> = o.out.lines().collect();
    let kind = "tickets/a.md:5: Kind 'chore' is not one of: feature, quality, refactor, security, docs, report";
    assert_eq!(
        &lines[..3],
        &[
            kind,
            "tickets/b.md:3: the field block does not start with <!-- horch-ticket: 1 -->",
            kind,
        ],
        "{}",
        o.out
    );
    assert!(
        lines[3].starts_with("3 problems in ") && lines[3].ends_with("Nothing was queued."),
        "{}",
        o.out
    );
    assert_eq!(w.task_count(), 0);

    let w = World::new();
    w.write("a.md", &c1("A", FIELDS));
    w.write("MAP.md", MAP);
    let ledger = PathBuf::from(w.ok(&["ledger", "path"]).trim());
    let out = w.ok(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    assert!(!ledger.exists(), "the dry run created {}", ledger.display());
    assert!(
        out.starts_with("1 tickets in ")
            && out.ends_with("follow the ticket format. Nothing was queued.\n"),
        "{out}"
    );
    w.ok(&["ledger", "run", "new", "r1"]);
    assert_eq!(w.task_count(), 0);
}

#[test]
fn trf_12_claim_prints_the_snapshot_after_the_ticket_changed_or_went() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let text = c1("A", FIELDS);
    w.write("a.md", &text);
    w.write("MAP.md", MAP);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let show: serde_json::Value =
        serde_json::from_str(&w.ok(&["ledger", "show", "T-1", "--json"])).unwrap();
    let sha = show["task"]["ticket_sha"]
        .as_str()
        .or_else(|| show["ticket_sha"].as_str())
        .map(str::to_string);

    w.write("a.md", "# 01: Changed\n\nSomething else.\n");
    let worker = w
        .ok(&["ledger", "worker", "new", "--persona", "dev"])
        .trim()
        .to_string();
    let o = w.run_as(Some(&worker), &["ledger", "claim"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let snapshot_at = o.out.find("Do A.").expect("the claim prints the snapshot");
    let path_at = o.out.find("Ticket: ").expect("the claim prints the path");
    assert!(
        snapshot_at < path_at,
        "the snapshot comes first:\n{}",
        o.out
    );
    assert!(!o.out.contains("Something else."), "{}", o.out);
    assert!(o.out.contains("Ticket snapshot (sha256 "), "{}", o.out);
    if let Some(sha) = sha {
        assert!(o.out.contains(&sha[..12]), "{}", o.out);
    }

    std::fs::remove_file(w.proj().join("tickets/a.md")).unwrap();
    let o = w.run_as(Some(&worker), &["ledger", "claim"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert!(o.out.contains(text.trim_end()), "{}", o.out);
    let json: serde_json::Value =
        serde_json::from_str(&w.run_as(Some(&worker), &["ledger", "claim", "--json"]).out).unwrap();
    assert_eq!(json["ticket_snapshot"], text);
}

#[test]
fn trf_13_add_map_refuses_a_ticket_already_queued_unless_again() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write("a.md", &c1("A", FIELDS));
    w.write("MAP.md", MAP);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_ne!(o.code, 0);
    assert!(
        o.err
            .contains("tickets/a.md is already T-1 (queued) in this run."),
        "{}",
        o.err
    );
    assert!(o.err.contains("add --again"), "{}", o.err);
    assert_eq!(w.task_count(), 1);
    let out = w.ok(&["ledger", "add-map", "--again", "tickets/MAP.md"]);
    assert!(out.starts_with("T-2 queued for dev: A."), "{out}");
    assert_eq!(w.task_count(), 2);
}

#[test]
fn trf_14_add_map_stores_kind_review_and_check_none() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write(
        "a.md",
        &c1(
            "A",
            "**Persona:** primary `dev`\n**Kind:** quality\n**Check:** none\n**Own:** `src/a.rs`",
        ),
    );
    w.write(
        "b.md",
        &c1(
            "B",
            &FIELDS.replace("**Check:**", "**Review:** light\n**Check:**"),
        ),
    );
    w.write("MAP.md", &format!("{MAP}| 02 | [B](b.md) | | 1 |\n"));
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let st: serde_json::Value =
        serde_json::from_str(&w.run(&["ledger", "status", "--json"]).out).unwrap();
    let tasks = st["tasks"].as_array().unwrap();
    let (a, b) = (&tasks[0]["task"], &tasks[1]["task"]);
    assert_eq!(a["work_kind"], "quality");
    assert_eq!(a["review_mode"], "full");
    assert_eq!(a["check_none"], true);
    assert_eq!(a["land_check"], serde_json::Value::Null);
    assert_eq!(b["work_kind"], "feature");
    assert_eq!(b["review_mode"], "light");
    assert_eq!(b["check_none"], false);
    assert_eq!(b["land_check"], "true");
    assert!(a.get("ticket_snapshot").is_none(), "{a}");
}

fn with_skills(list: &str) -> String {
    FIELDS.replace("**Own:**", &format!("**Skills:** {list}\n**Own:**"))
}

#[test]
fn ticket_skills_dry_run_refuses_4_ids_and_an_unknown_id() {
    let w = World::new();
    w.write(
        "a.md",
        &c1("A", &with_skills("`tdd`, `trace`, `check`, `debug`")),
    );
    w.write("b.md", &c1("B", &with_skills("`tdd`, `no-such-skill`")));
    w.write("c.md", &c1("C", &with_skills("tdd")));
    w.write(
        "MAP.md",
        &format!("{MAP}| 02 | [B](b.md) | | 1 |\n| 03 | [C](c.md) | | 1 |\n"),
    );
    let o = w.run(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    let lines: Vec<&str> = o.out.lines().collect();
    assert_eq!(
        &lines[..3],
        &[
            "tickets/a.md:7: Skills names 4 skills; a ticket names at most 3",
            "tickets/b.md:7: Skills names 'no-such-skill', which is not in the skill catalog; list skills with horch skills",
            "tickets/c.md:7: Skills names no backticked skill id",
        ],
        "{}",
        o.out
    );
    w.ok(&["ledger", "run", "new", "r1"]);
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_ne!(o.code, 0, "{}", o.out);
    assert_eq!(w.task_count(), 0);
}

#[test]
fn ticket_skills_queue_and_the_claim_prints_load_first_before_the_ticket() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write(
        "a.md",
        &c1("A", &with_skills("`godot-build-verify`, `tdd`")),
    );
    w.write("MAP.md", MAP);
    w.ok(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let worker = w
        .ok(&["ledger", "worker", "new", "--persona", "dev"])
        .trim()
        .to_string();
    let o = w.run_as(Some(&worker), &["ledger", "claim"]);
    assert_eq!(o.code, 0, "{}", o.err);
    let load = o
        .out
        .find("LOAD FIRST: run horch skills read <id> for each of: godot-build-verify, tdd. Do this before your first edit.\n")
        .unwrap_or_else(|| panic!("no LOAD FIRST line:\n{}", o.out));
    assert!(load < o.out.find("Ticket snapshot").unwrap(), "{}", o.out);
}

#[test]
fn ticket_skills_come_from_add_flags_or_the_ticket_and_are_checked() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write("a.md", &c1("A", &with_skills("`tdd`")));
    let add = |skills: &[&str]| {
        let mut args = vec![
            "ledger",
            "add",
            "--file",
            "tickets/a.md",
            "--primary",
            "dev",
        ];
        for s in skills {
            args.extend(["--skill", s]);
        }
        w.run(&args)
    };
    for (skills, want) in [
        (&["no-such-skill"][..], "'no-such-skill'"),
        (&["tdd", "trace", "check", "debug"][..], "at most 3"),
    ] {
        let o = add(skills);
        assert_ne!(o.code, 0, "{skills:?}: {}", o.out);
        assert!(o.err.contains(want), "{skills:?}: {}", o.err);
    }
    assert_eq!(w.task_count(), 0);
    for skills in [&[][..], &["trace", "check"][..]] {
        let o = add(skills);
        assert_eq!(o.code, 0, "{skills:?}: {}", o.err);
    }
    w.write("a.md", &c1("A", FIELDS));
    assert_eq!(add(&[]).code, 0);
    let st: serde_json::Value =
        serde_json::from_str(&w.run(&["ledger", "status", "--json"]).out).unwrap();
    let skills: Vec<_> = st["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["task"]["skills"].clone())
        .collect();
    assert_eq!(
        skills,
        [
            serde_json::json!(["tdd"]),
            serde_json::json!(["trace", "check"]),
            serde_json::json!([])
        ]
    );
}

#[test]
fn fu_b04_add_map_refuses_an_unknown_category_and_stores_a_known_one() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let with =
        |word: &str| FIELDS.replace("**Check:**", &format!("**Category:** {word}\n**Check:**"));
    w.write("a.md", &c1("A", &with("cooking")));
    w.write("MAP.md", MAP);
    let o = w.run(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    assert!(
        o.out
            .starts_with("tickets/a.md:6: 'cooking' is not a category"),
        "{}",
        o.out
    );
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_ne!(o.code, 0, "{}", o.out);
    assert_eq!(w.task_count(), 0);
    w.write("a.md", &c1("A", &with("game-design")));
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    let show: serde_json::Value =
        serde_json::from_str(&w.ok(&["ledger", "show", "T-1", "--json"])).unwrap();
    assert_eq!(show["task"]["category"], "game-design");
}

#[test]
fn fu_b04_a_ticket_without_a_category_is_general_with_a_warning() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write("a.md", &c1("A", FIELDS));
    w.write("MAP.md", MAP);
    let o = w.run(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"]);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(
        o.err.contains("WARN ticket 1 names no **Category:**"),
        "{}",
        o.err
    );
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(o.err.contains("so its category is general; "), "{}", o.err);
    let show: serde_json::Value =
        serde_json::from_str(&w.ok(&["ledger", "show", "T-1", "--json"])).unwrap();
    assert_eq!(show["task"]["category"], "general");
}

const GATED_MAP: &str = "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n| 01 | [A](a.md) | | operator: Ship it? |\n| 02 | [B](b.md) | 01 | operator: Go on? |\n";

fn gate_questions(w: &World, task: &str) -> usize {
    let needle = format!("QUESTION: {task} waits at an operator gate");
    w.ok(&["ledger", "events"])
        .lines()
        .filter(|l| l.contains(&needle))
        .count()
}

fn gated_world() -> World {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    w.write("a.md", &c1("A", FIELDS));
    w.write("b.md", &c1("B", &FIELDS.replace("src/a.rs", "src/b.rs")));
    w.write("MAP.md", GATED_MAP);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    w
}

#[test]
fn fu_c11_add_map_queues_a_gate_row_held_at_its_gate() {
    let w = gated_world();
    let show: serde_json::Value =
        serde_json::from_str(&w.ok(&["ledger", "show", "T-1", "--json"])).unwrap();
    assert_eq!(show["task"]["status"], "queued");
    assert_eq!(show["task"]["held_reason"], "gate: Ship it?");
    let o = w.run(&["ledger", "status"]);
    assert_eq!(o.code, 1, "a gate keeps the run unsettled: {}", o.out);
    assert!(
        o.out.contains(
            "waits at an operator gate: Ship it?. Open it with horch ledger requeue T-1 \"<reason>\""
        ),
        "{}",
        o.out
    );
    let close = w.run(&["ledger", "run", "close"]);
    assert_ne!(close.code, 0, "{}", close.out);
}

#[test]
fn fu_c12_add_map_asks_a_phase_01_gate_once_and_a_blocked_gate_stays_silent() {
    let w = gated_world();
    assert_eq!(gate_questions(&w, "T-1"), 1);
    assert_eq!(gate_questions(&w, "T-2"), 0);
    w.ok(&["ledger", "add-map", "--again", "tickets/MAP.md"]);
    assert_eq!(
        gate_questions(&w, "T-1"),
        1,
        "the T-1 question is not repeated"
    );
}

#[test]
fn fu_c12_requeue_opens_the_gate() {
    let w = gated_world();
    let out = w.ok(&["ledger", "requeue", "T-1", "operator said yes"]);
    assert!(out.contains("T-1 is queued again."), "{out}");
    let show: serde_json::Value =
        serde_json::from_str(&w.ok(&["ledger", "show", "T-1", "--json"])).unwrap();
    assert_eq!(show["task"]["held_reason"], serde_json::Value::Null);
    let events = w.ok(&["ledger", "events"]);
    assert!(
        events.contains("NOTE: Tasks can start: T-1."),
        "the open gate nudges the orchestrator: {events}"
    );
}
