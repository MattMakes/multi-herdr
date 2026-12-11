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

fn fillers(f: &Fixture, count: usize, description: &str) {
    for n in 0..count {
        f.described(&format!("filler-{n:02}"), description, None);
    }
}

#[test]
fn mut_17_a_short_skill_that_matches_exactly_outranks_a_long_skill_that_holds_the_word() {
    let f = Fixture::new();
    f.described(
        "a-wordy",
        "Quince with oak elm ash yew bay fir pine teak cedar maple birch.",
        None,
    );
    f.described("b-terse", "Quince.", None);
    fillers(&f, 6, "Plain filler text.");
    assert_eq!(ids(&f.query("quince")), ["b-terse", "a-wordy"]);
}

#[test]
fn mut_18_a_repeated_word_helps_with_diminishing_effect() {
    let f = Fixture::new();
    f.described("a-single", "Fig oak elm ash yew bay.", None);
    f.described("b-pair", "Fig lime oak elm ash yew.", None);
    f.described("c-many", "Fig fig fig fig fig fig.", None);
    fillers(&f, 7, "Plain filler text here now.");
    let fig = f.query("fig");
    assert_eq!(ids(&fig)[0], "c-many", "6 figs beat 1 fig: {:?}", ids(&fig));
    let both = f.query("fig lime");
    assert_eq!(
        ids(&both)[0],
        "b-pair",
        "2 words beat 1 word 6 times: {:?}",
        ids(&both)
    );
}

#[test]
fn mut_19_a_rarer_word_ranks_its_skill_higher() {
    let f = Fixture::new();
    f.described("a-common", "Mango skill.", None);
    f.described("b-rare", "Papaya skill.", None);
    fillers(&f, 5, "Mango skill.");
    let response = f.query("papaya mango");
    assert_eq!(ids(&response)[0], "b-rare", "{:?}", ids(&response));
}

#[test]
fn mut_20_a_match_in_the_id_beats_the_same_word_in_a_description() {
    let f = Fixture::new();
    f.described("almond", "Walnut tree.", None);
    f.described("walnut", "Tree skill.", None);
    fillers(&f, 4, "Plain filler.");
    assert_eq!(ids(&f.query("walnut")), ["walnut", "almond"]);
}

#[test]
fn mut_20_a_match_in_a_trigger_beats_the_same_word_in_a_description() {
    let f = Fixture::new();
    let pecan = [("pecan", "a ticket asks", 0)];
    let hazel = [("hazel", "a ticket asks", 0)];
    f.described(
        "acorn",
        "Pecan skill.",
        Some(&Logic {
            triggers: &hazel,
            ..logic("acorn", "Do it.")
        }),
    );
    f.described(
        "bramble",
        "Bramble skill.",
        Some(&Logic {
            triggers: &pecan,
            ..logic("bramble", "Do it.")
        }),
    );
    fillers(&f, 4, "Plain filler.");
    assert_eq!(ids(&f.query("pecan")), ["bramble", "acorn"]);
}

fn plum_fixture() -> Fixture {
    let f = Fixture::new();
    f.described(
        "x-strong",
        "Plum quince damson medlar sloe rowan skill.",
        None,
    );
    f.described("y-weak", "Plum skill.", None);
    fillers(&f, 30, "Plain filler skill.");
    f.teammate("glob-dev", "skills_when:\n  \"*.godot\": [y-weak]\n");
    f
}

fn ranked_in_a_godot_project(f: &Fixture, query: &str) -> Vec<String> {
    let mut request = SearchRequest::new(query);
    request.project = Some(ProjectFacts::from_names(["main.godot"]));
    let response = f.search(&request);
    assert!(hit(&response, "y-weak").components.project > 0.0);
    ids(&response).into_iter().map(str::to_owned).collect()
}

#[test]
fn mut_21_a_long_ticket_text_ranks_as_well_as_its_title() {
    let f = plum_fixture();
    let title = ranked_in_a_godot_project(&f, "plum quince damson medlar sloe rowan");
    assert_eq!(title, ["x-strong", "y-weak"]);
    let long = "plum quince damson medlar sloe rowan with a long ticket body about words that no fixture holds: \
                xylophone quasar zeppelin wombat yodel vortex umbra tundra sonnet";
    assert_eq!(ranked_in_a_godot_project(&f, long), title);
}

