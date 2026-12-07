use std::path::{Path, PathBuf};

use horch_core::skill_graph::{
    assemble, build_gap_report, check, CheckReport, GapKind, Inputs, LinkClass, LinkType, Severity,
    SkillsFrom, Strength, Targets, TeammatesFrom, TelemetrySummary,
};
use horch_core::skills::catalog::content_digest_dir;

const ALPHA_LOGIC: &str = "schema_version: 1
skill: alpha
source_digest: DIGEST
kind: procedure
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
        std::fs::write(
            self.teammate_path(name),
            format!("---\nname: {name}\nbrief_description: A test teammate.\nagent: claude\nmodel: opus\n{front}---\nbody\n"),
        )
        .unwrap();
    }

    fn inputs(&self) -> Inputs {
        Inputs::load(
            SkillsFrom::Dir(&self.skills),
            TeammatesFrom::Dir(&self.teammates),
        )
        .unwrap()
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

#[test]
fn a_valid_fixture_has_no_problem_and_no_warning() {
    let report = Fixture::standard().check();
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    assert!(report.warnings.is_empty(), "{:#?}", report.warnings);
}

#[test]
fn an_unknown_key_is_refused_at_its_line() {
    let (f, path) = broken_alpha(
        "intent: Do the alpha work.\n",
        "intent: Do the alpha work.\ncolour: red\n",
    );
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "colour: red", 0),
        &["colour"],
    );
}

#[test]
fn an_unsupported_schema_version_is_refused() {
    let (f, path) = broken_alpha("schema_version: 1", "schema_version: 2");
    assert_one_problem(&f.check(), &path, 1, &["schema_version", "2"]);
}

#[test]
fn a_skill_that_differs_from_the_folder_is_refused() {
    let (f, path) = broken_alpha("skill: alpha", "skill: gamma");
    assert_one_problem(&f.check(), &path, 2, &["gamma", "alpha"]);
}

#[test]
fn a_missing_step_id_is_refused_at_the_step() {
    let (f, path) = broken_alpha("      - id: write-test\n        when:", "      - when:");
    let report = f.check();
    assert_eq!(report.problems.len(), 1, "{:#?}", report.problems);
    let p = &report.problems[0];
    assert_eq!(p.file, path);
    assert!(p.message.contains("id"), "{p:#?}");
    let step = line_of(&path, "- when: the ticket is read", 0);
    assert!(
        (step..step + 6).contains(&p.line),
        "{p:#?} not near line {step}"
    );
}

#[test]
fn a_duplicate_step_id_is_refused_at_the_second_one() {
    let (f, path) = broken_alpha("id: write-test", "id: read-ticket");
    let report = f.check();
    assert!(!report.problems.is_empty());
    let p = &report.problems[0];
    assert_eq!(p.line, line_of(&path, "id: read-ticket", 1), "{p:#?}");
    assert!(
        p.message.contains("read-ticket") && p.message.contains("twice"),
        "{p:#?}"
    );
}

#[test]
fn a_step_id_that_is_not_kebab_case_is_refused() {
    let (f, path) = broken_alpha("id: write-test", "id: Write_Test");
    let report = f.check();
    let p = &report.problems[0];
    assert_eq!(p.line, line_of(&path, "id: Write_Test", 0), "{p:#?}");
    assert!(
        p.message.contains("Write_Test") && p.message.contains("kebab"),
        "{p:#?}"
    );
}

#[test]
fn an_unknown_link_target_is_refused() {
    let (f, path) = broken_alpha("target: beta", "target: nope");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "target: nope", 0),
        &["nope"],
    );
}

#[test]
fn needs_on_an_unknown_step_is_refused() {
    let (f, path) = broken_alpha("needs: [read-ticket]", "needs: [no-such-step]");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "no-such-step", 0),
        &["no-such-step"],
    );
}

