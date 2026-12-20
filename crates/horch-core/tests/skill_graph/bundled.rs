use super::*;
use horch_core::skill_graph::validate::FindabilityOutcome;

#[test]
fn the_bundled_catalog_and_builtin_roster_load() {
    let inputs = bundled_inputs();
    let graph = assemble(inputs);
    assert!(graph
        .links
        .iter()
        .any(|l| l.from == "teammate:sound-engineer" && l.skill == "hark"));
    let report = check(inputs, &Targets::default());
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
    let inputs = bundled_inputs();
    let targets = Targets {
        require_all: true,
        ..Targets::default()
    };
    let report = check(inputs, &targets);
    assert!(report.problems.is_empty(), "{:#?}", shown_problems(&report));
    assert!(report.warnings.is_empty(), "{:#?}", report.warnings);
    let gaps = gap_nodes(
        inputs,
        &[
            GapKind::UnlinkedSkill,
            GapKind::MissingGraph,
            GapKind::StaleGraph,
        ],
    );
    assert!(gaps.is_empty(), "{gaps:#?}");
}

#[test]
fn mut_38_search_finds_every_bundled_skill_and_builtin_teammate_by_its_own_cues() {
    let targets = Targets {
        require_all: true,
        ..Targets::default()
    };
    let report = check(bundled_inputs(), &targets);
    assert!(!report.findability.is_empty());
    let misses: Vec<String> = report
        .findability
        .iter()
        .filter(|c| c.outcome == FindabilityOutcome::Problem)
        .map(|c| format!("{}:{}", c.item.kind.as_str(), c.item.name))
        .collect();
    assert!(
        misses.is_empty(),
        "built-in items that search does not find by their own cues: {misses:#?}\nfix the trigger, the brief_description or the link"
    );
}
