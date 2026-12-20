use super::*;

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
fn mut_55_a_section_that_matches_no_heading_is_a_warning_at_its_source() {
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
fn mut_59_a_required_step_that_needs_a_conditional_step_is_a_warning() {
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
fn mut_51_an_unsupported_schema_version_is_refused() {
    let (f, path) = broken_alpha("schema_version: 1", "schema_version: 2");
    assert_one_problem(&f.check(), &path, 1, &["schema_version", "2"]);
}

#[test]
fn mut_58_a_skill_that_differs_from_the_folder_is_refused_at_its_line() {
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
fn mut_53_a_duplicate_step_id_is_refused_at_the_second_one() {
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
fn mut_53_a_step_id_that_is_not_kebab_case_is_refused() {
    let (f, path) = broken_alpha("id: write-test", "id: Write_Test");
    let report = f.check();
    assert_eq!(report.problems.len(), 1, "{:#?}", report.problems);
    let p = &report.problems[0];
    assert_eq!(p.line, line_of(&path, "id: Write_Test", 0), "{p:#?}");
    assert!(
        p.message.contains("Write_Test") && p.message.contains("kebab"),
        "{p:#?}"
    );
}

#[test]
fn mut_51_an_unknown_link_target_is_refused() {
    let (f, path) = broken_alpha("target: beta", "target: nope");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "target: nope", 0),
        &["nope"],
    );
}

#[test]
fn mut_54_needs_on_an_unknown_step_is_refused() {
    let (f, path) = broken_alpha("needs: [read-ticket]", "needs: [no-such-step]");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "no-such-step", 0),
        &["no-such-step"],
    );
}

#[test]
fn mut_54_a_needs_cycle_is_refused_and_named() {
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
fn mut_55_a_dead_source_file_is_refused() {
    let (f, path) = broken_alpha("file: references/guide.md", "file: references/gone.md");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "references/gone.md", 0),
        &["references/gone.md"],
    );
}

#[test]
fn mut_55_a_source_file_outside_the_skill_is_refused_as_outside() {
    for bad in ["../beta/SKILL.md", "/etc/passwd"] {
        let (f, path) = broken_alpha("file: references/guide.md", &format!("file: {bad}"));
        assert_one_problem(
            &f.check(),
            &path,
            line_of(&path, bad, 0),
            &[bad, "outside the skill directory"],
        );
    }
}

#[test]
fn mut_55_a_source_file_in_graph_is_refused() {
    let bad = "graph/logic.yaml";
    let (f, path) = broken_alpha("file: references/guide.md", &format!("file: {bad}"));
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, bad, 0),
        &[bad, "points into graph/"],
    );
}

