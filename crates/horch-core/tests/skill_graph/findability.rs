use super::bundled::baseline_drift;
use super::*;
use horch_core::skill_graph::search::findability::{
    Exemption, Findability, ItemKind, MissingPiece, Side, Verdict,
};
use horch_core::skill_graph::validate::{FindabilityCheck, FindabilityOutcome};

fn kettle(f: &Fixture) {
    f.described(
        "kettle",
        "Boil water.",
        Some(&Logic {
            triggers: &[("copper kettle", "a ticket names the kettle", 0)],
            step_when: Some("the ticket starts"),
            ..logic("kettle", "Boil the water.")
        }),
    );
}

fn red_lamps(f: &Fixture) {
    red_lamps_with(f, 5);
}

fn red_lamps_with(f: &Fixture, others: usize) {
    f.described(
        "shade",
        "The shade skill.",
        Some(&Logic {
            triggers: &[("red lamp", "a ticket names the lamp", 0)],
            step_when: Some("the ticket starts"),
            ..logic("shade", "Dim the room.")
        }),
    );
    for n in 1..=others {
        let id = format!("red-lamp-{n}");
        f.described(
            &id,
            "Red lamp work.",
            Some(&Logic {
                triggers: &[("red lamp", "a ticket names the lamp", 0)],
                step_when: Some("the ticket starts"),
                ..logic(&id, "Light the room.")
            }),
        );
    }
    f.teammate("shade-dev", "skills: [shade]\n");
}

fn as_builtin(mut inputs: Inputs) -> Inputs {
    for s in &mut inputs.skills {
        s.origin = Origin::Builtin;
    }
    for t in &mut inputs.teammates {
        t.origin = Origin::Builtin;
    }
    inputs
}

fn skill_targets(id: &str) -> Targets {
    Targets {
        skills: vec![id.to_owned()],
        ..Targets::default()
    }
}

fn teammate_targets(name: &str) -> Targets {
    Targets {
        teammates: vec![name.to_owned()],
        ..Targets::default()
    }
}

fn found<'r>(report: &'r CheckReport, kind: ItemKind, name: &str) -> &'r FindabilityCheck {
    report
        .findability
        .iter()
        .find(|c| c.item.kind == kind && c.item.name == name)
        .unwrap_or_else(|| panic!("no findability result for {name} in {report:#?}"))
}

fn probes(item: &Findability, side: Side) -> Vec<(&str, Option<usize>, bool)> {
    item.probes
        .iter()
        .filter(|p| p.side == side)
        .map(|p| (p.query.as_str(), p.rank, p.passed))
        .collect()
}

#[test]
fn mut_36_a_skill_whose_trigger_only_it_holds_passes() {
    let f = Fixture::new();
    kettle(&f);
    red_lamps(&f);
    f.teammate("kettle-dev", "skills: [kettle]\n");
    let report = check(&as_builtin(f.inputs()), &skill_targets("kettle"));
    let c = found(&report, ItemKind::Skill, "kettle");
    assert_eq!(c.item.verdict, Verdict::Pass, "{c:#?}");
    assert_eq!(c.outcome, FindabilityOutcome::Pass);
    assert_eq!(
        probes(&c.item, Side::Worker),
        [("copper kettle", Some(1), true)]
    );
    assert_eq!(
        probes(&c.item, Side::Orchestrator),
        [("copper kettle", Some(1), true)]
    );
    assert!(report.verdict().is_ok(), "{report:#?}");
}

#[test]
fn mut_36_a_valid_linked_skill_whose_trigger_5_others_hold_fails_with_its_query_and_rank() {
    let f = Fixture::new();
    red_lamps(&f);
    let report = check(&as_builtin(f.inputs()), &skill_targets("shade"));
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    let c = found(&report, ItemKind::Skill, "shade");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NotFindable),
        "{c:#?}"
    );
    assert_eq!(
        probes(&c.item, Side::Worker),
        [("red lamp", Some(6), false)]
    );
    assert!(report.verdict().is_err());
}

#[test]
fn a_trigger_held_by_11_other_skills_reports_the_rank_past_the_default_search_limit() {
    let f = Fixture::new();
    red_lamps_with(&f, 11);
    let report = check(&as_builtin(f.inputs()), &skill_targets("shade"));
    let c = found(&report, ItemKind::Skill, "shade");
    assert_eq!(
        probes(&c.item, Side::Worker),
        [("red lamp", Some(12), false)]
    );
}

