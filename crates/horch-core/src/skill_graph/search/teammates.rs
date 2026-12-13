use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{LinkType, SkillGraph, TeammateLink, TeammateNode};
use super::super::schema::teammate_node;
use super::index::{domain_of, Corpus, Doc, Field};
use super::params::{
    link_weight, ELIGIBLE_IDENTITY_WORDS, FALLBACKS, PERSONA_SCALE, PROJECT_BOOST,
    QUERY_SHARE_EXPONENT, START_TOGETHER_LIMIT, START_TOGETHER_SHARE, TEAMMATE_LINKS,
    TEAMMATE_TEXT_WEIGHT, UNNAMED_DOMAIN_FACTOR, WHEN_MATCHED, WHEN_UNMATCHED,
};
use super::score::{text_match, TextMatch};
use super::tokenize::Query;
use super::{
    by_score, is_candidate, Detail, LeftOut, LeftOutReason, ScoreBreakdown, Scored, SearchRequest,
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

fn strongest_link_ids<'g>(graph: &'g SkillGraph, teammate: &str) -> BTreeMap<&'g str, usize> {
    let mut best: BTreeMap<&str, usize> = BTreeMap::new();
    for (at, link) in graph.links.iter().enumerate() {
        if link.teammate != teammate {
            continue;
        }
        let keep = best
            .get(link.skill.as_str())
            .is_some_and(|&b| link_weight(graph.links[b].link_type) >= link_weight(link.link_type));
        if !keep {
            best.insert(&link.skill, at);
        }
    }
    best
}

fn strongest_links<'g>(
    graph: &'g SkillGraph,
    teammate: &str,
) -> BTreeMap<&'g str, &'g TeammateLink> {
    strongest_link_ids(graph, teammate)
        .into_iter()
        .map(|(skill, at)| (skill, &graph.links[at]))
        .collect()
}

pub(super) struct StrongLink {
    skill: usize,
    link: usize,
}

pub(super) fn strong_links(graph: &SkillGraph) -> Vec<Vec<StrongLink>> {
    let skill_at: BTreeMap<&str, usize> = graph
        .skills
        .keys()
        .enumerate()
        .map(|(at, id)| (id.as_str(), at))
        .collect();
    graph
        .teammates
        .keys()
        .map(|name| {
            strongest_link_ids(graph, name)
                .into_iter()
                .filter_map(|(skill, link)| {
                    let skill = *skill_at.get(skill)?;
                    Some(StrongLink { skill, link })
                })
                .collect()
        })
        .collect()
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
    detail: Detail,
) -> BTreeMap<String, Scored> {
    let persona = request
        .persona
        .as_deref()
        .map(|name| (name, strongest_links(graph, name)));
    let touched = corpus.touched(query);
    let mut unnamed = corpus.domains();
    unnamed.retain(|domain| !query.sequence.iter().any(|w| w == domain));
    let mut out = BTreeMap::new();
    for ((id, doc), touched) in corpus.docs.iter().zip(touched) {
        let mut s = Scored::default();
        if touched {
            s.text = text_match(corpus, doc, query, detail);
        }
        let project = request
            .project
            .as_ref()
            .and_then(|facts| project_glob(graph, id, facts));
        let mut factor = s.text.query_share.powf(QUERY_SHARE_EXPONENT);
        let link = persona
            .as_ref()
            .and_then(|(name, links)| links.get(id.as_str()).map(|l| (name, l)));
        let in_scope = project.is_some() || link.is_some();
        if !in_scope && unnamed.contains(domain_of(id)) {
            factor *= UNNAMED_DOMAIN_FACTOR;
        }
        s.components.lexical = factor * s.text.words;
        s.components.specificity = factor * s.text.phrases;
        if let Some((name, link)) = link {
            s.components.persona = link_weight(link.link_type) * PERSONA_SCALE;
            s.persona = Some(format!("persona {name} {}", link_type_name(link.link_type)));
        }
        if let Some(glob) = project {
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
        LinkWhenPredicate::Phase(_) | LinkWhenPredicate::Always => false,
    };
    matched.then_some(match predicate {
        LinkWhenPredicate::FileGlob(text)
        | LinkWhenPredicate::TicketKeyword(text)
        | LinkWhenPredicate::Event(text) => text.as_str(),
        LinkWhenPredicate::Phase(phase) => phase.as_str(),
        LinkWhenPredicate::Always => "always",
    })
}

fn always_holds(predicate: &LinkWhenPredicate) -> bool {
    matches!(
        predicate,
        LinkWhenPredicate::Phase(_) | LinkWhenPredicate::Always
    )
}

fn when_state<'l>(
    link: &'l TeammateLink,
    query: &Query,
    project: Option<&ProjectFacts>,
) -> WhenState<'l> {
    if link.when.is_empty() || link.when.iter().any(always_holds) {
        return WhenState::Unconditional;
    }
    link.when
        .iter()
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
    strong: &'a [Vec<StrongLink>],
    by_skill: Vec<&'a Scored>,
    query: &'a Query,
    project: Option<&'a ProjectFacts>,
    eligibility: bool,
    detail: Detail,
}

