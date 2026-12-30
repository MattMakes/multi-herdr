use super::*;
use horch_core::skill_graph::SkillGraph;
use horch_core::workflows::catalog::WorkflowCatalog;

#[test]
fn mut_50_a_stale_digest_warns_and_is_a_gap_but_no_problem() {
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
fn mut_49_each_link_source_gets_its_type_and_default_class() {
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
fn mut_49_a_link_class_in_skill_links_overrides_the_default() {
    let f = Fixture::standard();
    f.teammate("worker", "skills: [alpha]\navailable_skills: [beta]\nskill_links:\n  alpha:\n    class: informational\n    when: [always]\n  beta:\n    when: [always]\n");
    let graph = assemble(&f.inputs());
    assert_eq!(graph.links[0].class, LinkClass::Informational);
    assert_eq!(graph.links[0].link_type.strength(), Strength::Strong);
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
fn mut_70_a_user_teammate_has_the_user_origin_and_a_builtin_teammate_the_builtin_origin() {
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
fn mut_48_a_user_teammate_that_names_an_unknown_skill_gives_1_finding() {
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

fn link_types(graph: &SkillGraph, teammate: &str) -> Vec<(String, LinkType)> {
    graph
        .links_of(teammate)
        .map(|l| (l.skill.clone(), l.link_type))
        .collect()
}

fn owned(rows: &[(&str, LinkType)]) -> Vec<(String, LinkType)> {
    rows.iter().map(|(s, t)| ((*s).to_owned(), *t)).collect()
}

#[test]
fn mut_44_each_activation_policy_gives_its_link_type() {
    let f = Fixture::new();
    f.teammate(
        "planner",
        "phase: plan\nskills: [tdd]\navailable_skills: [rust-testing]\n",
    );
    let graph = assemble(&runtime_inputs(&f));
    assert_eq!(
        link_types(&graph, "planner"),
        owned(&[
            ("create-plan", LinkType::InPhase),
            ("handoff", LinkType::InPhase),
            ("pre-flight", LinkType::InPhase),
            ("rust-testing", LinkType::MayUse),
            ("tdd", LinkType::Expects),
        ])
    );
}

#[test]
fn mut_45_a_skills_when_entry_gives_a_conditional_link_with_its_glob() {
    let f = Fixture::new();
    f.skill("gamma", None);
    f.teammate("worker", "skills_when:\n  \"*.rs\": [gamma]\n");
    let graph = assemble(&f.inputs());
    let links: Vec<_> = graph.links_of("worker").collect();
    assert_eq!(links.len(), 1, "{links:#?}");
    assert_eq!(links[0].skill, "gamma");
    assert_eq!(links[0].link_type, LinkType::Conditional);
    assert_eq!(
        serde_json::to_value(&links[0].when).unwrap(),
        serde_json::json!([{"file_glob": "*.rs"}])
    );
}

#[test]
fn mut_47_a_body_ref_needs_a_body_source_and_a_skill_that_is_not_activated() {
    let f = Fixture::new();
    for name in ["alpha", "beta", "epsilon"] {
        f.skill(name, None);
    }
    f.teammate(
        "worker",
        "skills: [alpha]\nskill_links:\n  alpha:\n    when: [always]\n    body_source: persona_body\n\
         \x20 beta:\n    when: [always]\n\
         \x20 epsilon:\n    when: [always]\n    body_source: persona_body\n",
    );
    let graph = assemble(&f.inputs());
    assert_eq!(
        link_types(&graph, "worker"),
        owned(&[("alpha", LinkType::Expects), ("epsilon", LinkType::BodyRef)])
    );
}

fn logic_with_digest(f: &Fixture, name: &str, digest: impl Fn(&str) -> String) {
    f.skill(name, None);
    let hex = content_digest_dir(&f.skills.join(name)).unwrap().hex();
    std::fs::create_dir_all(f.skills.join(name).join("graph")).unwrap();
    std::fs::write(
        f.logic_path(name),
        BETA_LOGIC.replace("DIGEST", &digest(&hex)),
    )
    .unwrap();
}

#[test]
fn mut_50_the_graph_state_follows_the_digest_and_the_parse() {
    let f = Fixture::new();
    f.skill("plain", None);
    logic_with_digest(&f, "bare", str::to_owned);
    logic_with_digest(&f, "prefixed", |hex| format!("sha256:{hex}"));
    logic_with_digest(&f, "stale", |hex| "0".repeat(hex.len()));
    logic_with_digest(&f, "broken", |hex| format!("{hex}\nkind: [unclosed"));
    let graph = assemble(&f.inputs());
    for (skill, want) in [
        ("plain", GraphState::Missing),
        ("bare", GraphState::Fresh),
        ("prefixed", GraphState::Fresh),
        ("stale", GraphState::Stale),
        ("broken", GraphState::Invalid),
    ] {
        assert_eq!(graph.skills[skill].state, want, "row {skill}");
    }
}

#[test]
fn mut_70_a_user_skill_has_the_user_origin() {
    let f = Fixture::new();
    f.skill("alpha", None);
    f.teammate("worker", "skills: [alpha]\n");
    let graph = assemble(&f.inputs());
    assert_eq!(graph.skills["alpha"].origin, Origin::User);
}

fn lock_with_a_missing_store(root: &Path) {
    let lock = serde_json::json!({
        "version": 1,
        "skills": [{
            "id": "gone-skill",
            "source": "github:example/gone",
            "requested_revision": null,
            "resolved_commit": null,
            "version": "1.0.0",
            "digest": format!("sha256:{}", "0".repeat(64)),
            "installed_at": "2026-12-01T00:00:00Z"
        }]
    });
    std::fs::write(root.join("marketplace.lock"), lock.to_string()).unwrap();
}

#[test]
fn mut_70_an_installed_skill_whose_folder_is_gone_keeps_its_node() {
    let f = Fixture::new();
    lock_with_a_missing_store(&f.skills);
    let catalog = horch_core::skills::SkillCatalog::installed(&f.skills).unwrap();
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Dir(&f.teammates),
    )
    .unwrap();
    let graph = assemble(&inputs);
    let node = graph.skills.get("gone-skill");
    assert!(
        node.is_some(),
        "{:?}",
        graph.skills.keys().collect::<Vec<_>>()
    );
    let node = node.unwrap();
    assert_eq!(node.origin, Origin::User);
    assert_eq!(node.state, GraphState::Missing);
}

fn fixture_with_a_broken_teammate() -> Fixture {
    let f = Fixture::new();
    f.skill("alpha", None);
    f.briefed_teammate(
        "sound-engineer",
        "Mixes the sound of a game.",
        "skills: [alpha]\n",
    );
    f.briefed_teammate("mixer", "Mixes the sound of a game.", "skills: [alpha]\n");
    std::fs::write(
        f.teammate_path("sound-engineer"),
        "---\nname: sound-engineer\nskills: [alpha\n---\nbody\n",
    )
    .unwrap();
    f
}

#[test]
fn a_teammate_file_that_does_not_parse_is_a_problem_of_the_graph() {
    let f = fixture_with_a_broken_teammate();
    let graph = assemble(&f.inputs());
    let files: Vec<_> = graph.problems.iter().map(|p| p.file.clone()).collect();
    assert_eq!(files, vec![f.teammate_path("sound-engineer")]);
    let names: Vec<&str> = graph.teammates.keys().map(String::as_str).collect();
    assert_eq!(names, ["mixer"]);
}

#[test]
fn search_reports_a_teammate_that_does_not_parse_and_still_ranks_the_others() {
    let f = fixture_with_a_broken_teammate();
    let response = f.query("mixes the sound");
    let files: Vec<_> = response.problems.iter().map(|p| p.file.clone()).collect();
    assert_eq!(files, vec![f.teammate_path("sound-engineer")]);
    let names: Vec<&str> = response.teammates.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["mixer"]);
}

#[test]
fn an_origin_is_named_builtin_or_user() {
    assert_eq!(Origin::Builtin.as_str(), "builtin");
    assert_eq!(Origin::User.as_str(), "user");
}

#[test]
fn a_teammate_file_with_a_wrong_front_matter_value_is_a_problem_at_its_file_line() {
    let f = Fixture::new();
    f.skill("alpha", None);
    f.teammate("worker", "skills: [alpha]\nbudget_usd: [wrong]\n");
    let path = f.teammate_path("worker");
    let graph = assemble(&f.inputs());
    assert_eq!(graph.problems.len(), 1, "{:#?}", graph.problems);
    assert_eq!(graph.problems[0].file, path);
    assert_eq!(
        graph.problems[0].line,
        line_of(&path, "budget_usd", 0),
        "{:#?}",
        graph.problems
    );
}

#[test]
fn a_subagent_skill_in_a_skills_folder_is_refused_with_the_folder_source_named() {
    let f = Fixture::new();
    f.skill("device-interaction", None);
    let err =
        Inputs::load(SkillsFrom::Dir(&f.skills), TeammatesFrom::Dir(&f.teammates)).unwrap_err();
    let text = format!("{err:#}");
    assert!(
        text.contains("skills-dir: operator skill 'device-interaction' is a subagent skill"),
        "{text}"
    );
}

fn gaps_of(f: &Fixture, kind: GapKind) -> Vec<(String, u64, String)> {
    let inputs = f.inputs();
    let graph = assemble(&inputs);
    build_gap_report(&graph, None)
        .with_author_warnings(&graph, &inputs.catalog)
        .entries
        .into_iter()
        .filter(|g| g.kind == kind)
        .map(|g| (g.node, g.impact, g.detail))
        .collect()
}

#[test]
fn fu_a22_a_depends_on_edge_without_a_class_is_a_gap() {
    let f = Fixture::standard();
    let got = gaps_of(&f, GapKind::UnclassedEdge);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "skill:alpha");
    assert!(got[0].2.contains("'beta'"), "{got:?}");
}

#[test]
fn fu_a22_a_classed_depends_on_edge_is_no_gap() {
    let f = Fixture::standard();
    f.write_logic(
        "alpha",
        &ALPHA_LOGIC.replace(
            "    reason: alpha needs beta",
            "    class: gating\n    reason: alpha needs beta",
        ),
    );
    assert!(gaps_of(&f, GapKind::UnclassedEdge).is_empty());
}

#[test]
fn fu_a22_an_unlinked_prose_mention_is_a_gap_and_a_url_is_not() {
    let f = Fixture::standard();
    f.skill("gamma", None);
    std::fs::write(
        f.skills.join("alpha/references/guide.md"),
        "# Tests\nUse `gamma` and `beta`.\nSee https://x.io/document/7207225/gamma/ too.\n",
    )
    .unwrap();
    let got = gaps_of(&f, GapKind::UnlinkedMention);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!((got[0].0.as_str(), got[0].1), ("skill:alpha", 1));
    assert!(
        got[0].2.contains("'gamma'") && got[0].2.contains("mentioned, not linked"),
        "{got:?}"
    );
}

const WORKFLOW: &str = r#"version: 1
id: wf-alpha
title: Do the alpha work
category: general
intent: Do the alpha work in 1 phase.
triggers:
  - do the alpha work
  - run the alpha flow
toolchain: []
web: false
questions: []
phases:
  - id: "01"
    title: Do it
    category: general
    teammate: { primary: worker, fallback: helper }
    skills: [beta]
    inputs: []
    artifact: docs/a.md
    edits: artifact
    checks: [artifacts, verdict]
    goal: Do the work.
    rule: Keep it small.
    done_when: docs/a.md exists.
final_review: "01"
deliverables: [docs/a.md]
final: []
fire:
  fixture: tiny-notes
  request: Do the alpha work.
  answers: {}
"#;

const GUIDE: &str = "# Do the alpha work\n\n## When to use it\n\n## What you get\n\n\
## Before you start\n\n## The phases\n\n## Questions and gates\n\n## When it goes wrong\n\n\
## Next workflow\n";

fn workflow_logic() -> String {
    ALPHA_LOGIC.replace("skill: alpha", "skill: wf-alpha")
}

fn alpha_with_workflow(yaml: &str) -> Fixture {
    let f = Fixture::standard();
    f.skill("wf-alpha", Some(&workflow_logic()));
    f.teammate("helper", "");
    f.teammate("planner", "permission_mode: plan\n");
    let folder = workflows_dir(&f).join("wf-alpha");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(workflows_dir(&f).join("_final.yaml"), "{}\n").unwrap();
    std::fs::write(folder.join("workflow.yaml"), yaml).unwrap();
    std::fs::write(folder.join("guide.md"), GUIDE).unwrap();
    f
}

fn workflows_dir(f: &Fixture) -> PathBuf {
    f.skills.with_file_name("workflows")
}

fn check_with_workflows(f: &Fixture, targets: &Targets) -> CheckReport {
    let mut inputs = f.inputs();
    inputs.workflows = WorkflowCatalog::from_dir(&workflows_dir(f)).unwrap();
    check(&inputs, targets)
}

fn changed(from: &str, to: &str) -> String {
    assert!(WORKFLOW.contains(from), "{from:?}");
    WORKFLOW.replacen(from, to, 1)
}

fn only_skill(id: &str) -> Targets {
    Targets {
        skills: vec![id.into()],
        ..Targets::default()
    }
}

#[test]
fn fu_c07_a_valid_workflow_has_no_problem() {
    let report = check_with_workflows(&alpha_with_workflow(WORKFLOW), &Targets::default());
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
}

#[test]
fn fu_c07_a_broken_rule_is_a_problem_of_the_workflow_of_the_skill() {
    let file = Path::new("workflows/wf-alpha/workflow.yaml");
    for (from, to, words) in [
        ("skills: [beta]", "skills: [missing]", ["V3", "'missing'"]),
        ("primary: worker", "primary: ghost", ["V2", "'ghost'"]),
        (
            "primary: worker",
            "primary: planner",
            ["V7", "'planner' cannot use Write"],
        ),
        ("edits: artifact", "edits: maybe", ["V1", "maybe"]),
    ] {
        let f = alpha_with_workflow(&changed(from, to));
        for targets in [Targets::default(), only_skill("wf-alpha")] {
            let report = check_with_workflows(&f, &targets);
            assert_one_problem(&report, file, 1, &words);
        }
        let of_beta = check_with_workflows(&f, &only_skill("beta"));
        assert!(of_beta.problems.is_empty(), "{:#?}", of_beta.problems);
    }
}

#[test]
fn fu_c07_a_guide_without_a_section_is_a_problem_of_the_guide() {
    let f = alpha_with_workflow(WORKFLOW);
    let guide = workflows_dir(&f).join("wf-alpha/guide.md");
    std::fs::write(guide, GUIDE.replace("## Next workflow\n", "")).unwrap();
    let report = check_with_workflows(&f, &only_skill("wf-alpha"));
    let file = Path::new("workflows/wf-alpha/guide.md");
    assert_one_problem(&report, file, 1, &["V19", "Next workflow"]);
}

#[test]
fn fu_c07_a_skill_without_a_workflow_is_not_read_as_a_workflow() {
    let f = Fixture::standard();
    f.write_logic(
        "alpha",
        &ALPHA_LOGIC.replace("kind: procedure", "kind: workflow"),
    );
    assert!(f.check().problems.is_empty());
}

fn workflow_alpha(class: &str) -> Fixture {
    let f = alpha_with_workflow(WORKFLOW);
    f.write_logic(
        "wf-alpha",
        &workflow_logic().replace(
            "    reason: alpha needs beta",
            &format!("    class: {class}\n    reason: alpha needs beta"),
        ),
    );
    f
}

#[test]
fn fu_a23_a_workflow_gating_edge_to_its_phase_skill_is_a_problem() {
    let f = workflow_alpha("gating");
    let report = check_with_workflows(&f, &Targets::default());
    let line = line_of(&f.logic_path("wf-alpha"), "target: beta", 0);
    assert_one_problem(
        &report,
        &f.logic_path("wf-alpha"),
        line,
        &[
            "gating",
            "'beta'",
            "phase skill of workflows/wf-alpha/workflow.yaml",
        ],
    );
}

#[test]
fn fu_a23_an_informational_edge_to_a_phase_skill_is_allowed() {
    let f = workflow_alpha("informational");
    let report = check_with_workflows(&f, &Targets::default());
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
}
