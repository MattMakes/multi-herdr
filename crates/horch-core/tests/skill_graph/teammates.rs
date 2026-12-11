use super::*;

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
