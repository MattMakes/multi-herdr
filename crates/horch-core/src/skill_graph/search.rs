use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::graph::{assemble, LinkType, SkillGraph, TeammateLink};
use super::loader::Inputs;
use super::schema::{skill_node, teammate_node, LogicGraph, SkillEdgeType};
use crate::roster::teammate::LinkWhenPredicate;
use crate::roster::ProjectFacts;

const DAMPING: f64 = 0.5;
const PERSONA_SCALE: f64 = 0.5;
const PROJECT_BOOST: f64 = 0.5;
const REVERSE_DEPENDS_ON: f64 = 0.5;
const WHEN_MATCHED: f64 = 1.5;
const WHEN_UNMATCHED: f64 = 0.5;
const REASON_CUES: usize = 2;
const REASON_SKILLS: usize = 3;

const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "an", "and", "any", "are", "as", "at", "be", "been",
    "but", "by", "can", "do", "does", "for", "from", "has", "have", "how", "i", "if", "in", "into",
    "is", "it", "its", "me", "my", "no", "not", "of", "on", "or", "our", "should", "so", "some",
    "than", "that", "the", "their", "them", "then", "there", "these", "this", "those", "to", "too",
    "up", "us", "was", "we", "were", "what", "when", "where", "which", "while", "who", "why",
    "will", "with", "would", "you", "your",
];

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub persona: Option<String>,
    pub project: Option<ProjectFacts>,
    pub skill_limit: usize,
    pub teammate_limit: usize,
}

