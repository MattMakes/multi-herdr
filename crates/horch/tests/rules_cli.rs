use std::path::{Path, PathBuf};
use std::process::Command;

const RULE: &str = "---\nhorch-rule: 1\nid: rust-one-job\nlanguage: rust\npaths:\n  - \"**/*.rs\"\nstate: active\nkind: do\n---\n\n# Give each function 1 job that its name states.\n\nA reader can then trust the name.\n";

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
        for dir in ["home", "state", "data", "project"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        World { _tmp: tmp, root }
    }

    fn user_store(&self) -> PathBuf {
        self.root.join("home/.config/horch/rules")
    }

    fn project(&self) -> PathBuf {
        self.root.join("project")
    }

    fn write_rule(&self, name: &str, text: &str) {
        std::fs::create_dir_all(self.user_store()).unwrap();
        std::fs::write(self.user_store().join(name), text).unwrap();
    }

    fn run(&self, args: &[&str]) -> Run {
        let out = Command::new(env!("CARGO_BIN_EXE_horch"))
            .arg("rules")
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.project())
            .output()
            .unwrap();
        Run {
            code: out.status.code().unwrap(),
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn rules_list_prints_no_rules_for_an_empty_home() {
    let world = World::new();
    let text = world.run(&["list"]);
    assert_eq!(
        (text.code, text.stdout.as_str()),
        (0, "no rules\n"),
        "{}",
        text.stderr
    );
    let json = world.run(&["list", "--json"]);
    assert_eq!((json.code, json.stdout.as_str()), (0, "[]\n"));
}

#[test]
fn rules_list_show_and_match_read_a_user_rule() {
    let world = World::new();
    world.write_rule("rust-one-job.md", RULE);
    let list = world.run(&["list"]);
    assert_eq!(
        list.stdout, "rust-one-job  user  rust  active  found 0  clean 0\n",
        "{}",
        list.stderr
    );
    assert_eq!(
        world.run(&["list", "--level", "project"]).stdout,
        "no rules\n"
    );
    let show = world.run(&["show", "rust-one-job"]);
    assert!(show.stdout.starts_with(RULE), "{}", show.stdout);
    assert!(
        show.stdout.contains("\nstate: active (user)\n"),
        "{}",
        show.stdout
    );
    let hit = world.run(&["match", "src/a.rs", "web/b.ts"]);
    assert_eq!(
        (hit.code, hit.stdout.as_str()),
        (0, "rust-one-job  user  rust\n")
    );
    assert_eq!(world.run(&["match", "web/b.ts"]).stdout, "");
}

#[test]
fn rules_check_exits_1_and_names_a_bad_file() {
    let world = World::new();
    world.write_rule("rust-one-job.md", RULE);
    let ok = world.run(&["check"]);
    assert_eq!((ok.code, ok.stdout.as_str()), (0, "rules: OK (1 rules)\n"));
    world.write_rule(
        "rust-anchored.md",
        &RULE
            .replace("rust-one-job", "rust-anchored")
            .replace("**/*.rs", "src/*.rs"),
    );
    let bad = world.run(&["check"]);
    assert_eq!(bad.code, 1);
    assert!(
        bad.stdout
            .contains("rust-anchored.md: pattern 'src/*.rs' does not start with '**/'"),
        "{}",
        bad.stdout
    );
    assert!(!bad.stdout.contains("rust-one-job.md"), "{}", bad.stdout);
}

#[test]
fn rules_brief_prints_the_block_for_a_git_folder_with_a_matching_file() {
    let world = World::new();
    world.write_rule("rust-one-job.md", RULE);
    assert_eq!(
        world.run(&["brief"]).stdout,
        "",
        "no tracked file matches yet"
    );
    std::fs::create_dir_all(world.project().join("src")).unwrap();
    std::fs::write(world.project().join("src/a.rs"), "fn a() {}\n").unwrap();
    git(&world.project(), &["init", "-q"]);
    git(&world.project(), &["add", "src/a.rs"]);
    let brief = world.run(&["brief"]);
    assert_eq!(brief.code, 0, "{}", brief.stderr);
    assert_eq!(
        brief.stdout,
        "== Language rules ==\nThese rules are from the rule store. The project's AGENTS.md and linters win over them.\nAfter a compaction, run: horch rules brief\n\n### Give each function 1 job that its name states. [rust-one-job]\nA reader can then trust the name.\n"
    );
}

#[test]
fn rules_show_of_an_unknown_id_exits_1() {
    let world = World::new();
    let run = world.run(&["show", "rust-nope"]);
    assert_eq!(run.code, 1);
    assert_eq!(
        run.stderr,
        "horch: no rule 'rust-nope'; list rules with horch rules list\n"
    );
}
