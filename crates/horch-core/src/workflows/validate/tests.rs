use super::{check, Problem, Surroundings};
use crate::workflows::catalog::FINAL_FILE;
use crate::workflows::testkit::{
    computer, example_catalog, roster, skills, with_slug_in_each_path, EXAMPLE,
};

pub(super) fn problems_of(edit: impl Fn(&str, &str) -> String) -> Vec<Problem> {
    let around = Surroundings {
        roster: roster(),
        skills: skills(),
        computer: computer(),
    };
    check(&example_catalog(edit), EXAMPLE, &around)
}

fn replaced(text: &str, changes: &[(&str, &str)]) -> String {
    changes.iter().fold(text.to_string(), |text, (from, to)| {
        assert!(text.contains(from), "the file has no {from}");
        text.replacen(from, to, 1)
    })
}

pub(super) fn planted_in(file: &str, changes: &[(&str, &str)]) -> Vec<Problem> {
    problems_of(|path, text| {
        if path.ends_with(file) {
            replaced(text, changes)
        } else {
            text.to_string()
        }
    })
}

pub(super) fn planted(changes: &[(&str, &str)]) -> Vec<Problem> {
    planted_in("workflow.yaml", changes)
}

pub(super) fn assert_found(problems: &[Problem], rule: &str, place: &str, says: &str) {
    let found = problems.iter().any(|p| {
        let shown = format!("{} {}", p.at, p.key);
        p.rule == rule && shown.trim() == place && p.text.contains(says)
    });
    assert!(found, "no {rule} at '{place}' with '{says}': {problems:#?}");
}

fn assert_only(changes: &[(&str, &str)], rule: &str, place: &str, says: &str) {
    let problems = planted(changes);
    assert_found(&problems, rule, place, says);
    let others: Vec<&Problem> = problems.iter().filter(|p| p.rule != rule).collect();
    assert!(others.is_empty(), "{changes:?}: {others:#?}");
}

const GATE_06: &str = "gate: { ask: \"Approve the spec docs/feature/02-spec.md and the tickets in docs/feature/tickets/?\" }";
const LOOP: &str = "loop: { fix: [\"06\", \"07\"], max_rounds: 3 }";
const VERDICT_10: &str = "checks: [artifacts, repo, verdict]";
const ANSWERS: &str =
    "answers: { size: standard, web_ui: yes, data_change: no, trust_boundary: no }";
const DEMO_REF: &str = "  - { step: demo, when: web_ui = yes }\n";

#[test]
fn the_example_of_the_design_has_no_problem() {
    assert_eq!(problems_of(|_, text| text.to_string()), []);
}

#[test]
fn v01_an_unknown_key_version_category_type_or_step() {
    for (from, to, says) in [
        ("web: {", "wbe: {", "wbe"),
        ("type: choice", "type: chioce", "chioce"),
        ("edits: map", "edits: maps", "maps"),
        ("review: light", "review: lite", "lite"),
    ] {
        assert_only(&[(from, to)], "V1", "", says);
    }
    for (from, to, place, says) in [
        ("version: 1", "version: 2", "version", "2 is unknown"),
        (
            "category: product",
            "category: produkt",
            "phase 02 category",
            "produkt",
        ),
        ("- docs\n", "- dosc\n", "final", "'dosc' is not a step"),
        ("- docs\n", "- docs\n  - docs\n", "final", "2 times"),
        (
            "toolchain: [node]",
            "toolchain: [nodejs]",
            "toolchain",
            "nodejs",
        ),
        ("use: wf-refactor", "use: refactor", "not_for", "refactor"),
        ("id: \"01\"", "id: \"1\"", "phase 1 id", "2 digits"),
        (
            "goal: Build each ticket of the map.",
            "goal: \"\"",
            "phase 06 goal",
            "no text",
        ),
        (
            "07-change.md\n    edits",
            "07 change.md\n    edits",
            "phase 07 artifact",
            "07 change",
        ),
    ] {
        assert_found(&planted(&[(from, to)]), "V1", place, says);
    }
    let folder = planted(&[("id: wf-new-feature", "id: wf-other")]);
    assert_found(&folder, "V1", "id", "wf-other");
    let shared = planted_in(FINAL_FILE, &[("goal:", "gaol:")]);
    assert_eq!(
        (shared.len(), shared[0].file.as_str()),
        (1, "workflows/_final.yaml")
    );
}

