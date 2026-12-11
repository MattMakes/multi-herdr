use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{LinkType, SkillGraph, TeammateLink, TeammateNode};
use super::super::schema::teammate_node;
use super::index::{Corpus, Cue, Doc, Field};
use super::params::{
    link_weight, ELIGIBLE_IDENTITY_WORDS, FALLBACKS, PERSONA_SCALE, PROJECT_BOOST,
    START_TOGETHER_IDENTITY_WORDS, START_TOGETHER_LIMIT, START_TOGETHER_SHARE, TEAMMATE_LINKS,
    TEAMMATE_TEXT_WEIGHT, WHEN_MATCHED, WHEN_UNMATCHED,
};
use super::score::text_match;
use super::tokenize::Query;
use super::{
    by_score, is_candidate, LeftOut, LeftOutReason, ScoreBreakdown, Scored, SearchRequest,
    TeammateClass, TeammateHit,
};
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

enum WhenState<'l> {
    Unconditional,
    Matched(&'l str),
    Unmatched,
}

fn matched_condition<'l>(
    predicate: &'l LinkWhenPredicate,
    query: &Query,
    project: Option<&ProjectFacts>,
) -> Option<&'l str> {
    let matched = match predicate {
        LinkWhenPredicate::FileGlob(glob) => project.is_some_and(|f| f.has_match(glob)),
        LinkWhenPredicate::TicketKeyword(text) | LinkWhenPredicate::Event(text) => {
            query.holds_all(text)
        }
        LinkWhenPredicate::Phase(phase) => query.words.contains(phase.as_str()),
        LinkWhenPredicate::Always => true,
    };
    matched.then_some(match predicate {
        LinkWhenPredicate::FileGlob(text)
        | LinkWhenPredicate::TicketKeyword(text)
        | LinkWhenPredicate::Event(text) => text.as_str(),
        LinkWhenPredicate::Phase(phase) => phase.as_str(),
        LinkWhenPredicate::Always => "always",
    })
}

fn when_state<'l>(
    link: &'l TeammateLink,
    query: &Query,
    project: Option<&ProjectFacts>,
) -> WhenState<'l> {
    let mut conditions = link
        .when
        .iter()
        .filter(|p| **p != LinkWhenPredicate::Always)
        .peekable();
    if conditions.peek().is_none() {
        return WhenState::Unconditional;
    }
    conditions
        .find_map(|p| matched_condition(p, query, project))
        .map_or(WhenState::Unmatched, WhenState::Matched)
}

fn when_factor(state: &WhenState) -> f64 {
    match state {
        WhenState::Unconditional => 1.0,
        WhenState::Matched(_) => WHEN_MATCHED,
        WhenState::Unmatched => WHEN_UNMATCHED,
    }
}

fn gives_eligible(link_type: LinkType, state: &WhenState) -> bool {
    match link_type {
        LinkType::Expects | LinkType::InPhase => true,
        LinkType::Conditional => matches!(state, WhenState::Matched(_)),
        LinkType::MayUse | LinkType::BodyRef | LinkType::Blocks => false,
    }
}

fn link_label(skill: &str, link_type: LinkType, state: &WhenState) -> String {
    let name = link_type_name(link_type);
    match state {
        WhenState::Matched(condition) => format!("{skill} ({name} when {condition})"),
        WhenState::Unconditional | WhenState::Unmatched => format!("{skill} ({name})"),
    }
}

struct Ranking<'a> {
    graph: &'a SkillGraph,
    corpus: &'a Corpus,
    scored: &'a BTreeMap<String, Scored>,
    query: &'a Query,
    project: Option<&'a ProjectFacts>,
    eligibility: bool,
}

struct LinkUse {
    total: f64,
    components: ScoreBreakdown,
    label: String,
    eligible: bool,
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
        let state = when_state(link, r.query, r.project);
        let factor = link_weight(link.link_type) * when_factor(&state);
        let mut components = ScoreBreakdown::default();
        components.add_scaled(&relevance, factor);
        used.push(LinkUse {
            total: components.total(),
            components,
            label: link_label(skill, link.link_type, &state),
            eligible: gives_eligible(link.link_type, &state),
        });
    }
    used.sort_by(|a, b| {
        b.total
            .total_cmp(&a.total)
            .then_with(|| a.label.cmp(&b.label))
    });
    used
}

fn identity_words(doc: &Doc, query: &Query) -> usize {
    let identity: Vec<&Cue> = doc
        .cues
        .iter()
        .filter(|c| c.field == Field::TeammateName || c.field == Field::BriefDescription)
        .collect();
    query
        .words
        .iter()
        .filter(|w| identity.iter().any(|c| c.holds(w)))
        .count()
}

