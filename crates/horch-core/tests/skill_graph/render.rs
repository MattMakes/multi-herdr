use super::*;

fn logic_of(text: &str) -> horch_core::skill_graph::schema::LogicGraph {
    horch_marketplace::yaml::from_str(text).unwrap()
}

#[test]
fn mut_66_render_step_map_lists_scenes_steps_and_the_report_command() {
    let map = render_step_map(&logic_of(ALPHA_LOGIC));
    let want = "--- STEP MAP (alpha) ---
procedure: Do the alpha work.
scene prepare (PREPARE): Get ready.
  - read-ticket
    when: the task starts
    do: read the ticket
    check: the ticket is open
    optional: no; skip reason: not required
    see: SKILL.md#Alpha
  - write-test
    when: the ticket is read
    do: write a test
    check: the test fails
    needs: read-ticket
    optional: no; skip reason: not required
    see: references/guide.md#Tests
Report each step: horch ledger step alpha <step-id>
Report a skip: horch ledger step alpha <step-id> --status skipped --note \"<reason>\"
--- END STEP MAP (alpha) ---
";
    assert_eq!(map, want);
}

#[test]
fn render_step_map_shows_an_optional_step_its_skip_reason_and_each_section() {
    let text = ALPHA_LOGIC.replacen(
        "needs: [read-ticket]\n        source: {file: references/guide.md, section: Tests}",
        "needs: [read-ticket]\n        optional: true\n        report_skip_reason: true\n        source: {file: references/guide.md, section: [Tests, More tests]}",
        1,
    );
    let map = render_step_map(&logic_of(&text));
    let want = "    needs: read-ticket
    optional: yes; skip reason: required
    see: references/guide.md#Tests; references/guide.md#More tests
";
    assert!(map.contains(want), "{map}");
}

#[test]
fn render_step_map_shows_the_steps_and_the_topics_of_a_reference_skill_with_steps() {
    let text = BETA_LOGIC.replacen(
        "topics:\n",
        "scenes:\n  - id: act\n    type: ACT\n    goal: Use beta.\n    steps:\n      - id: use-beta\n        when: beta is needed\n        do: use beta\n        check: beta works\n        source: {file: SKILL.md, section: Alpha}\ntopics:\n",
        1,
    );
    let map = render_step_map(&logic_of(&text));
    let want = "--- STEP MAP (beta) ---
reference: Facts about beta.
scene act (ACT): Use beta.
  - use-beta
    when: beta is needed
    do: use beta
    check: beta works
    optional: no; skip reason: not required
    see: SKILL.md#Alpha
topics:
  - beta-basics: Basics
    triggers: beta basics
    see: SKILL.md#Alpha
Report each step: horch ledger step beta <step-id>
Report a skip: horch ledger step beta <step-id> --status skipped --note \"<reason>\"
--- END STEP MAP (beta) ---
";
    assert_eq!(map, want);
}

#[test]
fn mut_66_render_step_map_prints_a_topic_map_for_a_reference_skill() {
    let map = render_step_map(&logic_of(BETA_LOGIC));
    let want = "--- TOPIC MAP (beta) ---
reference: Facts about beta.
  - beta-basics: Basics
    triggers: beta basics
    see: SKILL.md#Alpha
--- END TOPIC MAP (beta) ---
";
    assert_eq!(map, want);
}

#[test]
fn render_step_map_keeps_each_field_on_one_line() {
    let text = ALPHA_LOGIC.replace(
        "do: read the ticket",
        "do: >-\n          read\n\n          the ticket",
    );
    let map = render_step_map(&logic_of(&text));
    assert!(map.contains("    do: read the ticket\n"), "{map}");
}

