use std::path::{Path, PathBuf};

use horch_core::roster::ProjectFacts;
use horch_core::skill_graph::graph::GraphState;
use horch_core::skill_graph::render::{
    render_step_map, render_trigger_list, resolve_load_first_skills, LOAD_FIRST_MAX,
    TRIGGER_MAX_BYTES, TRIGGER_MAX_LINES,
};
use horch_core::skill_graph::search::{
    search, tokenize, SearchError, SearchRequest, SearchResponse, SkillHit,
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
        self.briefed_teammate(name, "A test teammate.", front);
    }

    fn briefed_teammate(&self, name: &str, brief: &str, front: &str) {
        std::fs::write(
            self.teammate_path(name),
            format!("---\nname: {name}\nbrief_description: {brief}\nagent: claude\nmodel: opus\n{front}---\nbody\n"),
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
    assert!(
        report.logic_warnings.is_empty(),
        "{:#?}",
        report.logic_warnings
    );
}

fn logic_warnings_of(f: &Fixture) -> Vec<(LogicWarningKind, usize, String)> {
    let report = f.check();
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    report
        .logic_warnings
        .into_iter()
        .map(|w| (w.kind, w.line, w.message))
        .collect()
}

#[test]
fn a_section_that_matches_no_heading_is_a_warning_at_its_source() {
    let (f, path) = broken_alpha(
        "do: read the ticket\n        check: the ticket is open\n        source: {file: SKILL.md, section: Alpha}",
        "do: read the ticket\n        check: the ticket is open\n        source: {file: SKILL.md, section: Nope}",
    );
    let got = logic_warnings_of(&f);
    assert_eq!(got.len(), 1, "{got:#?}");
    let (kind, line, message) = &got[0];
    assert_eq!(*kind, LogicWarningKind::UnknownSection);
    assert_eq!(*line, line_of(&path, "section: Nope", 0));
    for word in ["Nope", "SKILL.md", "read-ticket"] {
        assert!(message.contains(word), "{word:?} not in {message}");
    }
}

#[test]
fn a_section_list_warns_only_for_the_name_that_matches_no_heading() {
    let (f, _) = broken_alpha(
        "phrase: alpha work\n    when: a ticket names alpha\n    depth: 0\n    source: {file: SKILL.md, section: Alpha}",
        "phrase: alpha work\n    when: a ticket names alpha\n    depth: 0\n    source: {file: SKILL.md, section: [\"`alpha`:\", Gone]}",
    );
    let got = logic_warnings_of(&f);
    assert_eq!(got.len(), 1, "{got:#?}");
    assert_eq!(got[0].0, LogicWarningKind::UnknownSection);
    assert!(got[0].2.contains("'Gone'"), "{got:#?}");
    assert!(!got[0].2.contains("alpha`"), "{got:#?}");
}

#[test]
fn a_required_step_that_needs_a_conditional_step_is_a_warning() {
    let (f, path) = broken_alpha("when: the task starts", "when: only if the ticket is new");
    let got = logic_warnings_of(&f);
    assert_eq!(got.len(), 1, "{got:#?}");
    let (kind, line, message) = &got[0];
    assert_eq!(*kind, LogicWarningKind::NeedsConditionalStep);
    assert_eq!(*line, line_of(&path, "id: write-test", 0));
    for word in ["'write-test'", "'read-ticket'", "optional"] {
        assert!(message.contains(word), "{word:?} not in {message}");
    }
}

#[test]
fn an_optional_conditional_step_or_an_optional_dependent_is_no_warning() {
    let conditional = ALPHA_LOGIC.replacen(
        "when: the task starts",
        "when: only if the ticket is new",
        1,
    );
    let optional_need = conditional.replacen(
        "when: only if the ticket is new",
        "when: only if the ticket is new\n        optional: true",
        1,
    );
    let optional_dependent = conditional.replacen(
        "needs: [read-ticket]",
        "needs: [read-ticket]\n        optional: true",
        1,
    );
    for logic in [optional_need, optional_dependent] {
        let f = Fixture::standard();
        f.write_logic("alpha", &logic);
        assert!(logic_warnings_of(&f).is_empty(), "{logic}");
    }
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
fn at_equal_severity_and_impact_conflict_ranks_first_and_unannounced_branch_last() {
    let f = Fixture::standard();
    f.write_logic(
        "alpha",
        &ALPHA_LOGIC.replacen(
            "findings:\n",
            "findings:\n  - code: unannounced_branch\n    severity: low\n    detail: a branch\n  - code: conflict\n    severity: low\n    detail: a conflict\n",
            1,
        ),
    );
    let report = build_gap_report(&assemble(&f.inputs()), None);
    let low: Vec<&str> = report
        .entries
        .iter()
        .filter(|g| g.severity == Severity::Low && g.impact == 1)
        .map(|g| g.kind.as_str())
        .collect();
    assert_eq!(
        low,
        [
            "conflict",
            "single_teammate",
            "single_teammate",
            "weak_only_coverage",
            "unannounced_branch"
        ],
        "{report:#?}"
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

fn shown_problems(report: &CheckReport) -> Vec<String> {
    report
        .problems
        .iter()
        .map(|p| format!("{}:{}: {}", p.file.display(), p.line, p.message))
        .collect()
}

fn gap_nodes(inputs: &Inputs, kinds: &[GapKind]) -> Vec<String> {
    build_gap_report(&assemble(inputs), None)
        .entries
        .iter()
        .filter(|g| kinds.contains(&g.kind))
        .map(|g| format!("{} {}", g.kind.as_str(), g.node))
        .collect()
}

#[test]
fn skill_graph_every_bundled_skill_and_builtin_teammate_is_valid_and_fresh() {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = horch_core::roster::Roster::builtin().unwrap();
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap();
    let targets = Targets {
        require_all: true,
        ..Targets::default()
    };
    let report = check(&inputs, &targets);
    assert!(report.problems.is_empty(), "{:#?}", shown_problems(&report));
    assert!(report.warnings.is_empty(), "{:#?}", report.warnings);
    let gaps = gap_nodes(
        &inputs,
        &[
            GapKind::UnlinkedSkill,
            GapKind::MissingGraph,
            GapKind::StaleGraph,
        ],
    );
    assert!(gaps.is_empty(), "{gaps:#?}");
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
            "schema_version: 1\nskill: {}\nsource_digest: DIGEST\nkind: {kind}\nintent: {}\ntriggers:\n",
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

    fn search(&self, request: &SearchRequest) -> SearchResponse {
        search(&self.inputs(), request).unwrap()
    }

    fn query(&self, text: &str) -> SearchResponse {
        self.search(&SearchRequest::new(text))
    }
}

fn ids(response: &SearchResponse) -> Vec<&str> {
    response.skills.iter().map(|h| h.id.as_str()).collect()
}

fn hit<'a>(response: &'a SearchResponse, id: &str) -> &'a SkillHit {
    response
        .skills
        .iter()
        .find(|h| h.id == id)
        .unwrap_or_else(|| panic!("no hit {id} in {:?}", ids(response)))
}

fn in_top_3(response: &SearchResponse, id: &str) -> usize {
    let at = ids(response).iter().position(|h| *h == id);
    match at {
        Some(at) if at < 3 => at,
        _ => panic!("{id} not in the top 3 of {:?}", ids(response)),
    }
}

#[test]
fn search_tokenize_lowercases_keeps_hyphenated_ids_and_drops_stop_words() {
    assert_eq!(
        tokenize("Fix the Audio-Review, then TEST! -x- complexity-sweep"),
        ["fix", "audio-review", "test", "x", "complexity-sweep"]
    );
    assert_eq!(tokenize("audio_review: a/b"), ["audio", "review", "b"]);
    assert!(tokenize("the and of to a").is_empty());
}

#[test]
fn search_tokenize_drops_digit_only_tokens_and_common_ticket_words() {
    assert_eq!(
        tokenize("Make the 11 new tests pass 2 times via x86 within 516"),
        ["tests", "pass", "times", "x86"]
    );
}

fn text_score(hit: &SkillHit) -> f64 {
    hit.components.lexical + hit.components.specificity
}

#[test]
fn search_weights_a_cue_by_the_log_inverse_share_of_skills_that_hold_it() {
    let f = Fixture::corpus();
    let response = f.query("review");
    let rarity = (1.0_f64 + 8.0 / 3.0).ln();
    for id in ["code-review", "security-review", "audio-review"] {
        let h = hit(&response, id);
        assert!(
            (text_score(h) - h.components.lexical * rarity).abs() < 1e-9,
            "{id}: {:?}: 3 of 8 skills hold \"review\"",
            h.components
        );
    }
}

#[test]
fn search_scores_a_query_by_the_share_of_its_words_that_match() {
    let f = Fixture::corpus();
    let alone = text_score(hit(&f.query("loudness"), "audio-review"));
    let diluted = text_score(hit(&f.query("loudness xylophone quasar"), "audio-review"));
    assert!(alone > 0.0);
    assert!((diluted - alone / 3.0).abs() < 1e-9, "{alone} {diluted}");
}

#[test]
fn search_scores_a_matched_id_phrase_by_how_few_skills_hold_the_phrase() {
    let f = Fixture::corpus();
    let response = f.query("code review");
    assert_eq!(ids(&response)[0], "code-review", "{:?}", ids(&response));
    let phrase = text_score(hit(&response, "code-review"));
    let words_only = text_score(hit(&f.query("review code"), "code-review"));
    let one_holder = 3.0 * (1.0_f64 + 8.0).ln() / 2.0;
    assert!(
        (phrase - words_only - one_holder).abs() < 1e-9,
        "{phrase} {words_only}"
    );
}

#[test]
fn search_ranks_a_narrow_term_above_a_broad_one() {
    let f = Fixture::corpus();
    let response = f.query("review the loudness");
    assert_eq!(ids(&response)[0], "audio-review", "{:?}", ids(&response));
    let broad = hit(&response, "code-review");
    assert!(broad.components.specificity < 0.0, "{broad:?}");
    assert!(hit(&response, "audio-review").score > 2.0 * broad.score);
}

#[test]
fn search_finds_a_deep_branch_trigger_and_names_it() {
    let f = Fixture::corpus();
    for query in ["loudness normalization", "the mix is too quiet"] {
        let response = f.query(query);
        let at = in_top_3(&response, "audio-review");
        let reason = &response.skills[at].reason;
        assert!(
            reason.contains("loudness normalization") && reason.contains("depth 2"),
            "{query}: {reason}"
        );
    }
    let response = f.query("a token leak");
    let at = in_top_3(&response, "security-review");
    assert!(
        response.skills[at].reason.contains("token leak in logs"),
        "{}",
        response.skills[at].reason
    );
}

#[test]
fn search_matches_step_when_topic_trigger_intent_and_id() {
    let f = Fixture::corpus();
    in_top_3(&f.query("peaks above zero dbfs"), "audio-review");
    let topic = f.query("export preset");
    let at = in_top_3(&topic, "godot-build");
    assert!(
        topic.skills[at].reason.contains("export preset"),
        "{}",
        topic.skills[at].reason
    );
    in_top_3(&f.query("split long functions"), "complexity-sweep");
    in_top_3(&f.query("complexity sweep"), "complexity-sweep");
}

#[test]
fn search_surfaces_a_prerequisite_through_depends_on() {
    let f = Fixture::corpus();
    let response = f.query("cyclomatic score");
    assert_eq!(ids(&response)[0], "complexity-sweep");
    let at = in_top_3(&response, "code-analysis");
    let prereq = &response.skills[at];
    assert!(prereq.components.graph > 0.0, "{prereq:?}");
    assert!(
        prereq.reason.contains("depends_on") && prereq.reason.contains("complexity-sweep"),
        "{}",
        prereq.reason
    );
}

#[test]
fn search_penalizes_a_conflicts_with_neighbour() {
    let f = Fixture::corpus();
    let response = f.query("hotfix loudness");
    let a = hit(&response, "hotfix-a");
    let b = hit(&response, "hotfix-b");
    assert!(b.components.graph < 0.0, "{b:?}");
    assert!(a.score > b.score, "{a:?} {b:?}");
}

fn chain() -> Fixture {
    let f = Fixture::new();
    f.described(
        "hub",
        "The zebra okapi skill.",
        Some(&Logic {
            links: &[
                ("specializes", "spec"),
                ("composes_with", "comp"),
                ("similar_to", "sim"),
                ("depends_on", "prereq"),
            ],
            ..logic("hub", "Hub.")
        }),
    );
    f.described(
        "sim",
        "An okapi skill.",
        Some(&Logic {
            links: &[("similar_to", "far")],
            ..logic("sim", "Sim.")
        }),
    );
    f.described(
        "far",
        "An okapi skill.",
        Some(&Logic {
            links: &[("similar_to", "beyond")],
            ..logic("far", "Far.")
        }),
    );
    f.described(
        "child",
        "An okapi skill.",
        Some(&Logic {
            links: &[("depends_on", "hub")],
            ..logic("child", "Child.")
        }),
    );
    for id in ["spec", "comp", "prereq", "beyond", "lone"] {
        f.described(id, "An okapi skill.", None);
    }
    f.teammate(
        "all",
        "skills: [hub, sim, far, child, spec, comp, prereq, beyond, lone]\n",
    );
    f
}

fn seed_score(hit: &SkillHit) -> f64 {
    hit.score - hit.components.graph
}

#[test]
fn search_propagates_2_hops_through_each_link_type_among_text_matches() {
    let f = chain();
    let response = f.query("zebra okapi");
    assert_eq!(ids(&response)[0], "hub");
    for id in ["spec", "comp", "sim", "prereq", "child", "far"] {
        let h = hit(&response, id);
        assert!(h.components.graph > 0.0, "{id}: {h:?}");
        assert!(h.components.graph <= seed_score(h) + 1e-9, "{id}: {h:?}");
    }
    for (id, kind) in [
        ("spec", "specializes"),
        ("comp", "composes_with"),
        ("sim", "similar_to"),
    ] {
        assert!(hit(&response, id).reason.contains(kind), "{id}");
    }
    let prereq = hit(&response, "prereq").score;
    let child = hit(&response, "child").score;
    assert!(prereq > child, "prerequisite {prereq} dependent {child}");
    assert_eq!(hit(&response, "lone").components.graph, 0.0);
}

#[test]
fn search_returns_only_text_matches_and_names_a_prerequisite_in_a_free_slot() {
    let f = chain();
    let response = f.query("zebra");
    assert_eq!(ids(&response), ["hub", "prereq"]);
    let prereq = hit(&response, "prereq");
    assert!(prereq.components.graph > 0.0, "{prereq:?}");
    assert!(
        prereq.reason.contains("prerequisite") && prereq.reason.contains("hub"),
        "{}",
        prereq.reason
    );
    let mut request = SearchRequest::new("zebra");
    request.skill_limit = 1;
    assert_eq!(ids(&f.search(&request)), ["hub"]);
}

fn hub_fixture() -> Fixture {
    let f = Fixture::new();
    let spokes: Vec<String> = (0..30).map(|n| format!("spoke-{n:02}")).collect();
    let links: Vec<(&str, &str)> = spokes.iter().map(|s| ("similar_to", s.as_str())).collect();
    f.described(
        "hub",
        "The kiwi skill.",
        Some(&Logic {
            links: &links,
            ..logic("hub", "Hub.")
        }),
    );
    for spoke in &spokes {
        f.described(spoke, "The kiwi skill.", None);
    }
    f.described("solo", "The kiwi mango skill.", None);
    f
}

#[test]
fn search_caps_the_graph_term_so_text_decides_over_a_hub() {
    let f = hub_fixture();
    let response = f.query("kiwi mango");
    assert_eq!(ids(&response)[0], "solo", "{:?}", ids(&response));
    let hub = hit(&response, "hub");
    assert!(hub.components.graph > 0.0, "{hub:?}");
    assert!(hub.components.graph <= seed_score(hub) + 1e-9, "{hub:?}");
}

#[test]
fn search_persona_seeds_its_linked_skills_by_link_type() {
    let f = Fixture::corpus();
    let plain = f.query("review");
    assert!(plain.skills.iter().all(|h| h.components.persona == 0.0));
    let mut request = SearchRequest::new("review");
    request.persona = Some("sec-dev".into());
    let response = f.search(&request);
    assert_eq!(ids(&response)[0], "security-review", "{:?}", ids(&response));
    let expects = hit(&response, "security-review");
    let may_use = hit(&response, "code-review");
    assert!(
        expects.components.persona > may_use.components.persona,
        "{expects:?} {may_use:?}"
    );
    assert!(may_use.components.persona > 0.0);
    assert!(expects.reason.contains("sec-dev"), "{}", expects.reason);
    assert_eq!(hit(&response, "audio-review").components.persona, 0.0);
}

#[test]
fn search_persona_does_not_rank_the_teammates() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("loudness normalization");
    request.persona = Some("sec-dev".into());
    let response = f.search(&request);
    assert_eq!(response.teammates[0].name, "audio-dev");
    assert!(response
        .teammates
        .iter()
        .all(|t| t.components.persona == 0.0));
    assert!(response.teammates.iter().all(|t| t.name != "sec-dev"));
}

#[test]
fn search_refuses_an_unknown_persona() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("review");
    request.persona = Some("nobody".into());
    let err = search(&f.inputs(), &request).unwrap_err();
    assert!(
        matches!(&err, SearchError::UnknownPersona(name) if name == "nobody"),
        "{err:?}"
    );
}

