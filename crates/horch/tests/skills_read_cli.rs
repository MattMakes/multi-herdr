use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        World { _tmp: tmp, root }
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with(args, &[])
    }

    fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let teammates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", "/oracle/project")
            .env("HORCH_TEAMMATES_DIR", teammates)
            .env("HORCH_GIT_BIN", "/nonexistent")
            .envs(envs.iter().copied())
            .output()
            .unwrap()
    }

    fn horch(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "horch {args:?} failed: {}",
            text(&out)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn repo_skill(rel: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../skills")
            .join(rel),
    )
    .unwrap()
}

#[test]
fn skl_09_read_prints_skill_md() {
    let w = World::new();
    let raw = repo_skill("tdd/SKILL.md");
    assert_eq!(w.horch(&["skills", "read", "tdd", "--raw"]), raw);
    let got = w.horch(&["skills", "read", "tdd"]);
    let map = got
        .strip_prefix(raw.as_str())
        .expect("SKILL.md comes first");
    assert!(map.starts_with("\n--- STEP MAP (tdd) ---\n"), "{map}");
    assert!(map.ends_with("--- END STEP MAP (tdd) ---\n"), "{map}");
}

#[test]
fn skl_09_read_prints_a_named_file() {
    let w = World::new();
    let got = w.horch(&[
        "skills",
        "read",
        "godot-save-load",
        "references/json-saves.md",
    ]);
    assert_eq!(got, repo_skill("godot-save-load/references/json-saves.md"));
    let got = w.horch(&[
        "skills",
        "read",
        "godot-save-load",
        "./references/json-saves.md",
    ]);
    assert_eq!(got, repo_skill("godot-save-load/references/json-saves.md"));

    let src = w.root.join("src/demo");
    std::fs::create_dir_all(src.join("references")).unwrap();
    std::fs::write(
        src.join("SKILL.md"),
        "---\nname: demo\ndescription: A local demo.\n---\nBody\n",
    )
    .unwrap();
    std::fs::write(src.join("references/notes.md"), "notes\n").unwrap();
    w.horch(&["skills", "install", src.to_str().unwrap()]);
    assert!(w.horch(&["skills", "read", "demo"]).ends_with("Body\n"));
    assert_eq!(
        w.horch(&["skills", "read", "demo", "references/notes.md"]),
        "notes\n"
    );
}

#[test]
fn skl_09_read_lists_files() {
    let w = World::new();
    let got = w.horch(&["skills", "read", "godot-save-load", "--files"]);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/godot-save-load");
    let mut want: Vec<String> = ["references", "graph"]
        .iter()
        .flat_map(|sub| {
            std::fs::read_dir(dir.join(sub))
                .unwrap()
                .map(move |e| format!("{sub}/{}", e.unwrap().file_name().to_string_lossy()))
        })
        .collect();
    want.push("SKILL.md".into());
    want.sort();
    assert_eq!(got.lines().collect::<Vec<_>>(), want);
}

#[test]
fn skl_09_read_rejects_unknown_and_dotdot() {
    let w = World::new();
    for (args, needle) in [
        (
            &["skills", "read", "no-such-skill"][..],
            "no skill 'no-such-skill'",
        ),
        (
            &["skills", "read", "tdd", "nope.md"][..],
            "has no file 'nope.md'",
        ),
        (
            &["skills", "read", "tdd", "/etc/passwd"][..],
            "not a path inside",
        ),
        (
            &["skills", "read", "tdd", "../check/SKILL.md"][..],
            "not a path inside",
        ),
        (
            &["skills", "read", "tdd", "a/../SKILL.md"][..],
            "not a path inside",
        ),
    ] {
        let out = w.run(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
        assert!(out.stdout.is_empty(), "{args:?}: {}", text(&out));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(needle),
            "{args:?}: {}",
            text(&out)
        );
    }
}

#[test]
fn read_accepts_the_horch_prefix_that_briefings_print() {
    let w = World::new();
    let want = w.horch(&["skills", "read", "handoff"]);
    assert_eq!(w.horch(&["skills", "read", "horch:handoff"]), want);
    assert_eq!(
        w.horch(&["skills", "read", "horch:godot-save-load", "--files"]),
        w.horch(&["skills", "read", "godot-save-load", "--files"])
    );
}