fn class_of(eligible_link: bool, identity_words: usize) -> TeammateClass {
    if eligible_link || identity_words >= ELIGIBLE_IDENTITY_WORDS {
        TeammateClass::Eligible
    } else {
        TeammateClass::Related
    }
}

fn teammate_hit(r: &Ranking, name: &str, doc: &Doc) -> Option<TeammateHit> {
    let mut used = link_uses(r, name);
    let eligible_link = used.iter().any(|u| u.eligible);
    used.truncate(TEAMMATE_LINKS);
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
        class: r
            .eligibility
            .then(|| class_of(eligible_link, identity_words(doc, r.query))),
    })
}

pub(super) struct Ranked {
    pub(super) teammates: Vec<TeammateHit>,
    pub(super) fallbacks: Vec<TeammateHit>,
    pub(super) left_out: Option<LeftOut>,
    pub(super) start_together: Vec<String>,
}

enum Place {
    LeftOut,
    Fallback,
    Main,
}

fn place(request: &SearchRequest, node: &TeammateNode) -> Place {
    if !request.eligibility {
        return Place::Main;
    }
    if !node.offered_in(request.project.as_ref()) {
        Place::LeftOut
    } else if node.generic {
        Place::Fallback
    } else {
        Place::Main
    }
}

fn by_class_then_score(a: &TeammateHit, b: &TeammateHit) -> std::cmp::Ordering {
    a.class
        .cmp(&b.class)
        .then_with(|| by_score(|h: &TeammateHit| h.score, |h| &h.name)(a, b))
}

fn gating_skills<'g>(r: &Ranking<'g>, name: &'g str) -> BTreeSet<&'g str> {
    strongest_links(r.graph, name)
        .into_iter()
        .filter(|(_, link)| gives_eligible(link.link_type, &when_state(link, r.query, r.project)))
        .map(|(skill, _)| skill)
        .collect()
}

fn names_the_work(r: &Ranking, name: &str) -> bool {
    r.corpus
        .docs
        .get(name)
        .is_some_and(|doc| identity_words(doc, r.query) >= START_TOGETHER_IDENTITY_WORDS)
}

fn start_together(r: &Ranking, ranked: &[TeammateHit]) -> Vec<String> {
    let eligible: Vec<&TeammateHit> = ranked
        .iter()
        .filter(|h| h.class == Some(TeammateClass::Eligible))
        .collect();
    let Some(first) = eligible.first() else {
        return Vec::new();
    };
    let floor = START_TOGETHER_SHARE * first.score;
    let mut kept: Vec<(&str, BTreeSet<&str>)> = Vec::new();
    for hit in eligible.iter().take_while(|h| h.score >= floor) {
        if !names_the_work(r, &hit.name) {
            continue;
        }
        let gating = gating_skills(r, &hit.name);
        let same_job = !gating.is_empty() && kept.iter().any(|(_, links)| *links == gating);
        if !same_job {
            kept.push((&hit.name, gating));
        }
    }
    kept.into_iter()
        .take(START_TOGETHER_LIMIT)
        .map(|(name, _)| name.to_owned())
        .collect()
}

pub(super) fn teammate_hits(
    graph: &SkillGraph,
    corpus: &Corpus,
    scored: &BTreeMap<String, Scored>,
    query: &Query,
    request: &SearchRequest,
) -> Ranked {
    let r = Ranking {
        graph,
        corpus,
        scored,
        query,
        project: request.project.as_ref(),
        eligibility: request.eligibility,
    };
    let mut ranked = Ranked {
        teammates: Vec::new(),
        fallbacks: Vec::new(),
        left_out: None,
        start_together: Vec::new(),
    };
    let mut left_out = 0;
    for (name, doc) in &corpus.docs {
        let place = place(request, &graph.teammates[name]);
        if let Place::LeftOut = place {
            left_out += 1;
            continue;
        }
        let Some(mut hit) = teammate_hit(&r, name, doc) else {
            continue;
        };
        match place {
            Place::Fallback => {
                hit.class = None;
                ranked.fallbacks.push(hit);
            }
            Place::Main => ranked.teammates.push(hit),
            Place::LeftOut => {}
        }
    }
    ranked.teammates.sort_by(by_class_then_score);
    ranked.teammates.truncate(request.teammate_limit);
    ranked.start_together = start_together(&r, &ranked.teammates);
    ranked.fallbacks.sort_by(by_class_then_score);
    ranked.fallbacks.truncate(FALLBACKS);
    ranked.left_out = request.eligibility.then_some(LeftOut {
        count: left_out,
        reason: LeftOutReason::NotOffered,
    });
    ranked
}
