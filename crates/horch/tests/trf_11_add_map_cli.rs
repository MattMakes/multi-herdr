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
        let env = worker.map(|w| ("HORCH_WORKER_ID", w));
        self.run_with(env, args)
    }

    fn run_with(&self, env: Option<(&str, &str)>, args: &[&str]) -> Out {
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
            .env("HORCH_TEAMMATES_DIR", root.join("teammates"))
            .env("HORCH_NO_WATCHDOG", "1");
        cmd.envs(env);
        let o = cmd.output().unwrap();
        Out {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn label(&self, name: &str, categories: &str) {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../teammates")
            .join(format!("{name}.md"));
        let text = std::fs::read_to_string(source).unwrap();
        let body: String = text
            .strip_prefix("---\n")
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("categories:"))
            .map(|l| format!("{l}\n"))
            .collect();
        let dir = self.tmp.path().join("teammates");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{name}.md")),
            format!("---\ncategories: [{categories}]\n{body}"),
        )
        .unwrap();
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

const FIELDS: &str = "**Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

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
    w.write("b.md", "# 02: B\n\n**Persona:** primary `rust-developer`\n");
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
    let last = lines.last().unwrap();
    assert!(
        last.starts_with("3 problems in ") && last.ends_with("Nothing was queued."),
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
    let last = out.lines().last().unwrap_or_default();
    assert!(
        last.starts_with("1 tickets in ")
            && last.ends_with("follow the ticket format. Nothing was queued."),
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
        .ok(&["ledger", "worker", "new", "--persona", "rust-developer"])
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
    assert!(
        out.starts_with("T-2 queued for rust-developer: A."),
        "{out}"
    );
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
            "**Persona:** primary `rust-developer`\n**Kind:** quality\n**Check:** none\n**Own:** `src/a.rs`",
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
        .ok(&["ledger", "worker", "new", "--persona", "rust-developer"])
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
            "rust-developer",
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
    w.ok(&["ledger", "auto-spawn", "pause"]);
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

fn rust_ticket(persona: &str, category: &str) -> String {
    format!(
        "# 01: Add a Rust crate\n\n<!-- horch-ticket: 1 -->\n{persona}**Kind:** feature\n{category}**Check:** `true`\n**Own:** `src/a.rs`\n\n## Goal\n\nAdd a Rust crate to the cargo workspace, test first with cargo test and cargo clippy.\n"
    )
}

const RUST: &str = "**Category:** rust\n";

fn labelled_world(ticket: &str) -> World {
    let w = World::new();
    w.label("rust-developer", "rust");
    w.label("backend-developer", "backend");
    w.write("a.md", ticket);
    w.write("MAP.md", MAP);
    std::fs::write(w.proj().join("Cargo.toml"), "[workspace]\n").unwrap();
    w
}

fn dry_run(w: &World) -> Out {
    w.run(&["ledger", "add-map", "--dry-run", "tickets/MAP.md"])
}

fn shortlist_line(out: &str) -> &str {
    out.lines()
        .find(|l| l.starts_with("01 ["))
        .unwrap_or_else(|| panic!("no shortlist line:\n{out}"))
}

#[test]
fn fu_b05_add_map_refuses_an_unknown_primary_or_fallback_persona() {
    let w = labelled_world(&rust_ticket(
        "**Persona:** primary `nobody`, fallback `ghost`\n",
        RUST,
    ));
    let o = dry_run(&w);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    let lines: Vec<&str> = o.out.lines().collect();
    assert_eq!(
        &lines[..2],
        &[
            "tickets/a.md:4: ticket 1 names the primary persona 'nobody', which is not in the roster; list the teammates with horch teammates",
            "tickets/a.md:4: ticket 1 names the fallback persona 'ghost', which is not in the roster; list the teammates with horch teammates",
        ],
        "{}",
        o.out
    );
    w.ok(&["ledger", "run", "new", "r1"]);
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_ne!(o.code, 0, "{}", o.out);
    assert!(o.err.contains("primary persona 'nobody'"), "{}", o.err);
    assert_eq!(w.task_count(), 0);
}

#[test]
fn fu_b06_dry_run_prints_the_shortlist_line_before_the_summary() {
    let w = labelled_world(&rust_ticket(
        "**Persona:** primary `rust-developer`, fallback `opus`\n",
        RUST,
    ));
    let o = dry_run(&w);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    let lines: Vec<&str> = o.out.lines().collect();
    let line = lines[0];
    assert!(
        line.starts_with("01 [rust] persona: rust-developer | shortlist: rust-developer (")
            && line.ends_with(") | generic: sonnet"),
        "{line}"
    );
    let score = &line["01 [rust] persona: rust-developer | shortlist: rust-developer (".len()..]
        .split(')')
        .next()
        .unwrap();
    let decimals = score.split_once('.').map(|(_, d)| d.len());
    assert_eq!(decimals, Some(1), "a score has 1 decimal: {line}");
    assert!(
        lines.last().unwrap().starts_with("1 tickets in "),
        "{}",
        o.out
    );

    std::fs::remove_file(w.proj().join("Cargo.toml")).unwrap();
    let o = dry_run(&w);
    assert_eq!(
        shortlist_line(&o.out),
        "01 [rust] persona: rust-developer | shortlist: none | generic: sonnet",
        "offer_when keeps rust-developer out of a project with no Cargo.toml"
    );
}

#[test]
fn fu_b06_a_ticket_without_category_or_skills_gets_a_warn_in_its_line() {
    let w = labelled_world(&rust_ticket("**Persona:** primary `sonnet`\n", ""));
    let o = dry_run(&w);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    let line = shortlist_line(&o.out);
    assert!(
        line.starts_with("01 [general] WARN: no **Category:** or **Skills:** (hint: ")
            && line.contains(") | persona: sonnet | shortlist: ")
            && line.ends_with(" | generic: sonnet"),
        "{line}"
    );
}

#[test]
fn fu_b07_an_outside_category_persona_is_noted_and_still_queued() {
    let w = labelled_world(&rust_ticket(
        "**Persona:** primary `backend-developer`\n",
        RUST,
    ));
    let notice = "persona backend-developer is outside category rust";
    let o = dry_run(&w);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(
        shortlist_line(&o.out)
            .starts_with("01 [rust] persona: backend-developer (outside category rust) | shortlist: rust-developer ("),
        "{}",
        o.out
    );
    assert!(o.err.contains(notice), "{}", o.err);
    w.ok(&["ledger", "run", "new", "r1"]);
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert!(o.err.contains(notice), "{}", o.err);
    assert!(
        o.out.starts_with("T-1 queued for backend-developer: "),
        "{}",
        o.out
    );
}

#[test]
fn fu_b16_a_missing_persona_is_refused_with_the_shortlist() {
    let w = labelled_world(&rust_ticket("", RUST));
    let o = dry_run(&w);
    assert_eq!(o.code, 1, "{}{}", o.out, o.err);
    let first = o.out.lines().next().unwrap_or_default();
    assert!(
        first.starts_with(
            "tickets/a.md:3: the field block has no **Persona:** field; shortlist: rust-developer ("
        ) && first.ends_with(") | generic: sonnet"),
        "{}",
        o.out
    );
    w.ok(&["ledger", "run", "new", "r1"]);
    let o = w.run(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_ne!(o.code, 0, "{}", o.out);
    assert!(
        o.err.contains("**Persona:** field; shortlist: "),
        "{}",
        o.err
    );
    assert_eq!(w.task_count(), 0);
}

#[test]
fn fu_b06_ledger_task_prints_the_shortlist_after_the_queued_line() {
    let w = labelled_world(&rust_ticket(
        "**Persona:** primary `rust-developer`\n",
        RUST,
    ));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
    let root = w.tmp.path();
    let o = cmd
        .args([
            "ledger",
            "task",
            "Add a Rust crate",
            "--persona",
            "rust-developer",
            "--file",
            "tickets/a.md",
            "--check",
            "none",
        ])
        .current_dir(w.proj())
        .env_clear()
        .env("PATH", PATH)
        .env("HOME", root.join("home"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("HORCH_STATE_DIR", root.join("state"))
        .env("HORCH_PROJECT_DIR", w.proj())
        .env("HORCH_TEAMMATES_DIR", root.join("teammates"))
        .env("HORCH_WORKSPACE_ID", "w1")
        .env("HORCH_NO_WATCHDOG", "1")
        .output()
        .unwrap();
    let out = String::from_utf8(o.stdout).unwrap();
    let err = String::from_utf8(o.stderr).unwrap();
    assert!(o.status.success(), "{out}{err}");
    let lines: Vec<&str> = out.lines().collect();
    let queued = lines
        .iter()
        .position(|l| l.starts_with("T-1 queued in run "))
        .unwrap_or_else(|| panic!("no queued line:\n{out}"));
    let line = lines.get(queued + 1).copied().unwrap_or_default();
    assert!(
        line.starts_with("T-1 [rust] persona: rust-developer | shortlist: rust-developer (")
            && line.ends_with(") | generic: sonnet"),
        "{out}"
    );
}

fn rows(w: &World, sql: &str) -> Vec<Vec<Option<String>>> {
    let ledger = w.ok(&["ledger", "path"]);
    let db = rusqlite::Connection::open(ledger.trim()).unwrap();
    let mut stmt = db.prepare(sql).unwrap();
    let columns = stmt.column_count();
    let rows = stmt
        .query_map([], |r| (0..columns).map(|i| r.get(i)).collect())
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

fn sha(text: &str) -> String {
    horch_core::digest::sha256_bytes(text.as_bytes()).hex()
}

fn run_files(w: &World) -> Vec<(String, String, String)> {
    let root = w.proj().canonicalize().unwrap();
    rows(
        w,
        "SELECT kind, original_path, sha256 FROM run_files ORDER BY rowid",
    )
    .into_iter()
    .map(|row| {
        let columns: Vec<String> = row.into_iter().flatten().collect();
        let [kind, path, sha] = columns.try_into().unwrap();
        let path = std::path::Path::new(&path).strip_prefix(&root).unwrap();
        (kind, path.to_string_lossy().into_owned(), sha)
    })
    .collect()
}

fn file_row(kind: &str, path: &str, text: &str) -> (String, String, String) {
    (kind.into(), path.into(), sha(text))
}

fn assert_snapshot(w: &World, text: &str) {
    assert_eq!(
        rows(w, "SELECT ticket_snapshot, ticket_sha FROM tasks"),
        [[Some(text.to_string()), Some(sha(text))]]
    );
}

const ADD_A: &[&str] = &[
    "ledger",
    "add",
    "--file",
    "tickets/a.md",
    "--primary",
    "rust-developer",
];

const TASK_A: &[&str] = &[
    "ledger",
    "task",
    "Do A",
    "--persona",
    "rust-developer",
    "--file",
    "tickets/a.md",
];

const WORKSPACE: Option<(&str, &str)> = Some(("HORCH_WORKSPACE_ID", "w1"));

#[test]
fn rf_g7_add_file_snapshots_the_ticket_and_registers_it() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let text = c1("A", FIELDS);
    w.write("a.md", &text);
    w.ok(ADD_A);
    assert_snapshot(&w, &text);
    assert_eq!(run_files(&w), [file_row("ticket", "tickets/a.md", &text)]);
}

#[test]
fn rf_g7_task_file_snapshots_a_brief_and_registers_it() {
    let w = World::new();
    let text = "# Research\n\nFind out why.\n";
    w.write("a.md", text);
    let o = w.run_with(WORKSPACE, TASK_A);
    assert_eq!(o.code, 0, "{}{}", o.out, o.err);
    assert_snapshot(&w, text);
    assert_eq!(run_files(&w), [file_row("brief", "tickets/a.md", text)]);
}

#[test]
fn rf_g7_refresh_registers_the_ticket_text_that_it_read() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let (old, new) = (c1("A", FIELDS), c1("A again", FIELDS));
    w.write("a.md", &old);
    w.ok(ADD_A);
    w.write("a.md", &new);
    w.ok(&["ledger", "refresh", "T-1"]);
    assert_snapshot(&w, &new);
    assert_eq!(
        run_files(&w),
        [
            file_row("ticket", "tickets/a.md", &old),
            file_row("ticket", "tickets/a.md", &new)
        ]
    );
}

#[test]
fn rf_g6_add_map_registers_the_map_its_plan_files_and_its_tickets() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let plan = "ai_docs/plans/other";
    let map = format!("Spec: [spec](../spec.md)\n\n{MAP}");
    let ticket = c1("A", FIELDS);
    std::fs::create_dir_all(w.proj().join(plan).join("tickets")).unwrap();
    let files = [
        ("map", "tickets/MAP.md", map.as_str()),
        ("spec", "spec.md", "the spec"),
        ("brief", "brief.md", "the brief"),
        ("decisions", "decisions.md", "D1"),
        ("review_notes", "review-map-1.md", "notes 1"),
        ("review_notes", "review-spec-1.md", "notes 2"),
        ("ticket", "tickets/a.md", ticket.as_str()),
    ];
    for (_, name, text) in files {
        std::fs::write(w.proj().join(plan).join(name), text).unwrap();
    }
    std::fs::write(w.proj().join(plan).join("scratch.md"), "not listed").unwrap();
    w.ok(&["ledger", "add-map", &format!("{plan}/tickets/MAP.md")]);
    let want = files.map(|(kind, name, text)| file_row(kind, &format!("{plan}/{name}"), text));
    assert_eq!(run_files(&w), want);
    assert_eq!(
        rows(&w, "SELECT kind FROM run_files WHERE task_id IS NOT NULL"),
        [[Some("ticket".to_string())]]
    );
}

#[test]
fn rf_g6_add_map_finds_the_plan_files_by_the_run_slug_and_skips_a_remote_spec() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let map = format!("Spec: https://example.com/spec\n\n{MAP}");
    w.write("MAP.md", &map);
    let ticket = c1("A", FIELDS);
    w.write("a.md", &ticket);
    std::fs::create_dir_all(w.proj().join("ai_docs/plans/r1")).unwrap();
    std::fs::write(w.proj().join("ai_docs/plans/r1/decisions.md"), "D1").unwrap();
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    assert_eq!(
        run_files(&w),
        [
            file_row("map", "tickets/MAP.md", &map),
            file_row("decisions", "ai_docs/plans/r1/decisions.md", "D1"),
            file_row("ticket", "tickets/a.md", &ticket)
        ]
    );
}

const LINKS: &str = "SELECT 'T-' || n.seq, 'T-' || o.seq FROM tasks n
    JOIN tasks o ON o.task_id = n.supersedes_task_id ORDER BY n.seq";

fn with_supersedes<'a>(args: &[&'a str], key: &'a str) -> Vec<&'a str> {
    [args, &["--supersedes", key]].concat()
}

#[test]
fn rf_s4_add_and_task_link_the_task_that_they_replace() {
    let link = [[Some("T-2".to_string()), Some("T-1".to_string())]];
    for args in [ADD_A, TASK_A] {
        let w = World::new();
        w.write("a.md", &c1("A", FIELDS));
        let first = w.run_with(WORKSPACE, TASK_A);
        assert_eq!(first.code, 0, "{}", first.err);
        let second = w.run_with(WORKSPACE, &with_supersedes(args, "T-1"));
        assert_eq!(second.code, 0, "{}", second.err);
        assert_eq!(rows(&w, LINKS), link, "{args:?}");
    }
}

#[test]
fn rf_s4_supersedes_refuses_a_task_that_the_run_does_not_hold() {
    let w = World::new();
    w.write("a.md", &c1("A", FIELDS));
    w.ok(&["ledger", "run", "new", "r1"]);
    w.ok(ADD_A);
    let foreign = rows(&w, "SELECT task_id FROM tasks")[0][0].clone().unwrap();
    w.ok(&["ledger", "run", "new", "r2"]);
    for key in ["T-1", foreign.as_str()] {
        let args = [with_supersedes(ADD_A, key), vec!["--run", "r2"]].concat();
        let o = w.run(&args);
        assert_ne!(o.code, 0, "{key}: {}", o.out);
        assert!(o.err.contains("superseded task"), "{key}: {}", o.err);
    }
    assert_eq!(
        rows(&w, "SELECT CAST(count(*) AS TEXT) FROM tasks"),
        [[Some("1".to_string())]]
    );
}

#[test]
fn rf_s4_a_refused_task_creates_no_solo_run() {
    let w = World::new();
    w.write("a.md", &c1("A", FIELDS));
    let o = w.run_with(WORKSPACE, &with_supersedes(TASK_A, "T-1"));
    assert_ne!(o.code, 0, "{}", o.out);
    assert!(o.err.contains("T-1"), "{}", o.err);
    assert!(rows(&w, "SELECT run_id FROM runs").is_empty());
}

const FAN_OUT_MAP: &str = "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n| 01 | [Build](build.md) | | operator: Split it? |\n| 02 | [After](after.md) | 01 | |\n";

fn fan_out_world(review: &str) -> World {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let reviewed =
        |mode: &str| FIELDS.replace("**Check:**", &format!("**Review:** {mode}\n**Check:**"));
    let fan_out = "**Phase:** `wf-new-feature/04`\n**Reviewers:** `rust-reviewer`\n**Fan-out:** `tickets/parts/MAP.md`\n**Team:** `rust-developer`";
    let fields = reviewed("full").replace("src/a.rs", "src/build.rs");
    w.write("build.md", &c1("Build", &format!("{fields}\n{fan_out}")));
    w.write(
        "after.md",
        &c1("After", &FIELDS.replace("src/a.rs", "src/after.rs")),
    );
    w.write("MAP.md", FAN_OUT_MAP);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    std::fs::create_dir_all(w.proj().join("tickets/parts")).unwrap();
    w.write("parts/a.md", &c1("A", &reviewed(review)));
    w.write("parts/MAP.md", MAP);
    w
}

fn status_and_phase(w: &World) -> Vec<Vec<Option<String>>> {
    rows(
        w,
        "SELECT 'T-' || seq, status, review_mode, phase FROM tasks ORDER BY seq",
    )
}

#[test]
fn add_map_into_runs_the_command_that_the_requeue_refusal_prints() {
    let w = fan_out_world("light");
    let refused = w.run(&["ledger", "requeue", "T-1", "approved"]);
    assert_ne!(refused.code, 0, "{}", refused.out);
    let command = refused.err.split_once("horch ledger ").unwrap().1.trim();
    assert_eq!(command, "add-map tickets/parts/MAP.md --into T-1");
    let args: Vec<&str> = std::iter::once("ledger")
        .chain(command.split(' '))
        .collect();
    let out = w.ok(&args);
    for line in [
        "T-3 queued for rust-developer: A.",
        "Review raised from light to full, the mode of T-1.",
        "T-1 is done: expanded into T-3.",
    ] {
        assert!(out.contains(line), "{line}: {out}");
    }
    let row = |cells: [Option<&str>; 4]| cells.map(|c| c.map(str::to_string)).to_vec();
    let phase = Some("wf-new-feature/04");
    assert_eq!(
        status_and_phase(&w),
        [
            row([Some("T-1"), Some("done"), Some("full"), phase]),
            row([Some("T-2"), Some("queued"), Some("none"), None]),
            row([Some("T-3"), Some("queued"), Some("full"), phase]),
        ]
    );
    let waits = "SELECT b.seq || '' FROM task_deps d JOIN tasks t ON t.task_id = d.task_id
        JOIN tasks b ON b.task_id = d.blocked_by WHERE t.seq = 2 ORDER BY b.seq";
    let blockers: Vec<String> = rows(&w, waits).into_iter().flatten().flatten().collect();
    assert_eq!(blockers, ["1", "3"]);
}

#[test]
fn add_map_into_refuses_again_and_a_second_time() {
    let w = fan_out_world("full");
    let into = ["ledger", "add-map", "tickets/parts/MAP.md", "--into", "T-1"];
    let again = w.run(&[&into[..], &["--again"]].concat());
    assert_ne!(again.code, 0, "{}", again.out);
    assert!(again.err.contains("cannot be used with"), "{}", again.err);
    let out = w.ok(&into);
    assert!(!out.contains("raised"), "{out}");
    let second = w.run(&into);
    assert_ne!(second.code, 0, "{}", second.out);
    assert!(second.err.contains("T-1 is already done"), "{}", second.err);
    assert_eq!(w.task_count(), 3);
}

#[test]
fn add_map_gives_a_ticket_with_a_loop_its_own_worktree() {
    let w = World::new();
    w.ok(&["ledger", "run", "new", "r1"]);
    let mut map = String::from("# Map\n\n| # | Title |\n|---|---|\n");
    for (n, name, extra) in [
        (1, "a", "\n**Loop:** fix `04` · max 2"),
        (2, "b", ""),
        (3, "c", ""),
    ] {
        let own = format!("src/{name}.rs");
        let fields = format!("{FIELDS}\n**Worktree:** g1{extra}").replace("src/a.rs", &own);
        w.write(&format!("{name}.md"), &c1(name, &fields));
        map.push_str(&format!("| 0{n} | [{name}]({name}.md) |\n"));
    }
    w.write("MAP.md", &map);
    let out = w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    assert!(out.contains("Ticket 1 has a Loop"), "{out}");
    let groups: Vec<Option<String>> = rows(
        &w,
        "SELECT worktree_mode || coalesce(' ' || worktree_group, '') FROM tasks ORDER BY seq",
    )
    .into_iter()
    .flatten()
    .collect();
    let shared = Some("group g1".to_string());
    assert_eq!(groups, [Some("worktree".into()), shared.clone(), shared]);
}

const FAN_OUT_BESIDE_CODE: &str = "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n| 01 | [Split](split.md) | | operator: Split it? |\n| 02 | [Code](code.md) | | |\n";
const EXPAND: &[&str] = &["ledger", "add-map", "tickets/parts/MAP.md", "--into", "T-1"];

fn fan_out_beside_code() -> World {
    let w = World::new();
    for args in [
        &["config", "user.name", "n"][..],
        &["config", "user.email", "a@example.com"],
    ] {
        git(&w.proj(), args);
    }
    let steps = "check,recheck,land,cleanup";
    w.ok(&["ledger", "run", "new", "r1", "--steps", steps]);
    let split = format!(
        "{}\n**Phase:** `wf-own/04`\n**Fan-out:** `tickets/parts/MAP.md`\n**Team:** `rust-developer`",
        FIELDS.replace("src/a.rs", "tickets/parts/MAP.md")
    );
    w.write("split.md", &c1("Split", &split));
    let folder = "`src/` (the scope of the workflow)";
    w.write(
        "code.md",
        &c1("Code", &FIELDS.replace("`src/a.rs`", folder)),
    );
    w.write("MAP.md", FAN_OUT_BESIDE_CODE);
    std::fs::create_dir_all(w.proj().join("tickets/parts")).unwrap();
    w.write("parts/a.md", &c1("A", FIELDS));
    w.write("parts/MAP.md", MAP);
    w.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    w
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(dir).output();
    let done = done.unwrap();
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "git {args:?}: {err}");
}

fn claim_task(w: &World) -> (String, String) {
    let new = ["ledger", "worker", "new", "--persona", "rust-developer"];
    let worker = w.ok(&new).trim().to_string();
    let claimed = w.run_as(Some(&worker), &["ledger", "claim"]);
    let line = claimed.out.lines().next().unwrap_or_default().to_string();
    (worker, line)
}

fn finish_code(w: &World, worker: &str) {
    let as_worker = |args: &[&str]| {
        let o = w.run_as(Some(worker), args);
        assert_eq!(o.code, 0, "{args:?}: {}{}", o.out, o.err);
        o.out
    };
    let made = as_worker(&["ledger", "worktree", "new", "code"]);
    let path = made.lines().find_map(|l| l.strip_prefix("path: "));
    let dir = PathBuf::from(path.unwrap_or_else(|| panic!("no path: {made}")));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/a.rs"), "pub fn a() {}\n").unwrap();
    git(&dir, &["add", "src/a.rs"]);
    git(&dir, &["commit", "-q", "-m", "code"]);
    as_worker(&["ledger", "finish", "--wait"]);
    as_worker(&["ledger", "done", "The code is written."]);
}

fn statuses(w: &World) -> Vec<String> {
    let all = rows(w, "SELECT status FROM tasks ORDER BY seq");
    all.into_iter().flatten().flatten().collect()
}

#[test]
fn a_task_beside_a_fan_out_lands_before_the_fan_out_expands() {
    let w = fan_out_beside_code();
    let (coder, _) = claim_task(&w);
    finish_code(&w, &coder);

    w.ok(EXPAND);

    let (_, claimed) = claim_task(&w);
    assert!(claimed.starts_with("Claimed T-3"), "{claimed}");
    assert_eq!(statuses(&w), ["done", "done", "running"]);
}

#[test]
fn a_task_beside_a_fan_out_lands_after_the_fan_out_expanded() {
    let w = fan_out_beside_code();
    let (coder, _) = claim_task(&w);
    w.ok(EXPAND);

    finish_code(&w, &coder);

    let (_, claimed) = claim_task(&w);
    assert!(claimed.starts_with("Claimed T-3"), "{claimed}");
    assert_eq!(statuses(&w), ["done", "done", "running"]);
}

#[test]
fn a_cancelled_fan_out_holds_no_finished_task() {
    let w = fan_out_beside_code();
    let (coder, _) = claim_task(&w);
    finish_code(&w, &coder);

    w.ok(&["ledger", "cancel", "T-1", "not needed"]);
    w.ok(&["ledger", "add-map", "tickets/parts/MAP.md"]);

    let (_, claimed) = claim_task(&w);
    assert!(claimed.starts_with("Claimed T-3"), "{claimed}");
    assert_eq!(statuses(&w), ["cancelled", "done", "running"]);
}

fn share_a_worktree_as_an_older_horch_did(w: &World) {
    let ledger = w.ok(&["ledger", "path"]);
    let db = rusqlite::Connection::open(ledger.trim()).unwrap();
    let both = "UPDATE tasks SET worktree_mode = 'group', worktree_group = 'old'";
    assert_eq!(db.execute(both, []).unwrap(), 2);
}

#[test]
fn an_expanded_fan_out_of_an_older_ledger_names_the_command_that_lands_its_group() {
    let w = fan_out_beside_code();
    share_a_worktree_as_an_older_horch_did(&w);
    let (coder, _) = claim_task(&w);
    finish_code(&w, &coder);

    let out = w.ok(EXPAND);

    let (_, command) = out
        .split_once("No open task is left to land group old: run horch ")
        .unwrap_or_else(|| panic!("no command: {out}"));
    let command = command.lines().next().unwrap().trim_end_matches('.');
    w.ok(&command.split(' ').collect::<Vec<_>>());
    let (_, claimed) = claim_task(&w);
    assert!(claimed.starts_with("Claimed T-3"), "{claimed}");
    assert_eq!(statuses(&w), ["done", "done", "running"]);
}