const DEMO_SKILL: &str = "---\nname: demo\ndescription: A local demo.\n---\nBody\n";

const DEMO_PROCEDURE: &str = "schema_version: 1
skill: demo
source_digest: DIGEST
kind: procedure
category: general
intent: Do the demo work.
triggers:
  - phrase: demo work
    when: a ticket names demo
    depth: 0
    source: {file: SKILL.md}
scenes:
  - id: prepare
    type: PREPARE
    goal: Get ready.
    steps:
      - id: read-ticket
        when: the task starts
        do: read the ticket
        check: the ticket is open
        source: {file: SKILL.md}
      - id: write-test
        when: the ticket is read
        do: write a test
        check: the test fails
        needs: [read-ticket]
        source: {file: references/notes.md}
";

const DEMO_REFERENCE: &str = "schema_version: 1
skill: demo
source_digest: DIGEST
kind: reference
category: general
intent: Facts about demo.
triggers:
  - phrase: demo facts
    when: a question names demo
    depth: 0
    source: {file: SKILL.md}
topics:
  - id: demo-basics
    title: Basics
    triggers: [demo basics]
    summary: The basics.
    source: {file: references/notes.md, section: Notes}
";

impl World {
    fn install_demo(&self, logic: Option<&str>, digest: Option<&str>) {
        let src = self.root.join("src/demo");
        std::fs::create_dir_all(src.join("references")).unwrap();
        std::fs::write(src.join("SKILL.md"), DEMO_SKILL).unwrap();
        std::fs::write(src.join("references/notes.md"), "# Notes\nnotes\n").unwrap();
        if let Some(logic) = logic {
            let actual = horch_core::skills::catalog::content_digest_dir(&src)
                .unwrap()
                .hex();
            std::fs::create_dir_all(src.join("graph")).unwrap();
            let text = logic.replace("DIGEST", digest.unwrap_or(&actual));
            std::fs::write(src.join("graph/logic.yaml"), text).unwrap();
        }
        self.horch(&["skills", "install", src.to_str().unwrap()]);
    }

    fn loads(&self) -> Vec<serde_json::Value> {
        let dir = self.root.join("state/telemetry");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for entry in entries {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("skill-loads-") {
                let text = std::fs::read_to_string(&path).unwrap();
                rows.extend(text.lines().map(|l| serde_json::from_str(l).unwrap()));
            }
        }
        rows
    }
}

fn stdout_of(o: &Output) -> String {
    assert!(o.status.success(), "{}", text(o));
    String::from_utf8(o.stdout.clone()).unwrap()
}

#[test]
fn mut_68_read_appends_the_step_map_after_skill_md() {
    let w = World::new();
    w.install_demo(Some(DEMO_PROCEDURE), None);
    let out = w.run(&["skills", "read", "demo"]);
    let got = stdout_of(&out);
    let map = got.strip_prefix(DEMO_SKILL).expect("SKILL.md comes first");
    assert!(map.starts_with("\n--- STEP MAP (demo) ---\n"), "{map}");
    for want in [
        "scene prepare (PREPARE): Get ready.",
        "  - read-ticket\n",
        "    when: the task starts\n",
        "    do: write a test\n",
        "    check: the ticket is open\n",
        "    needs: read-ticket\n",
        "Report each step: horch ledger step demo <step-id>\n",
    ] {
        assert!(map.contains(want), "{want:?} not in {map}");
    }
    assert!(out.stderr.is_empty(), "{}", text(&out));
}

#[test]
fn read_appends_the_topic_map_of_a_reference_skill() {
    let w = World::new();
    w.install_demo(Some(DEMO_REFERENCE), None);
    let got = w.horch(&["skills", "read", "demo"]);
    let map = got.strip_prefix(DEMO_SKILL).expect("SKILL.md comes first");
    assert!(map.starts_with("\n--- TOPIC MAP (demo) ---\n"), "{map}");
    assert!(map.contains("  - demo-basics: Basics\n"), "{map}");
    assert!(
        map.contains("    see: references/notes.md#Notes\n"),
        "{map}"
    );
}

