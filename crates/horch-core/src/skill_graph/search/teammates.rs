use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{LinkType, SkillGraph, TeammateLink};
use super::super::schema::teammate_node;
use super::index::{Cue, CueKind, Index};
use super::score::lexical;
use super::tokenize::Query;
use super::{by_score, is_candidate, ScoreBreakdown, Scored, SearchRequest, TeammateHit};
use crate::roster::teammate::LinkWhenPredicate;
use crate::roster::ProjectFacts;

const PERSONA_SCALE: f64 = 0.5;
const PROJECT_BOOST: f64 = 0.5;
const WHEN_MATCHED: f64 = 1.5;
const WHEN_UNMATCHED: f64 = 0.5;
const TEAMMATE_LINKS: usize = 3;
const BRIEF_WEIGHT: f64 = 1.0;

fn link_type_name(link_type: LinkType) -> &'static str {
    match link_type {
        LinkType::Expects => "expects",
        LinkType::InPhase => "in_phase",
        LinkType::Conditional => "conditional",
        LinkType::MayUse => "may_use",
        LinkType::BodyRef => "body_ref",
        LinkType::Blocks => "blocks",
    }
}

fn link_weight(link_type: LinkType) -> f64 {
    match link_type {
        LinkType::Expects => 1.0,
        LinkType::InPhase => 0.8,
        LinkType::Conditional => 0.6,
        LinkType::MayUse => 0.4,
        LinkType::BodyRef => 0.2,
        LinkType::Blocks => 0.0,
    }
}

fn strongest_links<'g>(
    graph: &'g SkillGraph,
    teammate: &'g str,
) -> BTreeMap<&'g str, &'g TeammateLink> {
    let mut best: BTreeMap<&str, &TeammateLink> = BTreeMap::new();
    for link in graph.links_of(teammate) {
        let keep = best
            .get(link.skill.as_str())
            .is_some_and(|b| link_weight(b.link_type) >= link_weight(link.link_type));
        if !keep {
            best.insert(&link.skill, link);
        }
    }
    best
}

fn project_glob<'g>(graph: &'g SkillGraph, id: &str, facts: &ProjectFacts) -> Option<&'g str> {
    graph
        .links
        .iter()
        .filter(|l| l.skill == id)
        .flat_map(|l| l.when.iter())
        .find_map(|p| match p {
            LinkWhenPredicate::FileGlob(glob) if facts.has_match(glob) => Some(glob.as_str()),
            _ => None,
        })
}

pub(super) fn seeds(
    graph: &SkillGraph,
    index: &Index,
    query: &Query,
    request: &SearchRequest,
) -> BTreeMap<String, Scored> {
    let persona = request
        .persona
        .as_deref()
        .map(|name| (name, strongest_links(graph, name)));
    let mut out = BTreeMap::new();
    for (id, cues) in &index.cues {
        let mut s = Scored {
            lexical: lexical(index, cues, query),
            ..Scored::default()
        };
        s.components.lexical = s.lexical.raw;
        s.components.specificity = s.lexical.weighted - s.lexical.raw;
        if let Some((name, link)) = persona
            .as_ref()
            .and_then(|(name, links)| links.get(id.as_str()).map(|l| (name, l)))
        {
            s.components.persona = link_weight(link.link_type) * PERSONA_SCALE;
            s.persona = Some(format!("persona {name} {}", link_type_name(link.link_type)));
        }
        if let Some(glob) = request
            .project
            .as_ref()
            .and_then(|facts| project_glob(graph, id, facts))
        {
            s.components.project = PROJECT_BOOST;
            s.project = Some(format!("project matches {glob}"));
        }
        out.insert(id.clone(), s);
    }
    out
}

fn when_factor(link: &TeammateLink, query: &Query, project: Option<&ProjectFacts>) -> f64 {
    let conditions: Vec<&LinkWhenPredicate> = link
        .when
        .iter()
        .filter(|p| **p != LinkWhenPredicate::Always)
        .collect();
    if conditions.is_empty() {
        return 1.0;
    }
    let matched = conditions.iter().any(|p| match p {
        LinkWhenPredicate::FileGlob(glob) => project.is_some_and(|f| f.has_match(glob)),
        LinkWhenPredicate::TicketKeyword(text) | LinkWhenPredicate::Event(text) => {
            query.holds_all(text)
        }
        LinkWhenPredicate::Phase(phase) => query.words.contains(phase.as_str()),
        LinkWhenPredicate::Always => true,
    });
    if matched {
        WHEN_MATCHED
    } else {
        WHEN_UNMATCHED
    }
}