const SLUG_QUESTION: &str =
    "default: yes\n  - { id: slug, ask: Which name?, type: text, required: true, informs: [\"01\"] }\n\nphases";

fn planted_with_slug(changes: &[(&str, &str)]) -> Vec<Problem> {
    problems_of(|path, text| {
        if !path.ends_with("workflow.yaml") {
            return text.to_string();
        }
        with_slug_in_each_path(&replaced(text, changes))
    })
}

#[test]
fn v01_a_slug_in_a_path_needs_the_required_question_slug() {
    let asked = [
        ("default: yes\n\nphases", SLUG_QUESTION),
        ("answers: { size", "answers: { slug: tree-cooling, size"),
    ];
    assert_eq!(planted_with_slug(&asked), []);
    let absent = planted_with_slug(&[]);
    assert_eq!(absent.len(), 1, "{absent:#?}");
    assert_found(&absent, "V1", "questions", "'slug'");
    let with_default = SLUG_QUESTION.replace("required: true", "default: name");
    let optional = planted_with_slug(&[(asked[0].0, &with_default), asked[1]]);
    assert_found(&optional, "V1", "questions", "'slug'");
    let not_a_slug = "answers: { slug: Tree cooling, size";
    let wrong = planted_with_slug(&[asked[0], (asked[1].0, not_a_slug)]);
    assert_found(&wrong, "V19", "fire.answers", "Tree cooling");
}

#[test]
fn v02_an_unknown_or_unusable_teammate() {
    for (from, to, place) in [
        (
            "primary: spec-writer",
            "primary: spec-riter",
            "phase 02 teammate.primary",
        ),
        (
            "primary: spec-writer, fallback: opus",
            "primary: spec-writer, fallback: spec-riter",
            "phase 02 teammate.fallback",
        ),
        (
            "team: [backend-developer",
            "team: [spec-riter",
            "phase 06 fan_out.team",
        ),
        (
            "review: light",
            "review: light\n    reviewers: [spec-riter]",
            "phase 07 reviewers",
        ),
    ] {
        assert_only(
            &[(from, to)],
            "V2",
            place,
            "'spec-riter' is not in the roster",
        );
    }
    let unusable = roster()
        .teammates
        .values()
        .filter(|t| !t.offered || crate::routing::eligible::trains_on_input(t));
    let names: Vec<&String> = unusable.map(|t| &t.name).collect();
    assert!(!names.is_empty());
    for name in names {
        let changed = format!("primary: {name}");
        let problems = planted(&[("primary: spec-writer", &changed)]);
        assert_found(&problems, "V2", "phase 02 teammate.primary", name);
    }
}

#[test]
fn v03_an_unknown_skill_no_skill_or_more_than_3() {
    for (to, says) in [
        (
            "skills: [product-reqs]",
            "'product-reqs' is not in the skill catalog",
        ),
        ("skills: []", "0 skills"),
        ("skills: [tdd, check, trace, code-standard]", "4 skills"),
    ] {
        let from = "skills: [product-requirements]";
        assert_only(&[(from, to)], "V3", "phase 02 skills", says);
    }
}

#[test]
fn v04_an_unknown_phase_id() {
    for (from, to, place) in [
        (
            "after: [\"05\"]",
            "after: [\"05\", \"55\"]",
            "phase 06 after",
        ),
        (
            LOOP,
            "loop: { fix: [\"06\", \"07\", \"55\"], max_rounds: 3 }",
            "phase 08 loop.fix",
        ),
        (
            "final_review: \"10\"",
            "final_review: \"55\"",
            "final_review",
        ),
        (
            "default: yes\n\nphases",
            "default: yes\n    informs: [\"55\"]\n\nphases",
            "questions.trust_boundary.informs",
        ),
    ] {
        assert_only(&[(from, to)], "V4", place, "'55' is not a phase");
    }
}