#[test]
fn search_project_matches_file_glob_links() {
    let f = Fixture::corpus();
    let plain = f.query("build the project");
    assert_eq!(hit(&plain, "godot-build").components.project, 0.0);
    let mut request = SearchRequest::new("build the project");
    request.project = Some(ProjectFacts::from_names(["main.godot", "src"]));
    let response = f.search(&request);
    let godot = hit(&response, "godot-build");
    assert!(godot.components.project > 0.0, "{godot:?}");
    assert!(godot.reason.contains("*.godot"), "{}", godot.reason);
    assert!(godot.score > hit(&plain, "godot-build").score);
    let teammates: Vec<&str> = response.teammates.iter().map(|t| t.name.as_str()).collect();
    let at = |name: &str| teammates.iter().position(|t| *t == name).unwrap();
    assert!(at("godot-dev") < at("unity-dev"), "{teammates:?}");
}

fn wide_and_narrow() -> Fixture {
    let f = Fixture::new();
    let wide: Vec<String> = (0..12).map(|n| format!("fruit-{n:02}")).collect();
    for id in &wide {
        f.described(id, "The plum skill.", None);
    }
    f.described("strong", "The plum pear skill.", None);
    f.teammate("wide", &format!("skills: [{}]\n", wide.join(", ")));
    f.teammate("narrow", "skills: [strong]\n");
    f.briefed_teammate(
        "durian-dev",
        "Durian orchards and harvests.",
        "skills: []\n",
    );
    f
}