fn many_skills_fixture(skills: usize, when_len: usize) -> Fixture {
    let f = Fixture::new();
    let filler = "x".repeat(when_len);
    let mut list = Vec::new();
    for n in 0..skills {
        let id = format!("skill-{n:02}");
        let whens: Vec<String> = (0..3).map(|t| format!("case {n} {t} {filler}")).collect();
        let phrases: Vec<String> = (0..3).map(|t| format!("phrase {n} {t}")).collect();
        let triggers: Vec<(&str, &str, u32)> = (0..3)
            .map(|t| (phrases[t].as_str(), whens[t].as_str(), t as u32))
            .collect();
        f.described(
            &id,
            "A skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(&id, "Do the work.")
            }),
        );
        list.push(id);
    }
    f.teammate("many", &format!("skills: [{}]\n", list.join(", ")));
    f
}

fn trigger_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("when ")).collect()
}

#[test]
fn mut_63_the_trigger_list_caps_lines_and_names_the_omitted_count() {
    let f = many_skills_fixture(20, 10);
    let text = render_trigger_list(&assemble(&f.inputs()), "many");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    assert!(shown.iter().map(|l| l.len() + 1).sum::<usize>() <= TRIGGER_MAX_BYTES);
    let omitted = 60 - shown.len();
    let elision: Vec<&str> = text.lines().filter(|l| !l.starts_with("when ")).collect();
    assert_eq!(elision.len(), 1, "{text}");
    assert!(
        elision[0].contains(&format!("{omitted} more")),
        "{}",
        elision[0]
    );
    assert!(
        elision[0].contains("horch skills search \"<topic>\" --persona many"),
        "{}",
        elision[0]
    );
}

#[test]
fn mut_63_the_trigger_list_caps_bytes_before_lines_for_long_conditions() {
    let f = many_skills_fixture(20, 400);
    let text = render_trigger_list(&assemble(&f.inputs()), "many");
    let shown = trigger_lines(&text);
    let bytes: usize = shown.iter().map(|l| l.len() + 1).sum();
    assert!(bytes <= TRIGGER_MAX_BYTES, "{bytes} bytes:\n{text}");
    assert!(shown.len() < TRIGGER_MAX_LINES, "{text}");
    assert!(
        text.contains(&format!("{} more", 60 - shown.len())),
        "{text}"
    );
}

#[test]
fn the_trigger_list_has_no_elision_line_when_nothing_is_omitted() {
    let f = Fixture::standard();
    let text = render_trigger_list(&assemble(&f.inputs()), "worker");
    assert_eq!(
        text,
        "when a ticket names alpha -> horch skills read alpha\nwhen a question names beta -> horch skills read beta\n"
    );
}

#[test]
fn mut_64_the_trigger_list_orders_by_link_strength_then_depth_and_drops_blocked_skills() {
    let f = Fixture::new();
    f.described(
        "aaa",
        "Offered.",
        Some(&Logic {
            triggers: &[("aaa shallow", "aaa shallow case", 0)],
            ..logic("aaa", "Offered.")
        }),
    );
    f.described(
        "zzz",
        "Expected.",
        Some(&Logic {
            triggers: &[
                ("zzz shallow", "zzz shallow case", 0),
                ("zzz deep", "zzz deep case", 2),
            ],
            ..logic("zzz", "Expected.")
        }),
    );
    f.described(
        "ban",
        "Blocked.",
        Some(&Logic {
            triggers: &[("ban case", "ban case", 0)],
            ..logic("ban", "Blocked.")
        }),
    );
    f.teammate(
        "ord",
        "skills: [zzz]\navailable_skills: [aaa]\ndisabled_skills: [\"horch:ban\"]\n",
    );
    let text = render_trigger_list(&assemble(&f.inputs()), "ord");
    assert_eq!(
        text,
        "when zzz shallow case -> horch skills read zzz\nwhen zzz deep case -> horch skills read zzz\nwhen aaa shallow case -> horch skills read aaa\n"
    );
}