#[test]
fn a_needs_cycle_is_refused_and_named() {
    let (f, path) = broken_alpha(
        "check: the ticket is open\n",
        "check: the ticket is open\n        needs: [write-test]\n",
    );
    let report = f.check();
    assert_eq!(report.problems.len(), 1, "{:#?}", report.problems);
    let p = &report.problems[0];
    assert_eq!(p.file, path);
    assert_eq!(p.line, line_of(&path, "id: read-ticket", 0), "{p:#?}");
    assert!(p.message.contains("cycle"), "{p:#?}");
    assert!(
        p.message
            .contains("read-ticket -> write-test -> read-ticket"),
        "{p:#?}"
    );
}

#[test]
fn a_dead_source_file_is_refused() {
    let (f, path) = broken_alpha("file: references/guide.md", "file: references/gone.md");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "references/gone.md", 0),
        &["references/gone.md"],
    );
}

#[test]
fn a_source_file_outside_the_skill_or_in_graph_is_refused() {
    for bad in ["../beta/SKILL.md", "graph/logic.yaml", "/etc/passwd"] {
        let (f, path) = broken_alpha("file: references/guide.md", &format!("file: {bad}"));
        assert_one_problem(&f.check(), &path, line_of(&path, bad, 0), &[bad]);
    }
}

#[test]
fn a_procedure_without_scenes_is_refused() {
    let f = Fixture::standard();
    let start = ALPHA_LOGIC.find("scenes:").unwrap();
    let end = ALPHA_LOGIC.find("findings:").unwrap();
    let logic = format!(
        "{}scenes: []\n{}",
        &ALPHA_LOGIC[..start],
        &ALPHA_LOGIC[end..]
    );
    f.write_logic("alpha", &logic);
    let path = f.logic_path("alpha");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "kind: procedure", 0),
        &["scenes"],
    );
}

#[test]
fn a_reference_without_scenes_or_topics_is_refused() {
    let f = Fixture::standard();
    let start = BETA_LOGIC.find("topics:").unwrap();
    f.write_logic("beta", &BETA_LOGIC[..start]);
    let path = f.logic_path("beta");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "kind: reference", 0),
        &["topics"],
    );
}

#[test]
fn a_teammate_link_to_an_unknown_skill_is_refused() {
    let f = Fixture::standard();
    f.teammate("worker", "skills: [alpha]\navailable_skills: [beta]\nskill_links:\n  alpha:\n    when: [always]\n  beta:\n    when: [always]\n  nope:\n    when: [always]\n    body_source: persona_body\n");
    let path = f.teammate_path("worker");
    assert_one_problem(&f.check(), &path, line_of(&path, "  nope:", 0), &["nope"]);
}

#[test]
fn a_teammate_link_with_an_empty_when_is_refused() {
    let f = Fixture::standard();
    f.teammate("worker", "skills: [alpha]\navailable_skills: [beta]\nskill_links:\n  alpha:\n    when: []\n  beta:\n    when: [always]\n");
    let path = f.teammate_path("worker");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "  alpha:", 0),
        &["alpha", "when"],
    );
}

#[test]
fn a_phantom_teammate_link_without_body_source_is_refused() {
    let f = Fixture::standard();
    f.teammate("worker", "skills: [alpha]\nskill_links:\n  alpha:\n    when: [always]\n  beta:\n    when: [always]\n");
    let path = f.teammate_path("worker");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "  beta:", 0),
        &["beta", "body_source"],
    );
}

#[test]
fn an_activated_skill_without_a_link_entry_is_refused() {
    let f = Fixture::standard();
    f.teammate(
        "worker",
        "skills: [alpha]\navailable_skills: [beta]\nskill_links:\n  alpha:\n    when: [always]\n",
    );
    let path = f.teammate_path("worker");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "skill_links:", 0),
        &["beta"],
    );
}

#[test]
fn a_named_or_required_teammate_must_link_every_activated_skill() {
    let f = Fixture::standard();
    assert!(f.check().problems.is_empty());
    let path = f.teammate_path("worker");
    let named = Targets {
        teammates: vec!["worker".into()],
        ..Targets::default()
    };
    let report = f.check_with(&named);
    assert_eq!(report.problems.len(), 2, "{:#?}", report.problems);
    assert!(report
        .problems
        .iter()
        .all(|p| p.file == path && p.line == 2));
    let all = Targets {
        require_all: true,
        ..Targets::default()
    };
    assert_eq!(f.check_with(&all).problems.len(), 2);
}

