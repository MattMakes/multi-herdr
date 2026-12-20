use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use horch_core::roster::ProjectFacts;
use horch_core::skill_graph::graph::GraphState;
use horch_core::skill_graph::render::{
    render_step_map, render_trigger_list, TRIGGER_MAX_BYTES, TRIGGER_MAX_LINES,
};
use horch_core::skill_graph::search::load_first::{resolve_load_first_skills, LOAD_FIRST_MAX};
use horch_core::skill_graph::search::{
    tokenize, ScoreBreakdown, SearchError, SearchRequest, SearchResponse, Searcher, SkillHit,
    WordListSource,
};
use horch_core::skill_graph::validate::LogicWarningKind;
use horch_core::skill_graph::{
    assemble, build_gap_report, check, CheckReport, GapKind, Inputs, LinkClass, LinkType, Origin,
    Severity, SkillsFrom, Strength, Targets, TeammatesFrom, TelemetrySummary,
};
use horch_core::skills::catalog::content_digest_dir;

const ALPHA_LOGIC: &str = "schema_version: 1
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
skill_links:
  - type: depends_on
    target: beta
    reason: alpha needs beta
scenes:
  - id: prepare
    type: PREPARE
    goal: Get ready.
    steps:
      - id: read-ticket
        when: the task starts
        do: read the ticket
        check: the ticket is open
        source: {file: SKILL.md, section: Alpha}
      - id: write-test
        when: the ticket is read
        do: write a test
        check: the test fails
        needs: [read-ticket]
        source: {file: references/guide.md, section: Tests}
findings:
  - code: missing_verify
    severity: medium
    detail: no verify scene
    target: write-test
";

const BETA_LOGIC: &str = "schema_version: 1
skill: beta
source_digest: DIGEST
kind: reference
category: general
intent: Facts about beta.
triggers:
  - phrase: beta facts
    when: a question names beta
    depth: 1
    source: {file: references/guide.md, section: Tests}
topics:
  - id: beta-basics
    title: Basics
    triggers: [beta basics]
    summary: The basics.
    source: {file: SKILL.md, section: Alpha}
";

struct Fixture {
    _tmp: tempfile::TempDir,
    skills: PathBuf,
    teammates: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let fixture = Fixture {
            _tmp: tmp,
            skills: root.join("skills"),
            teammates: root.join("teammates"),
        };
        std::fs::create_dir_all(&fixture.skills).unwrap();
        std::fs::create_dir_all(&fixture.teammates).unwrap();
        fixture
    }

    fn standard() -> Fixture {
        let f = Fixture::new();
        f.skill("alpha", Some(ALPHA_LOGIC));
        f.skill("beta", Some(BETA_LOGIC));
        f.teammate("worker", "skills: [alpha]\navailable_skills: [beta]\n");
        f
    }

    fn skill(&self, name: &str, logic: Option<&str>) {
        let dir = self.skills.join(name);
        std::fs::create_dir_all(dir.join("references")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: The {name} skill for graph tests.\n---\n# Alpha\nBody\n"),
        )
        .unwrap();
        std::fs::write(dir.join("references/guide.md"), "# Tests\nGuide\n").unwrap();
        if let Some(logic) = logic {
            self.write_logic(name, logic);
        }
    }

    fn write_logic(&self, name: &str, logic: &str) {
        let dir = self.skills.join(name);
        let digest = content_digest_dir(&dir).unwrap().hex();
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(self.logic_path(name), logic.replace("DIGEST", &digest)).unwrap();
    }

    fn logic_path(&self, name: &str) -> PathBuf {
        self.skills.join(name).join("graph/logic.yaml")
    }

    fn teammate_path(&self, name: &str) -> PathBuf {
        self.teammates.join(format!("{name}.md"))
    }

    fn teammate(&self, name: &str, front: &str) {
        self.briefed_teammate(name, "A test teammate.", front);
    }

    fn briefed_teammate(&self, name: &str, brief: &str, front: &str) {
        self.persona_teammate(name, brief, front, "body");
    }

    fn persona_teammate(&self, name: &str, brief: &str, front: &str, persona: &str) {
        std::fs::write(
            self.teammate_path(name),
            format!("---\nname: {name}\nbrief_description: {brief}\nagent: claude\nmodel: opus\n{front}---\n{persona}\n"),
        )
        .unwrap();
    }

    fn inputs(&self) -> Inputs {
        let mut inputs = Inputs::load(
            SkillsFrom::Dir(&self.skills),
            TeammatesFrom::Dir(&self.teammates),
        )
        .unwrap();
        inputs.word_lists = WordListSource::new(
            Path::new("fixture/synonyms.yaml"),
            "schema_version: 1\nsynonyms: []\nfold_exceptions: []\n",
        );
        inputs
    }

    fn check_with(&self, targets: &Targets) -> CheckReport {
        check(&self.inputs(), targets)
    }

    fn check(&self) -> CheckReport {
        self.check_with(&Targets::default())
    }
}

