use super::*;

fn hit<'a>(response: &'a SearchResponse, id: &str) -> &'a SkillHit {
    response
        .skills
        .iter()
        .find(|h| h.id == id)
        .unwrap_or_else(|| panic!("no hit {id} in {:?}", ids(response)))
}

fn in_top_3(response: &SearchResponse, id: &str) -> usize {
    let at = ids(response).iter().position(|h| *h == id);
    match at {
        Some(at) if at < 3 => at,
        _ => panic!("{id} not in the top 3 of {:?}", ids(response)),
    }
}

fn text_score(hit: &SkillHit) -> f64 {
    hit.components.lexical + hit.components.specificity
}

#[test]
fn search_weights_a_cue_by_the_log_inverse_share_of_skills_that_hold_it() {
    let f = Fixture::corpus();
    let response = f.query("review");
    let rarity = (1.0_f64 + 8.0 / 3.0).ln();
    for id in ["code-review", "security-review", "audio-review"] {
        let h = hit(&response, id);
        assert!(
            (text_score(h) - h.components.lexical * rarity).abs() < 1e-9,
            "{id}: {:?}: 3 of 8 skills hold \"review\"",
            h.components
        );
    }
}

#[test]
fn search_scores_a_query_by_the_share_of_its_words_that_match() {
    let f = Fixture::corpus();
    let alone = text_score(hit(&f.query("loudness"), "audio-review"));
    let diluted = text_score(hit(&f.query("loudness xylophone quasar"), "audio-review"));
    assert!(alone > 0.0);
    assert!((diluted - alone / 3.0).abs() < 1e-9, "{alone} {diluted}");
}

#[test]
fn search_scores_a_matched_id_phrase_by_how_few_skills_hold_the_phrase() {
    let f = Fixture::corpus();
    let response = f.query("code review");
    assert_eq!(ids(&response)[0], "code-review", "{:?}", ids(&response));
    let phrase = text_score(hit(&response, "code-review"));
    let words_only = text_score(hit(&f.query("review code"), "code-review"));
    let one_holder = 3.0 * (1.0_f64 + 8.0).ln() / 2.0;
    assert!(
        (phrase - words_only - one_holder).abs() < 1e-9,
        "{phrase} {words_only}"
    );
}

#[test]
fn search_ranks_a_narrow_term_above_a_broad_one() {
    let f = Fixture::corpus();
    let response = f.query("review the loudness");
    assert_eq!(ids(&response)[0], "audio-review", "{:?}", ids(&response));
    let broad = hit(&response, "code-review");
    assert!(broad.components.specificity < 0.0, "{broad:?}");
    assert!(hit(&response, "audio-review").score > 2.0 * broad.score);
}

#[test]
fn search_finds_a_deep_branch_trigger_and_names_it() {
    let f = Fixture::corpus();
    for query in ["loudness normalization", "the mix is too quiet"] {
        let response = f.query(query);
        let at = in_top_3(&response, "audio-review");
        let reason = &response.skills[at].reason;
        assert!(
            reason.contains("loudness normalization") && reason.contains("depth 2"),
            "{query}: {reason}"
        );
    }
    let response = f.query("a token leak");
    let at = in_top_3(&response, "security-review");
    assert!(
        response.skills[at].reason.contains("token leak in logs"),
        "{}",
        response.skills[at].reason
    );
}

#[test]
fn search_matches_step_when_topic_trigger_intent_and_id() {
    let f = Fixture::corpus();
    in_top_3(&f.query("peaks above zero dbfs"), "audio-review");
    let topic = f.query("export preset");
    let at = in_top_3(&topic, "godot-build");
    assert!(
        topic.skills[at].reason.contains("export preset"),
        "{}",
        topic.skills[at].reason
    );
    in_top_3(&f.query("split long functions"), "complexity-sweep");
    in_top_3(&f.query("complexity sweep"), "complexity-sweep");
}

#[test]
fn search_surfaces_a_prerequisite_through_depends_on() {
    let f = Fixture::corpus();
    let response = f.query("cyclomatic score");
    assert_eq!(ids(&response)[0], "complexity-sweep");
    let at = in_top_3(&response, "code-analysis");
    let prereq = &response.skills[at];
    assert!(prereq.components.graph > 0.0, "{prereq:?}");
    assert!(
        prereq.reason.contains("depends_on") && prereq.reason.contains("complexity-sweep"),
        "{}",
        prereq.reason
    );
}

