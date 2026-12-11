use super::*;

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

fn rows_of(report: &horch_core::skill_graph::GapReport, kind: GapKind) -> Vec<&str> {
    report
        .entries
        .iter()
        .filter(|g| g.kind == kind)
        .map(|g| g.node.as_str())
        .collect()
}

fn rows_at<'a>(
    report: &'a horch_core::skill_graph::GapReport,
    node: &str,
) -> Vec<(Severity, &'a str)> {
    report
        .entries
        .iter()
        .filter(|g| g.node == node)
        .map(|g| (g.severity, g.kind.as_str()))
        .collect()
}

#[test]
fn mut_46_a_skill_whose_only_link_is_blocks_is_an_unlinked_skill() {
    let f = Fixture::standard();
    f.skill("gated", None);
    f.teammate(
        "guard",
        "skills: [alpha]\ndisabled_skills: [\"horch:gated\"]\n",
    );
    let graph = assemble(&f.inputs());
    let gated: Vec<(&str, LinkType)> = graph
        .links
        .iter()
        .filter(|l| l.skill == "gated")
        .map(|l| (l.teammate.as_str(), l.link_type))
        .collect();
    assert_eq!(gated, [("guard", LinkType::Blocks)]);
    let report = build_gap_report(&graph, None);
    assert_eq!(
        rows_at(&report, "skill:gated"),
        [
            (Severity::High, "unlinked_skill"),
            (Severity::Medium, "missing_graph")
        ],
        "{report:#?}"
    );
}

#[test]
fn mut_60_a_teammate_with_3_expects_is_not_overloaded_and_1_with_4_is() {
    let f = gaps_fixture();
    f.teammate("trio", "skills: [c1, c2, c3]\n");
    let report = build_gap_report(&assemble(&f.inputs()), None);
    assert_eq!(
        rows_of(&report, GapKind::OverloadedExpected),
        ["teammate:busy"],
        "{report:#?}"
    );
}

#[test]
fn mut_60_a_teammate_that_names_an_unknown_skill_is_a_high_gap() {
    let f = Fixture::standard();
    f.teammate("scout", "skills: [alpha, ghost]\n");
    let report = build_gap_report(&assemble(&f.inputs()), None);
    assert_eq!(
        rows_at(&report, "teammate:scout"),
        [(Severity::High, "unknown_skill")],
        "{report:#?}"
    );
}

#[test]
fn mut_62_a_finding_names_its_step_or_topic_and_else_the_skill() {
    let f = Fixture::standard();
    f.write_logic(
        "alpha",
        &ALPHA_LOGIC.replacen(
            "findings:\n",
            "findings:\n  - code: near_duplicate\n    severity: high\n    detail: no target\n  - code: dead_skill_ref\n    severity: high\n    detail: unknown target\n    target: no-such-step\n",
            1,
        ),
    );
    f.write_logic(
        "beta",
        &format!("{BETA_LOGIC}findings:\n  - code: other\n    severity: high\n    detail: on a topic\n    target: beta-basics\n"),
    );
    let report = build_gap_report(&assemble(&f.inputs()), None);
    let nodes: Vec<(&str, &str)> = report
        .entries
        .iter()
        .filter(|g| matches!(g.kind, GapKind::Finding(_)))
        .map(|g| (g.kind.as_str(), g.node.as_str()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("dead_skill_ref", "skill:alpha"),
            ("near_duplicate", "skill:alpha"),
            ("other", "skill:beta#beta-basics"),
            ("missing_verify", "skill:alpha#write-test"),
        ],
        "{report:#?}"
    );
}

#[test]
fn mut_60_the_gap_report_ranks_every_category_deterministically() {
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
fn mut_61_telemetry_loads_raise_the_impact_weight() {
    let f = gaps_fixture();
    let graph = assemble(&f.inputs());
    let telemetry = TelemetrySummary {
        skill_loads: [("c3".to_string(), 50), ("c2".to_string(), 5)]
            .into_iter()
            .collect(),
    };
    let report = build_gap_report(&graph, Some(&telemetry));
    let missing: Vec<(&str, u64)> = report
        .entries
        .iter()
        .filter(|g| g.kind == GapKind::MissingGraph)
        .map(|g| (g.node.as_str(), g.impact))
        .collect();
    assert_eq!(
        missing,
        [
            ("skill:c3", 51),
            ("skill:c2", 6),
            ("skill:c1", 1),
            ("skill:c4", 1),
            ("skill:orphan", 0)
        ]
    );
}

fn node_rows(report: &horch_core::skill_graph::GapReport) -> Vec<(Severity, &str, &str)> {
    report
        .entries
        .iter()
        .map(|g| (g.severity, g.kind.as_str(), g.node.as_str()))
        .collect()
}

#[test]
fn mut_60_the_report_of_1_skill_keeps_its_rows_and_its_step_rows_and_no_others() {
    let f = gaps_fixture();
    let report = build_gap_report(&assemble(&f.inputs()), None);
    assert_eq!(
        node_rows(&report.clone().for_skill("alpha")),
        [
            (Severity::Medium, "missing_verify", "skill:alpha#write-test"),
            (Severity::Medium, "stale_graph", "skill:alpha"),
            (Severity::Low, "single_teammate", "skill:alpha"),
        ]
    );
    assert_eq!(
        node_rows(&report.for_skill("orphan")),
        [
            (Severity::High, "unlinked_skill", "skill:orphan"),
            (Severity::Medium, "missing_graph", "skill:orphan"),
        ]
    );
}

#[test]
fn mut_61_a_severity_prints_the_word_that_the_json_report_carries() {
    use horch_core::skill_graph::schema::Severity;
    for (severity, word) in [
        (Severity::High, "high"),
        (Severity::Medium, "medium"),
        (Severity::Low, "low"),
    ] {
        assert_eq!(severity.as_str(), word);
        assert_eq!(
            serde_json::to_string(&severity).unwrap(),
            format!("\"{word}\"")
        );
    }
}