#[test]
fn v05_a_cycle_with_its_path() {
    let changes = [("after: [\"01\"]", "after: [\"01\", \"05\"]")];
    let problems = planted(&changes);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert_eq!(
        (problems[0].rule.as_str(), problems[0].key.as_str()),
        ("V5", "after")
    );
    let path = problems[0].text.split_once(": ").unwrap().1;
    let ids: Vec<&str> = path.split(" -> ").collect();
    assert_eq!(ids.first(), ids.last(), "{path}");
    assert!(ids.contains(&"02") && ids.contains(&"05"), "{path}");
}

#[test]
fn v06_a_phase_id_that_is_there_2_times() {
    assert_only(
        &[("id: \"09\"", "id: \"08\""), ("\"08\", \"09\"]", "\"08\"]")],
        "V6",
        "phase 08 id",
        "2 times",
    );
}

#[test]
fn v07_a_teammate_that_cannot_do_the_edit() {
    let read_only = "architect-reviewer";
    for (from, place, tool) in [
        ("primary: spec-writer", "phase 02 teammate.primary", "Write"),
        (
            "primary: sonnet-feature",
            "phase 07 teammate.primary",
            "Edit",
        ),
    ] {
        let to = format!("primary: {read_only}");
        assert_only(&[(from, &to)], "V7", place, &format!("cannot use {tool}"));
    }
    let team = format!("team: [{read_only}, ");
    assert_only(
        &[("team: [", &team)],
        "V7",
        "phase 06 fan_out.team",
        "cannot use Edit",
    );
}

#[test]
fn v08_a_gate_without_a_question_or_about_work_that_is_not_there() {
    let gate = |ask: &str| format!("gate: {{ ask: \"{ask}\" }}");
    for (ask, says) in [
        ("", "asks no question"),
        (
            "Approve docs/feature/10-acceptance.md?",
            "no phase before it writes",
        ),
        (
            "Does phase 07 pass?",
            "phase 07, which it does not wait for",
        ),
        ("Approve docs/feature/03-design.md?", "can be off"),
        ("Approve phase 04?", "phase 04, which can be off"),
    ] {
        assert_only(&[(GATE_06, &gate(ask))], "V8", "phase 06 gate.ask", says);
    }
    let allowed = gate("Approve docs/feature/03-design.md, if it ran?");
    assert_eq!(planted(&[(GATE_06, &allowed)]), []);
}

#[test]
fn v09_an_output_that_nobody_reads() {
    let changes = [(
        "artifact: docs/feature/01-research.md",
        "artifact: [docs/feature/01-research.md, docs/feature/extra.md]",
    )];
    assert_only(&changes, "V9", "phase 01 artifact", "docs/feature/extra.md");
    let read_only_by_09 = [
        changes[0],
        (
            "inputs: [landed/06, docs/feature/07-change.md]\n    artifact: docs/feature/09",
            "inputs: [landed/06, docs/feature/07-change.md, docs/feature/extra.md]\n    artifact: docs/feature/09",
        ),
        ("08-security.md, docs/feature/09-ui-review.md", "08-security.md"),
        ("deliverables: [", "deliverables: [docs/feature/09-ui-review.md, "),
    ];
    let problems = planted(&read_only_by_09);
    assert_found(&problems, "V9", "phase 01 artifact", "web_ui=no");
    assert_eq!(problems.len(), 1, "{problems:#?}");
    let absent = [("deliverables: [", "deliverables: [docs/none.md, ")];
    assert_only(
        &absent,
        "V9",
        "deliverables",
        "no phase writes 'docs/none.md'",
    );
}

#[test]
fn v10_an_input_that_no_earlier_phase_writes() {
    for (from, to, place) in [
        (
            "inputs: [docs/feature/01-research.md]",
            "inputs: [docs/feature/01-research.md, docs/x.md]",
            "phase 02 inputs",
        ),
        (
            "inputs: [docs/feature/01-research.md]",
            "inputs: [docs/feature/01-research.md, docs/feature/05-late.md]",
            "phase 02 inputs",
        ),
        (
            "map: docs/feature/tickets/MAP.md",
            "map: docs/other/MAP.md",
            "phase 06 fan_out.map",
        ),
    ] {
        assert_only(&[(from, to)], "V10", place, "no phase before it");
    }
}