impl SearchRequest {
    pub fn new(query: &str) -> SearchRequest {
        SearchRequest {
            query: query.to_owned(),
            persona: None,
            project: None,
            skill_limit: 10,
            teammate_limit: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct ScoreBreakdown {
    pub lexical: f64,
    pub specificity: f64,
    pub graph: f64,
    pub persona: f64,
    pub project: f64,
}

impl ScoreBreakdown {
    pub fn total(&self) -> f64 {
        self.lexical + self.specificity + self.graph + self.persona + self.project
    }

    fn seed(&self) -> f64 {
        self.lexical + self.specificity + self.persona + self.project
    }

    fn add_scaled(&mut self, other: &ScoreBreakdown, factor: f64) {
        self.lexical += other.lexical * factor;
        self.specificity += other.specificity * factor;
        self.graph += other.graph * factor;
        self.persona += other.persona * factor;
        self.project += other.project * factor;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillHit {
    pub node: String,
    pub id: String,
    pub score: f64,
    pub components: ScoreBreakdown,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeammateHit {
    pub node: String,
    pub name: String,
    pub score: f64,
    pub components: ScoreBreakdown,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchResponse {
    pub skills: Vec<SkillHit>,
    pub teammates: Vec<TeammateHit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    UnknownPersona(String),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchError::UnknownPersona(name) => write!(f, "no teammate '{name}' in the roster"),
        }
    }
}

impl std::error::Error for SearchError {}

pub fn tokenize(text: &str) -> Vec<String> {
    text.to_ascii_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .map(|t| t.trim_matches('-'))
        .filter(|t| !t.is_empty() && !STOP_WORDS.contains(t))
        .map(str::to_owned)
        .collect()
}

fn expanded(tokens: &[String]) -> Vec<String> {
    tokens
        .iter()
        .flat_map(|t| t.split('-').filter(|p| !p.is_empty()).map(str::to_owned))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CueKind {
    Id,
    Trigger,
    Topic,
    Text,
}

impl CueKind {
    fn weight(self) -> f64 {
        match self {
            CueKind::Id => 3.0,
            CueKind::Trigger | CueKind::Topic => 2.0,
            CueKind::Text => 1.0,
        }
    }

    fn has_phrase(self) -> bool {
        self != CueKind::Text
    }
}

struct Cue {
    kind: CueKind,
    label: String,
    words: BTreeSet<String>,
    phrase: Vec<String>,
}

impl Cue {
    fn new(kind: CueKind, label: String, text: &str) -> Cue {
        let tokens = tokenize(text);
        let phrase = expanded(&tokens);
        let words = tokens.iter().chain(phrase.iter()).cloned().collect();
        Cue {
            kind,
            label,
            words,
            phrase,
        }
    }
}

fn trigger_label(phrase: &str, depth: u32) -> String {
    if depth == 0 {
        format!("trigger \"{phrase}\"")
    } else {
        format!("deep trigger \"{phrase}\" (depth {depth})")
    }
}

fn logic_cues(logic: &LogicGraph, cues: &mut Vec<Cue>) {
    cues.push(Cue::new(CueKind::Text, "intent".into(), &logic.intent));
    for t in &logic.triggers {
        let label = trigger_label(&t.phrase, t.depth);
        cues.push(Cue::new(CueKind::Trigger, label.clone(), &t.phrase));
        cues.push(Cue::new(CueKind::Text, label, &t.when));
    }
    for step in logic.steps() {
        let label = format!("step {} when \"{}\"", step.id, step.when);
        cues.push(Cue::new(CueKind::Text, label, &step.when));
    }
    for topic in &logic.topics {
        for trigger in &topic.triggers {
            let label = format!("topic {} trigger \"{trigger}\"", topic.id);
            cues.push(Cue::new(CueKind::Topic, label, trigger));
        }
    }
}

fn link_cues(link: &TeammateLink, cues: &mut Vec<Cue>) {
    for predicate in &link.when {
        let text = match predicate {
            LinkWhenPredicate::TicketKeyword(text) | LinkWhenPredicate::Event(text) => text,
            _ => continue,
        };
        let label = format!("teammate {} when \"{text}\"", link.teammate);
        cues.push(Cue::new(CueKind::Text, label, text));
    }
}

fn skill_cues(inputs: &Inputs, graph: &SkillGraph, id: &str) -> Vec<Cue> {
    let mut cues = vec![Cue::new(CueKind::Id, format!("id \"{id}\""), id)];
    if let Some(entry) = inputs.catalog.lookup(id) {
        cues.push(Cue::new(
            CueKind::Text,
            "description".into(),
            &entry.description,
        ));
    }
    if let Some(logic) = graph.skills.get(id).and_then(|n| n.logic.as_ref()) {
        logic_cues(logic, &mut cues);
    }
    for link in graph.links.iter().filter(|l| l.skill == id) {
        link_cues(link, &mut cues);
    }
    cues
}

struct Index {
    cues: BTreeMap<String, Vec<Cue>>,
    counts: BTreeMap<String, usize>,
}

impl Index {
    fn build(inputs: &Inputs, graph: &SkillGraph) -> Index {
        let cues: BTreeMap<String, Vec<Cue>> = graph
            .skills
            .keys()
            .map(|id| (id.clone(), skill_cues(inputs, graph, id)))
            .collect();
        let mut counts = BTreeMap::new();
        for skill in cues.values() {
            let words: BTreeSet<&String> = skill.iter().flat_map(|c| c.words.iter()).collect();
            for word in words {
                *counts.entry(word.clone()).or_insert(0) += 1;
            }
        }
        Index { cues, counts }
    }

    fn specificity(&self, word: &str) -> f64 {
        self.counts.get(word).map_or(0.0, |n| 1.0 / *n as f64)
    }
}

struct Query {
    words: BTreeSet<String>,
    sequence: Vec<String>,
}

impl Query {
    fn new(text: &str) -> Query {
        let tokens = tokenize(text);
        Query {
            sequence: expanded(&tokens),
            words: tokens.into_iter().collect(),
        }
    }

    fn holds_phrase(&self, phrase: &[String]) -> bool {
        phrase.len() >= 2 && self.sequence.windows(phrase.len()).any(|w| w == phrase)
    }

    fn holds_all(&self, text: &str) -> bool {
        let words = tokenize(text);
        !words.is_empty() && words.iter().all(|w| self.words.contains(w))
    }
}

#[derive(Default)]
struct CueMatch {
    raw: f64,
    weighted: f64,
    words: Vec<String>,
}

#[derive(Default)]
struct Lexical {
    raw: f64,
    weighted: f64,
    reason: Vec<(String, CueMatch)>,
}

fn best_cue<'c>(cues: &'c [Cue], word: &str) -> Option<&'c Cue> {
    cues.iter()
        .filter(|c| c.words.contains(word))
        .fold(None, |best: Option<&Cue>, c| match best {
            Some(b) if b.kind.weight() >= c.kind.weight() => Some(b),
            _ => Some(c),
        })
}

fn lexical(index: &Index, cues: &[Cue], query: &Query) -> Lexical {
    let mut matches: BTreeMap<&str, CueMatch> = BTreeMap::new();
    for word in &query.words {
        let Some(cue) = best_cue(cues, word) else {
            continue;
        };
        let m = matches.entry(cue.label.as_str()).or_default();
        m.raw += cue.kind.weight();
        m.weighted += cue.kind.weight() * index.specificity(word);
        m.words.push(word.clone());
    }
    for cue in cues
        .iter()
        .filter(|c| c.kind.has_phrase() && query.holds_phrase(&c.phrase))
    {
        let m = matches.entry(cue.label.as_str()).or_default();
        m.raw += cue.phrase.len() as f64;
        m.weighted += cue.phrase.iter().map(|w| index.specificity(w)).sum::<f64>();
        m.words.push(format!("\"{}\"", cue.phrase.join(" ")));
    }
    let mut out = Lexical::default();
    for (label, m) in matches {
        out.raw += m.raw;
        out.weighted += m.weighted;
        out.reason.push((label.to_owned(), m));
    }
    out.reason
        .sort_by(|a, b| b.1.weighted.total_cmp(&a.1.weighted).then(a.0.cmp(&b.0)));
    out
}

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

#[derive(Default)]
struct Scored {
    components: ScoreBreakdown,
    lexical: Lexical,
    persona: Option<String>,
    project: Option<String>,
    graph: Option<Inflow>,
}

fn seeds(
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

struct Arc {
    from: String,
    to: String,
    weight: f64,
    label: String,
}

fn arcs_of(graph: &SkillGraph) -> Vec<Arc> {
    let mut keyed: BTreeMap<(String, String, String), f64> = BTreeMap::new();
    for (id, node) in &graph.skills {
        let Some(logic) = &node.logic else { continue };
        for edge in &logic.skill_links {
            if edge.target == *id || !graph.skills.contains_key(&edge.target) {
                continue;
            }
            for (from, to, weight, label) in edge_arcs(id, &edge.target, edge.edge_type) {
                keyed.insert((from.to_owned(), to.to_owned(), label), weight);
            }
        }
    }
    keyed
        .into_iter()
        .map(|((from, to, label), weight)| Arc {
            from,
            to,
            weight,
            label,
        })
        .collect()
}

fn edge_arcs<'a>(
    a: &'a str,
    b: &'a str,
    edge: SkillEdgeType,
) -> Vec<(&'a str, &'a str, f64, String)> {
    match edge {
        SkillEdgeType::DependsOn => vec![
            (a, b, 1.0, format!("depends_on: needed by {a}")),
            (
                b,
                a,
                REVERSE_DEPENDS_ON,
                format!("depends_on: builds on {b}"),
            ),
        ],
        other => {
            let (name, weight) = match other {
                SkillEdgeType::Specializes => ("specializes", 1.0),
                SkillEdgeType::ComposesWith => ("composes_with", 1.0),
                SkillEdgeType::SimilarTo => ("similar_to", 1.0),
                _ => ("conflicts_with", -1.0),
            };
            vec![
                (a, b, weight, format!("{name} link from {a}")),
                (b, a, weight, format!("{name} link from {b}")),
            ]
        }
    }
}

struct Inflow {
    amount: f64,
    label: String,
}

fn hop(
    arcs: &[Arc],
    mass: &BTreeMap<String, f64>,
    factor: f64,
    inflow: &mut BTreeMap<String, Inflow>,
) -> BTreeMap<String, f64> {
    let mut next: BTreeMap<String, f64> = BTreeMap::new();
    for arc in arcs {
        let source = mass.get(&arc.from).copied().unwrap_or(0.0).max(0.0);
        if source == 0.0 {
            continue;
        }
        let amount = source * arc.weight;
        *next.entry(arc.to.clone()).or_insert(0.0) += amount;
        let stronger = inflow
            .get(&arc.to)
            .is_none_or(|i| (amount * factor).abs() > i.amount.abs());
        if stronger {
            let label = arc.label.clone();
            inflow.insert(
                arc.to.clone(),
                Inflow {
                    amount: amount * factor,
                    label,
                },
            );
        }
    }
    next
}

fn propagate(graph: &SkillGraph, scored: &mut BTreeMap<String, Scored>) {
    let arcs = arcs_of(graph);
    let seed: BTreeMap<String, f64> = scored
        .iter()
        .map(|(id, s)| (id.clone(), s.components.seed()))
        .collect();
    let mut inflow = BTreeMap::new();
    let first = hop(&arcs, &seed, DAMPING, &mut inflow);
    let second = hop(&arcs, &first, DAMPING * DAMPING, &mut inflow);
    for (id, s) in scored.iter_mut() {
        let one = first.get(id).copied().unwrap_or(0.0);
        let two = second.get(id).copied().unwrap_or(0.0);
        s.components.graph = DAMPING * one + DAMPING * DAMPING * two;
        s.graph = inflow.remove(id);
    }
}

fn skill_reason(s: &Scored) -> String {
    let mut parts: Vec<String> = s
        .lexical
        .reason
        .iter()
        .take(REASON_CUES)
        .map(|(label, m)| format!("{label} matches {}", m.words.join(", ")))
        .collect();
    if let Some(inflow) = s.graph.as_ref().filter(|_| s.components.graph != 0.0) {
        parts.push(inflow.label.clone());
    }
    parts.extend(s.persona.iter().cloned());
    parts.extend(s.project.iter().cloned());
    parts.join("; ")
}

fn is_candidate(s: &Scored) -> bool {
    s.components.seed() > 0.0 || s.components.graph > 0.0
}

fn by_score<T>(
    score: impl Fn(&T) -> f64,
    name: impl Fn(&T) -> &str,
) -> impl Fn(&T, &T) -> std::cmp::Ordering {
    move |a, b| {
        score(b)
            .total_cmp(&score(a))
            .then_with(|| name(a).cmp(name(b)))
    }
}

fn skill_hits(scored: &BTreeMap<String, Scored>, limit: usize) -> Vec<SkillHit> {
    let mut hits: Vec<SkillHit> = scored
        .iter()
        .filter(|(_, s)| is_candidate(s))
        .map(|(id, s)| SkillHit {
            node: skill_node(id),
            id: id.clone(),
            score: s.components.total(),
            components: s.components,
            reason: skill_reason(s),
        })
        .collect();
    hits.sort_by(by_score(|h: &SkillHit| h.score, |h| &h.id));
    hits.truncate(limit);
    hits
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

fn teammate_hit(
    graph: &SkillGraph,
    name: &str,
    scored: &BTreeMap<String, Scored>,
    query: &Query,
    project: Option<&ProjectFacts>,
) -> Option<TeammateHit> {
    let mut components = ScoreBreakdown::default();
    let mut used: Vec<(f64, String)> = Vec::new();
    for (skill, link) in strongest_links(graph, name) {
        let Some(s) = scored.get(skill) else { continue };
        let relevance = ScoreBreakdown {
            persona: 0.0,
            ..s.components
        };
        let total = relevance.total();
        if total <= 0.0 {
            continue;
        }
        let factor = link_weight(link.link_type) * when_factor(link, query, project);
        components.add_scaled(&relevance, factor);
        used.push((
            total * factor,
            format!("{skill} ({})", link_type_name(link.link_type)),
        ));
    }
    let score = components.total();
    if score <= 0.0 {
        return None;
    }
    used.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let named: Vec<String> = used.into_iter().take(REASON_SKILLS).map(|u| u.1).collect();
    Some(TeammateHit {
        node: teammate_node(name),
        name: name.to_owned(),
        score,
        components,
        reason: format!("links {}", named.join(", ")),
    })
}

fn teammate_hits(
    graph: &SkillGraph,
    scored: &BTreeMap<String, Scored>,
    query: &Query,
    request: &SearchRequest,
) -> Vec<TeammateHit> {
    let mut hits: Vec<TeammateHit> = graph
        .teammates
        .keys()
        .filter_map(|name| teammate_hit(graph, name, scored, query, request.project.as_ref()))
        .collect();
    hits.sort_by(by_score(|h: &TeammateHit| h.score, |h| &h.name));
    hits.truncate(request.teammate_limit);
    hits
}

pub fn search(inputs: &Inputs, request: &SearchRequest) -> Result<SearchResponse, SearchError> {
    let graph = assemble(inputs);
    if let Some(name) = &request.persona {
        if !graph.teammates.contains_key(name) {
            return Err(SearchError::UnknownPersona(name.clone()));
        }
    }
    let index = Index::build(inputs, &graph);
    let query = Query::new(&request.query);
    let mut scored = seeds(&graph, &index, &query, request);
    propagate(&graph, &mut scored);
    Ok(SearchResponse {
        skills: skill_hits(&scored, request.skill_limit),
        teammates: teammate_hits(&graph, &scored, &query, request),
    })
}
