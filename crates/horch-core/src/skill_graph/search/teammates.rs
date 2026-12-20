use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{LinkType, SkillGraph, TeammateLink, TeammateNode};
use super::super::schema::teammate_node;
use super::index::{Corpus, Doc, Field};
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
use crate::roster::{Phase, ProjectFacts};
use crate::taskledger::model::WorkKind;

pub fn ticket_query(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut in_goal = false;
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("# ") {
            kept.push(title.trim());
            in_goal = false;
        } else if let Some(heading) = line.strip_prefix("## ") {
            in_goal = heading.trim().eq_ignore_ascii_case("goal");
        } else if in_goal {
            kept.push(line);
        }
    }
    if kept.is_empty() {
        return text.to_owned();
    }
    kept.join("\n").trim().to_owned()
}

fn phases_of(kind: WorkKind) -> &'static [Phase] {
    match kind {
        WorkKind::Feature | WorkKind::Refactor | WorkKind::Docs => &[Phase::Implementation],
        WorkKind::Quality | WorkKind::Security => &[Phase::Implementation, Phase::Validation],
        WorkKind::Report => &[Phase::Research, Phase::Plan],
        WorkKind::Creative => &[
            Phase::Research,
            Phase::Plan,
            Phase::Implementation,
            Phase::Validation,
        ],
    }
}

fn fits_kind(kind: Option<WorkKind>, phase: Option<Phase>) -> bool {
    match (kind, phase) {
        (Some(kind), Some(phase)) => phases_of(kind).contains(&phase),
        _ => true,
    }
}

