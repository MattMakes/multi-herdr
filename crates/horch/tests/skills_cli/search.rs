use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;

use super::{keys, text, World};

const SEARCH_SKILLS: [(&str, &str, &str); 4] = [
    (
        "audio-review",
        "Review game audio.",
        "triggers:
  - phrase: sound pass
    when: a sound change lands
    depth: 0
    source: {file: SKILL.md}
  - phrase: loudness normalization
    when: the mix is too quiet or too loud
    depth: 2
    source: {file: SKILL.md}
",
    ),
    (
        "complexity-sweep",
        "Reduce function complexity.",
        "triggers:
  - phrase: cyclomatic score
    when: the analyzer flags a function
    depth: 0
    source: {file: SKILL.md}
skill_links:
  - type: depends_on
    target: code-analysis
    reason: the sweep reads the analyzer report
",
    ),
    (
        "code-analysis",
        "Run the static analyzer and collect metrics.",
        "triggers: []
",
    ),
    (
        "code-review",
        "Review code changes for bugs and style.",
        "triggers:
  - phrase: review a pull request
    when: a pull request is ready
    depth: 0
    source: {file: SKILL.md}
",
    ),
];

const SEARCH_TEAMMATES: [(&str, &str); 3] = [
    ("audio-dev", "skills: [audio-review]\n"),
    ("sweeper", "skills: [complexity-sweep, code-analysis]\n"),
    (
        "reviewer",
        "skills: [audio-review]\navailable_skills: [code-review]\nskills_when:\n  \"*.godot\": [complexity-sweep]\n",
    ),
];

const SEARCH_BENCHMARK: [(&str, &[&str]); 4] = [
    (
        "the mix is too quiet after the last change",
        &["audio-review"],
    ),
    (
        "loudness normalization of the menu music",
        &["audio-review"],
    ),
    (
        "reduce the cyclomatic score of the parser",
        &["complexity-sweep", "code-analysis"],
    ),
    ("review a pull request for style", &["code-review"]),
];

struct SearchFixture {
    world: World,
    skills: PathBuf,
    teammates: PathBuf,
}

impl SearchFixture {
    fn new() -> SearchFixture {
        let world = World::new();
        let f = SearchFixture {
            skills: world.root.join("search-skills"),
            teammates: world.root.join("search-teammates"),
            world,
        };
        std::fs::create_dir_all(&f.teammates).unwrap();
        for (id, description, body) in SEARCH_SKILLS {
            f.write_skill(id, description, body);
        }
        for (name, front) in SEARCH_TEAMMATES {
            std::fs::write(
                f.teammates.join(format!("{name}.md")),
                format!("---\nname: {name}\nbrief_description: A search teammate.\nagent: claude\nmodel: opus\n{front}---\nbody\n"),
            )
            .unwrap();
        }
        f
    }

