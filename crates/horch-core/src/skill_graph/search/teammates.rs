use std::collections::BTreeMap;

use super::super::graph::{LinkType, SkillGraph, TeammateLink};
use super::super::schema::teammate_node;
use super::index::{Corpus, Doc};
use super::params::{
    link_weight, PERSONA_SCALE, PROJECT_BOOST, TEAMMATE_LINKS, TEAMMATE_TEXT_WEIGHT, WHEN_MATCHED,
    WHEN_UNMATCHED,
};
use super::score::text_match;
use super::tokenize::Query;
use super::{by_score, is_candidate, ScoreBreakdown, Scored, SearchRequest, TeammateHit};
use crate::roster::teammate::LinkWhenPredicate;
use crate::roster::ProjectFacts;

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

pub(super) fn persona_link_names(graph: &SkillGraph, persona: &str) -> BTreeMap<String, String> {
    strongest_links(graph, persona)
        .into_iter()
        .map(|(skill, link)| (skill.to_owned(), link_type_name(link.link_type).to_owned()))
        .collect()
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
    corpus: &Corpus,
    query: &Query,
    request: &SearchRequest,
) -> BTreeMap<String, Scored> {
    let persona = request
        .persona
        .as_deref()
        .map(|name| (name, strongest_links(graph, name)));
    let mut out = BTreeMap::new();
    for (id, doc) in &corpus.docs {
        let mut s = Scored {
            text: text_match(corpus, doc, query),
            ..Scored::default()
        };
        s.components.lexical = s.text.words;
        s.components.specificity = s.text.phrases;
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

struct Ranking<'a> {
    graph: &'a SkillGraph,
    corpus: &'a Corpus,
    scored: &'a BTreeMap<String, Scored>,
    query: &'a Query,
    project: Option<&'a ProjectFacts>,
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

fn teammate_hit(r: &Ranking, name: &str, doc: &Doc) -> Option<TeammateHit> {
    let used = link_uses(r, name);
    let mut components = ScoreBreakdown::default();
    for u in &used {
        components.add_scaled(&u.components, 1.0);
    }
    let text = text_match(r.corpus, doc, r.query);
    components.lexical += TEAMMATE_TEXT_WEIGHT * text.words;
    components.specificity += TEAMMATE_TEXT_WEIGHT * text.phrases;
    let score = components.total();
    if score <= 0.0 {
        return None;
    }
    let mut reason: Vec<String> = Vec::new();
    if !used.is_empty() {
        let named: Vec<&str> = used.iter().map(|u| u.label.as_str()).collect();
        reason.push(format!("links {}", named.join(", ")));
    }
    reason.extend(text.reasons());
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
    corpus: &Corpus,
    scored: &BTreeMap<String, Scored>,
    query: &Query,
    request: &SearchRequest,
) -> Vec<TeammateHit> {
    let r = Ranking {
        graph,
        corpus,
        scored,
        query,
        project: request.project.as_ref(),
    };
    let mut hits: Vec<TeammateHit> = corpus
        .docs
        .iter()
        .filter_map(|(name, doc)| teammate_hit(&r, name, doc))
        .collect();
    hits.sort_by(by_score(|h: &TeammateHit| h.score, |h| &h.name));
    hits.truncate(request.teammate_limit);
    hits
}