fn line_of(path: &Path, needle: &str, nth: usize) -> usize {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.contains(needle))
        .nth(nth)
        .map(|(i, _)| i + 1)
        .unwrap_or_else(|| panic!("no line {nth} with {needle:?} in {}", path.display()))
}

fn assert_one_problem(report: &CheckReport, file: &Path, line: usize, words: &[&str]) {
    assert_eq!(report.problems.len(), 1, "{:#?}", report.problems);
    let p = &report.problems[0];
    assert_eq!(p.file, file, "{p:#?}");
    assert_eq!(p.line, line, "{p:#?}");
    for word in words {
        assert!(p.message.contains(word), "{word:?} not in {p:#?}");
    }
}

fn broken_alpha(from: &str, to: &str) -> (Fixture, PathBuf) {
    let f = Fixture::standard();
    assert!(ALPHA_LOGIC.contains(from), "{from:?}");
    f.write_logic("alpha", &ALPHA_LOGIC.replacen(from, to, 1));
    let path = f.logic_path("alpha");
    (f, path)
}

struct Logic<'a> {
    id: &'a str,
    intent: &'a str,
    triggers: &'a [(&'a str, &'a str, u32)],
    links: &'a [(&'a str, &'a str)],
    step_when: Option<&'a str>,
    topic: Option<&'a str>,
}

impl Logic<'_> {
    fn yaml(&self) -> String {
        let kind = if self.topic.is_some() {
            "reference"
        } else {
            "procedure"
        };
        let mut out = format!(
            "schema_version: 1\nskill: {}\nsource_digest: DIGEST\nkind: {kind}\ncategory: general\nintent: {}\ntriggers:\n",
            self.id, self.intent
        );
        for (phrase, when, depth) in self.triggers {
            out.push_str(&format!(
                "  - phrase: {phrase}\n    when: {when}\n    depth: {depth}\n    source: {{file: SKILL.md}}\n"
            ));
        }
        if !self.links.is_empty() {
            out.push_str("skill_links:\n");
            for (kind, target) in self.links {
                out.push_str(&format!(
                    "  - type: {kind}\n    target: {target}\n    reason: fixture link\n"
                ));
            }
        }
        if let Some(when) = self.step_when {
            out.push_str(&format!(
                "scenes:\n  - id: act\n    type: ACT\n    goal: Act.\n    steps:\n      - id: act-step\n        when: {when}\n        do: act\n        check: done\n        source: {{file: SKILL.md}}\n"
            ));
        }
        if let Some(topic) = self.topic {
            out.push_str(&format!(
                "topics:\n  - id: main\n    title: Main\n    triggers: [{topic}]\n    summary: The main topic.\n    source: {{file: SKILL.md}}\n"
            ));
        }
        out
    }
}

fn logic<'a>(id: &'a str, intent: &'a str) -> Logic<'a> {
    Logic {
        id,
        intent,
        triggers: &[],
        links: &[],
        step_when: None,
        topic: None,
    }
}