#[test]
fn a_named_skill_without_a_graph_or_unknown_is_refused() {
    let f = Fixture::standard();
    f.skill("gamma", None);
    f.teammate("other", "skills: [gamma]\n");
    assert!(f.check().problems.is_empty());
    let named = Targets {
        skills: vec!["gamma".into(), "nope".into()],
        ..Targets::default()
    };
    let report = f.check_with(&named);
    assert_eq!(report.problems.len(), 2, "{:#?}", report.problems);
    assert_eq!(report.problems[0].file, f.logic_path("gamma"));
    assert!(report.problems[1].message.contains("nope"));
    let all = Targets {
        require_all: true,
        ..Targets::default()
    };
    let report = f.check_with(&all);
    assert!(report
        .problems
        .iter()
        .any(|p| p.file == f.logic_path("gamma")));
}

#[test]
fn a_stale_digest_warns_and_is_a_gap_but_no_problem() {
    let f = Fixture::standard();
    std::fs::write(
        f.skills.join("alpha/references/guide.md"),
        "# Tests\nChanged\n",
    )
    .unwrap();
    let report = f.check();
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    assert_eq!(report.warnings.len(), 1, "{:#?}", report.warnings);
    assert_eq!(report.warnings[0].skill, "alpha");
    assert_eq!(report.warnings[0].file, f.logic_path("alpha"));
    let gaps = build_gap_report(&assemble(&f.inputs()), None);
    assert!(gaps
        .entries
        .iter()
        .any(|g| g.kind == GapKind::StaleGraph && g.node == "skill:alpha"));
}

#[test]
fn editing_only_the_logic_graph_is_not_stale() {
    let f = Fixture::standard();
    let digest = content_digest_dir(&f.skills.join("alpha")).unwrap().hex();
    let edited = ALPHA_LOGIC.replace("detail: no verify scene", "detail: still no verify scene");
    std::fs::write(f.logic_path("alpha"), edited.replace("DIGEST", &digest)).unwrap();
    let report = f.check();
    assert!(
        report.problems.is_empty() && report.warnings.is_empty(),
        "{report:#?}"
    );
}

fn assembly_fixture() -> Fixture {
    let f = Fixture::new();
    for name in ["alpha", "beta", "gamma", "delta", "epsilon"] {
        f.skill(name, None);
    }
    f.teammate(
        "worker",
        "skills: [alpha]\navailable_skills: [beta]\nskills_when:\n  \"*.rs\": [gamma]\n\
         disabled_skills: [\"horch:delta\"]\nskill_links:\n  alpha:\n    when: [always]\n\
         \x20 beta:\n    when: [always]\n  gamma:\n    when: [always]\n\
         \x20 epsilon:\n    when: [always]\n    body_source: persona_body\n",
    );
    f
}