#[test]
fn a_user_miss_gap_row_names_the_missing_piece() {
    let f = Fixture::new();
    red_lamps(&f);
    let user = check(&f.inputs(), &skill_targets("shade"));
    let gaps = build_gap_report(&assemble(&f.inputs()), None).with_not_findable(&user.findability);
    let details: Vec<&str> = gaps
        .entries
        .iter()
        .filter(|g| g.kind == GapKind::NotFindable)
        .map(|g| g.detail.as_str())
        .collect();
    assert_eq!(
        details,
        ["search does not find skill 'shade' by its own cues: not findable"]
    );
}

#[test]
fn every_probe_side_exemption_and_missing_piece_has_its_report_text() {
    let sides = [
        (Side::Worker, "worker"),
        (Side::Orchestrator, "orchestrator"),
        (Side::BriefDescription, "brief_description"),
        (Side::GatingLink, "gating_link"),
    ];
    for (side, text) in sides {
        assert_eq!(side.as_str(), text);
    }
    assert_eq!(Exemption::NotOffered.as_str(), "not offered");
    assert_eq!(Exemption::Generic.as_str(), "generic");
    let pieces = [
        (MissingPiece::NoLogicGraph, "no logic graph"),
        (MissingPiece::NoSkillLinks, "no skill_links"),
        (MissingPiece::NoLink, "no link from an offered teammate"),
        (MissingPiece::NotFindable, "not findable"),
    ];
    for (piece, text) in pieces {
        assert_eq!(piece.as_str(), text);
    }
}

#[test]
fn mut_37_a_builtin_miss_is_a_problem_and_a_user_miss_is_a_warning_with_a_gap_row() {
    let f = Fixture::new();
    red_lamps(&f);
    let builtin = check(&as_builtin(f.inputs()), &skill_targets("shade"));
    assert_eq!(
        found(&builtin, ItemKind::Skill, "shade").outcome,
        FindabilityOutcome::Problem
    );
    assert!(builtin.verdict().is_err());

    let user = check(&f.inputs(), &skill_targets("shade"));
    let c = found(&user, ItemKind::Skill, "shade");
    assert_eq!(c.outcome, FindabilityOutcome::Warning);
    assert_eq!(c.item.origin, Origin::User);
    assert!(user.verdict().is_ok(), "{user:#?}");

    let gaps = build_gap_report(&assemble(&f.inputs()), None).with_not_findable(&user.findability);
    let rows: Vec<(&str, &str, Origin)> = gaps
        .entries
        .iter()
        .filter(|g| g.kind == GapKind::NotFindable)
        .map(|g| (g.kind.as_str(), g.node.as_str(), g.origin))
        .collect();
    assert_eq!(rows, [("not_findable", "skill:shade", Origin::User)]);

    let builtin_gaps =
        build_gap_report(&assemble(&f.inputs()), None).with_not_findable(&builtin.findability);
    assert!(
        builtin_gaps
            .entries
            .iter()
            .all(|g| g.kind != GapKind::NotFindable),
        "{builtin_gaps:#?}"
    );
}

fn kettle_teammates(f: &Fixture) {
    kettle(f);
    f.briefed_teammate("strong-dev", "Kettle.", "skills: [kettle]\n");
    f.briefed_teammate("weak-dev", "Kettle.", "available_skills: [kettle]\n");
    f.briefed_teammate("boil-dev", "Copper pots.", "skills: [kettle]\n");
}

#[test]
fn a_teammate_with_only_a_weak_link_fails_and_one_with_a_strong_link_passes() {
    let f = Fixture::new();
    kettle_teammates(&f);
    let inputs = as_builtin(f.inputs());
    let weak = check(&inputs, &teammate_targets("weak-dev"));
    let c = found(&weak, ItemKind::Teammate, "weak-dev");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NoSkillLinks),
        "{c:#?}"
    );
    assert_eq!(
        probes(&c.item, Side::BriefDescription),
        [("Kettle.", Some(3), false)]
    );
    let strong = check(&inputs, &teammate_targets("strong-dev"));
    let c = found(&strong, ItemKind::Teammate, "strong-dev");
    assert_eq!(c.item.verdict, Verdict::Pass, "{c:#?}");
    assert_eq!(
        probes(&c.item, Side::BriefDescription),
        [("Kettle.", Some(1), true)]
    );
}

#[test]
fn a_teammate_that_is_not_offered_is_exempt() {
    let f = Fixture::new();
    kettle_teammates(&f);
    f.briefed_teammate("hidden-dev", "Kettle.", "offered: false\nskills: []\n");
    f.briefed_teammate("shown-dev", "Kettle.", "skills: []\n");
    let inputs = as_builtin(f.inputs());
    let hidden = check(&inputs, &teammate_targets("hidden-dev"));
    let c = found(&hidden, ItemKind::Teammate, "hidden-dev");
    assert_eq!(c.item.verdict, Verdict::Exempt(Exemption::NotOffered));
    assert_eq!(c.outcome, FindabilityOutcome::Exempt);
    assert!(hidden.verdict().is_ok(), "{hidden:#?}");
    let shown = check(&inputs, &teammate_targets("shown-dev"));
    let c = found(&shown, ItemKind::Teammate, "shown-dev");
    assert_eq!(c.item.verdict, Verdict::Miss(MissingPiece::NoSkillLinks));
}