#[test]
fn mut_22_a_whole_trigger_phrase_beats_its_words_in_another_order() {
    let f = Fixture::new();
    let reversed = [("stone river", "a ticket asks", 0)];
    let ordered = [("river stone", "a ticket asks", 0)];
    f.described(
        "a-reversed",
        "Pebble skill.",
        Some(&Logic {
            triggers: &reversed,
            ..logic("a-reversed", "Do it.")
        }),
    );
    f.described(
        "b-ordered",
        "Pebble skill.",
        Some(&Logic {
            triggers: &ordered,
            ..logic("b-ordered", "Do it.")
        }),
    );
    fillers(&f, 4, "Plain filler.");
    assert_eq!(ids(&f.query("river stone")), ["b-ordered", "a-reversed"]);
    assert_eq!(ids(&f.query("stone river")), ["a-reversed", "b-ordered"]);
}

#[test]
fn search_ranks_a_narrow_term_above_a_broad_one() {
    let f = Fixture::corpus();
    let response = f.query("review the loudness");
    assert_eq!(ids(&response)[0], "audio-review", "{:?}", ids(&response));
    let broad = hit(&response, "code-review");
    assert!(hit(&response, "audio-review").score > 2.0 * broad.score);
}

#[test]
fn search_counts_the_distinct_query_words_a_hit_matched_and_where() {
    let f = Fixture::corpus();
    let trigger = f.query("loudness normalization loudness xylophone");
    let audio = hit(&trigger, "audio-review");
    assert_eq!(audio.matched, 2, "{audio:?}");
    assert!(audio.key_match, "{audio:?}");
    let description = f.query("game");
    let audio = hit(&description, "audio-review");
    assert_eq!(audio.matched, 1, "{audio:?}");
    assert!(!audio.key_match, "{audio:?}");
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
    let err = f.searcher().search(&request).unwrap_err();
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

fn every_part_response() -> SearchResponse {
    let mut request = SearchRequest::new("complexity sweep of a function, review the build");
    request.persona = Some("godot-dev".into());
    request.project = Some(ProjectFacts::from_names(["main.godot"]));
    Fixture::corpus().search(&request)
}

type Part = fn(&ScoreBreakdown) -> f64;

fn assert_each_part_is_set_somewhere(response: &SearchResponse) {
    let parts: [(&str, Part); 5] = [
        ("lexical", |c| c.lexical),
        ("specificity", |c| c.specificity),
        ("graph", |c| c.graph),
        ("persona", |c| c.persona),
        ("project", |c| c.project),
    ];
    for (name, part) in parts {
        assert!(
            response.skills.iter().any(|h| part(&h.components) != 0.0),
            "no hit has a {name} part: {:?}",
            response.skills
        );
    }
}

#[test]
fn mut_32_the_parts_of_a_hit_sum_to_its_score() {
    let response = every_part_response();
    assert_each_part_is_set_somewhere(&response);
    for h in &response.skills {
        assert_eq!(h.node, format!("skill:{}", h.id));
        assert!(!h.reason.is_empty(), "{h:?}");
        let c = &h.components;
        let sum = c.lexical + c.specificity + c.graph + c.persona + c.project;
        assert!((sum - h.score).abs() < 1e-9, "{h:?}");
    }
}

#[test]
fn mut_33_with_a_persona_a_hit_names_the_persona_s_strongest_link() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("review");
    request.persona = Some("sec-dev".into());
    let response = f.search(&request);
    let link = |id: &str| hit(&response, id).link.clone();
    assert_eq!(link("security-review").as_deref(), Some("expects"));
    assert_eq!(link("code-review").as_deref(), Some("may_use"));
    assert_eq!(link("audio-review").as_deref(), Some("none"));
    let plain = f.query("review");
    assert!(plain.skills.iter().all(|h| h.link.is_none()), "{plain:?}");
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
