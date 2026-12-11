use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Serialize, Serializer};

use super::graph::{GraphState, LinkType, Origin, SkillGraph, SkillNode, Strength};
use super::schema::{part_node, skill_node, teammate_node, FindingCode, LogicGraph, Severity};
use super::search::findability::{ItemKind, Verdict};
use super::validate::{FindabilityCheck, FindabilityOutcome};

const OVERLOADED_EXPECTS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapKind {
    UnlinkedSkill,
    StaleGraph,
    MissingGraph,
    WeakOnlyCoverage,
    SingleTeammate,
    OverloadedExpected,
    UnknownSkill,
    NotFindable,
    Finding(FindingCode),
}

impl GapKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GapKind::UnlinkedSkill => "unlinked_skill",
            GapKind::StaleGraph => "stale_graph",
            GapKind::MissingGraph => "missing_graph",
            GapKind::WeakOnlyCoverage => "weak_only_coverage",
            GapKind::SingleTeammate => "single_teammate",
            GapKind::OverloadedExpected => "overloaded_expected",
            GapKind::UnknownSkill => "unknown_skill",
            GapKind::NotFindable => "not_findable",
            GapKind::Finding(code) => code.as_str(),
        }
    }
}

impl Serialize for GapKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GapEntry {
    pub severity: Severity,
    pub kind: GapKind,
    pub node: String,
    pub origin: Origin,
    pub impact: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GapReport {
    pub entries: Vec<GapEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct TelemetrySummary {
    pub skill_loads: BTreeMap<String, u64>,
}

struct Coverage {
    teammates: BTreeSet<String>,
    strong: bool,
}

pub fn build_gap_report(graph: &SkillGraph, telemetry: Option<&TelemetrySummary>) -> GapReport {
    let coverage = coverage(graph);
    let mut entries = Vec::new();
    for node in graph.skills.values() {
        let covered = coverage.get(node.id.as_str());
        let loads = telemetry
            .and_then(|t| t.skill_loads.get(&node.id))
            .copied()
            .unwrap_or(0);
        let linkers = covered.map_or(0, |c| c.teammates.len());
        let impact = linkers as u64 + loads;
        entries.extend(skill_gaps(node, covered, impact));
        if let Some(logic) = &node.logic {
            entries.extend(finding_gaps(logic, node.origin, impact));
        }
    }
    entries.extend(overloaded(graph));
    entries.extend(unknown_skills(graph));
    entries.sort_by(|a, b| rank(a).cmp(&rank(b)));
    GapReport { entries }
}

impl GapReport {
    pub fn with_not_findable(mut self, checks: &[FindabilityCheck]) -> GapReport {
        self.entries
            .extend(checks.iter().filter_map(not_findable_gap));
        self.entries.sort_by(|a, b| rank(a).cmp(&rank(b)));
        self
    }

    pub fn for_skill(mut self, id: &str) -> GapReport {
        let node = skill_node(id);
        let parts = format!("{node}#");
        self.entries
            .retain(|g| g.node == node || g.node.starts_with(&parts));
        self
    }
}

fn not_findable_gap(check: &FindabilityCheck) -> Option<GapEntry> {
    let item = &check.item;
    let node = match item.kind {
        ItemKind::Skill => skill_node(&item.name),
        ItemKind::Teammate => teammate_node(&item.name),
    };
    let reason = match item.verdict {
        Verdict::Miss(piece) => piece.as_str(),
        Verdict::Pass | Verdict::Exempt(_) => return None,
    };
    match check.outcome {
        FindabilityOutcome::Warning => Some(gap(
            Severity::Medium,
            GapKind::NotFindable,
            (node, item.origin),
            1,
            format!(
                "search does not find {} '{}' by its own cues: {reason}",
                item.kind.as_str(),
                item.name
            ),
        )),
        FindabilityOutcome::Pass | FindabilityOutcome::Exempt | FindabilityOutcome::Problem => None,
    }
}

fn rank(g: &GapEntry) -> (Severity, Reverse<u64>, u8, &'static str, &str, &str) {
    (
        g.severity,
        Reverse(g.impact),
        kind_weight(g.kind),
        g.kind.as_str(),
        &g.node,
        &g.detail,
    )
}

fn kind_weight(kind: GapKind) -> u8 {
    match kind {
        GapKind::Finding(FindingCode::Conflict) => 0,
        GapKind::Finding(FindingCode::UnannouncedBranch) => 2,
        GapKind::Finding(
            FindingCode::MissingVerify
            | FindingCode::MissingFinalize
            | FindingCode::UntriggeredStep
            | FindingCode::DeadSkillRef
            | FindingCode::DeadCommandRef
            | FindingCode::NearDuplicate
            | FindingCode::Other,
        )
        | GapKind::UnlinkedSkill
        | GapKind::StaleGraph
        | GapKind::MissingGraph
        | GapKind::WeakOnlyCoverage
        | GapKind::SingleTeammate
        | GapKind::OverloadedExpected
        | GapKind::UnknownSkill
        | GapKind::NotFindable => 1,
    }
}

fn coverage(graph: &SkillGraph) -> BTreeMap<&str, Coverage> {
    let mut out: BTreeMap<&str, Coverage> = BTreeMap::new();
    for link in graph
        .links
        .iter()
        .filter(|l| l.link_type != LinkType::Blocks)
    {
        let c = out.entry(link.skill.as_str()).or_insert_with(|| Coverage {
            teammates: BTreeSet::new(),
            strong: false,
        });
        c.teammates.insert(link.teammate.clone());
        c.strong |= link.link_type.strength() == Strength::Strong;
    }
    out
}

fn gap(severity: Severity, kind: GapKind, at: At, impact: u64, detail: String) -> GapEntry {
    GapEntry {
        severity,
        kind,
        node: at.0,
        origin: at.1,
        impact,
        detail,
    }
}

type At = (String, Origin);

fn skill_gaps(node: &SkillNode, covered: Option<&Coverage>, impact: u64) -> Vec<GapEntry> {
    let id = node.id.as_str();
    let at = || (skill_node(id), node.origin);
    let mut out = Vec::new();
    match covered {
        None => out.push(gap(
            Severity::High,
            GapKind::UnlinkedSkill,
            at(),
            impact,
            format!("no teammate links skill '{id}'"),
        )),
        Some(c) if !c.strong => out.push(gap(
            Severity::Low,
            GapKind::WeakOnlyCoverage,
            at(),
            impact,
            format!("skill '{id}' has only may_use or body_ref links"),
        )),
        Some(_) => {}
    }
    if covered.is_some_and(|c| c.teammates.len() == 1) {
        out.push(gap(
            Severity::Low,
            GapKind::SingleTeammate,
            at(),
            impact,
            format!("only 1 teammate links skill '{id}'"),
        ));
    }
    let state = match node.state {
        GraphState::Fresh => None,
        GraphState::Stale => Some((
            GapKind::StaleGraph,
            "the skill changed after its logic graph",
        )),
        GraphState::Missing => Some((GapKind::MissingGraph, "the skill has no graph/logic.yaml")),
        GraphState::Invalid => Some((GapKind::MissingGraph, "graph/logic.yaml does not parse")),
    };
    if let Some((kind, detail)) = state {
        out.push(gap(Severity::Medium, kind, at(), impact, detail.into()));
    }
    out
}

fn finding_gaps(logic: &LogicGraph, origin: Origin, impact: u64) -> Vec<GapEntry> {
    let parts: BTreeSet<&str> = logic
        .steps()
        .map(|s| s.id.as_str())
        .chain(logic.topics.iter().map(|t| t.id.as_str()))
        .collect();
    logic
        .findings
        .iter()
        .map(|f| {
            let node = match f.target.as_deref() {
                Some(part) if parts.contains(part) => part_node(&logic.skill, part),
                _ => skill_node(&logic.skill),
            };
            gap(
                f.severity,
                GapKind::Finding(f.code),
                (node, origin),
                impact,
                f.detail.clone(),
            )
        })
        .collect()
}

fn overloaded(graph: &SkillGraph) -> Vec<GapEntry> {
    graph
        .teammates
        .values()
        .filter_map(|t| {
            let name = &t.name;
            let expects = graph
                .links_of(name)
                .filter(|l| l.link_type == LinkType::Expects)
                .count();
            (expects > OVERLOADED_EXPECTS).then(|| {
                gap(
                    Severity::Low,
                    GapKind::OverloadedExpected,
                    (teammate_node(name), t.origin),
                    expects as u64,
                    format!("teammate '{name}' expects {expects} skills; keep it to {OVERLOADED_EXPECTS} or fewer"),
                )
            })
        })
        .collect()
}

fn unknown_skills(graph: &SkillGraph) -> Vec<GapEntry> {
    graph
        .unknown_skills
        .iter()
        .map(|u| {
            let origin = graph
                .teammates
                .get(&u.teammate)
                .map_or(Origin::User, |t| t.origin);
            gap(
                Severity::High,
                GapKind::UnknownSkill,
                (teammate_node(&u.teammate), origin),
                1,
                u.to_string(),
            )
        })
        .collect()
}