impl Fixture {
    fn described(&self, name: &str, description: &str, logic: Option<&Logic>) {
        let dir = self.skills.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {description}\n---\n# {name}\n"),
        )
        .unwrap();
        if let Some(logic) = logic {
            self.write_logic(name, &logic.yaml());
        }
    }

    fn corpus() -> Fixture {
        let f = Fixture::new();
        f.described(
            "code-review",
            "Review code changes for bugs and style.",
            Some(&Logic {
                triggers: &[("review a pull request", "a pull request is ready", 0)],
                ..logic("code-review", "Find defects in a diff.")
            }),
        );
        f.described(
            "security-review",
            "Review code for security problems.",
            Some(&Logic {
                triggers: &[
                    ("security audit", "code handles secrets", 0),
                    ("token leak in logs", "a log line prints a credential", 2),
                ],
                ..logic("security-review", "Find security defects.")
            }),
        );
        f.described(
            "audio-review",
            "Review game audio.",
            Some(&Logic {
                triggers: &[
                    ("sound pass", "a sound change lands", 0),
                    (
                        "loudness normalization",
                        "the mix is too quiet or too loud",
                        2,
                    ),
                ],
                step_when: Some("a clip peaks above zero dbfs"),
                ..logic("audio-review", "Check the sound of a game.")
            }),
        );
        f.described(
            "complexity-sweep",
            "Reduce function complexity.",
            Some(&Logic {
                triggers: &[("cyclomatic score", "the analyzer flags a function", 0)],
                links: &[("depends_on", "code-analysis")],
                ..logic("complexity-sweep", "Split long functions.")
            }),
        );
        f.described(
            "code-analysis",
            "Run the static analyzer and collect metrics.",
            Some(&logic("code-analysis", "Measure the code.")),
        );
        f.described(
            "godot-build",
            "Build and export an engine project.",
            Some(&Logic {
                topic: Some("export preset"),
                ..logic("godot-build", "Facts about builds.")
            }),
        );
        f.described("hotfix-a", "Ship a hotfix.", None);
        f.described(
            "hotfix-b",
            "Ship a hotfix.",
            Some(&Logic {
                links: &[("conflicts_with", "audio-review")],
                ..logic("hotfix-b", "Ship it.")
            }),
        );
        f.teammate("audio-dev", "skills: [audio-review]\n");
        f.teammate(
            "sec-dev",
            "skills: [security-review]\navailable_skills: [code-review]\n",
        );
        f.teammate(
            "godot-dev",
            "skills: [code-review]\nskills_when:\n  \"*.godot\": [godot-build]\n",
        );
        f.teammate(
            "unity-dev",
            "skills: [code-review]\nskills_when:\n  \"*.unity\": [godot-build]\n",
        );
        f.teammate(
            "sweeper",
            "skills: [complexity-sweep, code-analysis, hotfix-a, hotfix-b]\n",
        );
        f
    }

    fn searcher(&self) -> Searcher {
        Searcher::new(&self.inputs())
    }

    fn search(&self, request: &SearchRequest) -> SearchResponse {
        self.searcher().search(request).unwrap()
    }

    fn query(&self, text: &str) -> SearchResponse {
        self.search(&SearchRequest::new(text))
    }
}

fn bundled_inputs() -> &'static Inputs {
    static INPUTS: OnceLock<Inputs> = OnceLock::new();
    INPUTS.get_or_init(|| {
        let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
        let roster = horch_core::roster::Roster::builtin().unwrap();
        Inputs::load(
            SkillsFrom::Catalog(&catalog),
            TeammatesFrom::Roster(&roster),
        )
        .unwrap()
    })
}

pub(crate) fn bundled_searcher() -> &'static Searcher {
    static SEARCHER: OnceLock<Searcher> = OnceLock::new();
    SEARCHER.get_or_init(|| Searcher::new(bundled_inputs()))
}

fn ids(response: &SearchResponse) -> Vec<&str> {
    response.skills.iter().map(|h| h.id.as_str()).collect()
}

mod assembly;
mod bundled;
mod findability;
mod gaps;
mod golden;
mod load_first;
mod logic;
mod mutant_misses;
mod render;
mod search;
mod teammates;
mod validate;
mod words;