#[test]
fn a_generic_teammate_is_exempt_from_the_rank_rule() {
    let f = Fixture::new();
    kettle_teammates(&f);
    f.briefed_teammate(
        "any-dev",
        "Kettle.",
        "generic: true\nskills: [kettle]\nskill_links:\n  kettle: {when: [always]}\n",
    );
    let report = check(&as_builtin(f.inputs()), &teammate_targets("any-dev"));
    let c = found(&report, ItemKind::Teammate, "any-dev");
    assert_eq!(c.item.verdict, Verdict::Exempt(Exemption::Generic));
    assert_eq!(c.outcome, FindabilityOutcome::Exempt);
    assert!(report.verdict().is_ok(), "{report:#?}");
}

#[test]
fn mut_42_a_skill_that_no_eligible_teammate_reaches_fails_the_orchestrator_side() {
    let f = Fixture::new();
    kettle(&f);
    f.briefed_teammate(
        "melon-dev",
        "Melon farm tools.",
        "skills_when:\n  \"*.melon\": [kettle]\n",
    );
    let report = check(&as_builtin(f.inputs()), &skill_targets("kettle"));
    let c = found(&report, ItemKind::Skill, "kettle");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NotFindable),
        "{c:#?}"
    );
    assert_eq!(
        probes(&c.item, Side::Worker),
        [("copper kettle", Some(1), true)]
    );
    assert_eq!(
        probes(&c.item, Side::Orchestrator),
        [("copper kettle", None, false)]
    );
}

fn kettle_check(front: &str, brief: &str) -> FindabilityCheck {
    let f = Fixture::new();
    kettle(&f);
    f.briefed_teammate("pot-dev", brief, front);
    let report = check(&as_builtin(f.inputs()), &skill_targets("kettle"));
    found(&report, ItemKind::Skill, "kettle").clone()
}

#[test]
fn mut_42_a_skill_linked_only_by_teammates_that_are_not_offered_skips_the_orchestrator_side() {
    let c = kettle_check("offered: false\nskills: [kettle]\n", "Copper kettle work.");
    assert_eq!(c.item.verdict, Verdict::Pass, "{c:#?}");
    assert!(probes(&c.item, Side::Orchestrator).is_empty(), "{c:#?}");
}

#[test]
fn a_skill_with_one_offered_linker_that_search_does_not_return_is_not_findable() {
    let f = Fixture::new();
    kettle(&f);
    f.briefed_teammate(
        "pot-dev",
        "Copper kettle work.",
        "offered: false\nskills: [kettle]\n",
    );
    f.briefed_teammate(
        "melon-dev",
        "Melon farm tools.",
        "available_skills: [kettle]\n",
    );
    let report = check(&as_builtin(f.inputs()), &skill_targets("kettle"));
    let c = found(&report, ItemKind::Skill, "kettle");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NotFindable),
        "{c:#?}"
    );
    assert_eq!(
        probes(&c.item, Side::Orchestrator),
        [("copper kettle", None, false)]
    );
}

#[test]
fn a_skill_with_no_link_at_all_names_the_missing_link() {
    let f = Fixture::new();
    kettle(&f);
    let report = check(&as_builtin(f.inputs()), &skill_targets("kettle"));
    let c = found(&report, ItemKind::Skill, "kettle");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NoLink),
        "{c:#?}"
    );
}

#[test]
fn a_weak_link_from_an_offered_teammate_that_search_returns_as_eligible_passes() {
    let c = kettle_check("available_skills: [kettle]\n", "Copper kettle work.");
    assert_eq!(c.item.verdict, Verdict::Pass, "{c:#?}");
    assert_eq!(
        probes(&c.item, Side::Orchestrator),
        [("copper kettle", Some(1), true)]
    );
}

#[test]
fn a_weak_link_from_a_generic_teammate_does_not_reach_the_skill() {
    let c = kettle_check(
        "generic: true\navailable_skills: [kettle]\n",
        "Copper kettle work.",
    );
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NoLink),
        "{c:#?}"
    );
}

#[test]
fn a_blocks_link_does_not_reach_the_skill() {
    let c = kettle_check(
        "skills: []\ndisabled_skills: [\"horch:kettle\"]\n",
        "Copper kettle work.",
    );
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NoLink),
        "{c:#?}"
    );
}

