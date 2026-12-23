use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;

use super::{text, World};

const GRAPH_LOGIC: &str = "schema_version: 1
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
";

const ALPHA_FINDING: &str = "findings:
  - code: other
    severity: low
    detail: a test finding
";

struct GraphFixture {
    world: World,
    skills: PathBuf,
    teammates: PathBuf,
}

impl GraphFixture {
    fn new() -> GraphFixture {
        let world = World::new();
        let skills = world.root.join("fixture-skills");
        let teammates = world.root.join("fixture-teammates");
        let dir = skills.join("alpha");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&teammates).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: alpha\ndescription: The alpha skill for graph tests.\n---\n# Alpha\n",
        )
        .unwrap();
        std::fs::write(
            teammates.join("worker.md"),
            "---\nname: worker\nbrief_description: A test teammate.\nagent: claude\nmodel: opus\nskills: [alpha]\n---\nbody\n",
        )
        .unwrap();
        let f = GraphFixture {
            world,
            skills,
            teammates,
        };
        f.write_logic(GRAPH_LOGIC);
        f
    }

    fn logic_path(&self) -> PathBuf {
        self.skills.join("alpha/graph/logic.yaml")
    }

    fn write_logic(&self, logic: &str) {
        let dir = self.skills.join("alpha");
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(self.logic_path(), logic.replace("DIGEST", &digest)).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut all = vec!["skills", "graph"];
        all.extend_from_slice(args);
        all.extend_from_slice(&[
            "--skills-dir",
            self.skills.to_str().unwrap(),
            "--teammates-dir",
            self.teammates.to_str().unwrap(),
        ]);
        self.world
            .command(&all, Path::new("/nonexistent"))
            .output()
            .unwrap()
    }
}

#[test]
fn skills_graph_check_passes_a_valid_fixture() {
    let f = GraphFixture::new();
    let out = f.run(&["check"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).is_empty(),
        "{}",
        text(&out)
    );
}

#[test]
fn skills_graph_check_exits_1_with_the_file_and_line() {
    let f = GraphFixture::new();
    f.write_logic(&GRAPH_LOGIC.replace("kind: procedure", "kind: procedure\ncolour: red"));
    let out = f.run(&["check"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let want = format!("{}:5:", f.logic_path().display());
    assert!(text(&out).contains(&want), "{want}: {}", text(&out));

    let json = f.run(&["check", "--json"]);
    assert_eq!(json.status.code(), Some(1), "{}", text(&json));
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["problems"][0]["line"], 5);
    assert_eq!(
        v["problems"][0]["file"],
        f.logic_path().display().to_string()
    );
}

#[test]
fn skills_graph_check_warns_on_a_stale_digest_and_exits_0() {
    let f = GraphFixture::new();
    std::fs::write(
        f.skills.join("alpha/SKILL.md"),
        "---\nname: alpha\ndescription: The alpha skill for graph tests.\n---\n# Alpha\nEdited\n",
    )
    .unwrap();
    let out = f.run(&["check"]);
    assert!(out.status.success(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("stale") && stderr.contains("alpha"),
        "{}",
        text(&out)
    );
}

#[test]
fn skills_graph_check_warns_on_an_unknown_section_and_exits_0() {
    let f = GraphFixture::new();
    f.write_logic(&GRAPH_LOGIC.replacen("section: Alpha}", "section: Nope}", 1));
    let out = f.run(&["check"]);
    assert!(out.status.success(), "{}", text(&out));
    let want = format!("warning: {}:11: ", f.logic_path().display());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&want) && stderr.contains("'Nope'"),
        "{want}: {}",
        text(&out)
    );

    let json = f.run(&["check", "--json"]);
    assert!(json.status.success(), "{}", text(&json));
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v["logic_warnings"][0]["kind"], "unknown_section");
    assert_eq!(v["logic_warnings"][0]["line"], 11);
}