#[test]
fn v11_an_unknown_check_or_an_edit_without_the_repository_check() {
    for (from, to, place, says) in [
        (
            "checks: [artifacts, tickets]",
            "checks: [artifacts, tickts]",
            "phase 05 checks",
            "'tickts' is not a check",
        ),
        (
            "checks: [artifacts, repo]",
            "checks: [artifacts]",
            "phase 07 checks",
            "needs the check 'repo'",
        ),
        (
            "checks: [repo]",
            "checks: []",
            "phase 06 checks",
            "needs the check 'repo'",
        ),
        (
            "checks: [artifacts, repo]",
            "checks: [artifacts, repo, tickets]",
            "phase 07 checks",
            "the folder of the tickets",
        ),
        (
            "\nphases:",
            "\nchecks:\n  repo: test -s x\n\nphases:",
            "checks.repo",
            "built-in",
        ),
    ] {
        assert_only(&[(from, to)], "V11", place, says);
    }
}

#[test]
fn v12_a_command_with_a_program_that_is_not_there() {
    let checks = |command: &str| format!("\nchecks:\n  own: {command:?}\n\nphases:");
    for (command, says) in [
        ("test -s x && magick x", "'magick'"),
        ("cat x | jq .", "'jq'"),
        ("test \"$(magick x)\" = 1", "'magick'"),
        ("ffmpeg -version", "'ffmpeg'"),
        ("echo `date`", "backtick"),
    ] {
        assert_only(
            &[("\nphases:", &checks(command))],
            "V12",
            "checks.own",
            says,
        );
    }
    let good = checks("{repo_check} && npm test && git diff --quiet || ! grep -q x y");
    assert_eq!(planted(&[("\nphases:", &good)]), []);
}

#[test]
fn v13_a_product_without_a_final_review() {
    assert_only(
        &[("final_review: \"10\"\n", "")],
        "V13",
        "final_review",
        "name the phase",
    );
    let last_review = "- id: \"10\"\n    title: Prove each acceptance criterion end to end\n";
    let off = format!("{last_review}    when: web_ui = yes\n");
    let problems = planted(&[(last_review, &off)]);
    assert_found(&problems, "V13", "phase 10 when", "web_ui=no");
    let early = [("final_review: \"10\"", "final_review: \"08\"")];
    assert_found(
        &planted(&early),
        "V13",
        "phase 10 gate",
        "after the final review 08",
    );
    assert_found(
        &planted(&early),
        "V13",
        "phase 09 loop",
        "while the final review 08",
    );
    let silent = [(VERDICT_10, "checks: [artifacts, repo]")];
    assert_found(&planted(&silent), "V13", "phase 10 checks", "'verdict'");
}

#[test]
fn v14_a_web_workflow_without_the_demo_at_its_end() {
    for (changes, says) in [
        (
            vec![(DEMO_REF, ""), ("\n  demo: yes", "")],
            "needs the step 'demo'",
        ),
        (
            vec![("web: { when: web_ui = yes }", "web: false")],
            "web is false",
        ),
        (
            vec![("web: { when: web_ui = yes }", "web: true")],
            "no condition",
        ),
        (
            vec![(DEMO_REF, "  - { step: demo, when: size = large }\n")],
            "same condition",
        ),
        (
            vec![
                ("  - docs\n", ""),
                (
                    DEMO_REF,
                    "  - { step: demo, when: web_ui = yes }\n  - docs\n",
                ),
            ],
            "last ticket",
        ),
    ] {
        assert_only(&changes, "V14", "final", says);
    }
}

