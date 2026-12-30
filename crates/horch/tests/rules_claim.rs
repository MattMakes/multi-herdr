use std::path::PathBuf;
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

struct Claim {
    code: i32,
    text: String,
}

fn rule(id: &str, glob: &str) -> String {
    format!(
        "---\nhorch-rule: 1\nid: {id}\nlanguage: x\npaths:\n  - \"{glob}\"\nstate: active\n---\n\n# Rule {id}.\n\nBody of {id}.\n"
    )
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

    fn state(&self) -> PathBuf {
        self.root.join("state")
    }

    fn write_rule(&self, name: &str, text: &str) {
        let store = self.root.join("home/.config/horch/rules");
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join(name), text).unwrap();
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

    fn horch(&self, worker: &str, args: &[&str]) -> Claim {
        let out = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.state())
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_WORKER_ID", worker)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        Claim {
            code: out.status.code().unwrap(),
            text: String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn ok(&self, worker: &str, args: &[&str]) -> String {
        let out = self.horch(worker, args);
        assert_eq!(out.code, 0, "{args:?}: {}", out.text);
        out.text
    }

    fn claim_task(&self, own_line: &str) -> Claim {
        self.claim_task_as("dev", own_line)
    }

    fn claim_task_as(&self, persona: &str, own_line: &str) -> Claim {
        self.ok("", &["ledger", "run", "new", "r1"]);
        let text = format!(
            "# 01: Change a\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `{persona}`\n**Kind:** quality\n**Check:** none\n{own_line}\n## Goal\n\nChange a.\n"
        );
        std::fs::write(self.project().join("tickets/a.md"), text).unwrap();
        self.ok(
            "",
            &[
                "ledger",
                "add",
                "--file",
                "tickets/a.md",
                "--primary",
                persona,
            ],
        );
        let id = self.ok("", &["ledger", "worker", "new", "--persona", persona]);
        self.horch(id.trim(), &["ledger", "claim"])
    }

    fn injected_lines(&self) -> Vec<serde_json::Value> {
        let path = self.state().join("langrules/injected.jsonl");
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}

const OWN_SRC: &str = "**Own:** `src/` (the test writes files there)\n";

fn assert_no_rules_block(claim: &Claim) {
    assert_eq!(claim.code, 0, "{}", claim.text);
    assert!(claim.text.contains("Claimed T-1"), "{}", claim.text);
    assert!(
        !claim.text.contains("== Language rules =="),
        "{}",
        claim.text
    );
}

fn ids(line: &serde_json::Value) -> &Vec<serde_json::Value> {
    line["rules"].as_array().unwrap()
}

#[test]
fn a_claim_prints_the_rules_of_the_own_paths() {
    let world = World::new();
    world.write_rule("rust-a.md", &rule("rust-a", "**/*.rs"));
    world.write_rule("python-a.md", &rule("python-a", "**/*.py"));
    let claim = world.claim_task(OWN_SRC);
    assert_eq!(claim.code, 0, "{}", claim.text);
    assert!(
        claim.text.contains("== Language rules =="),
        "{}",
        claim.text
    );
    assert!(claim.text.contains("[rust-a]"), "{}", claim.text);
    assert!(!claim.text.contains("python-a"), "{}", claim.text);
    let lines = world.injected_lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(ids(&lines[0]), &[serde_json::json!("rust-a")]);
    assert_eq!(lines[0]["task"], "T-1");
    assert_eq!(lines[0]["channel"], "prompt");
}

#[test]
fn a_claim_with_no_rule_file_prints_no_rules_block() {
    let world = World::new();
    assert_no_rules_block(&world.claim_task(OWN_SRC));
    assert!(world.injected_lines().is_empty());
}

#[test]
fn a_claim_of_a_task_with_no_own_path_prints_no_rules_block() {
    let world = World::new();
    world.write_rule("rust-a.md", &rule("rust-a", "**/*.rs"));
    assert_no_rules_block(&world.claim_task(""));
    assert!(world.injected_lines().is_empty());
}

#[test]
fn a_rule_file_that_does_not_parse_does_not_fail_the_claim() {
    let world = World::new();
    world.write_rule("rust-a.md", "---\nhorch-rule: [\n---\n# Broken\n");
    world.write_rule("config.yaml", "prompt_max_bytes: [\n");
    let claim = world.claim_task(OWN_SRC);
    assert_no_rules_block(&claim);
    assert!(
        claim
            .text
            .contains("horch ledger claim: NOTE: language rules are not delivered: "),
        "{}",
        claim.text
    );
}

#[test]
fn a_claude_claim_prints_one_line() {
    let world = World::new();
    world.write_rule("rust-a.md", &rule("rust-a", "**/*.rs"));
    world.write_rule("python-a.md", &rule("python-a", "**/*.py"));
    let claim = world.claim_task_as("rust-developer", OWN_SRC);
    assert_no_rules_block(&claim);
    assert!(
        claim.text.contains("LANGUAGE RULES: 1 rules apply to this task: rust-a. Claude loads each one from .claude/rules/horch/ when you open a matching file.\n"),
        "{}",
        claim.text
    );
    let lines = world.injected_lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(ids(&lines[0]), &[serde_json::json!("rust-a")]);
    assert_eq!(lines[0]["channel"], "native");
}

#[test]
fn a_claude_claim_with_claude_mirror_false_prints_the_text() {
    let world = World::new();
    world.write_rule("rust-a.md", &rule("rust-a", "**/*.rs"));
    world.write_rule("config.yaml", "claude_mirror: false\n");
    let claim = world.claim_task_as("rust-developer", OWN_SRC);
    assert!(
        claim.text.contains("== Language rules =="),
        "{}",
        claim.text
    );
    assert!(!claim.text.contains("LANGUAGE RULES:"), "{}", claim.text);
    assert_eq!(world.injected_lines()[0]["channel"], "prompt");
}
