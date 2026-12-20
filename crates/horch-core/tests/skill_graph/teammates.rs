use super::golden::{golden_queries, Needs};
use super::*;
use horch_core::skill_graph::search::{skills_to_name, LeftOut, LeftOutReason, TeammateClass};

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
fn search_without_eligibility_ranks_every_teammate_the_project_offers() {
    let f = orchard();
    let mut request = SearchRequest::new("kiwi ripeness");
    request.teammate_limit = 20;
    request.project = Some(ProjectFacts::from_names(["Cargo.toml", "farm.kiwi"]));
    let response = f.search(&request);
    let names = teammate_names(&response);
    for name in ["hidden-dev", "any-dev"] {
        assert!(names.contains(&name), "{name} not in {names:?}");
    }
    assert!(!names.contains(&"unreal-dev"), "{names:?}");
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

fn crew() -> Fixture {
    let f = Fixture::new();
    f.described("kiwi-check", "Check kiwi ripeness.", None);
    f.described("kiwi-peel", "Peel kiwi skins.", None);
    f.described("kiwi-slice", "Slice kiwi rings.", None);
    f.described("plum-dry", "Dry plums in the sun.", None);
    f.briefed_teammate(
        "full-dev",
        "Kiwi ripeness work.",
        "skills: [kiwi-check, kiwi-peel, kiwi-slice]\n",
    );
    f.briefed_teammate(
        "twin-dev",
        "Kiwi work.",
        "skills: [kiwi-check, kiwi-peel, kiwi-slice]\n",
    );
    f.briefed_teammate(
        "pair-dev",
        "Kiwi skins.",
        "skills: [kiwi-check, kiwi-peel]\n",
    );
    f.persona_teammate(
        "loose-dev",
        "A test teammate.",
        "available_skills: [kiwi-check, kiwi-peel, kiwi-slice]\n",
        "Kiwi ripeness, kiwi skins and kiwi rings: check, peel and slice kiwi.",
    );
    f.teammate(
        "any-dev",
        "generic: true\nskills: [kiwi-check, kiwi-peel, kiwi-slice]\n",
    );
    f
}

const CREW_QUERY: &str = "check kiwi ripeness, peel kiwi skins, slice kiwi rings";

fn score_of(response: &SearchResponse, name: &str) -> f64 {
    response
        .teammates
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no teammate {name} in {:?}", teammate_names(response)))
        .score
}

#[test]
fn mut_72_an_eligible_teammate_under_the_share_of_the_first_is_not_started_together() {
    let f = crew();
    f.briefed_teammate("one-dev", "Kiwi crew.", "skills: [kiwi-slice, plum-dry]\n");
    let response = eligible_search(&f, CREW_QUERY);
    let top = score_of(&response, "full-dev");
    assert!(score_of(&response, "pair-dev") >= 0.6 * top, "{response:?}");
    assert!(score_of(&response, "one-dev") < 0.6 * top, "{response:?}");
    assert_eq!(response.start_together, ["full-dev", "pair-dev"]);
}

#[test]
fn a_teammate_that_names_little_of_the_work_is_not_started_before_one_that_names_more() {
    let f = crew();
    f.briefed_teammate(
        "kiwi-chef",
        "Peel skins, slice rings.",
        "skills: [kiwi-slice]\n",
    );
    let response = eligible_search(&f, CREW_QUERY);
    assert_eq!(response.teammates[0].name, "full-dev");
    assert_eq!(response.start_together[0], "kiwi-chef", "{response:?}");
}

fn half_and_whole(half_brief: &str) -> Vec<String> {
    let f = Fixture::new();
    f.described("kiwi-check", "Check kiwi ripeness.", None);
    f.described("plum-dry", "Dry plums in the sun.", None);
    f.described("fig-cut", "Cut figs.", None);
    f.briefed_teammate(
        "whole-dev",
        "Kiwi ripeness work.",
        "skills: [kiwi-check, plum-dry]\n",
    );
    f.briefed_teammate("half-dev", half_brief, "skills: [kiwi-check, fig-cut]\n");
    let response = eligible_search(&f, "kiwi ripeness");
    assert!(
        score_of(&response, "half-dev") >= 0.6 * score_of(&response, "whole-dev"),
        "{response:?}"
    );
    response.start_together
}

#[test]
fn a_teammate_that_names_1_of_2_query_words_leaves_the_set_and_one_that_names_both_stays() {
    assert_eq!(half_and_whole("Kiwi farm work."), ["whole-dev"]);
    let both = half_and_whole("Ripeness of a kiwi.");
    assert_eq!(both.len(), 2, "{both:?}");
}

#[test]
fn mut_73_a_related_or_generic_teammate_is_never_started_together() {
    let f = crew();
    f.persona_teammate(
        "loose-dev",
        "Rings.",
        "available_skills: [kiwi-check, kiwi-peel, kiwi-slice]\n",
        "Kiwi ripeness, kiwi skins and kiwi rings: check, peel and slice kiwi.",
    );
    let response = eligible_search(&f, CREW_QUERY);
    assert_eq!(
        class_of(&response, "loose-dev"),
        Some(TeammateClass::Related)
    );
    assert!(score_of(&response, "loose-dev") > score_of(&response, "pair-dev"));
    assert_eq!(response.fallbacks[0].name, "any-dev");
    assert!(
        !response
            .start_together
            .iter()
            .any(|n| n == "loose-dev" || n == "any-dev"),
        "{:?}",
        response.start_together
    );
}

#[test]
fn mut_74_of_2_teammates_with_the_same_gating_links_only_the_better_fit_starts() {
    let f = crew();
    f.briefed_teammate(
        "ring-dev",
        "Kiwi rings.",
        "skills: [kiwi-check, kiwi-peel, kiwi-slice]\n",
    );
    let response = eligible_search(&f, CREW_QUERY);
    let same_job = ["full-dev", "ring-dev"];
    for name in same_job {
        assert_eq!(
            class_of(&response, name),
            Some(TeammateClass::Eligible),
            "{name}"
        );
    }
    let started: Vec<&String> = response
        .start_together
        .iter()
        .filter(|n| same_job.contains(&n.as_str()))
        .collect();
    assert_eq!(started, ["ring-dev"], "{:?}", response.start_together);
}

#[test]
fn mut_75_at_most_4_teammates_start_together() {
    let f = Fixture::new();
    f.described("kiwi-check", "Check kiwi ripeness.", None);
    for n in 1..=6 {
        let extra = format!("extra-{n}");
        f.described(&extra, "An unrelated skill.", None);
        f.briefed_teammate(
            &format!("crew-{n}"),
            "A kiwi crew.",
            &format!("skills: [kiwi-check, {extra}]\n"),
        );
    }
    let response = eligible_search(&f, "kiwi ripeness");
    assert_eq!(teammate_names(&response).len(), 6, "{response:?}");
    assert_eq!(
        response.start_together,
        ["crew-1", "crew-2", "crew-3", "crew-4"]
    );
}

#[test]
fn mut_75_no_teammate_starts_together_without_eligibility() {
    let response = crew().search(&SearchRequest::new(CREW_QUERY));
    assert!(!response.teammates.is_empty());
    assert!(response.start_together.is_empty(), "{response:?}");
}

#[test]
fn mut_78_the_skills_to_name_are_the_confident_hits_of_the_query() {
    let f = Fixture::corpus();
    let searcher = f.searcher();
    let request = SearchRequest::new("Fix loudness normalization of the game audio, then build");
    let response = searcher.search(&request).unwrap();
    assert!(response.skills.len() >= 2, "{:?}", ids(&response));
    let named = skills_to_name(&searcher, &request, &response).unwrap();
    assert_eq!(named, ["audio-review"]);
}

#[test]
fn a_persona_seed_on_a_linked_skill_adds_nothing_to_the_teammates_that_link_it() {
    let mut request = SearchRequest::new("review");
    request.persona = Some("sec-dev".into());
    let response = Fixture::corpus().search(&request);
    let linking: Vec<(&str, f64)> = response
        .teammates
        .iter()
        .filter(|t| t.reason.contains("security-review") || t.reason.contains("code-review"))
        .map(|t| (t.name.as_str(), t.components.persona))
        .collect();
    assert!(
        linking.iter().any(|(name, _)| *name == "sec-dev"),
        "{linking:?}"
    );
    assert!(
        linking.iter().all(|(_, persona)| *persona == 0.0),
        "{linking:?}"
    );
}
