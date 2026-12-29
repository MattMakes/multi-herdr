use super::*;
use horch_core::skill_graph::search::findability::{Finder, Probe, Side};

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
fn a_skill_id_of_common_words_is_found_by_its_name() {
    let f = Fixture::new();
    f.described("do-it", "Quince work.", None);
    f.described("a-doer", "Do-it tasks with do-it tools.", None);
    fillers(&f, 6, "Plain filler text.");
    assert_eq!(ids(&f.query("Do It"))[0], "do-it");
}

#[test]
fn a_query_with_more_words_than_the_id_keeps_the_order_by_score() {
    let f = Fixture::new();
    f.described(
        "quince",
        "Oak elm ash yew bay fir pine teak cedar maple birch.",
        None,
    );
    f.described("jam", "Quince jam. Cook quince jam with quince.", None);
    fillers(&f, 6, "Plain filler text.");
    assert_eq!(ids(&f.query("quince")), ["quince", "jam"]);
    assert_eq!(ids(&f.query("quince jam")), ["jam", "quince"]);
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

fn link_text_fixture() -> Fixture {
    let f = Fixture::new();
    f.described("aa-pantry", "Plain pantry text.", None);
    f.described("bb-shelf", "Plain shelf text.", None);
    f.described("cc-cellar", "Plain cellar text.", None);
    fillers(&f, 6, "Plain filler text here.");
    f.teammate(
        "cook-dev",
        "skills: [aa-pantry, bb-shelf, cc-cellar]\nskill_links:\n  aa-pantry:\n    when: [{ticket_keyword: marmalade}]\n  bb-shelf:\n    when: [{event: quokka}]\n  cc-cellar:\n    when: [{file_glob: \"*.quince\"}, {phase: plan}, always]\n",
    );
    f.teammate("idle-dev", "skills: [filler-00]\n");
    f
}

fn teammate_ids(response: &SearchResponse) -> Vec<&str> {
    response.teammates.iter().map(|t| t.name.as_str()).collect()
}

#[test]
fn a_ticket_keyword_of_a_teammate_link_finds_the_skill_and_the_teammate() {
    let response = link_text_fixture().query("marmalade");
    assert_eq!(ids(&response), ["aa-pantry"]);
    assert_eq!(teammate_ids(&response), ["cook-dev"]);
    assert!(
        hit(&response, "aa-pantry").reason.contains("marmalade"),
        "{:?}",
        hit(&response, "aa-pantry").reason
    );
}

#[test]
fn an_event_of_a_teammate_link_finds_the_skill_and_the_teammate() {
    let response = link_text_fixture().query("quokka");
    assert_eq!(ids(&response), ["bb-shelf"]);
    assert_eq!(teammate_ids(&response), ["cook-dev"]);
}

#[test]
fn a_file_glob_a_phase_or_always_on_a_teammate_link_adds_no_search_text() {
    let f = link_text_fixture();
    for query in ["quince", "plan", "always"] {
        let response = f.query(query);
        assert!(response.skills.is_empty(), "{query}: {:?}", response.skills);
        assert!(
            response.teammates.is_empty(),
            "{query}: {:?}",
            response.teammates
        );
    }
}

#[test]
fn a_phase_on_a_teammate_link_is_met_and_reads_no_query_word() {
    let f = Fixture::new();
    f.described("aa-pantry", "Plain pantry text.", None);
    f.teammate("free-dev", "skills: [aa-pantry]\n");
    f.teammate(
        "phase-dev",
        "skills: [aa-pantry]\nskill_links:\n  aa-pantry:\n    when: [{phase: validation}]\n",
    );
    for query in ["pantry", "pantry validation"] {
        let response = f.query(query);
        let score = |name: &str| {
            response
                .teammates
                .iter()
                .find(|t| t.name == name)
                .unwrap()
                .score
        };
        assert_eq!(score("phase-dev"), score("free-dev"), "{query}");
    }
}

#[test]
fn a_skill_that_explains_more_of_the_query_outranks_1_word_held_often() {
    let f = Fixture::new();
    f.described("aa-grove", "Papaya papaya papaya papaya.", None);
    f.described(
        "bb-basket",
        "Mango kiwi and other plain text for the long shelf.",
        None,
    );
    f.described("cc-mango", "Mango plain text.", None);
    f.described("dd-kiwi", "Kiwi plain text.", None);
    fillers(&f, 6, "Plain plain text.");
    let response = f.query("papaya mango kiwi lemon");
    assert_eq!(ids(&response)[0], "bb-basket", "{:?}", response.skills);
}

fn domain_fixture() -> Fixture {
    let f = Fixture::new();
    for id in ["orchard-a", "orchard-b", "orchard-c", "orchard-d"] {
        f.described(id, "Plain filler text here.", None);
    }
    f.described("orchard-press", "Press the fruit.", None);
    f.described("zz-press", "Press the fruit.", None);
    f.teammate(
        "orchard-dev",
        "skills_when:\n  \"*.orchard\": [orchard-press]\n",
    );
    f
}

#[test]
fn a_skill_of_a_domain_that_the_query_does_not_name_ranks_below_its_equal() {
    let f = domain_fixture();
    assert_eq!(ids(&f.query("press fruit")), ["zz-press", "orchard-press"]);
    assert_eq!(ids(&f.query("press orchard fruit"))[0], "orchard-press");
}

#[test]
fn a_skill_that_the_persona_links_keeps_its_text_score() {
    let f = domain_fixture();
    f.teammate("press-dev", "skills: [orchard-press]\n");
    let mut request = SearchRequest::new("press fruit");
    request.persona = Some("press-dev".into());
    let response = f.search(&request);
    assert_eq!(
        hit(&response, "orchard-press").components.lexical,
        hit(&response, "zz-press").components.lexical
    );
}

#[test]
fn a_skill_of_the_domain_of_the_project_keeps_its_text_score() {
    let f = domain_fixture();
    let mut request = SearchRequest::new("press fruit");
    let outside = f.search(&request);
    request.project = Some(ProjectFacts::from_names(["farm.orchard"]));
    let inside = f.search(&request);
    let lexical = |r: &SearchResponse| hit(r, "orchard-press").components.lexical;
    assert!(lexical(&inside) > lexical(&outside), "{inside:?}");
    assert_eq!(
        lexical(&inside),
        hit(&inside, "zz-press").components.lexical
    );
}

fn rarity_fixture() -> Fixture {
    let f = Fixture::new();
    f.described("aardvark", "Papaya plain text.", None);
    f.described("badger", "Mango kiwi text.", None);
    f.described("cheetah", "Mango plain text.", None);
    f.described("dingo", "Mango plain text.", None);
    f.described("eland", "Kiwi plain text.", None);
    f.described("ferret", "Kiwi plain text.", None);
    fillers(&f, 4, "Plain plain text.");
    f
}

#[test]
fn two_words_held_by_3_of_10_skills_outrank_1_word_held_by_1_skill() {
    let response = rarity_fixture().query("papaya mango kiwi");
    assert_eq!(
        ids(&response)[..2],
        ["badger", "aardvark"],
        "{:?}",
        ids(&response)
    );
}

fn maple_pair() -> Fixture {
    let f = Fixture::new();
    let phrase = [("red maple", "a ticket asks", 0)];
    f.described(
        "aa-maple",
        "Red maple skill.",
        Some(&Logic {
            triggers: &phrase,
            links: &[("similar_to", "bb-maple")],
            ..logic("aa-maple", "Do it.")
        }),
    );
    f.described(
        "bb-maple",
        "Red maple skill.",
        Some(&Logic {
            triggers: &phrase,
            ..logic("bb-maple", "Do it.")
        }),
    );
    fillers(&f, 4, "Plain filler.");
    f.teammate("dev", "skills: [aa-maple, bb-maple]\n");
    f.teammate(
        "godot-dev",
        "skills_when:\n  \"*.godot\": [aa-maple, bb-maple]\n",
    );
    f
}

fn seed_parts(hit: &SkillHit) -> f64 {
    let c = &hit.components;
    assert!(c.lexical > 0.0 && c.specificity > 0.0, "{hit:?}");
    assert!(c.persona > 0.0 && c.project > 0.0, "{hit:?}");
    c.lexical + c.specificity + c.persona + c.project
}

#[test]
fn a_linked_skill_passes_on_half_of_the_sum_of_the_4_seed_parts_of_its_neighbour() {
    let mut request = SearchRequest::new("red maple");
    request.persona = Some("dev".into());
    request.project = Some(ProjectFacts::from_names(["main.godot"]));
    let response = maple_pair().search(&request);
    let (a, b) = (hit(&response, "aa-maple"), hit(&response, "bb-maple"));
    let (seed_a, seed_b) = (seed_parts(a), seed_parts(b));
    let expect = |own: f64, other: f64| 0.5 * other + 0.25 * own;
    assert!(expect(seed_a, seed_b) < seed_a && expect(seed_b, seed_a) < seed_b);
    assert!(
        (a.components.graph - expect(seed_a, seed_b)).abs() < 1e-9,
        "{a:?} {b:?}"
    );
    assert!(
        (b.components.graph - expect(seed_b, seed_a)).abs() < 1e-9,
        "{a:?} {b:?}"
    );
}

#[test]
fn a_teammate_takes_the_trigger_phrase_part_of_each_skill_it_expects() {
    let response = maple_pair().query("red maple");
    let (a, b) = (hit(&response, "aa-maple"), hit(&response, "bb-maple"));
    assert!(a.components.specificity > 0.0 && b.components.specificity > 0.0);
    let dev = response
        .teammates
        .iter()
        .find(|t| t.name == "dev")
        .unwrap_or_else(|| panic!("no dev in {:?}", response.teammates));
    let expect = a.components.specificity + b.components.specificity;
    assert!(
        (dev.components.specificity - expect).abs() < 1e-9,
        "{:?} {a:?} {b:?}",
        dev.components
    );
}

fn quad_fixture() -> Fixture {
    let f = Fixture::new();
    let phrase = [("red maple", "a ticket asks", 0)];
    f.described(
        "aa-phrase",
        "Plain text.",
        Some(&Logic {
            triggers: &phrase,
            ..logic("aa-phrase", "Do it.")
        }),
    );
    for id in ["bb-words", "cc-words", "dd-words"] {
        f.described(id, "Red maple red maple.", None);
    }
    fillers(&f, 12, "Plain filler.");
    f.teammate(
        "quad",
        "skills: [aa-phrase, bb-words, cc-words, dd-words]\n",
    );
    f
}

#[test]
fn a_teammate_keeps_a_phrase_skill_among_its_3_best_links_when_the_other_links_hold_more_words() {
    let response = quad_fixture().query("red maple");
    let phrase = hit(&response, "aa-phrase");
    let words = hit(&response, "bb-words");
    assert!(phrase.components.specificity > 0.0, "{phrase:?}");
    assert_eq!(words.components.specificity, 0.0, "{words:?}");
    let quad = response
        .teammates
        .iter()
        .find(|t| t.name == "quad")
        .unwrap_or_else(|| panic!("no quad in {:?}", response.teammates));
    assert!(
        (quad.components.specificity - phrase.components.specificity).abs() < 1e-9,
        "{:?} {phrase:?}",
        quad.components
    );
}

fn project_quad_fixture() -> Fixture {
    let f = Fixture::new();
    for id in ["aa-proj", "bb-words", "cc-words", "dd-words"] {
        f.described(id, "Red maple red maple.", None);
    }
    fillers(&f, 12, "Plain filler.");
    f.teammate("quad", "skills: [aa-proj, bb-words, cc-words, dd-words]\n");
    f.teammate("godot-dev", "skills_when:\n  \"*.godot\": [aa-proj]\n");
    f
}

#[test]
fn a_teammate_keeps_a_project_skill_among_its_3_best_links_when_the_other_links_hold_more_words() {
    let mut request = SearchRequest::new("red maple");
    request.project = Some(ProjectFacts::from_names(["main.godot"]));
    let response = project_quad_fixture().search(&request);
    let project = hit(&response, "aa-proj");
    assert!(project.components.project > 0.0, "{project:?}");
    assert_eq!(hit(&response, "bb-words").components.project, 0.0);
    let quad = response
        .teammates
        .iter()
        .find(|t| t.name == "quad")
        .unwrap_or_else(|| panic!("no quad in {:?}", response.teammates));
    assert!(
        (quad.components.project - project.components.project).abs() < 1e-9,
        "{:?} {project:?}",
        quad.components
    );
}

#[test]
fn the_specificity_of_a_phrase_held_by_1_of_8_skills_is_its_field_weight_times_its_rarity() {
    let f = Fixture::new();
    let phrase = [("red maple", "a ticket asks", 0)];
    f.described(
        "aa-phrase",
        "Plain text.",
        Some(&Logic {
            triggers: &phrase,
            ..logic("aa-phrase", "Do it.")
        }),
    );
    fillers(&f, 7, "Plain filler.");
    let response = f.query("red maple");
    let specificity = hit(&response, "aa-phrase").components.specificity;
    let expected = 2.0 * (1.0_f64 + 7.5 / 1.5).ln();
    assert!((specificity - expected).abs() < 1e-9, "{specificity}");
}

#[test]
fn a_word_is_credited_to_the_cue_of_the_strongest_field_that_holds_it() {
    let f = Fixture::new();
    f.described("maple", "Maple skill.", None);
    fillers(&f, 4, "Plain filler.");
    let reason = hit(&f.query("maple"), "maple").reason.clone();
    assert_eq!(reason, "id \"maple\" matches maple");
}

#[test]
fn a_word_in_a_description_and_a_trigger_phrase_is_credited_to_the_trigger_phrase() {
    let f = Fixture::new();
    let phrase = [("maple syrup", "a ticket asks", 0)];
    f.described(
        "aa-tree",
        "Maple skill.",
        Some(&Logic {
            triggers: &phrase,
            ..logic("aa-tree", "Do it.")
        }),
    );
    fillers(&f, 4, "Plain filler.");
    let reason = hit(&f.query("maple"), "aa-tree").reason.clone();
    assert_eq!(reason, "trigger \"maple syrup\" matches maple");
}

#[test]
fn the_reason_lists_the_cue_with_the_larger_word_score_first() {
    let f = Fixture::new();
    f.described("beta", "Alpha skill.", None);
    fillers(&f, 6, "Plain filler.");
    let got = f.query("alpha beta");
    assert_eq!(
        hit(&got, "beta").reason,
        "id \"beta\" matches beta; description matches alpha"
    );
}

#[test]
fn the_reason_lists_a_phrase_cue_above_a_cue_with_a_smaller_score() {
    let f = Fixture::new();
    let phrase = [("red maple", "a ticket asks", 0)];
    f.described(
        "red-maple",
        "Zeta skill.",
        Some(&Logic {
            triggers: &phrase,
            ..logic("red-maple", "Do it.")
        }),
    );
    fillers(&f, 7, "Plain filler.");
    let reason = hit(&f.query("red maple zeta"), "red-maple").reason.clone();
    assert!(reason.starts_with("id \"red-maple\" matches"), "{reason}");
    assert!(
        reason.ends_with("; trigger \"red maple\" matches \"red maple\""),
        "{reason}"
    );
}

#[test]
fn a_link_to_a_skill_that_does_not_exist_takes_no_share_of_the_links_of_its_skill() {
    let f = Fixture::new();
    f.described(
        "aa-quince",
        "Quince skill.",
        Some(&Logic {
            links: &[("similar_to", "bb-quince"), ("similar_to", "ghost")],
            ..logic("aa-quince", "Do it.")
        }),
    );
    f.described(
        "bb-quince",
        "Quince skill.",
        Some(&logic("bb-quince", "Do it.")),
    );
    fillers(&f, 5, "Plain filler.");
    let response = f.query("quince");
    let (a, b) = (hit(&response, "aa-quince"), hit(&response, "bb-quince"));
    let (seed_a, seed_b) = (seed_score(a), seed_score(b));
    assert!(seed_a > 0.0 && seed_b > 0.0, "{a:?} {b:?}");
    let expected = 0.5 * seed_a + 0.25 * seed_b;
    assert!((b.components.graph - expected).abs() < 1e-9, "{a:?} {b:?}");
}

#[test]
fn a_skill_that_links_to_itself_gets_nothing_from_that_link() {
    let f = Fixture::new();
    f.described(
        "aa-quince",
        "Quince skill.",
        Some(&Logic {
            links: &[("similar_to", "aa-quince")],
            ..logic("aa-quince", "Do it.")
        }),
    );
    fillers(&f, 5, "Plain filler.");
    let response = f.query("quince");
    let a = hit(&response, "aa-quince");
    assert!(a.components.lexical > 0.0, "{a:?}");
    assert_eq!(a.components.graph, 0.0, "{a:?}");
}

fn two_sources(desc_a: &str, desc_b: &str) -> SearchResponse {
    let f = Fixture::new();
    for (id, desc) in [("aa-src", desc_a), ("bb-src", desc_b)] {
        f.described(
            id,
            desc,
            Some(&Logic {
                links: &[("similar_to", "target")],
                ..logic(id, "Do it.")
            }),
        );
    }
    f.described("target", "Quince skill.", Some(&logic("target", "Do it.")));
    fillers(&f, 5, "Plain filler.");
    f.query("quince walnut")
}

fn linked_from(response: &SearchResponse) -> Vec<&'static str> {
    let reason = &hit(response, "target").reason;
    ["aa-src", "bb-src"]
        .into_iter()
        .filter(|id| reason.contains(&format!("similar_to link from {id}")))
        .collect()
}