#[test]
fn a_weak_link_whose_teammate_search_does_not_return_as_eligible_is_not_findable() {
    let c = kettle_check("available_skills: [kettle]\n", "Melon farm tools.");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NotFindable),
        "{c:#?}"
    );
    assert_eq!(
        probes(&c.item, Side::Orchestrator),
        [("copper kettle", None, false)]
    );
}

#[test]
fn mut_42_an_orchestrator_skill_is_exempt_from_the_orchestrator_side() {
    let f = Fixture::new();
    f.described(
        "skill-creator",
        "Make skills.",
        Some(&Logic {
            triggers: &[("write a new skill", "a ticket asks for a skill", 0)],
            step_when: Some("the ticket starts"),
            ..logic("skill-creator", "Make a skill.")
        }),
    );
    f.teammate(
        "orchestrator",
        "offered: false\navailable_skills: [skill-creator]\n",
    );
    let report = check(&as_builtin(f.inputs()), &skill_targets("skill-creator"));
    let c = found(&report, ItemKind::Skill, "skill-creator");
    assert_eq!(c.item.verdict, Verdict::Pass, "{c:#?}");
    assert!(probes(&c.item, Side::Orchestrator).is_empty(), "{c:#?}");
}

#[test]
fn mut_42_a_teammate_fails_when_a_gating_link_does_not_return_it() {
    let f = Fixture::new();
    kettle(&f);
    f.teammate("boil-dev", "skills: [kettle]\n");
    f.briefed_teammate(
        "melon-dev",
        "Melon farm tools.",
        "skills_when:\n  \"*.melon\": [kettle]\nskill_links:\n  kettle: {class: gating, when: [always]}\n",
    );
    f.briefed_teammate(
        "pot-dev",
        "Copper pot tools.",
        "skills: [kettle]\nskill_links:\n  kettle: {class: gating, when: [always]}\n",
    );
    let inputs = as_builtin(f.inputs());
    let report = check(&inputs, &teammate_targets("melon-dev"));
    let c = found(&report, ItemKind::Teammate, "melon-dev");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NotFindable),
        "{c:#?}"
    );
    assert_eq!(
        probes(&c.item, Side::BriefDescription),
        [("Melon farm tools.", Some(1), true)]
    );
    assert_eq!(
        probes(&c.item, Side::GatingLink),
        [("copper kettle", Some(3), false)]
    );
    let report = check(&inputs, &teammate_targets("pot-dev"));
    let c = found(&report, ItemKind::Teammate, "pot-dev");
    assert_eq!(c.item.verdict, Verdict::Pass, "{c:#?}");
    assert_eq!(
        probes(&c.item, Side::GatingLink),
        [("copper kettle", Some(1), true)]
    );
}

#[test]
fn a_skill_with_no_logic_graph_names_the_missing_graph() {
    let f = Fixture::new();
    f.described("bare", "A bare skill.", None);
    f.teammate("bare-dev", "skills: [bare]\n");
    let report = check(&as_builtin(f.inputs()), &skill_targets("bare"));
    let c = found(&report, ItemKind::Skill, "bare");
    assert_eq!(
        c.item.verdict,
        Verdict::Miss(MissingPiece::NoLogicGraph),
        "{c:#?}"
    );
}

fn lamps_and_kettle_report() -> CheckReport {
    let f = Fixture::new();
    kettle(&f);
    red_lamps(&f);
    f.teammate("boil-dev", "skills: [kettle]\n");
    let targets = Targets {
        skills: vec!["kettle".into(), "shade".into()],
        ..Targets::default()
    };
    check(&as_builtin(f.inputs()), &targets)
}

#[test]
fn mut_38_a_baseline_entry_that_now_passes_fails_the_test() {
    let report = lamps_and_kettle_report();
    let drift = baseline_drift(&report.findability, "skill:kettle\nskill:shade\n");
    assert_eq!(drift.stale, ["skill:kettle"]);
    assert!(drift.new.is_empty(), "{:?}", drift.new);
}

#[test]
fn a_builtin_miss_missing_from_the_baseline_fails_the_test() {
    let report = lamps_and_kettle_report();
    let drift = baseline_drift(&report.findability, "\n");
    assert_eq!(drift.new, ["skill:shade"]);
    assert!(drift.stale.is_empty(), "{:?}", drift.stale);
}

#[test]
fn a_check_with_no_target_runs_no_findability() {
    let f = Fixture::new();
    red_lamps(&f);
    let report = check(&as_builtin(f.inputs()), &Targets::default());
    assert!(report.findability.is_empty(), "{report:#?}");
}