#[test]
fn v15_a_gate_with_half_a_default() {
    let shared = "default: yes, timeout_s: 30";
    for (to, key, says) in [
        ("default: yes", "gate.timeout_s", "needs a time limit"),
        ("timeout_s: 30", "gate.default", "needs a default"),
        ("default: maybe, timeout_s: 30", "gate.default", "'maybe'"),
        ("default: yes, timeout_s: 4", "gate.timeout_s", "4 is not"),
        (
            "default: yes, timeout_s: 3601",
            "gate.timeout_s",
            "3601 is not",
        ),
    ] {
        let problems = planted_in(FINAL_FILE, &[(shared, to)]);
        assert_eq!(problems.len(), 1, "{problems:#?}");
        assert_eq!(problems[0].file, "workflows/_final.yaml");
        assert_found(&problems, "V15", &format!("step demo {key}"), says);
    }
    let no_default = planted_in(FINAL_FILE, &[(&format!(", {shared}"), "")]);
    assert_found(
        &no_default,
        "V15",
        "step demo gate.default",
        "the step 'demo'",
    );
    let waited = GATE_06.replace("?\" }", "?\", default: yes, timeout_s: 30 }");
    assert_only(
        &[(GATE_06, &waited)],
        "V15",
        "phase 06 gate.default",
        "a task waits",
    );
}

#[test]
fn v16_a_loop_that_cannot_end_or_cannot_fix() {
    for (to, key, says) in [
        (
            "loop: { fix: [\"06\", \"07\"] }",
            "loop.max_rounds",
            "from 1 to 5",
        ),
        (
            "loop: { fix: [\"06\", \"07\"], max_rounds: 6 }",
            "loop.max_rounds",
            "from 1 to 5",
        ),
        (
            "loop: { fix: [\"06\", \"07\", \"10\"], max_rounds: 3 }",
            "loop.fix",
            "phase 10 is not before",
        ),
        ("loop: { fix: [], max_rounds: 3 }", "loop.fix", "1 or more"),
        (
            "loop: { fix: [\"06\"], max_rounds: 3 }",
            "loop.fix",
            "size=small",
        ),
    ] {
        assert_only(&[(LOOP, to)], "V16", &format!("phase 08 {key}"), says);
    }
    let silent = [("checks: [artifacts, verdict]", "checks: [artifacts]")];
    assert_only(&silent, "V16", "phase 08 checks", "'verdict'");
}

#[test]
fn v17_a_question_or_a_condition_that_does_not_fit() {
    let question = |text: &str| format!("default: yes\n  - {text}\n\nphases");
    let from = "default: yes\n\nphases";
    for (from, to, place, says) in [
        (
            "when: size = large\n    inputs",
            "when: sise = large\n    inputs",
            "phase 03 when",
            "'sise'",
        ),
        (
            "when: size = large\n    inputs",
            "when: size = huge\n    inputs",
            "phase 03 when",
            "'huge'",
        ),
        (
            "when: size = large\n    inputs",
            "when: size is large\n    inputs",
            "phase 03 when",
            "size is large",
        ),
        (
            "default: standard",
            "default: normal",
            "questions.size",
            "the default",
        ),
        (
            "default: standard",
            "required: true",
            "questions.size",
            "needs a default",
        ),
        (
            "default: standard",
            "default: standard\n    required: true",
            "questions.size",
            "1 of default and required",
        ),
        (
            "options: [small, standard, large]",
            "options: [standard]",
            "questions.size",
            "2 or more",
        ),
    ] {
        assert_found(&planted(&[(from, to)]), "V17", place, says);
    }
    let unused = question("{ id: extra, ask: Why?, type: text, required: true }");
    assert_found(
        &planted(&[(from, &unused)]),
        "V17",
        "questions.extra",
        "no informs",
    );
}

#[test]
fn v17_answers_that_leave_no_phase() {
    let changes = [
        ("when: size = small", "when: size = small and web_ui = yes"),
        (
            "when: trust_boundary = yes",
            "when: trust_boundary = yes and size = large",
        ),
        (
            "after: [\"06\", \"07\", \"08\", \"09\"]",
            "after: [\"06\", \"07\", \"08\", \"09\"]\n    when: size = large",
        ),
        (
            "when: data_change = yes",
            "when: data_change = yes and size = large",
        ),
    ];
    assert_found(&planted(&changes), "V17", "phases", "size=small");
}

