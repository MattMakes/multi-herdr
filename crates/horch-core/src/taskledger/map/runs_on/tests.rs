use super::*;
use crate::harness::HarnessKind;
use crate::routing::runs_on::Computer;

const FULL: &str = "**Runs on:** primary harness `codex` model `sol` effort `high`, \
                    fallback model `fable` · **Approved:** `fable`";

fn ticket(line: &str) -> String {
    format!(
        "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `rust-developer`, fallback `opus` · **Parallel:** yes\n\
         {line}\n**Kind:** docs\n**Own:** `docs/a.md`\n\nText\n"
    )
}

fn everything() -> ThisComputer {
    ThisComputer::new(Box::new(Computer::with_every_harness))
}

fn problem_of(line: &str) -> Option<(usize, String)> {
    let roster = Roster::builtin().unwrap();
    problem(
        &ticket(line),
        "rust-developer",
        Some("opus"),
        &roster,
        &everything(),
    )
}

#[test]
fn a_line_gives_each_side_its_harness_model_and_effort() {
    let runs_on = read(&ticket(FULL));
    assert_eq!(
        runs_on.primary,
        RunChoice {
            harness: Some(HarnessKind::Codex),
            model: Some("sol".into()),
            effort: Some("high".into()),
            is_approved: false,
        }
    );
    assert_eq!(
        runs_on.fallback,
        RunChoice {
            model: Some("fable".into()),
            is_approved: true,
            ..RunChoice::default()
        }
    );
}

#[test]
fn a_line_outside_the_field_block_or_in_a_ticket_with_no_version_is_text() {
    let below = ticket("**Review:** none") + FULL;
    let unversioned = ticket(FULL).replace("<!-- horch-ticket: 1 -->\n", "");
    for text in [below, unversioned] {
        assert_eq!(read(&text), RunsOn::default(), "{text}");
    }
}

#[test]
fn a_line_that_is_written_again_reads_the_same() {
    for line in [
        FULL,
        "**Runs on:** fallback harness `pi` model `ollama/qwen3.8`",
        "**Runs on:** primary effort `low`",
    ] {
        assert_eq!(parse(line).unwrap().to_string(), line);
    }
}

#[test]
fn a_malformed_line_is_refused_with_the_form() {
    for (line, why) in [
        ("**Runs on:** `codex`", "names no side"),
        ("**Runs on:** primary `codex`", "'`codex`'"),
        ("**Runs on:** primary harness codex", "'codex'"),
        ("**Runs on:** primary", "primary has no part"),
        ("**Runs on:** primary model `a` model `b`", "2 times model"),
        (
            "**Runs on:** primary model `a`, primary effort `low`",
            "2 times primary",
        ),
        ("**Runs on:** primary harness `emacs`", "emacs"),
        (
            "**Runs on:** primary model `sonnet` · **Parallel:** yes",
            "Parallel",
        ),
        (
            "**Runs on:** primary model `sonnet` · **Approved:** `fable`",
            "no side has the model fable",
        ),
    ] {
        let problem = parse(line).unwrap_err();
        assert!(problem.starts_with("Runs on"), "{line}: {problem}");
        assert!(problem.contains(why), "{line}: {problem}");
    }
}

#[test]
fn a_choice_that_cannot_start_is_a_problem_of_the_line_with_the_side_and_the_repair() {
    let (line, why) = problem_of("**Runs on:** primary model `opus-9`").unwrap();
    assert_eq!(line, 5);
    assert!(
        why.starts_with("Runs on, primary rust-developer: claude has no model 'opus-9'"),
        "{why}"
    );
    let (_, why) = problem_of("**Runs on:** fallback model `fable`").unwrap();
    assert!(
        why.starts_with("Runs on, fallback opus: fable is of the reserved tier fable"),
        "{why}"
    );
    assert_eq!(problem_of(FULL), None);
}

#[test]
fn a_fallback_part_needs_a_fallback_teammate() {
    let roster = Roster::builtin().unwrap();
    let text = ticket("**Runs on:** fallback model `sonnet`");
    let (_, why) = problem(&text, "rust-developer", None, &roster, &everything()).unwrap();
    assert_eq!(
        why,
        "Runs on has a fallback part, but the ticket has no fallback teammate; add it to Persona"
    );
}

#[test]
fn a_wrong_word_is_a_problem_of_the_ticket_and_never_the_default() {
    let (line, why) = problem_of("**Runs on:** primary harness `codx` model `sol`").unwrap();
    assert_eq!(line, 5);
    assert!(why.contains("codx"), "{why}");
}

#[test]
fn a_line_that_horch_does_not_read_is_refused() {
    let unversioned = ticket(FULL).replace("<!-- horch-ticket: 1 -->\n", "");
    let only_line = format!("# 01: A\n\n{FULL}\n");
    let below = ticket("**Review:** none") + FULL + "\n\n## Goal\n";
    let twice = ticket(&format!("{FULL}\n{FULL}"));
    let roster = Roster::builtin().unwrap();
    for (text, line, part) in [
        (unversioned, 4, "<!-- horch-ticket: 1 -->"),
        (only_line, 3, "<!-- horch-ticket: 1 -->"),
        (below, 10, "field block"),
        (twice, 6, "2 lines"),
    ] {
        let found = problem(
            &text,
            "rust-developer",
            Some("opus"),
            &roster,
            &everything(),
        );
        let (at, why) = found.expect(&text);
        assert_eq!(at, line, "{text}");
        assert!(why.contains(part), "{why}");
    }
    let example = ticket("**Review:** none") + "\n## Goal\n\n" + FULL + "\n";
    let found = problem(
        &example,
        "rust-developer",
        Some("opus"),
        &roster,
        &everything(),
    );
    assert_eq!(found, None, "a line in the body is an example");
}

#[test]
fn the_same_teammate_needs_2_choices_that_start_differently() {
    let roster = Roster::builtin().unwrap();
    let of =
        |name: &str, line: &str| problem(&ticket(line), name, Some(name), &roster, &everything());
    for (name, line) in [
        ("opus", "**Runs on:** fallback model `opus`"),
        ("codex-sol", "**Runs on:** fallback model `sol`"),
    ] {
        let (_, why) = of(name, line).expect(line);
        assert!(why.contains("start the same"), "{why}");
    }
    assert_eq!(of("opus", "**Runs on:** fallback model `sonnet`"), None);
    assert_eq!(of("opus", "**Runs on:** fallback effort `low`"), None);
}