#[test]
fn the_reason_names_the_stronger_of_2_linked_skills_when_it_comes_first() {
    let response = two_sources("Quince walnut skill.", "Quince skill.");
    assert!(seed_score(hit(&response, "aa-src")) > seed_score(hit(&response, "bb-src")));
    assert_eq!(
        linked_from(&response),
        ["aa-src"],
        "{:?}",
        hit(&response, "target")
    );
}

#[test]
fn the_reason_names_the_stronger_of_2_linked_skills_when_it_comes_last() {
    let response = two_sources("Quince skill.", "Quince walnut skill.");
    assert!(seed_score(hit(&response, "bb-src")) > seed_score(hit(&response, "aa-src")));
    assert_eq!(
        linked_from(&response),
        ["bb-src"],
        "{:?}",
        hit(&response, "target")
    );
}

#[test]
fn the_reason_names_the_first_of_2_linked_skills_of_equal_strength() {
    let response = two_sources("Quince skill.", "Quince skill.");
    assert_eq!(
        seed_score(hit(&response, "aa-src")),
        seed_score(hit(&response, "bb-src"))
    );
    assert_eq!(
        linked_from(&response),
        ["aa-src"],
        "{:?}",
        hit(&response, "target")
    );
}

#[test]
fn the_reason_names_a_direct_link_over_a_link_through_a_middle_skill() {
    let f = Fixture::new();
    f.described(
        "dd-src",
        "Quince skill.",
        Some(&Logic {
            links: &[("similar_to", "target")],
            ..logic("dd-src", "Do it.")
        }),
    );
    f.described(
        "mm-mid",
        "Plain filler.",
        Some(&Logic {
            links: &[("similar_to", "ss-far"), ("similar_to", "target")],
            ..logic("mm-mid", "Do it.")
        }),
    );
    f.described("ss-far", "Quince skill.", Some(&logic("ss-far", "Do it.")));
    f.described("target", "Quince skill.", Some(&logic("target", "Do it.")));
    fillers(&f, 4, "Plain filler.");
    let reason = hit(&f.query("quince"), "target").reason.clone();
    assert!(reason.contains("similar_to link from dd-src"), "{reason}");
    assert!(!reason.contains("link from mm-mid"), "{reason}");
}

