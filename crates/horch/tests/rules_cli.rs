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
        list.stdout, "rust-one-job  user  rust  active  found 0  clean 0  never\n",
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

impl World {
    fn input(&self, name: &str, text: &str) -> String {
        let path = self.root.join("in").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    fn ok(&self, args: &[&str]) -> String {
        let run = self.run(args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.stderr);
        run.stdout
    }

    fn last_evidence(&self, id: &str) -> serde_json::Value {
        let show = self.ok(&["show", id, "--evidence"]);
        serde_json::from_str(show.lines().last().unwrap()).unwrap()
    }
}

fn assert_line(line: &serde_json::Value, event: &str, fields: &[(&str, &str)]) {
    assert_eq!(line["v"], 1, "{line}");
    assert_eq!(line["event"], event, "{line}");
    assert!(line["run"].is_null(), "{line}");
    assert!(line["at"].as_str().unwrap().ends_with('Z'), "{line}");
    for (key, value) in fields {
        assert_eq!(line[*key], *value, "{key} in {line}");
    }
}

#[test]
fn rules_cli_adds_lists_archives_restores_and_removes() {
    let world = World::new();
    let file = world.input("rust-one-job.md", RULE);
    assert_eq!(
        world.ok(&["add", &file]),
        "added rust-one-job (user, rust)\n"
    );
    let created = world.last_evidence("rust-one-job");
    assert_line(&created, "created", &[("from", "operator")]);
    assert_eq!(created["text_sha"].as_str().unwrap().len(), 64);
    assert_eq!(
        world.ok(&["list"]),
        "rust-one-job  user  rust  active  found 0  clean 0  never\n"
    );
    assert_eq!(
        world.ok(&["archive", "rust-one-job", "--reason", "too noisy"]),
        "archived rust-one-job\n"
    );
    let archived = world.last_evidence("rust-one-job");
    assert_line(
        &archived,
        "state",
        &[
            ("to", "archived"),
            ("by", "operator"),
            ("reason", "too noisy"),
        ],
    );
    assert_eq!(world.ok(&["match", "src/a.rs"]), "");
    assert_eq!(world.ok(&["archive", "rust-one-job"]), "already archived\n");
    assert_eq!(
        world.ok(&["restore", "rust-one-job"]),
        "restored rust-one-job\n"
    );
    let restored = world.last_evidence("rust-one-job");
    assert_line(&restored, "state", &[("to", "active"), ("by", "operator")]);
    assert_eq!(
        world.ok(&["match", "src/a.rs"]),
        "rust-one-job  user  rust\n"
    );
    assert_eq!(
        world.ok(&["remove", "rust-one-job"]),
        "removed rust-one-job\n"
    );
    assert!(!world.user_store().join("rust-one-job.md").exists());
    let evidence =
        std::fs::read_to_string(world.user_store().join("evidence/rust-one-job.jsonl")).unwrap();
    assert_eq!(evidence.lines().count(), 4);
    let removed: serde_json::Value =
        serde_json::from_str(evidence.lines().last().unwrap()).unwrap();
    assert_line(&removed, "state", &[("to", "removed"), ("by", "operator")]);
    assert_eq!(world.ok(&["list"]), "no rules\n");
}

#[test]
fn rules_add_fills_the_keys_of_a_plain_claude_rule_file() {
    let world = World::new();
    let plain = world.input(
        "rust-plain.md",
        "---\npaths:\n  - \"**/src/*.rs\"\nalwaysApply: false\n---\n\n# Keep it short.\n\nShort code reads fast.\n",
    );
    let refused = world.run(&["add", &plain]);
    assert_eq!(
        (refused.code, refused.stderr.as_str()),
        (1, "horch: give --language\n")
    );
    let bare = world.input("odd-rule.md", "---\nalwaysApply: false\n---\n\n# Odd.\n");
    let refused = world.run(&["add", &bare, "--language", "cobol"]);
    assert_eq!(
        (refused.code, refused.stderr.as_str()),
        (1, "horch: give --paths for the language 'cobol'\n")
    );
    assert!(!world.user_store().exists());
    assert_eq!(
        world.ok(&["add", &plain, "--language", "rust"]),
        "added rust-plain (user, rust)\n"
    );
    assert_eq!(
        std::fs::read_to_string(world.user_store().join("rust-plain.md")).unwrap(),
        "---\nhorch-rule: 1\nid: rust-plain\nlanguage: rust\npaths:\n- '**/src/*.rs'\nstate: active\nalwaysApply: false\n---\n\n# Keep it short.\n\nShort code reads fast.\n"
    );
    world.ok(&["add", &bare, "--language", "shell", "--id", "shell-odd"]);
    let odd = std::fs::read_to_string(world.user_store().join("shell-odd.md")).unwrap();
    assert!(
        odd.contains("id: shell-odd\nlanguage: shell\npaths:\n- '**/*.sh'\n"),
        "{odd}"
    );
    assert_eq!(world.ok(&["check"]), "rules: OK (2 rules)\n");
}

#[test]
fn rules_add_refuses_an_id_that_exists() {
    let world = World::new();
    let file = world.input("rust-one-job.md", RULE);
    world.ok(&["add", &file]);
    let before = std::fs::read_to_string(world.user_store().join("rust-one-job.md")).unwrap();
    let again = world.run(&["add", &file]);
    assert_eq!(
        (again.code, again.stderr.as_str()),
        (
            1,
            "horch: rule 'rust-one-job' exists; use horch rules edit\n"
        )
    );
    let after = std::fs::read_to_string(world.user_store().join("rust-one-job.md")).unwrap();
    assert_eq!(before, after);
    let evidence =
        std::fs::read_to_string(world.user_store().join("evidence/rust-one-job.jsonl")).unwrap();
    assert_eq!(evidence.lines().count(), 1);
}

#[test]
fn rules_edit_writes_reworded_and_keeps_the_state() {
    let world = World::new();
    world.ok(&["add", &world.input("rust-one-job.md", RULE)]);
    let created_sha = world.last_evidence("rust-one-job")["text_sha"].clone();
    world.ok(&["archive", "rust-one-job"]);
    let new_text = RULE
        .replace("state: active", "state: active\nowner: team-a")
        .replace(
            "A reader can then trust the name.",
            "A reader trusts the name.",
        );
    let file = world.input("new.md", &new_text);
    assert_eq!(
        world.ok(&["edit", "rust-one-job", "--from", &file]),
        "reworded rust-one-job\n"
    );
    let reworded = world.last_evidence("rust-one-job");
    assert_line(&reworded, "reworded", &[("by", "operator")]);
    assert_ne!(reworded["text_sha"], created_sha);
    let stored = std::fs::read_to_string(world.user_store().join("rust-one-job.md")).unwrap();
    assert!(
        stored.contains("state: archived\nkind: do\nowner: team-a\n"),
        "{stored}"
    );
    assert!(
        stored.ends_with("\nA reader trusts the name.\n"),
        "{stored}"
    );
    assert_eq!(
        world.ok(&["edit", "rust-one-job", "--from", &file]),
        "no change\n"
    );
    let evidence =
        std::fs::read_to_string(world.user_store().join("evidence/rust-one-job.jsonl")).unwrap();
    assert_eq!(evidence.lines().count(), 3);
    let unknown = world.run(&["edit", "rust-nope", "--from", &file]);
    assert_eq!(
        (unknown.code, unknown.stderr.as_str()),
        (
            1,
            "horch: no rule 'rust-nope'; list rules with horch rules list\n"
        )
    );
}

#[test]
fn rules_add_with_level_project_writes_dot_fleet_rules() {
    let world = World::new();
    git(&world.project(), &["init", "-q"]);
    let file = world.input("rust-one-job.md", RULE);
    assert_eq!(
        world.ok(&["add", &file, "--level", "project"]),
        "added rust-one-job (project, rust)\n"
    );
    let store = world.project().join(".fleet/rules");
    assert!(store.join("rust-one-job.md").is_file());
    assert!(store.join("evidence/rust-one-job.jsonl").is_file());
    assert!(!world.user_store().exists());
    assert_eq!(
        world.ok(&["list"]),
        "rust-one-job  project  rust  active  found 0  clean 0  never\n"
    );
}

const MIRROR: &str = ".claude/rules/horch";

impl World {
    fn git_project_with_a_rust_file(&self) {
        let dir = self.project();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        git(&dir, &["init", "-q"]);
        git(&dir, &["add", "src/a.rs"]);
        git(
            &dir,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "-m",
                "init",
            ],
        );
    }