#[test]
fn mut_52_a_procedure_without_scenes_is_refused() {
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
fn mut_52_a_reference_without_scenes_or_topics_is_refused() {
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
fn mut_56_a_teammate_link_to_an_unknown_skill_is_refused() {
    let f = Fixture::standard();
    f.teammate("worker", "skills: [alpha]\navailable_skills: [beta]\nskill_links:\n  alpha:\n    when: [always]\n  beta:\n    when: [always]\n  nope:\n    when: [always]\n    body_source: persona_body\n");
    let path = f.teammate_path("worker");
    assert_one_problem(&f.check(), &path, line_of(&path, "  nope:", 0), &["nope"]);
}

#[test]
fn mut_56_a_teammate_link_with_an_empty_when_is_refused() {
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
fn mut_56_a_phantom_teammate_link_without_body_source_is_refused() {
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
fn mut_56_an_activated_skill_without_a_link_entry_is_refused() {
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
fn mut_57_a_named_skill_without_a_graph_or_unknown_is_refused() {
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
fn mut_51_a_graph_with_no_entry_trigger_is_refused() {
    let f = Fixture::standard();
    let start = ALPHA_LOGIC.find("triggers:").unwrap();
    let end = ALPHA_LOGIC.find("skill_links:").unwrap();
    let logic = format!(
        "{}triggers: []\n{}",
        &ALPHA_LOGIC[..start],
        &ALPHA_LOGIC[end..]
    );
    f.write_logic("alpha", &logic);
    let path = f.logic_path("alpha");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "triggers: []", 0),
        &["triggers", "entry trigger"],
    );
}

#[test]
fn mut_52_a_scene_without_steps_is_refused_at_the_scene() {
    let (f, path) = broken_alpha(
        "findings:",
        "  - id: verify\n    type: VERIFY\n    goal: Check it.\n    steps: []\nfindings:",
    );
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "- id: verify", 0),
        &["scene 'verify'", "no steps"],
    );
}

#[test]
fn mut_57_an_unknown_named_teammate_is_refused() {
    let f = Fixture::standard();
    let named = Targets {
        teammates: vec!["nope".into()],
        ..Targets::default()
    };
    assert_one_problem(
        &f.check_with(&named),
        Path::new("teammates/nope.md"),
        1,
        &["'nope'", "roster"],
    );
}

fn fixture_with_a_broken_alpha_and_beta() -> Fixture {
    let f = Fixture::standard();
    f.write_logic(
        "alpha",
        &ALPHA_LOGIC.replacen("schema_version: 1", "schema_version: 2", 1),
    );
    f.write_logic(
        "beta",
        &BETA_LOGIC
            .replacen("schema_version: 1", "schema_version: 3", 1)
            .replacen("section: Alpha", "section: Nope", 1),
    );
    let skill_md = f.skills.join("beta/SKILL.md");
    let text = std::fs::read_to_string(&skill_md).unwrap();
    std::fs::write(&skill_md, format!("{text}More\n")).unwrap();
    f
}

#[test]
fn mut_57_a_named_target_reports_only_its_own_problems() {
    let f = fixture_with_a_broken_alpha_and_beta();
    let beta = f.logic_path("beta");
    let all = f.check();
    assert_eq!(all.problems.len(), 2, "{:#?}", all.problems);
    assert_eq!(all.warnings.len(), 1, "{:#?}", all.warnings);
    assert_eq!(all.warnings[0].file, beta);
    assert_eq!(all.logic_warnings.len(), 1, "{:#?}", all.logic_warnings);
    assert_eq!(all.logic_warnings[0].file, beta);
    let named = Targets {
        skills: vec!["alpha".into()],
        ..Targets::default()
    };
    let report = f.check_with(&named);
    let alpha = f.logic_path("alpha");
    assert_one_problem(&report, &alpha, 1, &["schema_version 2"]);
    assert!(report.warnings.is_empty(), "{:#?}", report.warnings);
    assert!(
        report.logic_warnings.is_empty(),
        "{:#?}",
        report.logic_warnings
    );
}

#[test]
fn mut_52_a_workflow_without_scenes_is_refused() {
    let f = Fixture::standard();
    let start = ALPHA_LOGIC.find("scenes:").unwrap();
    let end = ALPHA_LOGIC.find("findings:").unwrap();
    let logic = format!(
        "{}scenes: []\n{}",
        &ALPHA_LOGIC[..start],
        &ALPHA_LOGIC[end..]
    )
    .replacen("kind: procedure", "kind: workflow", 1);
    f.write_logic("alpha", &logic);
    let path = f.logic_path("alpha");
    assert_one_problem(
        &f.check(),
        &path,
        line_of(&path, "kind: workflow", 0),
        &["workflow", "scene"],
    );
}

#[test]
fn the_verdict_of_a_report_with_problems_says_how_many() {
    let f = Fixture::standard();
    let named = Targets {
        teammates: vec!["worker".into()],
        ..Targets::default()
    };
    let err = f.check_with(&named).verdict().unwrap_err();
    assert_eq!(err.to_string(), "the skill graph has 2 problem(s)");
}

#[test]
fn a_findability_outcome_prints_the_word_that_the_json_report_carries() {
    use horch_core::skill_graph::validate::FindabilityOutcome;
    for (outcome, word) in [
        (FindabilityOutcome::Pass, "pass"),
        (FindabilityOutcome::Exempt, "exempt"),
        (FindabilityOutcome::Problem, "problem"),
        (FindabilityOutcome::Warning, "warning"),
    ] {
        assert_eq!(outcome.as_str(), word);
        assert_eq!(
            serde_json::to_string(&outcome).unwrap(),
            format!("\"{word}\"")
        );
    }
}

fn alpha_without_category(origin: Origin) -> (Inputs, PathBuf) {
    let (f, path) = broken_alpha("category: general\n", "");
    let mut inputs = f.inputs();
    for source in inputs.skills.iter_mut().filter(|s| s.id == "alpha") {
        source.origin = origin;
    }
    (inputs, path)
}

#[test]
fn a_user_skill_with_no_category_reads_as_general_with_1_notice() {
    let (inputs, path) = alpha_without_category(Origin::User);
    let report = check(&inputs, &Targets::default());
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    assert_eq!(
        report.logic_warnings.len(),
        1,
        "{:#?}",
        report.logic_warnings
    );
    let w = &report.logic_warnings[0];
    assert_eq!(w.kind, LogicWarningKind::MissingCategory);
    assert_eq!(w.file, path);
    for word in ["'alpha'", "general", "category"] {
        assert!(w.message.contains(word), "{word:?} not in {w:#?}");
    }
    let graph = assemble(&inputs);
    let logic = graph.skills["alpha"].logic.as_ref().unwrap();
    assert_eq!(logic.category(), horch_core::skill_graph::Category::General);
}

#[test]
fn fu_b02_a_bundled_skill_with_an_omitted_category_fails() {
    let (inputs, path) = alpha_without_category(Origin::Builtin);
    let report = check(&inputs, &Targets::default());
    assert_one_problem(&report, &path, 1, &["'alpha'", "category", "game-design"]);
    assert!(report.verdict().is_err());
}

#[test]
fn fu_b02_an_unknown_category_of_a_user_skill_still_fails() {
    let (f, path) = broken_alpha("category: general", "category: cooking");
    let report = f.check();
    assert_eq!(report.problems.len(), 1, "{:#?}", report.problems);
    assert_eq!(report.problems[0].file, path);
    assert!(
        report.problems[0].message.contains("cooking"),
        "{:#?}",
        report.problems
    );
}