fn deep_first_fixture(skills: usize, per_skill: u32) -> Fixture {
    let f = Fixture::new();
    let mut list = Vec::new();
    for n in 0..skills {
        let id = format!("skill-{n:02}");
        let cases: Vec<(String, String, u32)> = (0..per_skill)
            .map(|d| (format!("p {n} {d}"), format!("depth {d} of {id}"), d))
            .collect();
        let triggers: Vec<(&str, &str, u32)> = cases
            .iter()
            .map(|(p, w, d)| (p.as_str(), w.as_str(), *d))
            .collect();
        f.described(
            &id,
            "A skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(&id, "Do the work.")
            }),
        );
        list.push(id);
    }
    f.teammate("deep", &format!("skills: [{}]\n", list.join(", ")));
    f
}

#[test]
fn the_trigger_list_shows_the_entry_trigger_of_each_gating_skill_inside_the_cap() {
    let f = deep_first_fixture(8, 3);
    let text = render_trigger_list(&assemble(&f.inputs()), "deep");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    for n in 0..8 {
        let entry = format!("when depth 0 of skill-{n:02} -> horch skills read skill-{n:02}");
        assert!(shown.contains(&entry.as_str()), "no {entry}:\n{text}");
    }
    let per_skill = |id: &str| shown.iter().filter(|l| l.ends_with(id)).count();
    assert!(
        (0..8).all(|n| per_skill(&format!("skill-{n:02}")) <= 2),
        "{text}"
    );
}

#[test]
fn the_trigger_list_of_one_skill_keeps_its_size_class_and_lists_shallow_first() {
    let f = deep_first_fixture(1, 13);
    let text = render_trigger_list(&assemble(&f.inputs()), "deep");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    assert_eq!(
        shown[0],
        "when depth 0 of skill-00 -> horch skills read skill-00"
    );
    assert!(!text.contains("depth 12 of"), "{text}");
    assert!(text.contains("1 more"), "{text}");
}

#[test]
fn the_trigger_list_lists_a_skill_trigger_once_when_a_persona_links_it_twice() {
    let f = Fixture::new();
    f.described(
        "dup",
        "Twice.",
        Some(&Logic {
            triggers: &[("dup case", "dup case", 0)],
            ..logic("dup", "Twice.")
        }),
    );
    f.teammate("twice", "skills: [dup]\nskills_when:\n  \"*.rs\": [dup]\n");
    let text = render_trigger_list(&assemble(&f.inputs()), "twice");
    assert_eq!(text, "when dup case -> horch skills read dup\n");
}

#[test]
fn the_trigger_list_is_empty_for_an_unknown_persona() {
    let f = Fixture::standard();
    assert_eq!(render_trigger_list(&assemble(&f.inputs()), "nobody"), "");
}

fn uneven_depth_fixture() -> Fixture {
    let f = Fixture::new();
    let mut list = Vec::new();
    for n in 0..7u32 {
        let id = format!("skill-{n:02}");
        let base = if n == 6 { 2 } else { 0 };
        let cases: Vec<(String, String, u32)> = (base..base + 2)
            .map(|d| (format!("p {n} {d}"), format!("depth {d} of {id}"), d))
            .collect();
        let triggers: Vec<(&str, &str, u32)> = cases
            .iter()
            .map(|(p, w, d)| (p.as_str(), w.as_str(), *d))
            .collect();
        f.described(
            &id,
            "A skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(&id, "Do the work.")
            }),
        );
        list.push(id);
    }
    f.teammate("uneven", &format!("skills: [{}]\n", list.join(", ")));
    f
}

#[test]
fn mut_64_inside_a_class_the_trigger_list_shows_1_trigger_of_each_skill_before_a_second() {
    let f = uneven_depth_fixture();
    let text = render_trigger_list(&assemble(&f.inputs()), "uneven");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    assert!(
        shown.contains(&"when depth 2 of skill-06 -> horch skills read skill-06"),
        "inside a class, the 1st trigger of skill-06 must come before the 2nd trigger of the other gating skills:\n{text}"
    );
    assert!(
        !shown.contains(&"when depth 1 of skill-05 -> horch skills read skill-05"),
        "inside a class, the 12 lines hold 7 first triggers and 5 second triggers:\n{text}"
    );
    assert!(text.contains("...and 2 more triggers"), "{text}");
}