    fn porcelain(&self) -> String {
        let out = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(self.project())
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    fn copy(&self, id: &str) -> PathBuf {
        self.project().join(MIRROR).join(format!("{id}.md"))
    }
}

#[test]
fn rules_sync_writes_the_mirror_and_git_status_stays_clean() {
    let world = World::new();
    world.git_project_with_a_rust_file();
    let file = world.input("rust-one-job.md", RULE);
    world.ok(&["add", &file]);
    assert_eq!(
        std::fs::read(world.copy("rust-one-job")).unwrap(),
        std::fs::read(world.user_store().join("rust-one-job.md")).unwrap()
    );
    assert_eq!(world.porcelain(), "");
    assert_eq!(world.ok(&["sync"]), "written: 0, removed: 0\n");
    assert_eq!(world.porcelain(), "");
}

#[test]
fn rules_archive_removes_the_copy_from_the_mirror() {
    let world = World::new();
    world.git_project_with_a_rust_file();
    let file = world.input("rust-one-job.md", RULE);
    world.ok(&["add", &file]);
    assert!(world.copy("rust-one-job").exists());
    world.ok(&["archive", "rust-one-job"]);
    assert!(!world.project().join(MIRROR).exists());
}

#[test]
fn rules_sync_remove_deletes_the_mirror_folder() {
    let world = World::new();
    world.git_project_with_a_rust_file();
    world.write_rule("rust-one-job.md", RULE);
    assert_eq!(world.ok(&["sync"]), "written: 1, removed: 0\n");
    std::fs::write(world.project().join(MIRROR).join("mine.md"), "# Mine.\n").unwrap();
    assert_eq!(
        world.ok(&["sync", "--remove"]),
        "written: 0, removed: 1\nkept (not from horch): mine.md\n"
    );
    std::fs::remove_file(world.project().join(MIRROR).join("mine.md")).unwrap();
    world.ok(&["sync", "--remove"]);
    assert!(!world.project().join(MIRROR).exists());
}

#[test]
fn rules_sync_with_claude_mirror_false_writes_nothing() {
    let world = World::new();
    world.git_project_with_a_rust_file();
    world.write_rule("config.yaml", "claude_mirror: false\n");
    let file = world.input("rust-one-job.md", RULE);
    world.ok(&["add", &file]);
    assert_eq!(world.ok(&["sync"]), "skipped: claude_mirror is false\n");
    assert!(!world.project().join(".claude").exists());
    assert_eq!(world.porcelain(), "");
}

#[test]
fn rules_show_and_list_name_the_last_injection() {
    let world = World::new();
    world.write_rule("rust-one-job.md", RULE);
    assert!(world
        .ok(&["show", "rust-one-job"])
        .ends_with("last injected: never\n"));
    let project = world.project().display().to_string();
    let line = |at: &str, worker: &str, channel: &str| {
        format!(
            "{{\"v\":1,\"at\":\"{at}\",\"project\":\"{project}\",\"run\":null,\"task\":null,\"worker\":\"{worker}\",\"channel\":\"{channel}\",\"rules\":[\"rust-one-job\"],\"dropped\":[]}}\n"
        )
    };
    let log = world.root.join("state/langrules/injected.jsonl");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let text =
        line("2026-12-01T00:00:00Z", "a", "prompt") + &line("2026-12-02T00:00:00Z", "b", "native");
    std::fs::write(&log, text).unwrap();
    assert!(world
        .ok(&["show", "rust-one-job"])
        .ends_with("last injected: 2026-12-02T00:00:00Z (b, native)\n"));
    assert_eq!(
        world.ok(&["list"]),
        "rust-one-job  user  rust  active  found 0  clean 0  2026-12-02T00:00:00Z\n"
    );
}