#[test]
fn a_prerequisite_that_is_not_a_skill_of_the_corpus_is_not_named() {
    let f = Fixture::new();
    f.described(
        "aa-quince",
        "Quince skill.",
        Some(&Logic {
            links: &[("depends_on", "ghost")],
            ..logic("aa-quince", "Do it.")
        }),
    );
    fillers(&f, 5, "Plain filler.");
    assert_eq!(ids(&f.query("quince")), ["aa-quince"]);
}

fn needs_two() -> Fixture {
    let f = Fixture::new();
    f.described(
        "aa-quince",
        "Quince skill.",
        Some(&Logic {
            links: &[("depends_on", "pp-one"), ("depends_on", "pp-two")],
            ..logic("aa-quince", "Do it.")
        }),
    );
    f.described("pp-one", "Plain text.", Some(&logic("pp-one", "Do it.")));
    f.described("pp-two", "Plain text.", Some(&logic("pp-two", "Do it.")));
    fillers(&f, 5, "Plain filler.");
    f
}

#[test]
fn each_of_2_prerequisites_gets_a_quarter_of_the_score_of_the_skill_that_needs_them() {
    let response = needs_two().query("quince");
    assert_eq!(ids(&response), ["aa-quince", "pp-one", "pp-two"]);
    let parent = hit(&response, "aa-quince").score;
    for id in ["pp-one", "pp-two"] {
        let prerequisite = hit(&response, id);
        assert!(
            (prerequisite.components.graph - 0.25 * parent).abs() < 1e-9,
            "{prerequisite:?} {parent}"
        );
        assert_eq!(prerequisite.score, prerequisite.components.graph);
    }
}

