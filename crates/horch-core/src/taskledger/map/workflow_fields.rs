use std::path::{Component, Path};

use super::{
    field_block, field_name, plain, team_fields, version_of, MapItem, TicketFacts, TICKET_VERSION,
};
use crate::roster::{Roster, Teammate};
use crate::taskledger::tasks::{GateAnswer, GateSpec};
use crate::workflows::graph::is_id as is_named_workflow;
use crate::workflows::validate::task::tool_refusal;

pub(super) const NAMES: [&str; 5] = ["Phase", "Reviewers", "Fan-out", "Team", "Loop"];

const LOOP_ROUNDS: std::ops::RangeInclusive<u8> = 1..=5;
const GATE_SECONDS: std::ops::RangeInclusive<u32> = 5..=3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopSpec {
    pub fix: Vec<String>,
    pub max_rounds: u8,
    pub report: Option<String>,
}

pub(super) fn read(facts: &mut TicketFacts, text: &str) {
    for field in fields_of(text) {
        match field.name {
            "Phase" => facts.workflow_phase = parse_phase(field.value).ok(),
            "Reviewers" => facts.reviewers = parse_teammates(&field).unwrap_or_default(),
            "Fan-out" => facts.fan_out = parse_fan_out(field.value).ok(),
            "Team" => facts.team = parse_teammates(&field).unwrap_or_default(),
            _ => facts.review_loop = parse_loop(field.value).ok(),
        }
    }
}

pub(super) fn value_problem(line: &str) -> Option<String> {
    let field = field_in(0, line)?;
    match field.name {
        "Phase" => parse_phase(field.value).err(),
        "Reviewers" | "Team" => parse_teammates(&field).err(),
        "Fan-out" => parse_fan_out(field.value).err(),
        _ => parse_loop(field.value).err(),
    }
}

pub(super) fn second_line_problem(line: &str) -> Option<String> {
    let Field { name, value, .. } = field_in(0, line)?;
    Some(format!(
        "{name} {value} is a second {name} line; a ticket has 1 {name} line"
    ))
}

pub(super) fn pair_problem(text: &str) -> Option<(usize, String)> {
    let fields = fields_of(text);
    let find = |name| fields.iter().find(|f| f.name == name);
    let has_members = team_fields::has_members(text);
    let (alone, missing) = match (find("Fan-out"), find("Team")) {
        (Some(_), None) if has_members => return None,
        (Some(fan_out), None) => (fan_out, "Team or Member"),
        (None, Some(team)) => (team, "Fan-out"),
        _ => return None,
    };
    let problem = format!(
        "{} {} needs a {missing} field; a ticket has both or neither",
        alone.name, alone.value
    );
    Some((alone.line, problem))
}

pub(super) fn teammate_problems(text: &str, roster: &Roster) -> Vec<(usize, String)> {
    let mut problems = Vec::new();
    for field in fields_of(text) {
        if !matches!(field.name, "Reviewers" | "Team") {
            continue;
        }
        let names = parse_teammates(&field).unwrap_or_default();
        let unknown = names.iter().filter(|name| roster.get(name).is_none());
        problems.extend(unknown.map(|name| {
            let problem = format!(
                "{} names '{name}', which is not in the roster; list the teammates with horch teammates",
                field.name
            );
            (field.line, problem)
        }));
    }
    problems.extend(silent_reviewer(text, roster));
    problems
}

pub fn silent_reviewer(text: &str, roster: &Roster) -> Option<(usize, String)> {
    let fields = fields_of(text);
    let field = fields.iter().find(|field| field.name == "Reviewers")?;
    let names = parse_teammates(field).unwrap_or_default();
    names.iter().find_map(|name| {
        let why = no_way_to_deliver(roster.get(name)?)?;
        let problem = format!(
            "Reviewers names '{name}', which cannot deliver its findings: it runs in a sandbox, \
             where a review comes from a file, and it cannot use Write: {why}. Name another \
             reviewer, or give '{name}' the tool Write"
        );
        Some((field.line, problem))
    })
}

