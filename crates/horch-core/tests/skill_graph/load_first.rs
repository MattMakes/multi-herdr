use super::*;

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn load_first(f: &Fixture, explicit: &[&str], title: &str, snapshot: &str) -> Vec<String> {
    resolve_load_first_skills(&names(explicit), title, snapshot, None, None, &f.searcher())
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
    );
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
