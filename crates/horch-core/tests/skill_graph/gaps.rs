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