fn no_way_to_deliver(teammate: &Teammate) -> Option<&'static str> {
    teammate.sandbox.as_ref()?;
    tool_refusal(teammate, "Write")
}

pub(super) fn gate_question(cell: &str) -> Result<Option<GateSpec>, String> {
    let text = plain(cell).split_whitespace().collect::<Vec<_>>().join(" ");
    let after_operator = text
        .get(..8)
        .filter(|head| head.eq_ignore_ascii_case("operator"))
        .map(|_| text[8..].trim_start());
    if let Some(form) = after_operator.and_then(|rest| rest.strip_prefix('(')) {
        return gate_with_default(form)
            .map(Some)
            .map_err(|problem| format!("Gate '{text}' {problem}"));
    }
    let question = after_operator
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(&text)
        .trim();
    Ok(asks(question).then(|| question.into()))
}

pub(super) fn waited_default_problems(items: &[MapItem]) -> Vec<(usize, String)> {
    let has_default = |item: &MapItem| item.task.gate.as_ref().is_some_and(|g| g.default.is_some());
    let waiting_for = |key: &String| items.iter().find(|i| i.task.blocked_by.contains(key));
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| has_default(item))
        .filter_map(|(at, item)| {
            let waiting = waiting_for(&item.key)?;
            let problem = format!(
                "the gate of ticket {} has a default answer, but ticket {} waits for it; only a ticket that no ticket waits for can have a default",
                item.key, waiting.key
            );
            Some((at, problem))
        })
        .collect()
}

struct Field<'a> {
    line: usize,
    name: &'static str,
    value: &'a str,
}

fn field_in(line: usize, text: &str) -> Option<Field<'_>> {
    let text = text.trim();
    let written = field_name(text)?;
    let name = NAMES
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(written))?;
    let (_, value) = text.split_once(":**")?;
    Some(Field {
        line,
        name,
        value: value.trim(),
    })
}

fn fields_of(text: &str) -> Vec<Field<'_>> {
    let lines: Vec<&str> = text.lines().collect();
    let Ok((start, block)) = field_block(&lines) else {
        return Vec::new();
    };
    if version_of(lines[start]).as_deref() != Some(TICKET_VERSION) {
        return Vec::new();
    }
    block
        .into_iter()
        .filter_map(|i| field_in(i + 1, lines[i]))
        .collect()
}

fn ticked_values(list: &str) -> Option<Vec<String>> {
    list.split(',')
        .map(|part| {
            let value = part.trim().strip_prefix('`')?.strip_suffix('`')?.trim();
            (!value.is_empty() && !value.contains('`')).then(|| value.to_string())
        })
        .collect()
}

fn one_ticked_value(text: &str) -> Option<String> {
    let mut values = ticked_values(text)?;
    values.pop().filter(|_| values.is_empty())
}

fn is_phase_id(id: &str) -> bool {
    id.len() == 2 && id.bytes().all(|b| b.is_ascii_digit())
}

fn is_workflow_id(id: &str) -> bool {
    is_named_workflow(id) || is_built_in_workflow(id)
}

