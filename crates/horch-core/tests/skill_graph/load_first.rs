use super::*;
use horch_core::skill_graph::search::load_first::LoadFirstError;

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn load_first(f: &Fixture, explicit: &[&str], title: &str, snapshot: &str) -> Vec<String> {
    resolve_load_first_skills(&names(explicit), title, snapshot, None, None, &f.searcher()).unwrap()
}

#[test]
fn load_first_keeps_the_explicit_skills_first_and_appends_a_confident_match() {
    let f = Fixture::corpus();
    let got = load_first(
        &f,
        &["tdd"],
        "Fix loudness normalization of the game audio",
        "The mix is too quiet or too loud.",
    );
    assert_eq!(got, names(&["tdd", "audio-review"]));
}

#[test]
fn load_first_does_not_repeat_an_explicit_skill() {
    let f = Fixture::corpus();
    let got = load_first(
        &f,
        &["audio-review", "tdd"],
        "Fix loudness normalization of the game audio",
        "The mix is too quiet or too loud.",
    );
    assert_eq!(got, names(&["audio-review", "tdd"]));
}

#[test]
fn load_first_adds_nothing_when_the_ticket_names_3_skills() {
    let f = Fixture::corpus();
    let got = load_first(
        &f,
        &["tdd", "check", "debug"],
        "Fix loudness normalization of the game audio",
        "The mix is too quiet or too loud.",
    );
    assert_eq!(got, names(&["tdd", "check", "debug"]));
}

const LADDER: [(&str, &str); 4] = [
    ("first", "amber basil cedar dahlia ember fennel"),
    ("second", "garnet hazel iris juniper"),
    ("third", "kelp lotus"),
    ("twin", "maple nutmeg olive pepper"),
];

fn ladder() -> Fixture {
    let f = Fixture::new();
    for (id, phrase) in LADDER {
        let triggers = [(phrase, "a ticket asks", 0)];
        f.described(
            id,
            "A ladder skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(id, "Do it.")
            }),
        );
    }
    for n in 0..80 {
        f.described(&format!("filler-{n:02}"), "A filler skill.", None);
    }
    f
}

#[test]
fn load_first_never_exceeds_3_skills() {
    let f = ladder();
    let title = [LADDER[0].1, LADDER[1].1, LADDER[2].1].join(" ");
    assert_eq!(
        load_first(&f, &[], &title, ""),
        names(&["first", "second", "third"])
    );
    let got = load_first(&f, &["tdd"], &title, "");
    assert_eq!(got.len(), LOAD_FIRST_MAX, "{got:?}");
    assert_eq!(got, names(&["tdd", "first", "second"]));
}

#[test]
fn load_first_names_nothing_without_a_margin_over_the_next_hit() {
    let f = ladder();
    let tied = [LADDER[1].1, LADDER[3].1].join(" ");
    assert!(load_first(&f, &[], &tied, "").is_empty());
    let leader_then_tie = [LADDER[0].1, LADDER[1].1, LADDER[3].1].join(" ");
    assert_eq!(load_first(&f, &[], &leader_then_tie, ""), names(&["first"]));
}

#[test]
fn load_first_skips_a_skill_that_the_title_names_as_its_subject() {
    let f = Fixture::corpus();
    let snapshot = "The mix is too quiet or too loud.";
    let plain = "Fix loudness normalization of the game audio";
    assert_eq!(
        load_first(&f, &[], plain, snapshot),
        names(&["audio-review"])
    );
    for title in [
        "Fix loudness normalization of the `audio-review` skill",
        "Fix loudness normalization in audio-review",
        "Fix loudness normalization of the `audio review` skill",
    ] {
        assert!(load_first(&f, &[], title, snapshot).is_empty(), "{title}");
    }
}

#[test]
fn load_first_adds_nothing_when_no_match_clears_the_threshold() {
    let f = Fixture::corpus();
    let got = load_first(&f, &["tdd"], "Rename a variable", "A tiny edit.");
    assert_eq!(got, names(&["tdd"]));
    assert!(load_first(&f, &[], "xyzzy plugh", "").is_empty());
}

