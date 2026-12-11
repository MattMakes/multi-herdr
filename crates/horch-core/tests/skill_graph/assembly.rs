use super::*;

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