fn misses_project(node: &TeammateNode, facts: Option<&ProjectFacts>) -> bool {
    facts.is_some_and(|facts| {
        !node.offer_when.is_empty() && !node.offer_when.iter().any(|p| facts.has_match(p))
    })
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
    let unnamed = corpus.unnamed_domains(query);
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
        if !in_scope && unnamed.holds(graph, id, query) {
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
        let state = when_state(link, r.query, r.project);
        let factor = link_weight(link.link_type) * when_factor(&state);
        let mut components = ScoreBreakdown::default();
        components.add_scaled(&s.components, factor);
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
    components.project = used
        .iter()
        .map(|u| u.components.project)
        .fold(0.0, f64::max);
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
    Skipped,
    LeftOut,
    Fallback,
    Main,
}

fn place(request: &SearchRequest, node: &TeammateNode) -> Place {
    if !fits_kind(request.work_kind, node.phase) {
        return Place::Skipped;
    }
    if !request.eligibility {
        if misses_project(node, request.project.as_ref()) {
            return Place::Skipped;
        }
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
        match place {
            Place::Skipped => continue,
            Place::LeftOut => {
                left_out += 1;
                continue;
            }
            Place::Fallback | Place::Main => {}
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
            Place::Skipped | Place::LeftOut => {}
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::super::params::{PROJECT_BOOST, UNNAMED_DOMAIN_FACTOR};
    use super::super::{ticket_query, SearchRequest, SearchResponse, Searcher, WordListSource};
    use crate::roster::ProjectFacts;
    use crate::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
    use crate::taskledger::model::WorkKind;

    struct Fixture {
        _tmp: tempfile::TempDir,
        skills: PathBuf,
        teammates: PathBuf,
    }

    impl Fixture {
        fn new() -> Fixture {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().to_path_buf();
            let fixture = Fixture {
                _tmp: tmp,
                skills: root.join("skills"),
                teammates: root.join("teammates"),
            };
            std::fs::create_dir_all(&fixture.skills).unwrap();
            std::fs::create_dir_all(&fixture.teammates).unwrap();
            fixture
        }

        fn skill(&self, id: &str, description: &str, category: &str) {
            let dir = self.skills.join(id);
            std::fs::create_dir_all(dir.join("graph")).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {id}\ndescription: {description}\n---\n# {id}\n"),
            )
            .unwrap();
            std::fs::write(
                dir.join("graph/logic.yaml"),
                format!(
                    "schema_version: 1\nskill: {id}\nsource_digest: x\nkind: procedure\nintent: {description}\ncategory: {category}\ntriggers: []\n"
                ),
            )
            .unwrap();
        }

        fn teammate(&self, name: &str, brief: &str, front: &str) {
            std::fs::write(
                self.teammates.join(format!("{name}.md")),
                format!("---\nname: {name}\nbrief_description: {brief}\nagent: claude\nmodel: opus\n{front}---\nbody\n"),
            )
            .unwrap();
        }

        fn searcher(&self) -> Searcher {
            let mut inputs = Inputs::load(
                SkillsFrom::Dir(&self.skills),
                TeammatesFrom::Dir(&self.teammates),
            )
            .unwrap();
            inputs.word_lists = WordListSource::new(
                Path::new("fixture/synonyms.yaml"),
                "schema_version: 1\nsynonyms: []\nfold_exceptions: []\n",
            );
            Searcher::new(&inputs)
        }

        fn search(&self, request: &SearchRequest) -> SearchResponse {
            self.searcher().search(request).unwrap()
        }
    }

    fn names(response: &SearchResponse) -> Vec<&str> {
        response.teammates.iter().map(|t| t.name.as_str()).collect()
    }

    const TICKET: &str = "# 7: Tune the kiwi press\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `durian-dev`\n**Kind:** feature\n**Skills:** `durian-care`\n**Own:** `src/durian.rs`\n**Check:** `cargo test durian`\n\n## Goal\n\nMake the kiwi press faster.\n\n## Steps\n\n1. Read the durian notes.\n";

    #[test]
    fn fu_b08_a_ticket_query_keeps_only_the_title_and_the_goal() {
        let query = ticket_query(TICKET);
        assert!(query.contains("Tune the kiwi press"), "{query}");
        assert!(query.contains("Make the kiwi press faster."), "{query}");
        assert!(!query.contains("durian"), "{query}");
        assert!(!query.contains("horch-ticket"), "{query}");
    }

    #[test]
    fn fu_b08_a_text_with_no_title_and_no_goal_stays_whole() {
        assert_eq!(ticket_query("kiwi press"), "kiwi press");
    }

    #[test]
    fn fu_b08_a_persona_named_only_in_the_field_block_does_not_match() {
        let f = Fixture::new();
        f.skill("kiwi-press", "Press kiwi fruit.", "general");
        f.teammate("kiwi-dev", "Kiwi presses.", "skills: [kiwi-press]\n");
        f.teammate("durian-dev", "Durian orchards.", "skills: []\n");
        let response = f.search(&SearchRequest::new(&ticket_query(TICKET)));
        assert_eq!(names(&response), ["kiwi-dev"]);
    }

    fn stack_fixture() -> Fixture {
        let f = Fixture::new();
        for id in ["mango-a", "mango-b", "mango-c"] {
            f.skill(id, "Mango work.", "general");
        }
        f.teammate(
            "stack-dev",
            "A stack teammate.",
            "skills_when:\n  \"*.mango\": [mango-a, mango-b, mango-c]\n",
        );
        f
    }

    #[test]
    fn fu_b09_the_project_boost_counts_once_per_teammate() {
        let f = stack_fixture();
        let mut request = SearchRequest::new("mango work");
        request.project = Some(ProjectFacts::from_names(["game.mango"]));
        let response = f.search(&request);
        let hit = &response.teammates[0];
        assert_eq!(hit.name, "stack-dev");
        assert!(hit.components.project > 0.0, "{hit:?}");
        assert!(hit.components.project <= PROJECT_BOOST, "{hit:?}");
    }

    fn phase_fixture() -> Fixture {
        let f = Fixture::new();
        f.skill("lime-juice", "Squeeze lime juice.", "general");
        for (name, front) in [
            ("builder", "phase: implementation\n"),
            ("checker", "phase: validation\n"),
            ("planner", "phase: plan\n"),
            ("anyone", ""),
        ] {
            f.teammate(
                name,
                "Lime work.",
                &format!("{front}skills: [lime-juice]\n"),
            );
        }
        f
    }

    fn ranked_for(f: &Fixture, kind: Option<WorkKind>) -> Vec<String> {
        let mut request = SearchRequest::new("squeeze lime juice");
        request.work_kind = kind;
        let mut names: Vec<String> = names(&f.search(&request))
            .into_iter()
            .map(str::to_owned)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn fu_b10_a_teammate_node_carries_its_phase() {
        let f = phase_fixture();
        let searcher = f.searcher();
        let phase = searcher.graph().teammates["checker"].phase;
        assert_eq!(phase, Some(crate::roster::Phase::Validation));
        assert_eq!(searcher.graph().teammates["anyone"].phase, None);
    }

    #[test]
    fn fu_b10_the_work_kind_filters_teammates_by_phase() {
        let f = phase_fixture();
        assert_eq!(
            ranked_for(&f, None),
            ["anyone", "builder", "checker", "planner"]
        );
        for kind in [WorkKind::Feature, WorkKind::Refactor, WorkKind::Docs] {
            assert_eq!(
                ranked_for(&f, Some(kind)),
                ["anyone", "builder"],
                "{kind:?}"
            );
        }
        for kind in [WorkKind::Quality, WorkKind::Security] {
            assert_eq!(
                ranked_for(&f, Some(kind)),
                ["anyone", "builder", "checker"],
                "{kind:?}"
            );
        }
        assert_eq!(
            ranked_for(&f, Some(WorkKind::Report)),
            ["anyone", "planner"]
        );
    }

    fn category_fixture() -> Fixture {
        let f = Fixture::new();
        f.skill("kumquat-x", "Slice papaya fruit.", "audio");
        f.skill("guava-x", "Slice papaya fruit.", "general");
        f.skill("loquat-x", "Slice papaya fruit.", "general");
        f
    }

    #[test]
    fn a_skill_of_a_software_topic_category_is_not_damped() {
        let f = Fixture::new();
        f.skill("guava-x", "Slice papaya fruit.", "general");
        for category in ["fleet", "backend", "web", "rust"] {
            f.skill(&format!("{category}-x"), "Slice papaya fruit.", category);
        }
        let response = f.search(&SearchRequest::new("slice papaya fruit"));
        let plain = skill_score(&response, "guava-x");
        assert!(plain > 0.0, "{response:?}");
        for category in ["fleet", "backend", "web", "rust"] {
            let score = skill_score(&response, &format!("{category}-x"));
            assert!((score - plain).abs() < 1e-9, "{category}: {response:?}");
        }
    }

    fn skill_score(response: &SearchResponse, id: &str) -> f64 {
        response.skills.iter().find(|s| s.id == id).unwrap().score
    }

    #[test]
    fn fu_b11_a_skill_of_an_unnamed_category_is_damped() {
        let f = category_fixture();
        let response = f.search(&SearchRequest::new("slice papaya fruit"));
        let plain = skill_score(&response, "guava-x");
        let damped = skill_score(&response, "kumquat-x");
        assert!(plain > 0.0, "{response:?}");
        assert!(
            (damped - plain * UNNAMED_DOMAIN_FACTOR).abs() < 1e-9,
            "{response:?}"
        );
        assert!((skill_score(&response, "loquat-x") - plain).abs() < 1e-9);
    }

    #[test]
    fn fu_b11_a_skill_of_a_named_category_keeps_its_score() {
        let f = category_fixture();
        let response = f.search(&SearchRequest::new("slice papaya fruit audio"));
        let plain = skill_score(&response, "guava-x");
        let named = skill_score(&response, "kumquat-x");
        assert!((named - plain).abs() < 1e-9, "{response:?}");
    }

    #[test]
    fn fu_b11_an_explicit_category_wins_over_the_id_prefix() {
        let f = Fixture::new();
        f.skill("melon-a", "Cut the rind.", "general");
        for id in ["melon-b", "melon-c", "melon-d"] {
            f.skill(id, "Cut the rind.", "audio");
        }
        f.skill("grape-e", "Cut the rind.", "general");
        let response = f.search(&SearchRequest::new("cut rind"));
        let plain = skill_score(&response, "grape-e");
        assert!(plain > 0.0, "{response:?}");
        assert!((skill_score(&response, "melon-a") - plain).abs() < 1e-9);
        let prefixed = skill_score(&response, "melon-b");
        assert!((prefixed - plain * UNNAMED_DOMAIN_FACTOR).abs() < 1e-9);
    }

    #[test]
    fn fu_b13_a_project_leaves_out_a_teammate_its_offer_globs_miss() {
        let f = Fixture::new();
        f.skill("plum-jam", "Cook plum jam.", "general");
        f.teammate(
            "engine-dev",
            "Plum jam.",
            "offer_when: [\"project.godot\"]\nskills: [plum-jam]\n",
        );
        f.teammate("jam-dev", "Plum jam.", "skills: [plum-jam]\n");
        let mut request = SearchRequest::new("cook plum jam");
        request.project = Some(ProjectFacts::from_names(["Cargo.toml"]));
        assert_eq!(names(&f.search(&request)), ["jam-dev"]);
        request.project = Some(ProjectFacts::from_names(["project.godot"]));
        let response = f.search(&request);
        let mut both = names(&response);
        both.sort();
        assert_eq!(both, ["engine-dev", "jam-dev"]);
    }
}
