use std::path::Path;

use crate::skills::SkillCatalog;
use crate::taskledger::map::{queue_problems, ticket_problems};

const CHOICE: &str = "primary harness `codex` model `sol`";

fn ticket(version: &str, fields: &str) -> String {
    format!(
        "# 01: A\n\n{version}**Persona:** primary `opus` · **Parallel:** yes\n{fields}\n\n## Goal\n\n\
         **Runs on:** an example in the body\n"
    )
}

fn versioned(fields: &str) -> String {
    ticket("<!-- horch-ticket: 1 -->\n", fields)
}

fn problems(text: &str) -> Vec<(usize, String)> {
    queue_problems(text, &SkillCatalog::bundled().unwrap(), Path::new("/x"))
}

fn assert_refused(text: &str, line: usize) {
    let found = problems(text);
    let [(at, why)] = &found[..] else {
        panic!("{text}\n{found:?}");
    };
    assert_eq!(*at, line, "{text}");
    assert!(why.contains("**Runs on:** primary harness"), "{why}");
}

#[test]
fn another_spelling_or_form_of_runs_on_is_refused_with_the_right_form() {
    for written in [
        "**Run on:**",
        "**Runs-on:**",
        "**RunsOn:**",
        "**Runs on**:",
        "**Runs on**",
        "Runs on:",
        "- **Runs on:**",
        "* Runs on:",
    ] {
        let line = format!("{written} {CHOICE}");
        assert_refused(&versioned(&line), 5);
        assert_refused(&ticket("", &line), 4);
    }
}

#[test]
fn runs_on_on_the_line_of_another_field_is_refused() {
    let line = format!("**Runs on:** {CHOICE}");
    let on_persona = format!(
        "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus` · {line}\n**Kind:** docs\n"
    );
    assert_refused(&on_persona, 4);
    assert_refused(&on_persona.replace("<!-- horch-ticket: 1 -->\n", ""), 3);
}

#[test]
fn runs_on_outside_the_field_block_or_with_no_version_line_is_refused() {
    let line = format!("**Runs on:** {CHOICE}");
    assert_refused(&versioned(&format!("**Kind:** docs\n\n{line}")), 7);
    assert_refused(&ticket("", &line), 4);
    assert_refused(&format!("# 01: A\n\n{line}\n"), 3);
}

#[test]
fn a_right_line_and_plain_text_are_no_problem() {
    let right = format!("**Runs on:** {CHOICE}\n**Kind:** docs");
    for text in [
        versioned(&right),
        ticket(
            "",
            "This ticket runs on codex: see the example.\n\n```\n**Runs on:** x\n```",
        ),
        "# Runs on: a title\n".to_string(),
    ] {
        assert_eq!(problems(&text), [], "{text}");
    }
}

#[test]
fn a_ticket_that_is_queued_alone_needs_right_lines_but_not_all_of_them() {
    let wrong = problems(&versioned(
        "**Runs on:** primary harness `codx`\n**Kind:** cooking",
    ));
    let lines: Vec<usize> = wrong.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [5, 6], "{wrong:?}");
    let no_persona = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Kind:** docs\n";
    assert_eq!(problems(no_persona), []);
    let catalog = SkillCatalog::bundled().unwrap();
    assert!(
        !ticket_problems(no_persona, &catalog).is_empty(),
        "a map needs each field"
    );
}