fn is_built_in_workflow(id: &str) -> bool {
    id.strip_prefix("wf-").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn parse_phase(value: &str) -> Result<String, String> {
    one_ticked_value(value)
        .filter(|phase| {
            phase
                .split_once('/')
                .is_some_and(|(workflow, id)| is_workflow_id(workflow) && is_phase_id(id))
        })
        .ok_or_else(|| {
            format!(
                "Phase {value} is not `<workflow id>/<2 digits>`, for example `wf-new-feature/06`"
            )
        })
}

fn parse_teammates(field: &Field<'_>) -> Result<Vec<String>, String> {
    ticked_values(field.value).ok_or_else(|| {
        format!(
            "{} {} is not a list of backticked teammates: write `<teammate>`, `<teammate>`",
            field.name, field.value
        )
    })
}

fn parse_fan_out(value: &str) -> Result<String, String> {
    one_ticked_value(value)
        .ok_or_else(|| format!("Fan-out {value} is not 1 backticked path of a MAP.md"))
}

fn parse_loop(value: &str) -> Result<LoopSpec, String> {
    loop_spec(value).ok_or_else(|| {
        format!(
            "Loop {value} is not: fix `<phase id>`, `<phase id>` · max <{} to {}>, then optionally \
             · report `<path>.md` with a path inside the project",
            LOOP_ROUNDS.start(),
            LOOP_ROUNDS.end()
        )
    })
}

fn loop_spec(value: &str) -> Option<LoopSpec> {
    let (fix, rest) = value.split_once('·')?;
    let (limit, report) = match rest.split_once('·') {
        Some((limit, report)) => (limit, Some(loop_report(report)?)),
        None => (rest, None),
    };
    let fix = ticked_values(fix.trim().strip_prefix("fix")?)?;
    let max_rounds = limit.trim().strip_prefix("max")?.trim().parse().ok()?;
    let valid = fix.iter().all(|id| is_phase_id(id)) && LOOP_ROUNDS.contains(&max_rounds);
    valid.then_some(LoopSpec {
        fix,
        max_rounds,
        report,
    })
}

fn loop_report(text: &str) -> Option<String> {
    let path = one_ticked_value(text.trim().strip_prefix("report")?)?;
    let is_inside_the_project = Path::new(&path)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    (is_inside_the_project && path.ends_with(".md")).then_some(path)
}

fn asks(question: &str) -> bool {
    !question.is_empty() && !question.eq_ignore_ascii_case("none")
}

fn gate_with_default(form: &str) -> Result<GateSpec, String> {
    let (inside, question) = form
        .split_once("):")
        .ok_or("has no ): before its question")?;
    let question = question.trim();
    if !asks(question) {
        return Err("asks no question".into());
    }
    let words: Vec<&str> = inside.split_whitespace().collect();
    let [default, answer, after, limit] = words[..] else {
        return Err(needs_both(inside));
    };
    if !default.eq_ignore_ascii_case("default") || !after.eq_ignore_ascii_case("after") {
        return Err(needs_both(inside));
    }
    Ok(GateSpec {
        question: question.to_string(),
        default: Some(gate_answer(answer)?),
        timeout_s: Some(gate_seconds(limit)?),
    })
}

fn needs_both(inside: &str) -> String {
    format!("has ({inside}); write a default and a time: (default yes after 30s)")
}

fn gate_answer(word: &str) -> Result<GateAnswer, String> {
    [GateAnswer::Yes, GateAnswer::No]
        .into_iter()
        .find(|answer| word.eq_ignore_ascii_case(answer.as_str()))
        .ok_or_else(|| format!("has the default '{word}', which is not yes or no"))
}

fn gate_seconds(limit: &str) -> Result<u32, String> {
    limit
        .strip_suffix('s')
        .and_then(|seconds| seconds.parse().ok())
        .filter(|seconds| GATE_SECONDS.contains(seconds))
        .ok_or_else(|| {
            format!(
                "has the time '{limit}', which is not {}s to {}s",
                GATE_SECONDS.start(),
                GATE_SECONDS.end()
            )
        })
}

#[cfg(test)]
mod tests {
    use crate::routing::runs_on::Computer;
    use std::path::Path;

    use super::*;
    use crate::skills::SkillCatalog;
    use crate::taskledger::map::{check, read, ticket_facts, Map, Problem, Selector};
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::{tasks, Store};

    const BASE: &str = "**Persona:** primary `opus` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

    const ALL_FIVE: &str = "**Phase:** `wf-new-feature/06`\n**Reviewers:** `rust-reviewer`, `opus`\n**Fan-out:** `docs/tickets/x/MAP.md`\n**Team:** `rust-developer`, `sonnet`\n**Loop:** fix `04`, `05` · max 3";

    fn ticket(fields: &str) -> String {
        format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n{BASE}\n{fields}\n\n## Goal\n\nG.\n")
    }

    fn selector() -> Selector {
        Selector::new(
            SkillCatalog::bundled().unwrap(),
            Roster::builtin().unwrap(),
            None,
            Computer::with_every_harness(),
        )
        .unwrap()
    }

    fn write(dir: &Path, map: &str, tickets: &[(&str, String)]) -> std::path::PathBuf {
        for (name, text) in tickets {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let path = dir.join("MAP.md");
        std::fs::write(&path, map).unwrap();
        path
    }

    fn one_ticket_map(dir: &Path, text: String) -> std::path::PathBuf {
        let map = "| # | Title |\n|---|---|\n| 01 | [A](a.md) |\n";
        write(dir, map, &[("a.md", text)])
    }

    fn problems_with(fields: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let path = one_ticket_map(dir.path(), ticket(fields));
        let (_, problems) = check(&path, dir.path(), &selector()).unwrap();
        let refused = read(&path, dir.path(), &selector()).is_err();
        assert_eq!(refused, !problems.is_empty(), "add-map and its dry run");
        problems.iter().map(Problem::to_string).collect()
    }

    fn assert_refused(fields: &str, at: &str, says: &[&str]) {
        let found = problems_with(fields);
        assert_eq!(found.len(), 1, "{fields}: {found:?}");
        assert!(found[0].starts_with(at), "{fields}: {found:?}");
        for text in says {
            assert!(found[0].contains(text), "{fields}: {found:?}");
        }
    }

    #[test]
    fn a_ticket_with_all_5_fields_passes_and_gives_each_value() {
        assert_eq!(problems_with(ALL_FIVE), Vec::<String>::new());
        let facts = ticket_facts(&ticket(ALL_FIVE));
        assert_eq!(facts.workflow_phase.as_deref(), Some("wf-new-feature/06"));
        assert_eq!(facts.reviewers, ["rust-reviewer", "opus"]);
        assert_eq!(facts.fan_out.as_deref(), Some("docs/tickets/x/MAP.md"));
        assert_eq!(facts.team, ["rust-developer", "sonnet"]);
        let review_loop = LoopSpec {
            fix: vec!["04".into(), "05".into()],
            max_rounds: 3,
            report: None,
        };
        assert_eq!(facts.review_loop, Some(review_loop));
    }

    #[test]
    fn an_old_ticket_gives_the_same_facts_as_before() {
        let facts = ticket_facts(&ticket("**Do not touch:** `src/b.rs`"));
        assert_eq!(facts.primary.as_deref(), Some("opus"));
        assert_eq!(facts.own, ["src/a.rs"]);
        assert_eq!(facts.no_touch, ["src/b.rs"]);
        assert_eq!(facts.check.as_deref(), Some("true"));
        assert_eq!(facts.workflow_phase, None);
        assert_eq!(facts.fan_out, None);
        assert_eq!(facts.review_loop, None);
        assert!(facts.reviewers.is_empty() && facts.team.is_empty());
    }

    #[test]
    fn a_field_line_in_the_body_of_a_ticket_is_text() {
        let text = format!("{}\n```\n{ALL_FIVE}\n```\n", ticket(""));
        let facts = ticket_facts(&text);
        assert_eq!(facts.workflow_phase, None);
        assert_eq!(facts.fan_out, None);
        assert_eq!(facts.review_loop, None);
        assert!(facts.reviewers.is_empty() && facts.team.is_empty());
    }

    #[test]
    fn add_map_stores_the_phase_on_the_task() {
        let dir = tempfile::tempdir().unwrap();
        let phase_of = |fields: &str| {
            let path = one_ticket_map(dir.path(), ticket(fields));
            let map = read(&path, dir.path(), &selector()).unwrap();
            map.items[0].task.phase.clone()
        };
        assert_eq!(phase_of(ALL_FIVE).as_deref(), Some("wf-new-feature/06"));
        assert_eq!(phase_of("**Do not touch:** `src/b.rs`"), None);
    }

    #[test]
    fn a_phase_of_a_named_workflow_is_a_phase() {
        let fields = "**Phase:** `ship-a-feature/01`";
        assert_eq!(problems_with(fields), Vec::<String>::new());
        let facts = ticket_facts(&ticket(fields));
        assert_eq!(facts.workflow_phase.as_deref(), Some("ship-a-feature/01"));
    }

    #[test]
    fn a_refresh_stores_a_new_phase_and_keeps_it_when_the_ticket_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let path = one_ticket_map(dir.path(), ticket(""));
        let new = read(&path, dir.path(), &selector()).unwrap().items[0]
            .task
            .clone();
        let new_run = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let task = store
            .immediate(|tx| {
                let run = runs::create(tx, dir.path(), &new_run)?;
                tasks::add(tx, &run, &new, Actor::Orchestrator)
            })
            .unwrap();
        for fields in ["**Phase:** `wf-a/02`", ""] {
            one_ticket_map(dir.path(), ticket(fields));
            let catalog = SkillCatalog::bundled().unwrap();
            let fresh = store
                .immediate(|tx| tasks::refresh(tx, &task, &catalog))
                .unwrap();
            assert_eq!(fresh.phase.as_deref(), Some("wf-a/02"), "{fields}");
        }
    }

    #[test]
    fn a_phase_that_is_not_a_workflow_and_2_digits_is_refused() {
        for value in [
            "`06`",
            "`New-feature/06`",
            "`../x/06`",
            "`wf-/06`",
            "`wf-New/06`",
            "`wf-a/6`",
            "`wf-a/006`",
            "`wf-a/0x`",
            "`wf-a/06/07`",
            "wf-a/06",
            "`wf-a/06`, `wf-a/07`",
        ] {
            assert_refused(
                &format!("**Phase:** {value}"),
                "a.md:8: Phase",
                &[value.trim_matches('`')],
            );
        }
    }

    #[test]
    fn a_teammate_that_is_not_in_the_roster_is_refused() {
        assert_refused(
            "**Reviewers:** `opus`, `no-such-reviewer`",
            "a.md:8: Reviewers",
            &["'no-such-reviewer'", "not in the roster"],
        );
        assert_refused(
            "**Fan-out:** `MAP.md`\n**Team:** `no-such-builder`",
            "a.md:9: Team",
            &["'no-such-builder'", "not in the roster"],
        );
    }

    #[test]
    fn a_teammate_list_without_backticks_is_refused() {
        assert_refused(
            "**Reviewers:** `opus`, sonnet",
            "a.md:8: Reviewers",
            &["`opus`, sonnet"],
        );
        assert_refused("**Reviewers:**", "a.md:8: Reviewers", &[]);
    }

    #[test]
    fn a_fan_out_without_a_team_is_refused() {
        assert_refused(
            "**Fan-out:** `x/MAP.md`",
            "a.md:8: Fan-out",
            &["`x/MAP.md`", "Team"],
        );
    }

    #[test]
    fn a_fan_out_that_names_no_single_map_is_refused() {
        for value in ["x/MAP.md", "`x/MAP.md`, `y/MAP.md`"] {
            assert_refused(
                &format!("**Fan-out:** {value}\n**Team:** `opus`"),
                "a.md:8: Fan-out",
                &[value],
            );
        }
    }

    #[test]
    fn a_team_without_a_fan_out_is_refused() {
        assert_refused("**Team:** `opus`", "a.md:8: Team", &["`opus`", "Fan-out"]);
    }

    #[test]
    fn a_loop_without_a_phase_or_with_a_limit_outside_1_to_5_is_refused() {
        for value in [
            "max 3",
            "fix · max 3",
            "fix `4` · max 3",
            "fix `04`",
            "fix `04` · max 0",
            "fix `04` · max 6",
            "fix `04` · max 300",
            "fix `04` · max many",
        ] {
            assert_refused(&format!("**Loop:** {value}"), "a.md:8: Loop", &[value]);
        }
    }

    #[test]
    fn a_loop_names_only_a_report_inside_the_project() {
        let with = |report: &str| format!("**Loop:** fix `04` · max 2 · report {report}");
        let named = with("`ai_docs/x/08-review.md`");
        assert_eq!(problems_with(&named), Vec::<String>::new());
        let review_loop = ticket_facts(&ticket(&named)).review_loop.unwrap();
        assert_eq!(
            review_loop.report.as_deref(),
            Some("ai_docs/x/08-review.md")
        );
        for report in [
            "",
            "ai_docs/r.md",
            "`ai_docs/r.txt`",
            "`ai_docs/`",
            "`/tmp/r.md`",
            "`../r.md`",
            "`ai_docs/../../r.md`",
            "`ai_docs/r.md`, `b.md`",
        ] {
            assert_refused(&with(report), "a.md:8: Loop", &[report]);
        }
    }

    #[test]
    fn a_second_line_of_the_same_field_is_refused_with_its_value() {
        for (first, second) in [
            ("**Phase:** `wf-a/06`", "**Phase:** `wf-a/07`"),
            ("**Reviewers:** `opus`", "**Reviewers:** `sonnet`"),
            ("**Loop:** fix `04` · max 2", "**Loop:** fix `05` · max 3"),
        ] {
            let value = second.split_once(":** ").unwrap().1;
            assert_refused(&format!("{first}\n{second}"), "a.md:9: ", &[value]);
        }
    }

    fn gated(rows: &str) -> (Map, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let map = format!("| # | Title | Blocked by | Gate |\n|---|---|---|---|\n{rows}");
        let own_b = ticket("").replace("src/a.rs", "src/b.rs");
        let path = write(dir.path(), &map, &[("a.md", ticket("")), ("b.md", own_b)]);
        let (map, problems) = check(&path, dir.path(), &selector()).unwrap();
        (map, problems.iter().map(Problem::to_string).collect())
    }

    fn gate_of(cell: &str) -> Result<Option<GateSpec>, String> {
        let (map, problems) = gated(&format!("| 01 | [A](a.md) | | {cell} |\n"));
        match problems.into_iter().next() {
            Some(problem) => Err(problem),
            None => Ok(map.items[0].task.gate.clone()),
        }
    }

    #[test]
    fn a_gate_cell_reads_its_default_and_its_time() {
        let video = GateSpec {
            question: "Create a demo video?".into(),
            default: Some(GateAnswer::Yes),
            timeout_s: Some(30),
        };
        let cell = "operator (default yes after 30s): Create a demo video?";
        assert_eq!(gate_of(cell), Ok(Some(video)));
        for (limit, answer) in [(5, GateAnswer::No), (3600, GateAnswer::No)] {
            let cell = format!("Operator (default no after {limit}s): Go?");
            let gate = gate_of(&cell).unwrap().unwrap();
            assert_eq!((gate.default, gate.timeout_s), (Some(answer), Some(limit)));
        }
    }

    #[test]
    fn a_gate_cell_without_parentheses_has_no_default() {
        for cell in ["operator: Go?", "Go?", "`Go?`"] {
            assert_eq!(gate_of(cell), Ok(Some(GateSpec::from("Go?"))), "{cell}");
        }
        for cell in ["", "none", "operator:"] {
            assert_eq!(gate_of(cell), Ok(None), "{cell}");
        }
    }

    #[test]
    fn a_gate_cell_with_a_wrong_default_or_time_is_refused() {
        for (inside, says) in [
            ("default maybe after 30s", "maybe"),
            ("default yes after 4s", "4s"),
            ("default yes after 3601s", "3601s"),
            ("default yes after 30", "30"),
            ("default yes", "default yes"),
            ("after 30s", "after 30s"),
            ("soon", "soon"),
        ] {
            let problem = gate_of(&format!("operator ({inside}): Go?")).unwrap_err();
            assert!(problem.starts_with("MAP.md:3: "), "{problem}");
            assert!(problem.contains(says), "{problem}");
        }
        for cell in [
            "operator (default yes after 30s):",
            "operator (default yes after 30s) Go?",
        ] {
            assert!(gate_of(cell).is_err(), "{cell}");
        }
    }

    #[test]
    fn a_default_on_a_ticket_that_another_ticket_waits_for_is_refused() {
        let rows =
            |cell: &str| format!("| 01 | [A](a.md) | | {cell} |\n| 02 | [B](b.md) | 01 | |\n");
        let (_, problems) = gated(&rows("operator (default yes after 30s): Go?"));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("MAP.md:3: "), "{problems:?}");
        assert!(problems[0].contains("ticket 2 waits for"), "{problems:?}");
        assert_eq!(gated(&rows("operator: Go?")).1, Vec::<String>::new());
    }
}