    fn write_skill(&self, id: &str, description: &str, body: &str) {
        let dir = self.skills.join(id);
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {id}\ndescription: {description}\n---\n# {id}\n"),
        )
        .unwrap();
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        std::fs::write(
            dir.join("graph/logic.yaml"),
            format!("schema_version: 1\nskill: {id}\nsource_digest: {digest}\nkind: procedure\ncategory: general\nintent: The {id} work.\n{body}"),
        )
        .unwrap();
    }

    fn run(&self, query: &str, args: &[&str]) -> Output {
        let mut all = vec!["skills", "search", query];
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

    fn json(&self, query: &str, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.push("--json");
        let out = self.run(query, &all);
        assert!(out.status.success(), "{}", text(&out));
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn top_ids(v: &Value, key: &str, field: &str) -> Vec<String> {
    v[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h[field].as_str().unwrap().to_owned())
        .collect()
}

fn skill_lines(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .skip_while(|l| !l.starts_with("skills ("))
        .skip(1)
        .take_while(|l| !l.starts_with("teammates ("))
        .collect()
}

fn assert_json_hits(v: &Value, query: &str, expected: &[&str]) {
    let ids = top_ids(v, "skills", "id");
    for want in expected {
        let at = ids.iter().position(|id| id == want);
        assert!(
            at.is_some_and(|at| at < 3),
            "{query}: {want} not in top 3 of {ids:?}"
        );
    }
    for hit in v["skills"].as_array().unwrap() {
        assert!(!hit["reason"].as_str().unwrap().is_empty(), "{hit}");
        assert_eq!(
            keys(&hit["components"]),
            ["graph", "lexical", "persona", "project", "specificity"]
        );
        assert_eq!(
            hit["node"],
            format!("skill:{}", hit["id"].as_str().unwrap())
        );
    }
}

fn assert_text_hits(stdout: &str, query: &str, expected: &[&str]) {
    let lines = skill_lines(stdout);
    for want in expected {
        let found = lines
            .iter()
            .take(3)
            .any(|l| l.split_whitespace().nth(1) == Some(*want));
        assert!(found, "{query}: {want} not in the top 3 of\n{stdout}");
    }
    for line in lines {
        assert!(line.split_whitespace().count() > 3, "no reason: {line}");
    }
}

#[test]
fn skills_search_ranks_the_benchmark_corpus_in_text_and_json() {
    let f = SearchFixture::new();
    for (query, expected) in SEARCH_BENCHMARK {
        let out = f.run(query, &[]);
        assert!(out.status.success(), "{}", text(&out));
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_text_hits(&stdout, query, expected);
        assert_eq!(stdout.as_bytes(), f.run(query, &[]).stdout.as_slice());
        assert_json_hits(&f.json(query, &[]), query, expected);
    }
}

#[test]
fn skills_search_names_the_deep_branch_and_the_teammate() {
    let f = SearchFixture::new();
    let v = f.json("the mix is too quiet", &[]);
    let reason = v["skills"][0]["reason"].as_str().unwrap();
    assert!(
        reason.contains("loudness normalization") && reason.contains("depth 2"),
        "{reason}"
    );
    assert_eq!(v["teammates"][0]["node"], "teammate:audio-dev");
}

#[test]
fn skills_search_takes_persona_project_and_limit() {
    let f = SearchFixture::new();
    let plain = f.json("review", &[]);
    assert_eq!(plain["skills"][0]["components"]["persona"], 0.0);
    let persona = f.json("review", &["--persona", "reviewer"]);
    let audio = &persona["skills"][0];
    assert_eq!(audio["id"], "audio-review", "{persona}");
    assert!(audio["reason"]
        .as_str()
        .unwrap()
        .contains("persona reviewer"));

    let project = f.world.root.join("game");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("main.godot"), "").unwrap();
    let v = f.json("function", &["--project", project.to_str().unwrap()]);
    let sweep = &v["skills"][0];
    assert_eq!(sweep["id"], "complexity-sweep", "{v}");
    assert!(
        sweep["components"]["project"].as_f64().unwrap() > 0.0,
        "{v}"
    );
    assert!(sweep["reason"].as_str().unwrap().contains("*.godot"));

    let limited = f.json("review", &["--limit", "1"]);
    assert_eq!(limited["skills"].as_array().unwrap().len(), 1);
}

#[test]
fn skills_search_refuses_an_unknown_persona() {
    let f = SearchFixture::new();
    let out = f.run("review", &["--persona", "nobody"]);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("nobody"), "{}", text(&out));
}

#[test]
fn skills_search_warns_on_a_teammate_file_that_does_not_parse_and_ranks_the_others() {
    let f = SearchFixture::new();
    let broken = f.teammates.join("sound-engineer.md");
    std::fs::write(
        &broken,
        "---\nname: sound-engineer\nskills: [audio-review\n---\nbody\n",
    )
    .unwrap();
    let out = f.run("the mix is too quiet", &[]);
    assert!(out.status.success(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("warning: "))
        .collect();
    assert_eq!(warnings.len(), 1, "{stderr}");
    assert!(
        warnings[0].contains(&broken.display().to_string()),
        "{stderr}"
    );
    let v = f.json("the mix is too quiet", &[]);
    assert_eq!(
        top_ids(&v, "teammates", "name"),
        ["audio-dev", "reviewer"],
        "{v}"
    );
}

#[test]
fn skills_search_reads_the_installed_catalog_and_roster_by_default() {
    let w = World::new();
    let out = w.horch(&[
        "skills",
        "search",
        "regression test before implementing",
        "--json",
    ]);
    let v: Value = serde_json::from_str(&out).unwrap();
    let ids = top_ids(&v, "skills", "id");
    assert!(ids.iter().take(3).any(|id| id == "tdd"), "{ids:?}");
    assert!(!v["teammates"].as_array().unwrap().is_empty(), "{v}");
}