fn teammate_names(response: &SearchResponse) -> Vec<&str> {
    response.teammates.iter().map(|t| t.name.as_str()).collect()
}

#[test]
fn search_scores_a_teammate_by_its_3_best_linked_skills() {
    let f = wide_and_narrow();
    let response = f.query("plum pear");
    assert_eq!(
        teammate_names(&response)[0],
        "narrow",
        "{:?}",
        response.teammates
    );
    let wide = response
        .teammates
        .iter()
        .find(|t| t.name == "wide")
        .unwrap();
    assert_eq!(
        wide.reason.matches("(expects)").count(),
        3,
        "{}",
        wide.reason
    );
}

#[test]
fn search_scores_a_teammate_by_its_brief_description() {
    let f = wide_and_narrow();
    let response = f.query("durian harvests");
    assert!(response.skills.is_empty(), "{:?}", ids(&response));
    assert_eq!(teammate_names(&response), ["durian-dev"]);
    let t = &response.teammates[0];
    assert!(t.reason.contains("brief_description"), "{}", t.reason);
    assert!((t.score - t.components.total()).abs() < 1e-9, "{t:?}");
}

#[test]
fn search_ranks_teammates_by_their_linked_skills() {
    let f = Fixture::corpus();
    let response = f.query("loudness normalization");
    let top = &response.teammates[0];
    assert_eq!(top.name, "audio-dev", "{:?}", response.teammates);
    assert_eq!(top.node, "teammate:audio-dev");
    assert!(top.reason.contains("audio-review"), "{}", top.reason);
    let response = f.query("security audit");
    let sec = response
        .teammates
        .iter()
        .position(|t| t.name == "sec-dev")
        .unwrap();
    assert_eq!(sec, 0, "{:?}", response.teammates);
}