#[test]
fn mut_65_the_trigger_list_cuts_a_condition_at_120_characters_and_collapses_white_space() {
    let kept = "the operator asks for a long change that touches the parser, the renderer, the step report and the skill load records at";
    assert_eq!(kept.chars().count(), 120);
    let when = format!("{}omically and at once", kept.replace(' ', "  \t "));
    let f = Fixture::new();
    f.described(
        "long",
        "Long.",
        Some(&Logic {
            triggers: &[("long case", &when, 0)],
            ..logic("long", "Long.")
        }),
    );
    f.teammate("cut", "skills: [long]\n");
    let text = render_trigger_list(&assemble(&f.inputs()), "cut");
    assert_eq!(text, format!("when {kept} -> horch skills read long\n"));
}

type Cases = Vec<(String, String, u32)>;
type SkillCases = (String, Cases);

fn gating_fixture(name: &str, skills: &[SkillCases]) -> Fixture {
    let f = Fixture::new();
    for (id, cases) in skills {
        let triggers: Vec<(&str, &str, u32)> = cases
            .iter()
            .map(|(p, w, d)| (p.as_str(), w.as_str(), *d))
            .collect();
        f.described(
            id,
            "A skill.",
            Some(&Logic {
                triggers: &triggers,
                ..logic(id, "Do the work.")
            }),
        );
    }
    let list: Vec<&str> = skills.iter().map(|(id, _)| id.as_str()).collect();
    f.teammate(name, &format!("skills: [{}]\n", list.join(", ")));
    f
}

fn case(id: &str, depth: u32) -> (String, String, u32) {
    (
        format!("p {id} {depth}"),
        format!("depth {depth} of {id}"),
        depth,
    )
}

#[test]
fn mut_64_a_third_trigger_of_one_skill_does_not_come_before_the_second_trigger_of_another() {
    let mut skills = vec![(
        "skill-00".to_owned(),
        vec![
            case("skill-00", 0),
            case("skill-00", 1),
            case("skill-00", 2),
        ],
    )];
    for n in 1..10 {
        let id = format!("skill-{n:02}");
        skills.push((id.clone(), vec![case(&id, 0), case(&id, 5)]));
    }
    let f = gating_fixture("third", &skills);
    let text = render_trigger_list(&assemble(&f.inputs()), "third");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), TRIGGER_MAX_LINES, "{text}");
    assert!(
        shown.contains(&"when depth 5 of skill-01 -> horch skills read skill-01"),
        "the 2nd trigger of skill-01 must come before the 3rd trigger of skill-00:\n{text}"
    );
    assert!(
        !shown.contains(&"when depth 2 of skill-00 -> horch skills read skill-00"),
        "{text}"
    );
}

#[test]
fn mut_63_the_trigger_list_may_fill_the_byte_cap_exactly() {
    let when = "c".repeat(120);
    let skills: Vec<SkillCases> = (0..11)
        .map(|n| {
            let id = format!("skill-{n:06}");
            (id.clone(), vec![(format!("p {id}"), when.clone(), 0)])
        })
        .collect();
    let f = gating_fixture("exact", &skills);
    let text = render_trigger_list(&assemble(&f.inputs()), "exact");
    let shown = trigger_lines(&text);
    assert_eq!(shown.len(), 10, "{text}");
    assert_eq!(
        shown.iter().map(|l| l.len() + 1).sum::<usize>(),
        TRIGGER_MAX_BYTES,
        "{text}"
    );
    assert!(text.contains("...and 1 more triggers"), "{text}");
}
