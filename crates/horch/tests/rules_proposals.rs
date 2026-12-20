use std::path::PathBuf;
use std::process::Command;

const LESSONS: &str = r#"{"lessons": [{"id": "one-job", "rule": "Give each function 1 job.",
  "kind": "do", "why": "A reader holds 1 idea at a time.",
  "bad": "fn save_and_notify(o: &Order) { save(o); notify(o); }",
  "good": "fn save(o: &Order) {}\nfn notify(o: &Order) {}",
  "language": "rust", "lanes": ["S"], "candidates": ["S-004"], "seen": 1, "check": "none"}]}"#;

const CANDIDATES: &str = r#"{"lane": "S", "candidates": [
  {"lane": "S", "id": "S-004", "type": "two-jobs", "path": "src/a.rs", "start_line": 1, "end_line": 9,
   "function": "save_and_notify", "evidence": {}}]}"#;

const ID: &str = "rust-one-job";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "state", "data", "project", "in"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        World { _tmp: tmp, root }
    }

    fn store(&self) -> PathBuf {
        self.root.join("home/.config/horch/rules")
    }

    fn input(&self, name: &str, text: &str) -> String {
        let path = self.root.join("in").join(name);
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    fn run(&self, args: &[&str]) -> Run {
        let out = Command::new(env!("CARGO_BIN_EXE_horch"))
            .arg("rules")
            .args(args)
            .current_dir(self.root.join("project"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.root.join("project"))
            .output()
            .unwrap();
        Run {
            code: out.status.code().unwrap(),
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        let run = self.run(args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.stderr);
        run.stdout
    }

    fn import(&self, lessons: &str) -> String {
        let lessons = self.input("lessons.json", lessons);
        let candidates = self.input("candidates-s.json", CANDIDATES);
        let args = ["import-lessons", "--lessons", &lessons];
        self.ok(&[&args[..], &["--candidates", &candidates, "--run", "r1"]].concat())
    }

    fn evidence(&self) -> Vec<serde_json::Value> {
        let path = self.store().join("evidence").join(format!("{ID}.jsonl"));
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn rule_text(&self) -> String {
        std::fs::read_to_string(self.store().join(format!("{ID}.md"))).unwrap()
    }
}

fn reworded(lessons: &str) -> String {
    lessons.replace("Give each function 1 job.", "Give each function one job.")
}

#[test]
fn import_lessons_writes_proposals_that_match_does_not_print() {
    let world = World::new();
    assert_eq!(world.import(LESSONS), format!("proposed {ID}\n"));
    assert_eq!(world.ok(&["match", "src/a.rs"]), "");
    assert_eq!(
        world.ok(&["pending"]),
        format!("{ID} (user, rust) new rule: Give each function 1 job.\nApprove: horch rules approve <id>...   Decline: horch rules decline <id>...\n")
    );
    let proposal =
        std::fs::read_to_string(world.store().join("proposals").join(format!("{ID}.md"))).unwrap();
    assert!(proposal.contains("state: proposed\n"), "{proposal}");
    assert!(proposal.contains("detects:\n- S:two-jobs\n"), "{proposal}");
    assert!(proposal.contains("check: none\n"), "{proposal}");
    let created = &world.evidence()[0];
    assert_eq!(created["event"], "created");
    assert_eq!(created["from"], "humanize-code");
    assert_eq!(created["run"], "r1");
    assert_eq!(created["candidates"], serde_json::json!(["S-004"]));
    assert_eq!(created["lanes"], serde_json::json!(["S"]));
    assert_eq!(
        world.import(LESSONS),
        format!("skipped {ID}: already proposed\n")
    );
}

#[test]
fn approve_makes_the_rule_active_and_writes_evidence() {
    let world = World::new();
    world.import(LESSONS);
    assert_eq!(world.ok(&["approve", ID]), format!("approved {ID}\n"));
    assert!(!world
        .store()
        .join("proposals")
        .join(format!("{ID}.md"))
        .exists());
    assert!(world.rule_text().contains("state: active\n"));
    assert_eq!(
        world.ok(&["match", "src/a.rs"]),
        format!("{ID}  user  rust\n")
    );
    let last = world.evidence().pop().unwrap();
    assert_eq!(
        (&last["event"], &last["to"], &last["by"]),
        (&"state".into(), &"active".into(), &"operator".into())
    );
    assert_eq!(world.ok(&["pending"]), "nothing waits for approval\n");
    assert_eq!(
        world.import(LESSONS),
        format!("skipped {ID}: already a rule\n")
    );
}

#[test]
fn decline_then_import_skips_the_same_text() {
    let world = World::new();
    world.import(LESSONS);
    assert_eq!(
        world.ok(&["decline", ID, "--reason", "too broad"]),
        format!("declined {ID}\n")
    );
    let last = world.evidence().pop().unwrap();
    assert_eq!(last["event"], "declined");
    assert_eq!(last["reason"], "too broad");
    assert_eq!(last["text_sha"], world.evidence()[0]["text_sha"]);
    assert_eq!(world.ok(&["pending"]), "nothing waits for approval\n");
    assert_eq!(
        world.import(LESSONS),
        format!("skipped {ID}: declined before\n")
    );
    assert_eq!(world.import(&reworded(LESSONS)), format!("proposed {ID}\n"));
}

#[test]
fn a_new_text_for_an_active_rule_replaces_it_on_approve() {
    let world = World::new();
    world.import(LESSONS);
    world.ok(&["approve", ID]);
    assert_eq!(
        world.import(&reworded(LESSONS)),
        format!("proposed {ID} (new text for the active rule)\n")
    );
    assert!(world.ok(&["pending"]).starts_with(&format!(
        "{ID} (user, rust) new text: Give each function one job.\n"
    )));
    world.ok(&["approve", ID]);
    let text = world.rule_text();
    assert!(text.contains("# Give each function one job.\n"), "{text}");
    assert!(text.contains("state: active\n"), "{text}");
    assert!(!text.contains("replaces"), "{text}");
    let evidence = world.evidence();
    let last = evidence.last().unwrap();
    assert_eq!(
        (&last["event"], &last["by"]),
        (&"reworded".into(), &"operator".into())
    );
    assert_eq!(last["text_sha"], evidence[evidence.len() - 2]["text_sha"]);
}

#[test]
fn approve_of_an_unknown_id_exits_1() {
    let world = World::new();
    world.import(LESSONS);
    let run = world.run(&["approve", ID, "rust-nope"]);
    assert_eq!(run.code, 1);
    assert_eq!(
        run.stderr,
        format!("horch: no proposal 'rust-nope'; list them with horch rules pending (done before it: {ID})\n")
    );
    assert_eq!(run.stdout, format!("approved {ID}\n"));
}

#[test]
fn a_lesson_of_an_unknown_language_prints_an_error_and_the_others_are_written() {
    let world = World::new();
    let two = LESSONS.replace(
        "\"check\": \"none\"}]}",
        "\"check\": \"none\"}, {\"id\": \"x\", \"rule\": \"Do x.\", \"kind\": \"do\", \"why\": \"Y.\", \"bad\": \"a\", \"good\": \"b\", \"language\": \"cobol\", \"lanes\": [\"S\"], \"candidates\": [\"S-004\"], \"seen\": 1}]}",
    );
    let lessons = world.input("lessons.json", &two);
    let run = world.run(&["import-lessons", "--lessons", &lessons]);
    assert_eq!(run.code, 1, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        format!(
            "proposed {ID}\nerror cobol-x: lesson 'x': no file globs for the language 'cobol'\n"
        )
    );
}