#[test]
fn search_honours_the_limits_and_returns_nothing_for_no_match() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("review");
    assert_eq!((request.skill_limit, request.teammate_limit), (10, 5));
    request.skill_limit = 2;
    request.teammate_limit = 1;
    let response = f.search(&request);
    assert_eq!(response.skills.len(), 2);
    assert_eq!(response.teammates.len(), 1);
    let none = f.query("xylophone quasar");
    assert!(none.skills.is_empty() && none.teammates.is_empty());
}

#[test]
fn search_hits_carry_node_ids_reasons_and_components_that_sum_to_the_score() {
    let f = Fixture::corpus();
    let response = f.query("complexity sweep of a function");
    assert!(response.skills.len() >= 2, "{:?}", ids(&response));
    for h in &response.skills {
        assert_eq!(h.node, format!("skill:{}", h.id));
        assert!(!h.reason.is_empty(), "{h:?}");
        let c = &h.components;
        let sum = c.lexical + c.specificity + c.graph + c.persona + c.project;
        assert!((sum - h.score).abs() < 1e-3, "{h:?}");
    }
}

#[test]
fn search_is_deterministic() {
    let mut request = SearchRequest::new("review the loudness of a hotfix build");
    request.persona = Some("godot-dev".into());
    request.project = Some(ProjectFacts::from_names(["main.godot"]));
    let response = Fixture::corpus().search(&request);
    assert!(response.skills.len() >= 3 && !response.teammates.is_empty());
    let first = serde_json::to_string(&response).unwrap();
    for _ in 0..3 {
        let again = serde_json::to_string(&Fixture::corpus().search(&request)).unwrap();
        assert_eq!(first, again);
    }
}

