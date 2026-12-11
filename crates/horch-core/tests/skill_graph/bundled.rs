use std::collections::BTreeSet;

use super::*;
use horch_core::skill_graph::validate::{FindabilityCheck, FindabilityOutcome};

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

const FINDABILITY_BASELINE: &str = include_str!("../fixtures/skill_graph/findability_baseline.txt");

pub(super) struct BaselineDrift {
    pub(super) new: Vec<String>,
    pub(super) stale: Vec<String>,
}

pub(super) fn baseline_drift(checks: &[FindabilityCheck], baseline: &str) -> BaselineDrift {
    let misses: BTreeSet<String> = checks
        .iter()
        .filter(|c| c.outcome == FindabilityOutcome::Problem)
        .map(|c| format!("{}:{}", c.item.kind.as_str(), c.item.name))
        .collect();
    let listed: BTreeSet<String> = baseline
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    BaselineDrift {
        new: misses.difference(&listed).cloned().collect(),
        stale: listed.difference(&misses).cloned().collect(),
    }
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
    let drift = baseline_drift(&report.findability, FINDABILITY_BASELINE);
    assert!(
        drift.new.is_empty(),
        "built-in items that search does not find by their own cues: {:#?}\nfix the trigger, the brief_description or the link",
        drift.new
    );
    assert!(
        drift.stale.is_empty(),
        "these items are findable now: {:#?}\ndelete their lines from tests/fixtures/skill_graph/findability_baseline.txt",
        drift.stale
    );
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