#[test]
fn load_first_ignores_a_skill_the_persona_alone_ranks() {
    let f = Fixture::corpus();
    let got = resolve_load_first_skills(
        &[],
        "Rename a variable",
        "A tiny edit.",
        Some("sec-dev"),
        None,
        &f.searcher(),
    )
    .unwrap();
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn load_first_is_deterministic() {
    let f = Fixture::corpus();
    let run = || {
        load_first(
            &f,
            &[],
            "Fix loudness normalization of the game audio",
            "The mix is too quiet or too loud.",
        )
    };
    assert_eq!(run(), run());
}

const HARBOR: [(&str, &str, &str); 3] = [
    (
        "harbor-pilot",
        "Guide ships into port.",
        "harbor pilot docking",
    ),
    ("river-guide", "Lead rafting trips.", "river guide rafting"),
    ("summit-lead", "Lead climbs.", "summit rope belay"),
];

fn harbor() -> Fixture {
    let f = Fixture::new();
    for (id, description, phrase) in HARBOR {
        let triggers = [(phrase, "a ticket asks", 0)];
        f.described(
            id,
            description,
            Some(&Logic {
                triggers: &triggers,
                ..logic(id, "Do it.")
            }),
        );
    }
    f
}

fn add_unrelated(f: &Fixture, count: usize) {
    for n in 0..count {
        f.described(&format!("unrelated-{n:02}"), "An unrelated skill.", None);
    }
}

fn harbor_with_unrelated() -> Fixture {
    let f = harbor();
    add_unrelated(&f, 80);
    f
}

fn load_first_as(f: &Fixture, persona: &str, title: &str) -> Vec<String> {
    resolve_load_first_skills(&[], title, "", Some(persona), None, &f.searcher()).unwrap()
}

#[test]
fn mut_71_an_unlinked_match_needs_2_words_in_the_id_or_a_trigger() {
    let f = harbor_with_unrelated();
    f.teammate("raft-dev", "skills: [river-guide]\n");
    f.teammate("port-dev", "skills: [harbor-pilot]\n");
    let one_key_word = "Guide ships into the harbor";
    assert!(load_first_as(&f, "raft-dev", one_key_word).is_empty());
    assert_eq!(
        load_first_as(&f, "port-dev", one_key_word),
        names(&["harbor-pilot"])
    );
    assert_eq!(
        load_first_as(&f, "raft-dev", "Guide ships with the harbor pilot"),
        names(&["harbor-pilot"])
    );
}

#[test]
fn mut_35_load_first_is_the_same_with_20_unrelated_skills_added() {
    let title = "Plan the harbor pilot docking route";
    let small = harbor();
    let alone = load_first(&small, &[], title, "");
    assert_eq!(alone, names(&["harbor-pilot"]));
    let grown = harbor();
    add_unrelated(&grown, 20);
    assert_eq!(load_first(&grown, &[], title, ""), alone);
}

const VOYAGE_LONG: &str =
    "lumab lumac lumad lumaf lumag lumah lumaj lumak lumal lumam lumap lumar lumas lumat lumav lumaw";
const VOYAGE_SHORT: &str =
    "rovab rovac rovad rovaf rovag rovah rovaj rovak roval rovam rovap rovar";
const SKY_WORDS: &str = "quasar nebula pulsar comet meteor aurora";

fn shore() -> Fixture {
    let f = harbor_with_unrelated();
    let skill = |id: &str, description: &str, triggers: &[(&str, &str, u32)]| {
        f.described(
            id,
            description,
            Some(&Logic {
                triggers,
                ..logic(id, "Do it.")
            }),
        );
    };
    skill(
        "tide-chart",
        "Read the tide-table, tide-table, tide-table.",
        &[
            ("tide-table", "the tide-table changes", 0),
            ("tide-table at dawn", "the tide-table changes", 0),
            ("tide-table at dusk", "the tide-table changes", 0),
            ("tide-table at noon", "the tide-table changes", 0),
        ],
    );
    skill(
        "star-watch",
        &format!("Watch the {SKY_WORDS}."),
        &[("sky watch", "a ticket asks", 0)],
    );
    skill(
        "long-voyage",
        "A voyage.",
        &[(VOYAGE_LONG, "a ticket asks", 0)],
    );
    skill(
        "short-voyage",
        "A voyage.",
        &[(VOYAGE_SHORT, "a ticket asks", 0)],
    );
    f
}

fn tide() -> Fixture {
    let f = Fixture::new();
    for n in 0..300 {
        f.described(
            &format!("plain-{n:03}"),
            "An unrelated skill about plain things, written as a long line of ordinary words for the corpus.",
            None,
        );
    }
    f.described(
        "tide-chart",
        "tide-table",
        Some(&Logic {
            triggers: &[("tide-table", "the tide-table changes", 0)],
            ..logic("tide-chart", "Read it.")
        }),
    );
    f
}

#[test]
fn mut_34_a_confident_match_needs_2_matched_words() {
    let f = tide();
    assert!(load_first(&f, &[], "tide-table", "").is_empty());
    assert_eq!(
        load_first(&f, &[], "read the tide-table", ""),
        names(&["tide-chart"])
    );
}

#[test]
fn mut_34_a_confident_match_needs_a_word_in_the_id_or_a_trigger() {
    let f = shore();
    assert!(load_first(&f, &[], SKY_WORDS, "").is_empty());
    assert_eq!(
        load_first(&f, &[], &format!("{SKY_WORDS} sky"), ""),
        names(&["star-watch"])
    );
}

#[test]
fn mut_34_a_confident_match_needs_a_margin_over_the_next_hit() {
    let f = shore();
    let close = format!("{VOYAGE_LONG} {VOYAGE_SHORT}");
    assert!(load_first(&f, &[], &close, "").is_empty());
    let clear = format!("{VOYAGE_LONG} rovab");
    assert_eq!(load_first(&f, &[], &clear, ""), names(&["long-voyage"]));
}

fn noise_phrase(n: usize) -> String {
    let letters = ['b', 'c', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'm', 'p', 'r'];
    ['b', 'c', 'd', 'f', 'g', 'h', 'j', 'k']
        .iter()
        .map(|last| format!("vox{}{last}", letters[n]))
        .collect::<Vec<_>>()
        .join(" ")
}

fn harbor_with_noise(count: usize) -> Fixture {
    let f = harbor_with_unrelated();
    for n in 0..count {
        let id = format!("noise-{n:02}");
        let phrase = noise_phrase(n);
        let triggers = [(phrase.as_str(), "a ticket asks", 0)];
        f.described(
            &id,
            "A noise skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(&id, "Do it.")
            }),
        );
    }
    f
}

