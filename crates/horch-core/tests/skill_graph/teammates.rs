use super::golden::{golden_queries, Needs};
use super::*;
use horch_core::skill_graph::search::{LeftOut, LeftOutReason, TeammateClass};

#[test]
fn search_persona_does_not_rank_the_teammates() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("loudness normalization");
    request.persona = Some("sec-dev".into());
    let response = f.search(&request);
    assert_eq!(response.teammates[0].name, "audio-dev");
    assert!(response
        .teammates
        .iter()
        .all(|t| t.components.persona == 0.0));
    assert!(response.teammates.iter().all(|t| t.name != "sec-dev"));
}

fn wide_and_narrow() -> Fixture {
    let f = Fixture::new();
    let wide: Vec<String> = (0..12).map(|n| format!("fruit-{n:02}")).collect();
    for id in &wide {
        f.described(id, "The plum skill.", None);
    }
    f.described("strong", "The plum pear skill.", None);
    f.teammate("wide", &format!("skills: [{}]\n", wide.join(", ")));
    f.teammate("narrow", "skills: [strong]\n");
    f.briefed_teammate(
        "durian-dev",
        "Durian orchards and harvests.",
        "skills: []\n",
    );
    f
}

fn teammate_names(response: &SearchResponse) -> Vec<&str> {
    response.teammates.iter().map(|t| t.name.as_str()).collect()
}

#[test]
fn search_scores_a_teammate_by_its_3_best_linked_skills() {
    let f = wide_and_narrow();
    let response = f.query("plum pear");
    assert_eq!(
        teammate_names(&response)[0],
        "narrow",
        "{:?}",
        response.teammates
    );
    let wide = response
        .teammates
        .iter()
        .find(|t| t.name == "wide")
        .unwrap();
    assert_eq!(
        wide.reason.matches("(expects)").count(),
        3,
        "{}",
        wide.reason
    );
}

#[test]
fn search_scores_a_teammate_by_its_brief_description() {
    let f = wide_and_narrow();
    let response = f.query("durian harvests");
    assert!(response.skills.is_empty(), "{:?}", ids(&response));
    assert_eq!(teammate_names(&response), ["durian-dev"]);
    let t = &response.teammates[0];
    assert!(t.reason.contains("brief_description"), "{}", t.reason);
    assert!((t.score - t.components.total()).abs() < 1e-9, "{t:?}");
}

#[test]
fn search_ranks_teammates_by_their_linked_skills() {
    let f = Fixture::corpus();
    let response = f.query("loudness normalization");
    let top = &response.teammates[0];
    assert_eq!(top.name, "audio-dev", "{:?}", response.teammates);
    assert_eq!(top.node, "teammate:audio-dev");
    assert!(top.reason.contains("audio-review"), "{}", top.reason);
    let response = f.query("security audit");
    let sec = response
        .teammates
        .iter()
        .position(|t| t.name == "sec-dev")
        .unwrap();
    assert_eq!(sec, 0, "{:?}", response.teammates);
}

#[test]
fn search_scores_a_teammate_by_its_persona_text() {
    let f = wide_and_narrow();
    f.persona_teammate(
        "orchard-dev",
        "A test teammate.",
        "skills: []\n",
        "You pick rambutan and lychee from the trees.",
    );
    let response = f.query("rambutan");
    assert_eq!(teammate_names(&response), ["orchard-dev"]);
    assert!(response.skills.is_empty(), "{:?}", ids(&response));
}

#[test]
fn search_gives_a_teammate_nothing_for_a_blocks_link() {
    let f = Fixture::corpus();
    f.teammate(
        "blocker",
        "skills: [code-review]\ndisabled_skills: [\"horch:audio-review\"]\n",
    );
    let response = f.query("loudness normalization");
    assert!(
        teammate_names(&response).iter().all(|t| *t != "blocker"),
        "{:?}",
        response.teammates
    );
}

fn orchard() -> Fixture {
    let f = Fixture::new();
    f.described("kiwi-check", "Check kiwi ripeness.", None);
    f.described("mango-sort", "Sort mango crates.", None);
    f.briefed_teammate(
        "hidden-dev",
        "Kiwi ripeness checks.",
        "offered: false\nskills: [kiwi-check, mango-sort]\n",
    );
    f.briefed_teammate(
        "unreal-dev",
        "Kiwi ripeness checks.",
        "offer_when: [\"*.uproject\"]\nskills: [kiwi-check, mango-sort]\n",
    );
    f.teammate("strong-dev", "skills: [kiwi-check]\n");
    f.teammate("weak-dev", "available_skills: [kiwi-check]\n");
    f.teammate(
        "cond-match-dev",
        "skills_when:\n  \"*.kiwi\": [kiwi-check]\n",
    );
    f.teammate(
        "cond-miss-dev",
        "skills_when:\n  \"*.melon\": [kiwi-check]\n",
    );
    f.briefed_teammate(
        "brief-two-dev",
        "Papaya and guava orchards.",
        "skills: []\n",
    );
    f.briefed_teammate("brief-one-dev", "Papaya groves.", "skills: []\n");
    f.briefed_teammate(
        "any-dev",
        "Kiwi ripeness and papaya guava work of any kind.",
        "generic: true\nskills: [kiwi-check, mango-sort]\n",
    );
    f
}