struct Briefs {
    words: BTreeMap<String, BTreeSet<String>>,
    counts: BTreeMap<String, usize>,
}

impl Briefs {
    fn build(graph: &SkillGraph) -> Briefs {
        let words: BTreeMap<String, BTreeSet<String>> = graph
            .teammates
            .values()
            .map(|t| {
                let cue = Cue::new(CueKind::Text, String::new(), &t.brief_description);
                (t.name.clone(), cue.words)
            })
            .collect();
        let mut counts = BTreeMap::new();
        for word in words.values().flatten() {
            *counts.entry(word.clone()).or_insert(0) += 1;
        }
        Briefs { words, counts }
    }

    fn score(&self, name: &str, query: &Query) -> (f64, f64) {
        let Some(words) = self.words.get(name) else {
            return (0.0, 0.0);
        };
        let matched: Vec<&String> = query.words.iter().filter(|w| words.contains(*w)).collect();
        let weighted: f64 = matched.iter().map(|w| 1.0 / self.counts[*w] as f64).sum();
        (
            matched.len() as f64,
            BRIEF_WEIGHT * weighted / query.words.len().max(1) as f64,
        )
    }
}

struct Ranking<'a> {
    graph: &'a SkillGraph,
    scored: &'a BTreeMap<String, Scored>,
    query: &'a Query,
    project: Option<&'a ProjectFacts>,
    briefs: &'a Briefs,
}

struct LinkUse {
    total: f64,
    components: ScoreBreakdown,
    label: String,
}

fn link_uses(r: &Ranking, name: &str) -> Vec<LinkUse> {
    let mut used = Vec::new();
    for (skill, link) in strongest_links(r.graph, name) {
        let Some(s) = r.scored.get(skill).filter(|s| is_candidate(s)) else {
            continue;
        };
        let relevance = ScoreBreakdown {
            persona: 0.0,
            ..s.components
        };
        let factor = link_weight(link.link_type) * when_factor(link, r.query, r.project);
        let mut components = ScoreBreakdown::default();
        components.add_scaled(&relevance, factor);
        used.push(LinkUse {
            total: components.total(),
            components,
            label: format!("{skill} ({})", link_type_name(link.link_type)),
        });
    }
    used.sort_by(|a, b| {
        b.total
            .total_cmp(&a.total)
            .then_with(|| a.label.cmp(&b.label))
    });
    used.truncate(TEAMMATE_LINKS);
    used
}

fn teammate_hit(r: &Ranking, name: &str) -> Option<TeammateHit> {
    let used = link_uses(r, name);
    let mut components = ScoreBreakdown::default();
    for u in &used {
        components.add_scaled(&u.components, 1.0);
    }
    let (raw, weighted) = r.briefs.score(name, r.query);
    components.lexical += raw;
    components.specificity += weighted - raw;
    let score = components.total();
    if score <= 0.0 {
        return None;
    }
    let mut reason: Vec<String> = Vec::new();
    if !used.is_empty() {
        let named: Vec<&str> = used.iter().map(|u| u.label.as_str()).collect();
        reason.push(format!("links {}", named.join(", ")));
    }
    if weighted > 0.0 {
        reason.push("brief_description matches".to_owned());
    }
    Some(TeammateHit {
        node: teammate_node(name),
        name: name.to_owned(),
        score,
        components,
        reason: reason.join("; "),
    })
}

pub(super) fn teammate_hits(
    graph: &SkillGraph,
    scored: &BTreeMap<String, Scored>,
    query: &Query,
    request: &SearchRequest,
) -> Vec<TeammateHit> {
    let briefs = Briefs::build(graph);
    let r = Ranking {
        graph,
        scored,
        query,
        project: request.project.as_ref(),
        briefs: &briefs,
    };
    let mut hits: Vec<TeammateHit> = graph
        .teammates
        .keys()
        .filter_map(|name| teammate_hit(&r, name))
        .collect();
    hits.sort_by(by_score(|h: &TeammateHit| h.score, |h| &h.name));
    hits.truncate(request.teammate_limit);
    hits
}