#[test]
fn search_penalizes_a_conflicts_with_neighbour() {
    let f = Fixture::corpus();
    let response = f.query("hotfix loudness");
    let a = hit(&response, "hotfix-a");
    let b = hit(&response, "hotfix-b");
    assert!(b.components.graph < 0.0, "{b:?}");
    assert!(a.score > b.score, "{a:?} {b:?}");
}

fn chain() -> Fixture {
    let f = Fixture::new();
    f.described(
        "hub",
        "The zebra okapi skill.",
        Some(&Logic {
            links: &[
                ("specializes", "spec"),
                ("composes_with", "comp"),
                ("similar_to", "sim"),
                ("depends_on", "prereq"),
            ],
            ..logic("hub", "Hub.")
        }),
    );
    f.described(
        "sim",
        "An okapi skill.",
        Some(&Logic {
            links: &[("similar_to", "far")],
            ..logic("sim", "Sim.")
        }),
    );
    f.described(
        "far",
        "An okapi skill.",
        Some(&Logic {
            links: &[("similar_to", "beyond")],
            ..logic("far", "Far.")
        }),
    );
    f.described(
        "child",
        "An okapi skill.",
        Some(&Logic {
            links: &[("depends_on", "hub")],
            ..logic("child", "Child.")
        }),
    );
    for id in ["spec", "comp", "prereq", "beyond", "lone"] {
        f.described(id, "An okapi skill.", None);
    }
    f.teammate(
        "all",
        "skills: [hub, sim, far, child, spec, comp, prereq, beyond, lone]\n",
    );
    f
}

fn seed_score(hit: &SkillHit) -> f64 {
    hit.score - hit.components.graph
}

#[test]
fn search_propagates_2_hops_through_each_link_type_among_text_matches() {
    let f = chain();
    let response = f.query("zebra okapi");
    assert_eq!(ids(&response)[0], "hub");
    for id in ["spec", "comp", "sim", "prereq", "child", "far"] {
        let h = hit(&response, id);
        assert!(h.components.graph > 0.0, "{id}: {h:?}");
        assert!(h.components.graph <= seed_score(h) + 1e-9, "{id}: {h:?}");
    }
    for (id, kind) in [
        ("spec", "specializes"),
        ("comp", "composes_with"),
        ("sim", "similar_to"),
    ] {
        assert!(hit(&response, id).reason.contains(kind), "{id}");
    }
    let prereq = hit(&response, "prereq").score;
    let child = hit(&response, "child").score;
    assert!(prereq > child, "prerequisite {prereq} dependent {child}");
    assert_eq!(hit(&response, "lone").components.graph, 0.0);
}

#[test]
fn search_returns_only_text_matches_and_names_a_prerequisite_in_a_free_slot() {
    let f = chain();
    let response = f.query("zebra");
    assert_eq!(ids(&response), ["hub", "prereq"]);
    let prereq = hit(&response, "prereq");
    assert!(prereq.components.graph > 0.0, "{prereq:?}");
    assert!(
        prereq.reason.contains("prerequisite") && prereq.reason.contains("hub"),
        "{}",
        prereq.reason
    );
    let mut request = SearchRequest::new("zebra");
    request.skill_limit = 1;
    assert_eq!(ids(&f.search(&request)), ["hub"]);
}

fn hub_fixture() -> Fixture {
    let f = Fixture::new();
    let spokes: Vec<String> = (0..30).map(|n| format!("spoke-{n:02}")).collect();
    let links: Vec<(&str, &str)> = spokes.iter().map(|s| ("similar_to", s.as_str())).collect();
    f.described(
        "hub",
        "The kiwi skill.",
        Some(&Logic {
            links: &links,
            ..logic("hub", "Hub.")
        }),
    );
    for spoke in &spokes {
        f.described(spoke, "The kiwi skill.", None);
    }
    f.described("solo", "The kiwi mango skill.", None);
    f
}