fn logic_of(text: &str) -> horch_core::skill_graph::schema::LogicGraph {
    serde_yaml::from_str(text).unwrap()
}

#[test]
fn render_step_map_lists_scenes_steps_and_the_report_command() {
    let map = render_step_map(&logic_of(ALPHA_LOGIC));
    let want = "--- STEP MAP (alpha) ---
procedure: Do the alpha work.
scene prepare (PREPARE): Get ready.
  - read-ticket
    when: the task starts
    do: read the ticket
    check: the ticket is open
    optional: no; skip reason: not required
    see: SKILL.md#Alpha
  - write-test
    when: the ticket is read
    do: write a test
    check: the test fails
    needs: read-ticket
    optional: no; skip reason: not required
    see: references/guide.md#Tests
Report each step: horch ledger step alpha <step-id>
Report a skip: horch ledger step alpha <step-id> --status skipped --note \"<reason>\"
--- END STEP MAP (alpha) ---
";
    assert_eq!(map, want);
}

#[test]
fn render_step_map_shows_an_optional_step_its_skip_reason_and_each_section() {
    let text = ALPHA_LOGIC.replacen(
        "needs: [read-ticket]\n        source: {file: references/guide.md, section: Tests}",
        "needs: [read-ticket]\n        optional: true\n        report_skip_reason: true\n        source: {file: references/guide.md, section: [Tests, More tests]}",
        1,
    );
    let map = render_step_map(&logic_of(&text));
    let want = "    needs: read-ticket
    optional: yes; skip reason: required
    see: references/guide.md#Tests; references/guide.md#More tests
";
    assert!(map.contains(want), "{map}");
}

#[test]
fn render_step_map_shows_the_steps_and_the_topics_of_a_reference_skill_with_steps() {
    let text = BETA_LOGIC.replacen(
        "topics:\n",
        "scenes:\n  - id: act\n    type: ACT\n    goal: Use beta.\n    steps:\n      - id: use-beta\n        when: beta is needed\n        do: use beta\n        check: beta works\n        source: {file: SKILL.md, section: Alpha}\ntopics:\n",
        1,
    );
    let map = render_step_map(&logic_of(&text));
    let want = "--- STEP MAP (beta) ---
reference: Facts about beta.
scene act (ACT): Use beta.
  - use-beta
    when: beta is needed
    do: use beta
    check: beta works
    optional: no; skip reason: not required
    see: SKILL.md#Alpha
topics:
  - beta-basics: Basics
    triggers: beta basics
    see: SKILL.md#Alpha
Report each step: horch ledger step beta <step-id>
Report a skip: horch ledger step beta <step-id> --status skipped --note \"<reason>\"
--- END STEP MAP (beta) ---
";
    assert_eq!(map, want);
}

