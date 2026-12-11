use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::graph::{assemble, LinkType, SkillGraph, TeammateLink};
use super::loader::Inputs;
use super::schema::{skill_node, teammate_node, LogicGraph, SkillEdgeType};
use super::validate::ValidationProblem;
use crate::roster::teammate::LinkWhenPredicate;
use crate::roster::ProjectFacts;

const DAMPING: f64 = 0.5;
const PERSONA_SCALE: f64 = 0.5;
const PROJECT_BOOST: f64 = 0.5;
const REVERSE_DEPENDS_ON: f64 = 0.5;
const WHEN_MATCHED: f64 = 1.5;
const WHEN_UNMATCHED: f64 = 0.5;
const REASON_CUES: usize = 2;
const TEAMMATE_LINKS: usize = 3;
const BRIEF_WEIGHT: f64 = 1.0;

const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "an", "and", "any", "are", "as", "at", "be", "been",
    "but", "by", "can", "do", "does", "for", "from", "has", "have", "how", "i", "if", "in", "into",
    "is", "it", "its", "me", "my", "no", "not", "of", "on", "or", "our", "should", "so", "some",
    "than", "that", "the", "their", "them", "then", "there", "these", "this", "those", "to", "too",
    "up", "us", "was", "we", "were", "what", "when", "where", "which", "while", "who", "why",
    "will", "with", "would", "you", "your", "again", "against", "because", "before", "behind",
    "being", "between", "both", "could", "did", "done", "during", "each", "every", "first", "had",
    "he", "her", "here", "his", "just", "left", "made", "make", "may", "might", "more", "most",
    "must", "new", "now", "only", "other", "out", "over", "own", "per", "same", "second", "she",
    "shall", "still", "such", "they", "through", "under", "until", "used", "very", "via", "within",
    "without", "yet",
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

    fn text(&self) -> f64 {
        self.lexical + self.specificity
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
    #[serde(skip)]
    pub problems: Vec<ValidationProblem>,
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
        .filter(|t| !t.bytes().all(|b| b.is_ascii_digit()))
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
    phrases: BTreeMap<Vec<String>, usize>,
}

impl Index {
    fn build(inputs: &Inputs, graph: &SkillGraph) -> Index {
        let cues: BTreeMap<String, Vec<Cue>> = graph
            .skills
            .keys()
            .map(|id| (id.clone(), skill_cues(inputs, graph, id)))
            .collect();
        let mut counts = BTreeMap::new();
        let mut phrases = BTreeMap::new();
        for skill in cues.values() {
            let words: BTreeSet<&String> = skill.iter().flat_map(|c| c.words.iter()).collect();
            for word in words {
                *counts.entry(word.clone()).or_insert(0) += 1;
            }
            let held: BTreeSet<&Vec<String>> = skill
                .iter()
                .filter(|c| c.kind.has_phrase() && c.phrase.len() >= 2)
                .map(|c| &c.phrase)
                .collect();
            for phrase in held {
                *phrases.entry(phrase.clone()).or_insert(0) += 1;
            }
        }
        Index {
            cues,
            counts,
            phrases,
        }
    }

    fn rarity(&self, holders: Option<&usize>) -> f64 {
        let skills = self.cues.len() as f64;
        holders.map_or(0.0, |n| (1.0 + skills / *n as f64).ln())
    }

    fn specificity(&self, word: &str) -> f64 {
        self.rarity(self.counts.get(word))
    }

    fn phrase_specificity(&self, phrase: &[String]) -> f64 {
        self.rarity(self.phrases.get(phrase))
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
        m.weighted += cue.kind.weight() * index.phrase_specificity(&cue.phrase);
        m.words.push(format!("\"{}\"", cue.phrase.join(" ")));
    }
    let mut out = Lexical::default();
    for (label, m) in matches {
        out.raw += m.raw;
        out.weighted += m.weighted;
        out.reason.push((label.to_owned(), m));
    }
    out.weighted /= query.words.len().max(1) as f64;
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
    let mut degree: BTreeMap<String, usize> = BTreeMap::new();
    for (from, _, _) in keyed.keys() {
        *degree.entry(from.clone()).or_insert(0) += 1;
    }
    keyed
        .into_iter()
        .map(|((from, to, label), weight)| Arc {
            weight: weight / degree[&from] as f64,
            from,
            to,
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
        let cap = s.components.seed().max(0.0);
        s.components.graph = (DAMPING * one + DAMPING * DAMPING * two).clamp(-cap, cap);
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
    s.components.text() > 0.0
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

fn skill_hits(
    graph: &SkillGraph,
    scored: &BTreeMap<String, Scored>,
    limit: usize,
) -> Vec<SkillHit> {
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
    add_prerequisites(graph, &mut hits, limit);
    hits
}

fn prerequisites<'g>(graph: &'g SkillGraph, id: &str) -> Vec<&'g str> {
    graph
        .skills
        .get(id)
        .and_then(|n| n.logic.as_ref())
        .map(|logic| {
            logic
                .skill_links
                .iter()
                .filter(|e| e.edge_type == SkillEdgeType::DependsOn)
                .map(|e| e.target.as_str())
                .filter(|t| *t != id && graph.skills.contains_key(*t))
                .collect()
        })
        .unwrap_or_default()
}

fn add_prerequisites(graph: &SkillGraph, hits: &mut Vec<SkillHit>, limit: usize) {
    let mut at = 0;
    while at < hits.len() && hits.len() < limit {
        let parent = hits[at].clone();
        let needed = prerequisites(graph, &parent.id);
        let share = DAMPING * parent.score / needed.len().max(1) as f64;
        for target in needed {
            if hits.len() < limit && hits.iter().all(|h| h.id != target) {
                hits.push(prerequisite_hit(target, &parent.id, share));
            }
        }
        at += 1;
    }
}

fn prerequisite_hit(id: &str, parent: &str, share: f64) -> SkillHit {
    let components = ScoreBreakdown {
        graph: share,
        ..ScoreBreakdown::default()
    };
    SkillHit {
        node: skill_node(id),
        id: id.to_owned(),
        score: components.total(),
        components,
        reason: format!("prerequisite: depends_on: needed by {parent}"),
    }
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

fn teammate_hits(r: &Ranking, limit: usize) -> Vec<TeammateHit> {
    let mut hits: Vec<TeammateHit> = r
        .graph
        .teammates
        .keys()
        .filter_map(|name| teammate_hit(r, name))
        .collect();
    hits.sort_by(by_score(|h: &TeammateHit| h.score, |h| &h.name));
    hits.truncate(limit);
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
    let briefs = Briefs::build(&graph);
    let ranking = Ranking {
        graph: &graph,
        scored: &scored,
        query: &query,
        project: request.project.as_ref(),
        briefs: &briefs,
    };
    Ok(SearchResponse {
        skills: skill_hits(&graph, &scored, request.skill_limit),
        teammates: teammate_hits(&ranking, request.teammate_limit),
        problems: graph.problems.clone(),
    })
}