#[test]
fn prerequisites_never_take_the_list_above_its_limit() {
    let mut request = SearchRequest::new("quince");
    request.skill_limit = 2;
    assert_eq!(ids(&needs_two().search(&request)), ["aa-quince", "pp-one"]);
}

#[test]
fn a_prerequisite_that_is_already_a_text_hit_is_listed_once() {
    let response = chain().query("zebra okapi");
    let mut seen = ids(&response);
    let listed = seen.len();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), listed, "{:?}", ids(&response));
}

fn wire_name<T: serde::Serialize>(value: &T) -> String {
    serde_json::from_value::<String>(serde_json::to_value(value).unwrap()).unwrap()
}

#[test]
fn the_text_of_a_teammate_class_is_its_name_in_the_json_output() {
    use horch_core::skill_graph::search::TeammateClass;
    for class in [TeammateClass::Eligible, TeammateClass::Related] {
        assert_eq!(class.as_str(), wire_name(&class));
    }
    assert_ne!(
        TeammateClass::Eligible.as_str(),
        TeammateClass::Related.as_str()
    );
}

#[test]
fn the_text_of_a_left_out_reason_is_its_name_in_the_json_output() {
    use horch_core::skill_graph::search::LeftOutReason;
    let reason = LeftOutReason::NotOffered;
    assert_eq!(reason.as_str(), wire_name(&reason));
    assert!(!reason.as_str().is_empty());
}