#[test]
fn render_step_map_prints_a_topic_map_for_a_reference_skill() {
    let map = render_step_map(&logic_of(BETA_LOGIC));
    let want = "--- TOPIC MAP (beta) ---
reference: Facts about beta.
  - beta-basics: Basics
    triggers: beta basics
    see: SKILL.md#Alpha
--- END TOPIC MAP (beta) ---
";
    assert_eq!(map, want);
}

#[test]
fn render_step_map_keeps_each_field_on_one_line() {
    let text = ALPHA_LOGIC.replace(
        "do: read the ticket",
        "do: >-\n          read\n\n          the ticket",
    );
    let map = render_step_map(&logic_of(&text));
    assert!(map.contains("    do: read the ticket\n"), "{map}");
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn load_first(f: &Fixture, explicit: &[&str], title: &str, snapshot: &str) -> Vec<String> {
    resolve_load_first_skills(&names(explicit), title, snapshot, None, None, &f.inputs())
}

#[test]
fn load_first_keeps_the_explicit_skills_first_and_appends_a_confident_match() {
    let f = Fixture::corpus();
    let got = load_first(
        &f,
        &["tdd"],
        "Fix loudness normalization of the game audio",
        "The mix is too quiet or too loud.",
    );
    assert_eq!(got, names(&["tdd", "audio-review"]));
}

#[test]
fn load_first_does_not_repeat_an_explicit_skill() {
    let f = Fixture::corpus();
    let got = load_first(
        &f,
        &["audio-review", "tdd"],
        "Fix loudness normalization of the game audio",
        "The mix is too quiet or too loud.",
    );
    assert_eq!(got, names(&["audio-review", "tdd"]));
}

#[test]
fn load_first_adds_nothing_when_the_ticket_names_3_skills() {
    let f = Fixture::corpus();
    let got = load_first(
        &f,
        &["tdd", "check", "debug"],
        "Fix loudness normalization of the game audio",
        "The mix is too quiet or too loud.",
    );
    assert_eq!(got, names(&["tdd", "check", "debug"]));
}

const LADDER: [(&str, &str); 4] = [
    ("first", "amber basil cedar dahlia ember fennel"),
    ("second", "garnet hazel iris juniper"),
    ("third", "kelp lotus"),
    ("twin", "maple nutmeg olive pepper"),
];

fn ladder() -> Fixture {
    let f = Fixture::new();
    for (id, phrase) in LADDER {
        let triggers = [(phrase, "a ticket asks", 0)];
        f.described(
            id,
            "A ladder skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(id, "Do it.")
            }),
        );
    }
    for n in 0..80 {
        f.described(&format!("filler-{n:02}"), "A filler skill.", None);
    }
    f
}

#[test]
fn load_first_never_exceeds_3_skills() {
    let f = ladder();
    let title = [LADDER[0].1, LADDER[1].1, LADDER[2].1].join(" ");
    assert_eq!(
        load_first(&f, &[], &title, ""),
        names(&["first", "second", "third"])
    );
    let got = load_first(&f, &["tdd"], &title, "");
    assert_eq!(got.len(), LOAD_FIRST_MAX, "{got:?}");
    assert_eq!(got, names(&["tdd", "first", "second"]));
}

#[test]
fn load_first_names_nothing_without_a_margin_over_the_next_hit() {
    let f = ladder();
    let tied = [LADDER[1].1, LADDER[3].1].join(" ");
    assert!(load_first(&f, &[], &tied, "").is_empty());
    let leader_then_tie = [LADDER[0].1, LADDER[1].1, LADDER[3].1].join(" ");
    assert_eq!(load_first(&f, &[], &leader_then_tie, ""), names(&["first"]));
}

#[test]
fn load_first_skips_a_skill_that_the_title_names_as_its_subject() {
    let f = Fixture::corpus();
    let snapshot = "The mix is too quiet or too loud.";
    let plain = "Fix loudness normalization of the game audio";
    assert_eq!(
        load_first(&f, &[], plain, snapshot),
        names(&["audio-review"])
    );
    for title in [
        "Fix loudness normalization of the `audio-review` skill",
        "Fix loudness normalization in audio-review",
        "Fix loudness normalization of the `audio review` skill",
    ] {
        assert!(load_first(&f, &[], title, snapshot).is_empty(), "{title}");
    }
}

#[test]
fn load_first_adds_nothing_when_no_match_clears_the_threshold() {
    let f = Fixture::corpus();
    let got = load_first(&f, &["tdd"], "Rename a variable", "A tiny edit.");
    assert_eq!(got, names(&["tdd"]));
    assert!(load_first(&f, &[], "xyzzy plugh", "").is_empty());
}