fn noise_snapshot(count: usize) -> String {
    (0..count).map(noise_phrase).collect::<Vec<_>>().join(". ")
}

#[test]
fn mut_34_a_confident_match_needs_a_place_in_the_top_10_for_the_full_text() {
    let f = harbor_with_noise(12);
    let title = "Plan the harbor pilot docking route";
    assert!(load_first(&f, &[], title, &noise_snapshot(11)).is_empty());
    assert_eq!(
        load_first(&f, &[], title, &noise_snapshot(9)),
        names(&["harbor-pilot"])
    );
}

#[test]
fn load_first_fails_with_its_reason_when_the_search_fails() {
    let f = harbor_with_unrelated();
    let got = resolve_load_first_skills(
        &names(&["tdd"]),
        "Plan the harbor pilot docking route",
        "",
        Some("nobody"),
        None,
        &f.searcher(),
    );
    let reason = LoadFirstError::SearchFailed(SearchError::UnknownPersona("nobody".to_owned()));
    assert_eq!(got, Err(reason.clone()));
    assert_eq!(
        reason.to_string(),
        "the confident skill match failed: no teammate 'nobody' in the roster"
    );
}

#[test]
fn a_load_first_failure_exposes_the_search_error_as_its_source() {
    use std::error::Error;
    let reason = LoadFirstError::SearchFailed(SearchError::UnknownPersona("nobody".to_owned()));
    assert_eq!(
        reason.source().map(ToString::to_string),
        Some("no teammate 'nobody' in the roster".to_owned())
    );
}
