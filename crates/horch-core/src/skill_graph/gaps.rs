use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Serialize, Serializer};

use super::graph::{GraphState, LinkType, Origin, SkillGraph, SkillNode};
use super::schema::{
    part_node, skill_node, teammate_node, FindingCode, LogicGraph, Severity, SkillEdgeType,
};
use super::search::findability::{ItemKind, Verdict};
use super::validate::{FindabilityCheck, FindabilityOutcome};
use crate::skills::{reading, SkillCatalog};

const OVERLOADED_EXPECTS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapKind {
    UnlinkedSkill,
    StaleGraph,
    MissingGraph,
    OverloadedExpected,
    UnknownSkill,
    NotFindable,
    UnlinkedMention,
    UnclassedEdge,
    Finding(FindingCode),
}

impl GapKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GapKind::UnlinkedSkill => "unlinked_skill",
            GapKind::StaleGraph => "stale_graph",
            GapKind::MissingGraph => "missing_graph",
            GapKind::OverloadedExpected => "overloaded_expected",
            GapKind::UnknownSkill => "unknown_skill",
            GapKind::NotFindable => "not_findable",
            GapKind::UnlinkedMention => "unlinked_mention",
            GapKind::UnclassedEdge => "unclassed_edge",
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

pub fn build_gap_report(graph: &SkillGraph, telemetry: Option<&TelemetrySummary>) -> GapReport {
    let coverage = coverage(graph);
    let mut entries = Vec::new();
    for node in graph.skills.values() {
        let covered = coverage.get(node.id.as_str());
        let loads = telemetry
            .and_then(|t| t.skill_loads.get(&node.id))
            .copied()
            .unwrap_or(0);
        let linkers = covered.map_or(0, BTreeSet::len);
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

    pub fn with_author_warnings(mut self, graph: &SkillGraph, catalog: &SkillCatalog) -> GapReport {
        let ids: BTreeSet<&str> = catalog
            .entries()
            .filter(|e| !e.is_plugin())
            .map(|e| e.id.as_str())
            .collect();
        for node in graph.skills.values() {
            self.entries.extend(unlinked_mentions(
                node,
                &markdown_of(catalog, &node.id),
                &ids,
            ));
            if let Some(logic) = &node.logic {
                self.entries.extend(unclassed_edges(logic, node.origin));
            }
        }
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
        | GapKind::OverloadedExpected
        | GapKind::UnknownSkill
        | GapKind::NotFindable
        | GapKind::UnlinkedMention
        | GapKind::UnclassedEdge => 1,
    }
}

fn coverage(graph: &SkillGraph) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut out: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for link in graph
        .links
        .iter()
        .filter(|l| l.link_type != LinkType::Blocks)
    {
        out.entry(link.skill.as_str())
            .or_default()
            .insert(link.teammate.as_str());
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

fn skill_gaps(node: &SkillNode, covered: Option<&BTreeSet<&str>>, impact: u64) -> Vec<GapEntry> {
    let id = node.id.as_str();
    let at = || (skill_node(id), node.origin);
    let mut out = Vec::new();
    if covered.is_none() {
        out.push(gap(
            Severity::High,
            GapKind::UnlinkedSkill,
            at(),
            impact,
            format!("no teammate links skill '{id}'"),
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

fn unclassed_edges(logic: &LogicGraph, origin: Origin) -> Vec<GapEntry> {
    logic
        .skill_links
        .iter()
        .filter(|e| e.edge_type == SkillEdgeType::DependsOn && e.class.is_none())
        .map(|e| {
            gap(
                Severity::Low,
                GapKind::UnclassedEdge,
                (skill_node(&logic.skill), origin),
                1,
                format!(
                    "depends_on edge to '{}' has no class; set class: gating or class: informational",
                    e.target
                ),
            )
        })
        .collect()
}

fn markdown_of(catalog: &SkillCatalog, id: &str) -> Vec<Vec<u8>> {
    let Ok(files) = reading::files(catalog, id) else {
        return Vec::new();
    };
    files
        .iter()
        .filter(|p| p.ends_with(".md"))
        .filter_map(|p| reading::read(catalog, id, p).ok())
        .collect()
}

fn unlinked_mentions(node: &SkillNode, texts: &[Vec<u8>], ids: &BTreeSet<&str>) -> Vec<GapEntry> {
    let id = node.id.as_str();
    let linked: BTreeSet<&str> = node
        .logic
        .iter()
        .flat_map(|l| l.skill_links.iter().map(|e| e.target.as_str()))
        .chain([id])
        .collect();
    mentions(texts.iter().map(Vec::as_slice), ids)
        .into_iter()
        .filter(|(name, _)| !linked.contains(name.as_str()))
        .map(|(name, count)| {
            gap(
                Severity::Low,
                GapKind::UnlinkedMention,
                (skill_node(id), node.origin),
                count as u64,
                format!("skill '{id}' names '{name}' {count} time(s): mentioned, not linked; add a skill_links edge or drop the mention"),
            )
        })
        .collect()
}

fn mentions<'a>(
    texts: impl IntoIterator<Item = &'a [u8]>,
    ids: &BTreeSet<&str>,
) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for text in texts {
        let named = words(text)
            .filter_map(|(s, e)| Some((s, e, std::str::from_utf8(&text[s..e]).ok()?)))
            .filter(|(_, _, name)| ids.contains(name))
            .filter(|(s, e, name)| is_mention(text, *s, *e, name));
        for (_, _, name) in named {
            *out.entry(name.to_owned()).or_insert(0) += 1;
        }
    }
    out
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

fn words(text: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = 0;
    text.split(|&b| !is_word(b)).filter_map(move |run| {
        let start = at;
        at += run.len() + 1;
        (!run.is_empty()).then_some((start, start + run.len()))
    })
}

fn in_url(text: &[u8], start: usize) -> bool {
    let token_start = text[..start]
        .iter()
        .rposition(|b| b.is_ascii_whitespace() || matches!(b, b'(' | b'<' | b'[' | b'"' | b'\''))
        .map_or(0, |i| i + 1);
    let token = &text[token_start..start];
    token.windows(3).any(|w| w == b"://") || token.starts_with(b"www.")
}

fn is_mention(text: &[u8], start: usize, end: usize, name: &str) -> bool {
    let before = start.checked_sub(1).map(|j| text[j]);
    let after = text.get(end).copied();
    !in_url(text, start)
        && (name.contains('-')
            || match (before, after) {
                (Some(b'`'), Some(b'`')) | (Some(b'/'), Some(b'/')) => true,
                (Some(b':'), _) => start >= 2 && is_word(text[start - 2]),
                _ => false,
            })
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

#[cfg(test)]
mod tests {
    use super::*;

    fn count(text: &str, id: &str) -> usize {
        let ids = BTreeSet::from([id]);
        mentions([text.as_bytes()], &ids)
            .get(id)
            .copied()
            .unwrap_or(0)
    }

    #[test]
    fn a_hyphenated_id_counts_in_plain_prose() {
        assert_eq!(
            count("run code-review now, then code-review again", "code-review"),
            2
        );
    }

    #[test]
    fn a_hyphenated_id_does_not_match_inside_a_longer_id() {
        assert_eq!(
            count("godot-code-review and code-review-all", "code-review"),
            0
        );
    }

    #[test]
    fn a_bare_id_counts_in_backticks() {
        assert_eq!(count("use `tdd` here", "tdd"), 1);
    }

    #[test]
    fn a_bare_id_counts_between_slashes() {
        assert_eq!(count("see ../tdd/SKILL.md", "tdd"), 1);
    }

    #[test]
    fn a_bare_id_counts_after_a_namespace() {
        assert_eq!(count("load horch:tdd first", "tdd"), 1);
    }

    #[test]
    fn a_bare_id_in_prose_does_not_count() {
        assert_eq!(count("check the build, tdd is fine", "tdd"), 0);
        assert_eq!(count("`tdd and tdd/ and /tdd and :tdd", "tdd"), 0);
    }

    #[test]
    fn a_colon_counts_only_after_a_word_byte() {
        assert_eq!(count(" :tdd", "tdd"), 0);
        assert_eq!(count(":tdd", "tdd"), 0);
        assert_eq!(count("a:tdd", "tdd"), 1);
    }

    #[test]
    fn a_hyphenated_id_counts_after_a_lone_colon() {
        assert_eq!(count(" :code-review", "code-review"), 1);
    }

    #[test]
    fn id_at_the_text_edges_is_judged() {
        assert_eq!(count("code-review", "code-review"), 1);
        assert_eq!(count("tdd", "tdd"), 0);
    }

    #[test]
    fn counts_add_up_across_texts_and_ids() {
        let ids = BTreeSet::from(["tdd", "check-it"]);
        let texts = [&b"`tdd` check-it"[..], &b"check-it `tdd` `tdd`"[..]];
        let got = mentions(texts, &ids);
        assert_eq!(got.get("tdd"), Some(&3));
        assert_eq!(got.get("check-it"), Some(&2));
    }

    #[test]
    fn an_id_inside_a_url_path_does_not_count() {
        assert_eq!(
            count(
                "see https://docs.example.com/document/7207225/code-review/x",
                "code-review"
            ),
            0
        );
        assert_eq!(count("<https://x.io/tdd/a>", "tdd"), 0);
        assert_eq!(count("[a](www.x.io/code-review)", "code-review"), 0);
    }

    #[test]
    fn an_id_after_a_url_still_counts() {
        assert_eq!(
            count("https://x.io/code-review then code-review", "code-review"),
            1
        );
    }
}