#[test]
fn load_first_ignores_a_skill_the_persona_alone_ranks() {
    let f = Fixture::corpus();
    let got = resolve_load_first_skills(
        &[],
        "Rename a variable",
        "A tiny edit.",
        Some("sec-dev"),
        None,
        &f.inputs(),
    );
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn load_first_is_deterministic() {
    let f = Fixture::corpus();
    let run = || {
        load_first(
            &f,
            &[],
            "Fix loudness normalization of the game audio",
            "The mix is too quiet or too loud.",
        )
    };
    assert_eq!(run(), run());
}

fn many_skills_fixture(skills: usize, when_len: usize) -> Fixture {
    let f = Fixture::new();
    let filler = "x".repeat(when_len);
    let mut list = Vec::new();
    for n in 0..skills {
        let id = format!("skill-{n:02}");
        let whens: Vec<String> = (0..3).map(|t| format!("case {n} {t} {filler}")).collect();
        let phrases: Vec<String> = (0..3).map(|t| format!("phrase {n} {t}")).collect();
        let triggers: Vec<(&str, &str, u32)> = (0..3)
            .map(|t| (phrases[t].as_str(), whens[t].as_str(), t as u32))
            .collect();
        f.described(
            &id,
            "A skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(&id, "Do the work.")
            }),
        );
        list.push(id);
    }
    f.teammate("many", &format!("skills: [{}]\n", list.join(", ")));
    f
}

fn trigger_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("when ")).collect()
}

#[test]
fn the_trigger_list_caps_lines_and_names_the_omitted_count() {
    let f = many_skills_fixture(20, 10);
    let text = render_trigger_list(&assemble(&f.inputs()), "many");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    assert!(shown.iter().map(|l| l.len() + 1).sum::<usize>() <= TRIGGER_MAX_BYTES);
    let omitted = 60 - shown.len();
    let elision: Vec<&str> = text.lines().filter(|l| !l.starts_with("when ")).collect();
    assert_eq!(elision.len(), 1, "{text}");
    assert!(
        elision[0].contains(&format!("{omitted} more")),
        "{}",
        elision[0]
    );
    assert!(
        elision[0].contains("horch skills search \"<topic>\" --persona many"),
        "{}",
        elision[0]
    );
}

#[test]
fn the_trigger_list_caps_bytes_before_lines_for_long_conditions() {
    let f = many_skills_fixture(20, 400);
    let text = render_trigger_list(&assemble(&f.inputs()), "many");
    let shown = trigger_lines(&text);
    let bytes: usize = shown.iter().map(|l| l.len() + 1).sum();
    assert!(bytes <= TRIGGER_MAX_BYTES, "{bytes} bytes:\n{text}");
    assert!(shown.len() < TRIGGER_MAX_LINES, "{text}");
    assert!(
        text.contains(&format!("{} more", 60 - shown.len())),
        "{text}"
    );
}

#[test]
fn the_trigger_list_has_no_elision_line_when_nothing_is_omitted() {
    let f = Fixture::standard();
    let text = render_trigger_list(&assemble(&f.inputs()), "worker");
    assert_eq!(
        text,
        "when a ticket names alpha -> horch skills read alpha\nwhen a question names beta -> horch skills read beta\n"
    );
}

#[test]
fn the_trigger_list_orders_by_link_strength_then_depth_and_drops_blocked_skills() {
    let f = Fixture::new();
    f.described(
        "aaa",
        "Offered.",
        Some(&Logic {
            triggers: &[("aaa shallow", "aaa shallow case", 0)],
            ..logic("aaa", "Offered.")
        }),
    );
    f.described(
        "zzz",
        "Expected.",
        Some(&Logic {
            triggers: &[
                ("zzz shallow", "zzz shallow case", 0),
                ("zzz deep", "zzz deep case", 2),
            ],
            ..logic("zzz", "Expected.")
        }),
    );
    f.described(
        "ban",
        "Blocked.",
        Some(&Logic {
            triggers: &[("ban case", "ban case", 0)],
            ..logic("ban", "Blocked.")
        }),
    );
    f.teammate(
        "ord",
        "skills: [zzz]\navailable_skills: [aaa]\ndisabled_skills: [\"horch:ban\"]\n",
    );
    let text = render_trigger_list(&assemble(&f.inputs()), "ord");
    assert_eq!(
        text,
        "when zzz shallow case -> horch skills read zzz\nwhen zzz deep case -> horch skills read zzz\nwhen aaa shallow case -> horch skills read aaa\n"
    );
}

fn deep_first_fixture(skills: usize, per_skill: u32) -> Fixture {
    let f = Fixture::new();
    let mut list = Vec::new();
    for n in 0..skills {
        let id = format!("skill-{n:02}");
        let cases: Vec<(String, String, u32)> = (0..per_skill)
            .map(|d| (format!("p {n} {d}"), format!("depth {d} of {id}"), d))
            .collect();
        let triggers: Vec<(&str, &str, u32)> = cases
            .iter()
            .map(|(p, w, d)| (p.as_str(), w.as_str(), *d))
            .collect();
        f.described(
            &id,
            "A skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(&id, "Do the work.")
            }),
        );
        list.push(id);
    }
    f.teammate("deep", &format!("skills: [{}]\n", list.join(", ")));
    f
}

#[test]
fn the_trigger_list_shows_the_entry_trigger_of_each_gating_skill_inside_the_cap() {
    let f = deep_first_fixture(8, 3);
    let text = render_trigger_list(&assemble(&f.inputs()), "deep");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    for n in 0..8 {
        let entry = format!("when depth 0 of skill-{n:02} -> horch skills read skill-{n:02}");
        assert!(shown.contains(&entry.as_str()), "no {entry}:\n{text}");
    }
    let per_skill = |id: &str| shown.iter().filter(|l| l.ends_with(id)).count();
    assert!(
        (0..8).all(|n| per_skill(&format!("skill-{n:02}")) <= 2),
        "{text}"
    );
}