#[test]
fn a_phrase_synonym_matches_only_a_skill_that_writes_its_words_together_and_in_order() {
    let f = Fixture::new();
    f.described("aa-mixer", "Mix the sound effect.", None);
    f.described("bb-apart", "Sound the bell for the effect.", None);
    f.described("cc-reversed", "Effect sound check.", None);
    fillers(&f, 4, "Plain filler text.");
    let mut inputs = f.inputs();
    inputs.word_lists = WordListSource::new(
        &PathBuf::from("lists/synonyms.yaml"),
        "schema_version: 1\nsynonyms:\n  - [sfx, sound effect]\nfold_exceptions: []\n",
    );
    let got = Searcher::new(&inputs)
        .search(&SearchRequest::new("sfx"))
        .unwrap();
    assert_eq!(ids(&got), ["aa-mixer"]);
}

fn full_request(searcher: &Searcher, query: &str) -> SearchRequest {
    let graph = searcher.graph();
    SearchRequest {
        eligibility: true,
        skill_limit: graph.skills.len(),
        teammate_limit: graph.teammates.len(),
        ..SearchRequest::new(query)
    }
}

fn searched_rank(searcher: &Searcher, probe: &Probe) -> Option<usize> {
    let response = searcher
        .search(&full_request(searcher, &probe.query))
        .unwrap();
    let at = match probe.side {
        Side::Worker => response.skills.iter().position(|h| h.id == probe.wanted),
        _ => response
            .teammates
            .iter()
            .position(|h| h.name == probe.wanted),
    };
    at.map(|at| at + 1)
}

fn ranked_probes(searcher: &Searcher) -> Vec<Probe> {
    let graph = searcher.graph();
    let mut finder = Finder::new(searcher);
    let mut items: Vec<_> = graph
        .skills
        .keys()
        .step_by(9)
        .filter_map(|id| finder.skill(id))
        .collect();
    items.extend(
        graph
            .teammates
            .keys()
            .step_by(9)
            .filter_map(|n| finder.teammate(n)),
    );
    items
        .into_iter()
        .flat_map(|item| item.probes)
        .filter(|p| p.rank.is_some() && p.side != Side::Orchestrator)
        .collect()
}

#[test]
fn the_findability_check_ranks_each_probe_as_a_search_does() {
    let searcher = bundled_searcher();
    let probes = ranked_probes(searcher);
    assert!(probes.len() >= 20, "{}", probes.len());
    for probe in &probes {
        assert_eq!(probe.rank, searched_rank(searcher, probe), "{probe:?}");
    }
}