#[test]
fn read_without_a_logic_graph_prints_skill_md_only() {
    let w = World::new();
    w.install_demo(None, None);
    assert_eq!(w.horch(&["skills", "read", "demo"]), DEMO_SKILL);
}

#[test]
fn mut_68_raw_and_named_file_reads_print_the_exact_bytes() {
    let w = World::new();
    w.install_demo(Some(DEMO_PROCEDURE), None);
    assert_eq!(w.horch(&["skills", "read", "demo", "--raw"]), DEMO_SKILL);
    assert_eq!(w.horch(&["skills", "read", "demo", "SKILL.md"]), DEMO_SKILL);
    assert_eq!(
        w.horch(&["skills", "read", "demo", "references/notes.md"]),
        "# Notes\nnotes\n"
    );
    let logic = w.horch(&["skills", "read", "demo", "graph/logic.yaml"]);
    assert!(
        logic.starts_with("schema_version: 1\nskill: demo\n"),
        "{logic}"
    );
    assert!(!logic.contains("STEP MAP"), "{logic}");
}

#[test]
fn raw_conflicts_with_files() {
    let w = World::new();
    let out = w.run(&["skills", "read", "tdd", "--raw", "--files"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

#[test]
fn files_lists_the_logic_graph_and_records_no_load() {
    let w = World::new();
    w.install_demo(Some(DEMO_PROCEDURE), None);
    let got = w.horch(&["skills", "read", "demo", "--files"]);
    assert_eq!(
        got.lines().collect::<Vec<_>>(),
        ["SKILL.md", "graph/logic.yaml", "references/notes.md"]
    );
    assert!(w.loads().is_empty(), "{:?}", w.loads());
}

#[test]
fn a_stale_logic_graph_warns_once_on_stderr() {
    let w = World::new();
    w.install_demo(Some(DEMO_PROCEDURE), Some("sha256:0000"));
    let out = w.run(&["skills", "read", "demo"]);
    let got = stdout_of(&out);
    assert!(got.starts_with(DEMO_SKILL), "{got}");
    assert!(got.contains("--- STEP MAP (demo) ---"), "{got}");
    assert!(!got.contains("stale"), "{got}");
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.contains("demo") && err.contains("stale"), "{err}");
}

#[test]
fn mut_68_each_read_records_one_skill_load() {
    let w = World::new();
    w.install_demo(Some(DEMO_PROCEDURE), None);
    let envs = [
        ("HORCH_NOW", "2026-12-07T10:00:00Z"),
        ("HORCH_WORKER_ID", "w-1"),
        ("HORCH_ROLE", "dev-1"),
        ("HORCH_TEAMMATE", "rust-developer"),
    ];
    stdout_of(&w.run_with(&["skills", "read", "demo"], &envs));
    stdout_of(&w.run_with(&["skills", "read", "demo", "references/notes.md"], &envs));
    let path = w.root.join("state/telemetry/skill-loads-2026-12.jsonl");
    assert!(path.is_file(), "{}", path.display());
    let rows = w.loads();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_load(&rows[0], "SKILL.md");
    assert_load(&rows[1], "references/notes.md");
}

fn assert_load(row: &serde_json::Value, file: &str) {
    assert_eq!(row["ts"], "2026-12-07T10:00:00Z", "{row}");
    assert_eq!(row["skill"], "demo", "{row}");
    assert_eq!(row["file"], file, "{row}");
    assert_eq!(row["source"], "skills_read", "{row}");
    assert_eq!(row["worker_id"], "w-1", "{row}");
    assert_eq!(row["role"], "dev-1", "{row}");
    assert_eq!(row["persona"], "rust-developer", "{row}");
    assert_eq!(row["project"], "/oracle/project", "{row}");
}

#[test]
fn a_read_that_cannot_record_still_prints_the_skill() {
    let w = World::new();
    w.install_demo(None, None);
    std::fs::create_dir_all(w.root.join("state")).unwrap();
    std::fs::write(w.root.join("state/telemetry"), "not a folder").unwrap();
    let out = w.run(&["skills", "read", "demo"]);
    assert_eq!(stdout_of(&out), DEMO_SKILL);
}
