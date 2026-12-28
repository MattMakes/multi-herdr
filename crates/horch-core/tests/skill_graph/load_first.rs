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

const LADDER: [(&str, usize); 4] = [("first", 16), ("second", 13), ("third", 11), ("twin", 13)];

fn ladder_words(rung: usize, count: usize) -> String {
    (0..count)
        .map(|n| format!("{}{}x", LADDER[rung].0, char::from(b'a' + n as u8)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn ladder_phrase(rung: usize) -> String {
    ladder_words(rung, LADDER[rung].1)
}

fn ladder() -> Fixture {
    let f = Fixture::new();
    for (rung, (id, _)) in LADDER.into_iter().enumerate() {
        let phrase = ladder_phrase(rung);
        let triggers = [(phrase.as_str(), "a ticket asks", 0)];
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
    let title = [ladder_phrase(0), ladder_phrase(1), ladder_phrase(2)].join(" ");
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
    let tied = [ladder_phrase(1), ladder_phrase(3)].join(" ");
    assert!(load_first(&f, &[], &tied, "").is_empty());
    let leader_then_tie = [ladder_phrase(0), ladder_phrase(1), ladder_phrase(3)].join(" ");
    assert_eq!(load_first(&f, &[], &leader_then_tie, ""), names(&["first"]));
}

fn lifted_by_a_link(links: &[(&str, &str)]) -> Vec<String> {
    let f = Fixture::new();
    for (id, phrase, links) in [
        ("lifted", "amber basil cedar", links),
        ("hub", "garnet hazel iris", &[]),
        ("rival", "maple nutmeg olive", &[]),
    ] {
        f.described(
            id,
            "A plain skill.",
            Some(&Logic {
                triggers: &[(phrase, "a ticket asks", 0)],
                links,
                ..logic(id, "Do it.")
            }),
        );
    }
    add_unrelated(&f, 80);
    load_first(
        &f,
        &[],
        "amber maple garnet basil nutmeg hazel cedar olive",
        "",
    )
}

#[test]
fn a_link_to_a_weak_hit_does_not_make_1_of_2_equal_matches_confident() {
    assert!(lifted_by_a_link(&[]).is_empty());
    let linked = lifted_by_a_link(&[("depends_on", "hub")]);
    assert!(linked.is_empty(), "{linked:?}");
}

#[test]
fn load_first_drops_a_match_far_weaker_than_the_first() {
    let f = ladder();
    let weak = ladder_words(2, 2);
    let title = [ladder_phrase(0), weak.clone()].join(" ");
    assert_eq!(load_first(&f, &[], &title, ""), names(&["first"]));
    assert_eq!(load_first(&f, &[], &weak, ""), names(&["third"]));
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
    "rovab rovac rovad rovaf rovag rovah rovaj rovak roval rovam rovap rovar rovas rovat rovav";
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
fn mut_34_a_confident_match_needs_a_place_in_the_top_5_for_the_title_and_the_goal() {
    let f = harbor_with_noise(12);
    let title = "Plan the harbor pilot docking route";
    let ticket = |rivals: usize| goal_only(title, &noise_snapshot(rivals));
    assert!(load_first(&f, &[], title, &ticket(5)).is_empty());
    assert_eq!(
        load_first(&f, &[], title, &ticket(4)),
        names(&["harbor-pilot"])
    );
}

#[test]
fn a_ticket_without_a_goal_section_gets_the_skill_of_its_title() {
    let f = harbor_with_noise(12);
    let title = "Plan the harbor pilot docking route";
    let ticket = format!(
        "# 07: {title}\n\n{FIELD_BLOCK}\n\n## Evidence\n\n{}\n\n{STANDARD_SECTIONS}",
        noise_snapshot(11)
    );
    assert_eq!(
        load_first(&f, &[], title, &ticket),
        names(&["harbor-pilot"])
    );
}

#[test]
fn a_one_off_task_with_only_a_title_gets_the_skill_of_its_title() {
    let f = harbor_with_noise(12);
    for (title, expected) in [
        ("Plan the harbor pilot docking route", vec!["harbor-pilot"]),
        ("Rename a variable", vec![]),
    ] {
        let ticket = format!("# {title}\n");
        assert_eq!(load_first(&f, &[], title, &ticket), names(&expected));
    }
}

fn goal_only(title: &str, goal: &str) -> String {
    format!("# 07: {title}\n\n## Goal\n\n{goal}\n")
}

const FIELD_BLOCK: &str = "<!-- horch-ticket: 1 -->
**Persona:** primary `opus`, fallback `sonnet` · **Parallel:** yes
**Kind:** feature
**Review:** full
**Check:** `cargo test -p app && cargo clippy -- -D warnings`
**Own:** `src/`, `tests/`
**Worktree:** isolated";

const STANDARD_SECTIONS: &str = "## Steps

1. Read the code that the goal names, and write down how it works today.
2. Write the failing test first. Then make the smallest change that passes it.
3. Run the Check and read its full output.

## Rules

- Edit only the files of the Own line. Do not add a dependency.
- Work in your own worktree and commit exact files there.
- Send a QUESTION with a recommended option when a decision is not yours.

## Done when

- The Check passes and nothing is uncommitted in the worktree.
- Run `horch ledger finish`. Then run `horch ledger done` with a summary of the files, the decisions and the review.
";

fn with_standard_text(title: &str, goal: &str) -> String {
    format!("# 07: {title}\n\n{FIELD_BLOCK}\n\n## Goal\n\n{goal}\n\n{STANDARD_SECTIONS}")
}

const TICKETS_BY_SKILL: [(&str, &str, &str); 6] = [
    (
        "security-review",
        "Review the unsafe block in the FFI layer",
        "The raw pointer that the C library returns is read in 1 unsafe block. State its safety invariant and check aliasing.",
    ),
    (
        "web-accessibility-audit",
        "Check the settings page for keyboard and screen reader accessibility",
        "A screen reader user must reach every control of the settings page by keyboard.",
    ),
    (
        "service-observability",
        "Add structured logs and trace spans to the payment service",
        "An operator must follow 1 payment through the service with metrics, logs and traces.",
    ),
    (
        "incident-runbooks",
        "Write the postmortem action list for the login outage",
        "The login outage lasted 40 minutes. Turn the incident timeline into actions with an owner.",
    ),
    (
        "data-migrations",
        "Plan the backfill migration of the accounts column",
        "Add the nullable column, backfill it in batches, and switch reads with no downtime.",
    ),
    (
        "threat-model",
        "Write a threat model of the upload endpoint",
        "List the trust boundaries, the attackers and the mitigations of the upload endpoint.",
    ),
];

#[test]
fn the_standard_text_of_a_ticket_does_not_change_the_named_skills() {
    let named = |title: &str, ticket: &str| {
        resolve_load_first_skills(&[], title, ticket, None, None, bundled_searcher()).unwrap()
    };
    let mut wrong = Vec::new();
    for (skill, title, goal) in TICKETS_BY_SKILL {
        let short = named(title, &goal_only(title, goal));
        let full = named(title, &with_standard_text(title, goal));
        if !short.iter().any(|id| id == skill) || full != short {
            wrong.push(format!(
                "{skill}: goal only {short:?}, with the standard text {full:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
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