#[test]
fn skills_graph_check_requires_named_and_all_graphs() {
    let f = GraphFixture::new();
    let named = f.run(&["check", "--skill", "alpha", "--skill", "nope"]);
    assert_eq!(named.status.code(), Some(1), "{}", text(&named));
    assert!(text(&named).contains("nope"), "{}", text(&named));
    let teammate = f.run(&["check", "--teammate", "worker"]);
    assert_eq!(teammate.status.code(), Some(1), "{}", text(&teammate));
    assert!(
        text(&teammate).contains("skill_links"),
        "{}",
        text(&teammate)
    );
    let all = f.run(&["check", "--require-all"]);
    assert_eq!(all.status.code(), Some(1), "{}", text(&all));
}

#[test]
fn skills_graph_gaps_prints_text_and_json() {
    let f = GraphFixture::new();
    f.write_logic(&format!("{GRAPH_LOGIC}{ALPHA_FINDING}"));
    let out = f.run(&["gaps"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        stdout.contains("other") && stdout.contains("skill:alpha origin=user"),
        "{stdout}"
    );
    assert_eq!(stdout, String::from_utf8_lossy(&f.run(&["gaps"]).stdout));

    let json = f.run(&["gaps", "--json"]);
    assert!(json.status.success(), "{}", text(&json));
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    let entry = &v["entries"][0];
    assert_eq!(entry["kind"], "other");
    assert_eq!(entry["severity"], "low");
    assert_eq!(entry["node"], "skill:alpha");
    assert_eq!(entry["origin"], "user");
}

impl GraphFixture {
    fn with_unlinked_beta() -> GraphFixture {
        let f = GraphFixture::new();
        let dir = f.skills.join("beta");
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: beta\ndescription: The beta skill for graph tests.\n---\n# Alpha\n",
        )
        .unwrap();
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        let logic = GRAPH_LOGIC
            .replace("skill: alpha", "skill: beta")
            .replace("phrase: alpha work", "phrase: brass bell")
            .replace("DIGEST", &digest);
        std::fs::write(dir.join("graph/logic.yaml"), logic).unwrap();
        f
    }
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn skills_graph_check_prints_each_findability_query_rank_and_verdict() {
    let f = GraphFixture::with_unlinked_beta();
    let out = f.run(&["check", "--skill", "alpha", "--skill", "beta"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = stdout_of(&out);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "findability skill alpha: findable [pass]",
            "  worker query \"alpha work\": alpha rank 1, pass",
            "  orchestrator query \"alpha work\": worker rank 1, pass",
            "findability skill beta: missing: no link from an offered teammate [warning]",
            "  worker query \"brass bell\": beta rank 1, pass",
        ],
        "{}",
        text(&out)
    );
    let json = f.run(&["check", "--skill", "beta", "--json"]);
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    let item = &v["findability"][0];
    assert_eq!(item["name"], "beta");
    assert_eq!(item["outcome"], "warning");
    assert_eq!(item["verdict"]["reason"], "no_link");
    assert_eq!(item["probes"][0]["rank"], 1);
}

#[test]
fn skills_graph_gaps_takes_a_skill_filter_and_shows_a_not_findable_row() {
    let f = GraphFixture::with_unlinked_beta();
    f.write_logic(&format!("{GRAPH_LOGIC}{ALPHA_FINDING}"));
    let out = f.run(&["gaps", "--skill", "beta"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = stdout_of(&out);
    let rows: Vec<&str> = stdout.lines().filter(|l| !l.ends_with("gap(s)")).collect();
    assert!(rows.iter().all(|l| l.contains(" skill:beta ")), "{stdout}");
    assert!(
        rows.iter()
            .any(|l| l.contains("not_findable") && l.contains("origin=user")),
        "{stdout}"
    );
    assert!(
        stdout.ends_with(&format!("{} gap(s)\n", rows.len())),
        "{stdout}"
    );
    let all = stdout_of(&f.run(&["gaps"]));
    assert!(all.contains(" skill:alpha "), "{all}");

    let unknown = f.run(&["gaps", "--skill", "nope"]);
    assert_eq!(unknown.status.code(), Some(1), "{}", text(&unknown));
    assert!(
        text(&unknown).contains("no skill 'nope'"),
        "{}",
        text(&unknown)
    );
}