#[test]
fn search_caps_the_graph_term_so_text_decides_over_a_hub() {
    let f = hub_fixture();
    let response = f.query("kiwi mango");
    assert_eq!(ids(&response)[0], "solo", "{:?}", ids(&response));
    let hub = hit(&response, "hub");
    assert!(hub.components.graph > 0.0, "{hub:?}");
    assert!(hub.components.graph <= seed_score(hub) + 1e-9, "{hub:?}");
}

#[test]
fn search_persona_seeds_its_linked_skills_by_link_type() {
    let f = Fixture::corpus();
    let plain = f.query("review");
    assert!(plain.skills.iter().all(|h| h.components.persona == 0.0));
    let mut request = SearchRequest::new("review");
    request.persona = Some("sec-dev".into());
    let response = f.search(&request);
    assert_eq!(ids(&response)[0], "security-review", "{:?}", ids(&response));
    let expects = hit(&response, "security-review");
    let may_use = hit(&response, "code-review");
    assert!(
        expects.components.persona > may_use.components.persona,
        "{expects:?} {may_use:?}"
    );
    assert!(may_use.components.persona > 0.0);
    assert!(expects.reason.contains("sec-dev"), "{}", expects.reason);
    assert_eq!(hit(&response, "audio-review").components.persona, 0.0);
}

#[test]
fn search_refuses_an_unknown_persona() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("review");
    request.persona = Some("nobody".into());
    let err = search(&f.inputs(), &request).unwrap_err();
    assert!(
        matches!(&err, SearchError::UnknownPersona(name) if name == "nobody"),
        "{err:?}"
    );
}

#[test]
fn search_project_matches_file_glob_links() {
    let f = Fixture::corpus();
    let plain = f.query("build the project");
    assert_eq!(hit(&plain, "godot-build").components.project, 0.0);
    let mut request = SearchRequest::new("build the project");
    request.project = Some(ProjectFacts::from_names(["main.godot", "src"]));
    let response = f.search(&request);
    let godot = hit(&response, "godot-build");
    assert!(godot.components.project > 0.0, "{godot:?}");
    assert!(godot.reason.contains("*.godot"), "{}", godot.reason);
    assert!(godot.score > hit(&plain, "godot-build").score);
    let teammates: Vec<&str> = response.teammates.iter().map(|t| t.name.as_str()).collect();
    let at = |name: &str| teammates.iter().position(|t| *t == name).unwrap();
    assert!(at("godot-dev") < at("unity-dev"), "{teammates:?}");
}

#[test]
fn search_honours_the_limits_and_returns_nothing_for_no_match() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("review");
    assert_eq!((request.skill_limit, request.teammate_limit), (10, 5));
    request.skill_limit = 2;
    request.teammate_limit = 1;
    let response = f.search(&request);
    assert_eq!(response.skills.len(), 2);
    assert_eq!(response.teammates.len(), 1);
    let none = f.query("xylophone quasar");
    assert!(none.skills.is_empty() && none.teammates.is_empty());
}

#[test]
fn search_hits_carry_node_ids_reasons_and_components_that_sum_to_the_score() {
    let f = Fixture::corpus();
    let response = f.query("complexity sweep of a function");
    assert!(response.skills.len() >= 2, "{:?}", ids(&response));
    for h in &response.skills {
        assert_eq!(h.node, format!("skill:{}", h.id));
        assert!(!h.reason.is_empty(), "{h:?}");
        let c = &h.components;
        let sum = c.lexical + c.specificity + c.graph + c.persona + c.project;
        assert!((sum - h.score).abs() < 1e-3, "{h:?}");
    }
}

#[test]
fn search_is_deterministic() {
    let mut request = SearchRequest::new("review the loudness of a hotfix build");
    request.persona = Some("godot-dev".into());
    request.project = Some(ProjectFacts::from_names(["main.godot"]));
    let response = Fixture::corpus().search(&request);
    assert!(response.skills.len() >= 3 && !response.teammates.is_empty());
    let first = serde_json::to_string(&response).unwrap();
    for _ in 0..3 {
        let again = serde_json::to_string(&Fixture::corpus().search(&request)).unwrap();
        assert_eq!(first, again);
    }
}