fn eligible_search(f: &Fixture, text: &str) -> SearchResponse {
    let mut request = SearchRequest::new(text);
    request.eligibility = true;
    request.teammate_limit = 20;
    request.project = Some(ProjectFacts::from_names(["Cargo.toml", "farm.kiwi"]));
    f.search(&request)
}

fn class_of(response: &SearchResponse, name: &str) -> Option<TeammateClass> {
    response
        .teammates
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no teammate {name} in {:?}", teammate_names(response)))
        .class
}

#[test]
fn mut_28_a_teammate_not_offered_or_off_project_is_left_out_and_counted() {
    let f = orchard();
    let response = eligible_search(&f, "kiwi ripeness");
    let names = teammate_names(&response);
    assert!(!names.contains(&"hidden-dev"), "{names:?}");
    assert!(!names.contains(&"unreal-dev"), "{names:?}");
    assert_eq!(
        response.left_out,
        Some(LeftOut {
            count: 2,
            reason: LeftOutReason::NotOffered
        })
    );
}

#[test]
fn mut_29_a_strong_link_gives_eligible_and_a_weak_link_gives_related() {
    let f = orchard();
    let response = eligible_search(&f, "kiwi ripeness");
    assert_eq!(
        class_of(&response, "strong-dev"),
        Some(TeammateClass::Eligible)
    );
    assert_eq!(
        class_of(&response, "weak-dev"),
        Some(TeammateClass::Related)
    );
}

#[test]
fn mut_29_a_conditional_link_is_strong_only_when_its_when_matches() {
    let f = orchard();
    let response = eligible_search(&f, "kiwi ripeness");
    assert_eq!(
        class_of(&response, "cond-match-dev"),
        Some(TeammateClass::Eligible)
    );
    assert_eq!(
        class_of(&response, "cond-miss-dev"),
        Some(TeammateClass::Related)
    );
    let matched = response
        .teammates
        .iter()
        .find(|t| t.name == "cond-match-dev")
        .unwrap();
    assert!(matched.reason.contains("*.kiwi"), "{}", matched.reason);
}

#[test]
fn mut_30_a_brief_description_needs_2_query_words_for_eligible() {
    let f = orchard();
    let response = eligible_search(&f, "papaya guava");
    assert_eq!(
        class_of(&response, "brief-two-dev"),
        Some(TeammateClass::Eligible)
    );
    assert_eq!(
        class_of(&response, "brief-one-dev"),
        Some(TeammateClass::Related)
    );
}

#[test]
fn mut_31_a_generic_teammate_is_only_in_the_fallbacks() {
    let f = orchard();
    let response = eligible_search(&f, "kiwi ripeness");
    assert!(
        !teammate_names(&response).contains(&"any-dev"),
        "{:?}",
        teammate_names(&response)
    );
    let fallbacks: Vec<&str> = response.fallbacks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(fallbacks, ["any-dev"]);
    assert_eq!(response.fallbacks[0].class, None);
}

#[test]
fn search_without_eligibility_ranks_every_teammate() {
    let f = orchard();
    let mut request = SearchRequest::new("kiwi ripeness");
    request.teammate_limit = 20;
    request.project = Some(ProjectFacts::from_names(["Cargo.toml", "farm.kiwi"]));
    let response = f.search(&request);
    let names = teammate_names(&response);
    for name in ["hidden-dev", "unreal-dev", "any-dev"] {
        assert!(names.contains(&name), "{name} not in {names:?}");
    }
    assert!(response.teammates.iter().all(|t| t.class.is_none()));
    assert!(response.fallbacks.is_empty());
    assert_eq!(response.left_out, None);
}

fn bundled_teammate_searcher() -> Searcher {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = horch_core::roster::Roster::builtin().unwrap();
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap();
    Searcher::new(&inputs)
}

#[test]
fn every_bm25_golden_teammate_is_eligible_in_the_top_3() {
    let searcher = bundled_teammate_searcher();
    let mut misses = Vec::new();
    for q in golden_queries()
        .into_iter()
        .filter(|q| q.needs == Needs::Bm25 && !q.teammates.is_empty())
    {
        let mut request = SearchRequest::new(&q.query);
        request.eligibility = true;
        let response = searcher.search(&request).unwrap();
        let top: Vec<(&str, Option<TeammateClass>)> = response
            .teammates
            .iter()
            .take(3)
            .map(|t| (t.name.as_str(), t.class))
            .collect();
        for teammate in &q.teammates {
            if !top.contains(&(teammate.as_str(), Some(TeammateClass::Eligible))) {
                misses.push(format!("{}: {teammate} not eligible in {top:?}", q.id));
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}