#[test]
fn the_trigger_list_of_one_skill_keeps_its_size_class_and_lists_shallow_first() {
    let f = deep_first_fixture(1, 13);
    let text = render_trigger_list(&assemble(&f.inputs()), "deep");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    assert_eq!(
        shown[0],
        "when depth 0 of skill-00 -> horch skills read skill-00"
    );
    assert!(!text.contains("depth 12 of"), "{text}");
    assert!(text.contains("1 more"), "{text}");
}

#[test]
fn the_trigger_list_lists_a_skill_trigger_once_when_a_persona_links_it_twice() {
    let f = Fixture::new();
    f.described(
        "dup",
        "Twice.",
        Some(&Logic {
            triggers: &[("dup case", "dup case", 0)],
            ..logic("dup", "Twice.")
        }),
    );
    f.teammate("twice", "skills: [dup]\nskills_when:\n  \"*.rs\": [dup]\n");
    let text = render_trigger_list(&assemble(&f.inputs()), "twice");
    assert_eq!(text, "when dup case -> horch skills read dup\n");
}

#[test]
fn the_trigger_list_is_empty_for_an_unknown_persona() {
    let f = Fixture::standard();
    assert_eq!(render_trigger_list(&assemble(&f.inputs()), "nobody"), "");
}

fn user_roster(f: &Fixture) -> horch_core::roster::Roster {
    let dir = f.teammates.to_str().unwrap();
    horch_core::roster::Roster::load_layered(None, None, Some(dir)).unwrap()
}

fn runtime_inputs(f: &Fixture) -> Inputs {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = user_roster(f);
    Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap()
}

fn unknown_skill_gaps(inputs: &Inputs, teammate: &str) -> Vec<String> {
    let node = format!("teammate:{teammate}");
    build_gap_report(&assemble(inputs), None)
        .entries
        .iter()
        .filter(|g| g.kind == GapKind::UnknownSkill && g.node == node)
        .map(|g| g.detail.clone())
        .collect()
}

#[test]
fn a_user_teammate_with_skills_and_no_skill_links_expects_its_skill() {
    let f = Fixture::new();
    f.teammate("scout", "skills: [tdd]\n");
    let graph = assemble(&runtime_inputs(&f));
    let links: Vec<LinkType> = graph.links_of("scout").map(|l| l.link_type).collect();
    assert!(links.contains(&LinkType::Expects), "{links:?}");
    assert!(graph
        .links_of("scout")
        .any(|l| l.skill == "tdd" && l.link_type == LinkType::Expects));
}

#[test]
fn a_user_teammate_has_the_user_origin_and_a_builtin_teammate_the_builtin_origin() {
    let f = Fixture::new();
    f.teammate("scout", "skills: [tdd]\n");
    let graph = assemble(&runtime_inputs(&f));
    assert_eq!(graph.teammates["scout"].origin, Origin::User);
    assert_eq!(graph.teammates["rust-developer"].origin, Origin::Builtin);
    assert_eq!(graph.skills["tdd"].origin, Origin::Builtin);
}

#[test]
fn a_skill_with_no_graph_folder_is_a_missing_node_with_description_triggers() {
    let f = Fixture::new();
    f.skill("plain", None);
    f.teammate("worker", "skills: [plain]\n");
    let inputs = f.inputs();
    let graph = assemble(&inputs);
    let node = &graph.skills["plain"];
    assert_eq!(node.state, GraphState::Missing);
    assert_eq!(
        node.triggers,
        vec!["The plain skill for graph tests.".to_owned()]
    );
    assert!(check(&inputs, &Targets::default()).problems.is_empty());
}

#[test]
fn a_user_teammate_that_names_an_unknown_skill_gives_1_finding() {
    let f = Fixture::new();
    f.teammate("scout", "skills: [tdd, no-such-skill]\n");
    let inputs = runtime_inputs(&f);
    assert_eq!(
        unknown_skill_gaps(&inputs, "scout"),
        vec![
            "teammate 'scout' names skill 'no-such-skill', which is not in the catalog".to_owned()
        ]
    );
    assert!(assemble(&inputs)
        .links_of("scout")
        .any(|l| l.skill == "tdd" && l.link_type == LinkType::Expects));
}

#[test]
fn the_same_files_read_2_times_give_equal_graphs_and_equal_bytes() {
    let f = Fixture::new();
    f.teammate(
        "zeta",
        "skills: [tdd]\navailable_skills: [rust-error-handling]\n",
    );
    f.teammate("alpha", "skills: [no-such-skill]\n");
    let first = assemble(&runtime_inputs(&f));
    let second = assemble(&runtime_inputs(&f));
    assert_eq!(first, second);
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
    let first_gaps = serde_json::to_vec(&build_gap_report(&first, None)).unwrap();
    let second_gaps = serde_json::to_vec(&build_gap_report(&second, None)).unwrap();
    assert_eq!(first_gaps, second_gaps);
}