#[test]
fn assembly_classifies_each_link_source() {
    let f = assembly_fixture();
    assert!(f.check().problems.is_empty(), "{:#?}", f.check().problems);
    let graph = assemble(&f.inputs());
    let got: Vec<(&str, LinkType, LinkClass, Strength, &str, &str)> = graph
        .links
        .iter()
        .map(|l| {
            (
                l.skill.as_str(),
                l.link_type,
                l.class,
                l.link_type.strength(),
                l.from.as_str(),
                l.to.as_str(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (
                "alpha",
                LinkType::Expects,
                LinkClass::Gating,
                Strength::Strong,
                "teammate:worker",
                "skill:alpha"
            ),
            (
                "beta",
                LinkType::MayUse,
                LinkClass::Informational,
                Strength::Weak,
                "teammate:worker",
                "skill:beta"
            ),
            (
                "delta",
                LinkType::Blocks,
                LinkClass::Gating,
                Strength::None,
                "teammate:worker",
                "skill:delta"
            ),
            (
                "epsilon",
                LinkType::BodyRef,
                LinkClass::Informational,
                Strength::Weak,
                "teammate:worker",
                "skill:epsilon"
            ),
            (
                "gamma",
                LinkType::Conditional,
                LinkClass::Gating,
                Strength::Strong,
                "teammate:worker",
                "skill:gamma"
            ),
        ]
    );
}

#[test]
fn a_link_class_in_skill_links_overrides_the_default() {
    let f = Fixture::standard();
    f.teammate("worker", "skills: [alpha]\navailable_skills: [beta]\nskill_links:\n  alpha:\n    class: informational\n    when: [always]\n  beta:\n    when: [always]\n");
    let graph = assemble(&f.inputs());
    assert_eq!(graph.links[0].class, LinkClass::Informational);
    assert_eq!(graph.links[0].link_type.strength(), Strength::Strong);
}

fn gaps_fixture() -> Fixture {
    let f = Fixture::standard();
    f.skill("orphan", None);
    for name in ["c1", "c2", "c3", "c4"] {
        f.skill(name, None);
    }
    f.teammate("busy", "skills: [c1, c2, c3, c4]\n");
    std::fs::write(
        f.skills.join("alpha/SKILL.md"),
        "---\nname: alpha\ndescription: The alpha skill for graph tests.\n---\n# Alpha\nEdited\n",
    )
    .unwrap();
    f
}

#[test]
fn the_gap_report_ranks_every_category_deterministically() {
    let f = gaps_fixture();
    let graph = assemble(&f.inputs());
    let report = build_gap_report(&graph, None);
    assert_eq!(report, build_gap_report(&assemble(&f.inputs()), None));
    let first = &report.entries[0];
    assert_eq!(
        (first.severity, first.kind, first.node.as_str()),
        (Severity::High, GapKind::UnlinkedSkill, "skill:orphan")
    );
    let ranks: Vec<_> = report
        .entries
        .iter()
        .map(|g| {
            (
                g.severity,
                std::cmp::Reverse(g.impact),
                g.kind.as_str(),
                g.node.clone(),
            )
        })
        .collect();
    let mut sorted = ranks.clone();
    sorted.sort();
    assert_eq!(ranks, sorted);
    let has = |kind: GapKind, node: &str| {
        report
            .entries
            .iter()
            .any(|g| g.kind == kind && g.node == node)
    };
    assert!(has(GapKind::StaleGraph, "skill:alpha"));
    assert!(has(GapKind::MissingGraph, "skill:c1"));
    assert!(has(GapKind::WeakOnlyCoverage, "skill:beta"));
    assert!(has(GapKind::SingleTeammate, "skill:alpha"));
    assert!(has(GapKind::OverloadedExpected, "teammate:busy"));
    let finding = report
        .entries
        .iter()
        .find(|g| g.node == "skill:alpha#write-test")
        .expect("finding entry");
    assert_eq!(
        (finding.severity, finding.kind.as_str()),
        (Severity::Medium, "missing_verify")
    );
}

#[test]
fn telemetry_loads_raise_the_impact_weight() {
    let f = gaps_fixture();
    let graph = assemble(&f.inputs());
    let telemetry = TelemetrySummary {
        skill_loads: [("c1".to_string(), 50)].into_iter().collect(),
    };
    let report = build_gap_report(&graph, Some(&telemetry));
    let missing: Vec<&str> = report
        .entries
        .iter()
        .filter(|g| g.kind == GapKind::MissingGraph)
        .map(|g| g.node.as_str())
        .collect();
    assert_eq!(missing[0], "skill:c1", "{missing:?}");
}

#[test]
fn the_bundled_catalog_and_builtin_roster_load() {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = horch_core::roster::Roster::builtin().unwrap();
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap();
    let graph = assemble(&inputs);
    assert!(graph
        .links
        .iter()
        .any(|l| l.from == "teammate:sound-engineer" && l.skill == "hark"));
    let report = check(&inputs, &Targets::default());
    let shown = report
        .problems
        .iter()
        .map(|p| format!("{}:{}: {}", p.file.display(), p.line, p.message))
        .collect::<Vec<_>>();
    assert!(report.problems.is_empty(), "{shown:#?}");
}
