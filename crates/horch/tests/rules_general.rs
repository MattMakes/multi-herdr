use std::path::PathBuf;
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const GENERAL_HEADING: &str = "== General rules ==";
const LANGUAGE_HEADING: &str = "== Language rules ==";

const GENERAL: &str = "---\nhorch-rule: 1\nid: all-short-names\nlanguage: all\nstate: active\n---\n\n# Name a thing for its job.\n\nA reader then trusts the name.\n";
const RUST: &str = "---\nhorch-rule: 1\nid: a-rust-rule\nlanguage: rust\npaths:\n  - \"**/*.rs\"\nstate: active\n---\n\n# Give each function 1 job.\n\nBody of the Rust rule.\n";

const LESSONS: &str = r#"{"lessons": [{"id": "plain-words", "rule": "Use plain words.",
    "kind": "do", "why": "A reader is not a lawyer.", "bad": "utilize", "good": "use",
    "language": "all", "lanes": ["S"], "candidates": [], "seen": 1}]}"#;

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

struct Out {
    code: i32,
    text: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let world = World { _tmp: tmp, root };
        std::fs::create_dir_all(world.project().join("src")).unwrap();
        std::fs::create_dir_all(world.project().join("tickets")).unwrap();
        std::fs::write(world.project().join("src/a.rs"), "fn a() {}\n").unwrap();
        world.git(&["init", "-q", "-b", "main"]);
        world.git(&["add", "src/a.rs"]);
        world.git(&["commit", "-q", "-m", "init"]);
        world
    }

    fn project(&self) -> PathBuf {
        self.root.join("proj")
    }

    fn store(&self) -> PathBuf {
        self.root.join("home/.config/horch/rules")
    }

    fn write_rule(&self, id: &str, text: &str) {
        std::fs::create_dir_all(self.store()).unwrap();
        std::fs::write(self.store().join(format!("{id}.md")), text).unwrap();
    }

    fn write_input(&self, name: &str, text: &str) -> String {
        let path = self.root.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn horch(&self, worker: &str, args: &[&str]) -> Out {
        let out = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_WORKER_ID", worker)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        Out {
            code: out.status.code().unwrap(),
            text: String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.horch("", args);
        assert_eq!(out.code, 0, "{args:?}: {}", out.text);
        out.text
    }

    fn claim_task(&self, own_line: &str) -> String {
        self.ok(&["ledger", "run", "new", "r1"]);
        let text = format!(
            "# 01: Change a\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n**Kind:** quality\n**Check:** none\n{own_line}\n## Goal\n\nChange a.\n"
        );
        std::fs::write(self.project().join("tickets/a.md"), text).unwrap();
        self.ok(&[
            "ledger",
            "add",
            "--file",
            "tickets/a.md",
            "--primary",
            "dev",
        ]);
        let id = self.ok(&["ledger", "worker", "new", "--persona", "dev"]);
        let claim = self.horch(id.trim(), &["ledger", "claim"]);
        assert_eq!(claim.code, 0, "{}", claim.text);
        claim.text
    }
}

fn position(text: &str, part: &str) -> usize {
    text.find(part)
        .unwrap_or_else(|| panic!("{part} not in {text}"))
}

#[test]
fn add_writes_a_general_rule_with_no_paths_and_list_shows_it_first() {
    let world = World::new();
    world.write_rule("a-rust-rule", RUST);
    let input = world.write_input(
        "all-short-names.md",
        "---\nkind: do\n---\n\n# Name a thing for its job.\n",
    );
    let added = world.ok(&["rules", "add", &input, "--language", "all"]);
    assert_eq!(added, "added all-short-names (user, all)\n");
    let stored = std::fs::read_to_string(world.store().join("all-short-names.md")).unwrap();
    assert!(!stored.contains("paths"), "{stored}");
    assert_eq!(world.ok(&["rules", "check"]), "rules: OK (2 rules)\n");
    assert_eq!(
        world.ok(&["rules", "list"]),
        "all-short-names  user  all  active  found 0  clean 0  never\na-rust-rule  user  rust  active  found 0  clean 0  never\n"
    );
    assert!(world
        .ok(&["rules", "show", "all-short-names"])
        .starts_with(&stored));
    assert_eq!(
        world.ok(&["rules", "match", "web/a.py"]),
        "all-short-names  user  all\n"
    );
}

#[test]
fn edit_keeps_a_general_rule_without_paths() {
    let world = World::new();
    world.write_rule("all-short-names", GENERAL);
    let input = world.write_input("new.md", &GENERAL.replace("trusts", "can trust"));
    world.ok(&["rules", "edit", "all-short-names", "--from", &input]);
    let stored = std::fs::read_to_string(world.store().join("all-short-names.md")).unwrap();
    assert!(stored.contains("can trust"), "{stored}");
    assert!(!stored.contains("paths"), "{stored}");
    assert_eq!(world.ok(&["rules", "check"]), "rules: OK (1 rules)\n");
}

#[test]
fn a_lesson_for_all_languages_imports_as_a_general_proposal() {
    let world = World::new();
    let lessons = world.write_input("lessons.json", LESSONS);
    assert_eq!(
        world.ok(&["rules", "import-lessons", "--lessons", &lessons]),
        "proposed all-plain-words\n"
    );
    let proposal =
        std::fs::read_to_string(world.store().join("proposals/all-plain-words.md")).unwrap();
    assert!(proposal.contains("language: all\n"), "{proposal}");
    assert!(!proposal.contains("paths"), "{proposal}");
}

#[test]
fn a_python_task_gets_the_general_rule_and_not_the_rust_rule() {
    let world = World::new();
    world.write_rule("all-short-names", GENERAL);
    world.write_rule("a-rust-rule", RUST);
    let claim = world.claim_task("**Own:** `web/a.py`\n");
    assert!(claim.contains(GENERAL_HEADING), "{claim}");
    assert!(claim.contains("[all-short-names]"), "{claim}");
    assert!(!claim.contains("a-rust-rule"), "{claim}");
    assert!(!claim.contains(LANGUAGE_HEADING), "{claim}");
}

#[test]
fn a_rust_task_gets_the_general_rule_first_then_the_rust_rule() {
    let world = World::new();
    world.write_rule("all-short-names", GENERAL);
    world.write_rule("a-rust-rule", RUST);
    let claim = world.claim_task("**Own:** `src/a.rs`\n");
    let general = position(&claim, "[all-short-names]");
    let heading = position(&claim, LANGUAGE_HEADING);
    let rust = position(&claim, "[a-rust-rule]");
    assert!(position(&claim, GENERAL_HEADING) < general, "{claim}");
    assert!(general < heading && heading < rust, "{claim}");
}

#[test]
fn a_task_with_no_own_path_gets_the_general_rule() {
    let world = World::new();
    world.write_rule("all-short-names", GENERAL);
    world.write_rule("a-rust-rule", RUST);
    let claim = world.claim_task("");
    assert!(claim.contains("[all-short-names]"), "{claim}");
    assert!(!claim.contains("a-rust-rule"), "{claim}");
}
