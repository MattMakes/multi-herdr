use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::Serialize;

use super::super::graph::{LinkType, Origin, SkillNode, Strength, TeammateNode};
use super::super::schema::LinkClass;
use super::{Detail, SearchRequest, SearchResponse, Searcher, TeammateClass};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RankLimit {
    Top(usize),
    Any,
}

impl RankLimit {
    fn admits(self, rank: usize) -> bool {
        match self {
            RankLimit::Top(top) => rank <= top,
            RankLimit::Any => true,
        }
    }
}

const SKILL_TRIGGER_RANK: RankLimit = RankLimit::Top(3);
const BRIEF_DESCRIPTION_RANK: RankLimit = RankLimit::Top(3);
const GATING_LINK_RANK: RankLimit = RankLimit::Any;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Skill,
    Teammate,
}

impl ItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemKind::Skill => "skill",
            ItemKind::Teammate => "teammate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Worker,
    Orchestrator,
    BriefDescription,
    GatingLink,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Worker => "worker",
            Side::Orchestrator => "orchestrator",
            Side::BriefDescription => "brief_description",
            Side::GatingLink => "gating_link",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Probe {
    pub side: Side,
    pub query: String,
    pub wanted: String,
    pub rank: Option<usize>,
    pub passed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Exemption {
    NotOffered,
    Generic,
}

impl Exemption {
    pub fn as_str(self) -> &'static str {
        match self {
            Exemption::NotOffered => "not offered",
            Exemption::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingPiece {
    NoLogicGraph,
    NoSkillLinks,
    NoLink,
    NotFindable,
}

impl MissingPiece {
    pub fn as_str(self) -> &'static str {
        match self {
            MissingPiece::NoLogicGraph => "no logic graph",
            MissingPiece::NoSkillLinks => "no skill_links",
            MissingPiece::NoLink => "no link from an offered teammate",
            MissingPiece::NotFindable => "not findable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "verdict", content = "reason")]
pub enum Verdict {
    Pass,
    Exempt(Exemption),
    Miss(MissingPiece),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Findability {
    pub kind: ItemKind,
    pub name: String,
    pub origin: Origin,
    pub file: PathBuf,
    pub probes: Vec<Probe>,
    pub verdict: Verdict,
}

pub struct Finder<'s> {
    searcher: &'s Searcher,
    answers: BTreeMap<String, SearchResponse>,
}

fn entry_triggers(node: &SkillNode) -> Option<Vec<String>> {
    let logic = node.logic.as_ref()?;
    Some(
        logic
            .triggers
            .iter()
            .filter(|t| t.depth == 0)
            .map(|t| t.phrase.clone())
            .collect(),
    )
}

fn passed(probes: &[Probe]) -> bool {
    probes.iter().all(|p| p.passed)
}

impl<'s> Finder<'s> {
    pub fn new(searcher: &'s Searcher) -> Finder<'s> {
        Finder {
            searcher,
            answers: BTreeMap::new(),
        }
    }

    fn answer(&mut self, query: &str) -> &SearchResponse {
        let searcher = self.searcher;
        self.answers.entry(query.to_owned()).or_insert_with(|| {
            let graph = searcher.graph();
            let request = SearchRequest {
                eligibility: true,
                skill_limit: graph.skills.len(),
                teammate_limit: graph.teammates.len(),
                ..SearchRequest::new(query)
            };
            searcher.ranked(&request, Detail::RanksOnly)
        })
    }

    fn worker_probe(&mut self, id: &str, query: &str) -> Probe {
        let rank = self
            .answer(query)
            .skills
            .iter()
            .position(|h| h.id == id)
            .map(|at| at + 1);
        Probe {
            side: Side::Worker,
            query: query.to_owned(),
            wanted: id.to_owned(),
            rank,
            passed: rank.is_some_and(|r| SKILL_TRIGGER_RANK.admits(r)),
        }
    }

    fn orchestrator_probe(&mut self, query: &str, linked: &BTreeSet<String>) -> Probe {
        let reached = self
            .answer(query)
            .teammates
            .iter()
            .enumerate()
            .find(|(_, t)| t.class == Some(TeammateClass::Eligible) && linked.contains(&t.name))
            .map(|(at, t)| (at + 1, t.name.clone()));
        Probe {
            side: Side::Orchestrator,
            query: query.to_owned(),
            wanted: reached
                .as_ref()
                .map_or_else(|| "an eligible linked teammate".to_owned(), |r| r.1.clone()),
            rank: reached.as_ref().map(|r| r.0),
            passed: reached.is_some(),
        }
    }

    fn teammate_probe(&mut self, side: Side, name: &str, query: &str, limit: RankLimit) -> Probe {
        let hit = self
            .answer(query)
            .teammates
            .iter()
            .enumerate()
            .find(|(_, t)| t.name == name)
            .map(|(at, t)| (at + 1, t.class));
        Probe {
            side,
            query: query.to_owned(),
            wanted: name.to_owned(),
            rank: hit.map(|h| h.0),
            passed: hit.is_some_and(|(rank, class)| {
                class == Some(TeammateClass::Eligible) && limit.admits(rank)
            }),
        }
    }

    fn linking_teammates<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a TeammateNode> {
        let graph = self.searcher.graph();
        graph
            .links
            .iter()
            .filter(move |l| l.skill == id && l.link_type.strength() != Strength::None)
            .filter_map(|l| graph.teammates.get(&l.teammate))
    }

    fn linkers(&self, id: &str) -> BTreeSet<String> {
        self.linking_teammates(id)
            .filter(|t| t.offered && !t.generic)
            .map(|t| t.name.clone())
            .collect()
    }

    fn started_by_horch_only(&self, id: &str) -> bool {
        let mut teammates = self.linking_teammates(id).peekable();
        teammates.peek().is_some() && teammates.all(|t| !t.offered)
    }

    pub fn skill(&mut self, id: &str) -> Option<Findability> {
        let node = self.searcher.graph().skills.get(id)?.clone();
        let mut item = Findability {
            kind: ItemKind::Skill,
            name: id.to_owned(),
            origin: node.origin,
            file: node.logic_path.clone(),
            probes: Vec::new(),
            verdict: Verdict::Pass,
        };
        let Some(triggers) = entry_triggers(&node) else {
            item.verdict = Verdict::Miss(MissingPiece::NoLogicGraph);
            return Some(item);
        };
        for query in &triggers {
            let probe = self.worker_probe(id, query);
            item.probes.push(probe);
        }
        let worker = !triggers.is_empty() && passed(&item.probes);
        let orchestrator = self.orchestrator_side(id, &triggers, &mut item.probes);
        item.verdict = if worker {
            match orchestrator {
                OrchestratorSide::Reached => Verdict::Pass,
                OrchestratorSide::NoLink => Verdict::Miss(MissingPiece::NoLink),
                OrchestratorSide::Unreached => Verdict::Miss(MissingPiece::NotFindable),
            }
        } else {
            Verdict::Miss(MissingPiece::NotFindable)
        };
        Some(item)
    }

    fn orchestrator_side(
        &mut self,
        id: &str,
        triggers: &[String],
        probes: &mut Vec<Probe>,
    ) -> OrchestratorSide {
        if self.started_by_horch_only(id) {
            return OrchestratorSide::Reached;
        }
        let linked = self.linkers(id);
        if linked.is_empty() {
            return OrchestratorSide::NoLink;
        }
        let mut reached = false;
        for query in triggers {
            let probe = self.orchestrator_probe(query, &linked);
            reached |= probe.passed;
            probes.push(probe);
        }
        if reached {
            OrchestratorSide::Reached
        } else {
            OrchestratorSide::Unreached
        }
    }

    fn gating_skills(&self, name: &str) -> BTreeSet<String> {
        self.searcher
            .graph()
            .links_of(name)
            .filter(|l| l.class == LinkClass::Gating && l.link_type != LinkType::Blocks)
            .map(|l| l.skill.clone())
            .collect()
    }

    fn first_entry_trigger(&self, skill: &str) -> Option<String> {
        let node = self.searcher.graph().skills.get(skill)?;
        entry_triggers(node)?.into_iter().next()
    }

    pub fn teammate(&mut self, name: &str) -> Option<Findability> {
        let node: TeammateNode = self.searcher.graph().teammates.get(name)?.clone();
        let mut item = Findability {
            kind: ItemKind::Teammate,
            name: name.to_owned(),
            origin: node.origin,
            file: node.path.clone(),
            probes: Vec::new(),
            verdict: Verdict::Pass,
        };
        if !node.offered {
            item.verdict = Verdict::Exempt(Exemption::NotOffered);
            return Some(item);
        }
        if node.generic {
            item.verdict = Verdict::Exempt(Exemption::Generic);
            return Some(item);
        }
        let brief = self.teammate_probe(
            Side::BriefDescription,
            name,
            &node.brief_description,
            BRIEF_DESCRIPTION_RANK,
        );
        item.probes.push(brief);
        let mut graphless = false;
        for skill in self.gating_skills(name) {
            match self.first_entry_trigger(&skill) {
                Some(query) => {
                    let probe =
                        self.teammate_probe(Side::GatingLink, name, &query, GATING_LINK_RANK);
                    item.probes.push(probe);
                }
                None => graphless = true,
            }
        }
        item.verdict = if graphless {
            Verdict::Miss(MissingPiece::NoLogicGraph)
        } else if passed(&item.probes) {
            Verdict::Pass
        } else if node.skill_links.is_empty() {
            Verdict::Miss(MissingPiece::NoSkillLinks)
        } else {
            Verdict::Miss(MissingPiece::NotFindable)
        };
        Some(item)
    }
}

enum OrchestratorSide {
    Reached,
    NoLink,
    Unreached,
}