#[test]
fn v17_more_combinations_than_the_limit() {
    let ids: Vec<String> = (0..9).map(|n| format!("q{n}")).collect();
    let questions: String = ids
        .iter()
        .map(|id| format!("  - {{ id: {id}, ask: Why?, type: yes_no, default: yes }}\n"))
        .collect();
    let condition: Vec<String> = ids.iter().map(|id| format!("{id} = yes")).collect();
    let when = format!(
        "when: size = large and {}\n    inputs",
        condition.join(" and ")
    );
    let changes = [
        ("\nphases:", &*format!("{questions}\nphases:")),
        ("when: size = large\n    inputs", &when),
    ];
    assert_found(&planted(&changes), "V17", "questions", "1024");
}

#[test]
fn v18_an_edit_without_a_review_and_a_fan_out_without_its_parts() {
    for (from, to, place) in [
        ("    review: light\n", "", "phase 07 review"),
        (
            "skills: [product-requirements]",
            "skills: [product-requirements]\n    review: full",
            "phase 02 review",
        ),
        (GATE_06, "", "phase 06 gate"),
        (
            "review: light",
            "review: light\n    fan_out: { map: docs/feature/04-data.md, team: [opus] }",
            "phase 07 fan_out",
        ),
        (
            "edits: map",
            "edits: map\n    artifact: docs/x.md",
            "phase 06 artifact",
        ),
    ] {
        assert_only(&[(from, to)], "V18", place, "");
    }
    let team = "[backend-developer, frontend-developer, opus-domain, sonnet-feature, codex-sol, codex-terra, design-system-engineer, rust-developer, swift-developer]";
    assert_only(&[(team, "[]")], "V18", "phase 06 fan_out.team", "a team");
    let none = [(
        "skills: [product-requirements]",
        "skills: [product-requirements]\n    review: none",
    )];
    assert_eq!(planted(&none), []);
}

#[test]
fn v18_an_edit_with_all_its_outputs_in_ai_docs() {
    let output = "artifact: docs/feature/07-change.md\n    edits: scope";
    let outside = output.replace("docs/feature/", "ai_docs/");
    let problems = planted(&[(output, &outside)]);
    assert_found(&problems, "V18", "phase 07 artifact", "outside git");
    let both = output.replace(
        "docs/feature/07-change.md",
        "[docs/feature/07-change.md, ai_docs/log.md]",
    );
    let has_v18 = |from: &str, to: &str| planted(&[(from, to)]).iter().any(|p| p.rule == "V18");
    assert!(!has_v18(output, &both));
    let report = "artifact: docs/feature/01-research.md\n    edits: artifact";
    assert!(!has_v18(report, &report.replace("docs/", "ai_docs/")));
}

#[test]
fn v18_a_final_step_that_edits_with_all_its_outputs_in_ai_docs() {
    let changes = [(
        "artifact: docs/docs-changes.md",
        "artifact: ai_docs/docs.md",
    )];
    let problems = planted_in(FINAL_FILE, &changes);
    assert_found(&problems, "V18", "step docs artifact", "outside git");
}

#[test]
fn v19_a_guide_or_a_fire_that_is_not_complete() {
    for section in [
        "When to use it",
        "What you get",
        "Before you start",
        "The phases",
        "Questions and gates",
        "When it goes wrong",
        "Next workflow",
    ] {
        let heading = format!("## {section}");
        let problems = planted_in("guide.md", &[(&heading, "## Other")]);
        assert_eq!(problems.len(), 1, "{problems:#?}");
        assert_eq!(problems[0].file, "workflows/wf-new-feature/guide.md");
        assert_found(&problems, "V19", "", section);
    }
    for (to, says) in [
        ("answers: { size: standard, web_ui: yes, data_change: no }", "'trust_boundary' has no answer"),
        ("answers: { size: standard, web_ui: yes, data_change: no, trust_boundary: no, color: red }", "'color' is not a question"),
        ("answers: { size: huge, web_ui: yes, data_change: no, trust_boundary: no }", "'huge'"),
    ] {
        assert_only(&[(ANSWERS, to)], "V19", "fire.answers", says);
    }
    assert_only(&[("\n  demo: yes", "")], "V19", "fire.demo", "demo");
}