struct LinkUse {
    total: f64,
    components: ScoreBreakdown,
    label: String,
    eligible: bool,
}

fn link_uses(r: &Ranking, teammate: usize) -> Vec<LinkUse> {
    let mut used = Vec::new();
    for strong in &r.strong[teammate] {
        let s = r.by_skill[strong.skill];
        if !is_candidate(s) {
            continue;
        }
        let link = &r.graph.links[strong.link];
        let skill = link.skill.as_str();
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
    query
        .ids
        .words
        .iter()
        .filter(|&&id| {
            doc.posting(id).is_some_and(|p| {
                doc.word_cues(p)
                    .any(|c| c.field == Field::TeammateName || c.field == Field::BriefDescription)
            })
        })
        .count()
}

fn identity_share(r: &Ranking, name: &str) -> f64 {
    let named = identity_words(&r.corpus.docs[name], r.query);
    named as f64 / r.query.ids.words.len().max(1) as f64
}

fn class_of(eligible_link: bool, identity_words: usize) -> TeammateClass {
    if eligible_link || identity_words >= ELIGIBLE_IDENTITY_WORDS {
        TeammateClass::Eligible
    } else {
        TeammateClass::Related
    }
}

fn teammate_reason(used: &[LinkUse], text: &TextMatch) -> String {
    let mut reason: Vec<String> = Vec::new();
    if !used.is_empty() {
        let named: Vec<&str> = used.iter().map(|u| u.label.as_str()).collect();
        reason.push(format!("links {}", named.join(", ")));
    }
    reason.extend(text.reasons());
    reason.join("; ")
}

struct Candidate<'d> {
    at: usize,
    name: &'d str,
    doc: &'d Doc,
    touched: bool,
}

fn teammate_hit(r: &Ranking, c: &Candidate) -> Option<TeammateHit> {
    let (name, doc) = (c.name, c.doc);
    let mut used = link_uses(r, c.at);
    let eligible_link = used.iter().any(|u| u.eligible);
    used.truncate(TEAMMATE_LINKS);
    let mut components = ScoreBreakdown::default();
    for u in &used {
        components.add_scaled(&u.components, 1.0);
    }
    let text = if c.touched {
        text_match(r.corpus, doc, r.query, r.detail)
    } else {
        TextMatch::default()
    };
    components.lexical += TEAMMATE_TEXT_WEIGHT * text.words;
    components.specificity += TEAMMATE_TEXT_WEIGHT * text.phrases;
    let score = components.total();
    if score <= 0.0 {
        return None;
    }
    Some(TeammateHit {
        node: teammate_node(name),
        name: name.to_owned(),
        score,
        components,
        reason: r.detail.reason(|| teammate_reason(&used, &text)),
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

fn start_together(r: &Ranking, ranked: &[TeammateHit]) -> Vec<String> {
    let mut fits: Vec<(&str, f64)> = ranked
        .iter()
        .filter(|h| h.class == Some(TeammateClass::Eligible))
        .map(|h| {
            (
                h.name.as_str(),
                h.score * identity_share(r, &h.name).powf(QUERY_SHARE_EXPONENT),
            )
        })
        .filter(|(_, fit)| *fit > 0.0)
        .collect();
    fits.sort_by(by_score(|f: &(&str, f64)| f.1, |f| f.0));
    let floor = fits.first().map_or(0.0, |f| START_TOGETHER_SHARE * f.1);
    let mut kept: Vec<(&str, BTreeSet<&str>)> = Vec::new();
    for (name, _) in fits.iter().take_while(|f| f.1 >= floor) {
        let gating = gating_skills(r, name);
        let same_job = !gating.is_empty() && kept.iter().any(|(_, links)| *links == gating);
        if !same_job {
            kept.push((name, gating));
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
    strong: &[Vec<StrongLink>],
    scored: &BTreeMap<String, Scored>,
    query: &Query,
    request: &SearchRequest,
    detail: Detail,
) -> Ranked {
    let r = Ranking {
        graph,
        corpus,
        strong,
        by_skill: scored.values().collect(),
        query,
        project: request.project.as_ref(),
        eligibility: request.eligibility,
        detail,
    };
    let mut ranked = Ranked {
        teammates: Vec::new(),
        fallbacks: Vec::new(),
        left_out: None,
        start_together: Vec::new(),
    };
    let mut left_out = 0;
    let touched = corpus.touched(query);
    for (at, ((name, doc), touched)) in corpus.docs.iter().zip(touched).enumerate() {
        let place = place(request, &graph.teammates[name]);
        if let Place::LeftOut = place {
            left_out += 1;
            continue;
        }
        let candidate = Candidate {
            at,
            name,
            doc,
            touched,
        };
        let Some(mut hit) = teammate_hit(&r, &candidate) else {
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
