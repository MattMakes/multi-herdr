use crate::routing::runs_on::Computer;
use std::path::Path;

use crate::harness::HarnessKind;
use crate::roster::Roster;
use crate::skills::SkillCatalog;
use crate::taskledger::map::{check, read, MapItem, Problem, Selector};
use crate::taskledger::teams;

const DECIDE: &str = "**Orchestrator:** decide";
const PLAN: &str = "**Kind:** feature\n**Orchestrator:** plan\n**Fan-out:** `x/MAP.md`\n**Member:** 2 to 4 x `rust-developer`\n**Teamwork:** split · at least 2";
const LEAD: &str = "**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** 2 x `rust-developer`\n**Member:** 1 x `opus`";
const SAME: &str =
    "**Kind:** report\n**Check:** none\n**Member:** 3 x `researcher`\n**Teamwork:** same";
const TOGETHER: &str = "**Kind:** report\n**Check:** none\n**Member:** 2 x `researcher` · harness `codex` model `sol` effort `high` · skills `tdd`\n**Teamwork:** together";
const BODY: &str = "Write `docs/answer-{member}.md`.";

fn ticket(fields: &str, body: &str) -> String {
    format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\n## Goal\n\n{body}\n")
}

thread_local! {
    static SELECTOR: Selector = Selector::new(
        SkillCatalog::bundled().unwrap(),
        Roster::builtin().unwrap(),
        None, Computer::with_every_harness())
    .unwrap();
}

fn write(dir: &Path, text: &str, gate: &str) -> std::path::PathBuf {
    std::fs::write(dir.join("a.md"), text).unwrap();
    let path = dir.join("MAP.md");
    let map = format!("| # | Title | Gate |\n|---|---|---|\n| 01 | [A](a.md) | {gate} |\n");
    std::fs::write(&path, map).unwrap();
    path
}

fn problems_of(text: &str, gate: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), text, gate);
    let (problems, is_refused) = SELECTOR.with(|selector| {
        let (_, problems) = check(&path, dir.path(), selector).unwrap();
        (problems, read(&path, dir.path(), selector).is_err())
    });
    assert_eq!(is_refused, !problems.is_empty(), "add-map and its dry run");
    problems.iter().map(Problem::to_string).collect()
}

fn item(fields: &str) -> MapItem {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &ticket(fields, BODY), "");
    let map = SELECTOR.with(|selector| read(&path, dir.path(), selector).unwrap());
    map.items.into_iter().next().unwrap()
}

fn assert_refused(fields: &str, body: &str, says: &[&str]) {
    let found = problems_of(&ticket(fields, body), "");
    assert_eq!(found.len(), 1, "{fields}: {found:?}");
    for text in says {
        assert!(found[0].contains(text), "{fields}: {text}: {found:?}");
    }
}

#[test]
fn each_form_of_a_step_and_of_a_team_passes_without_a_persona() {
    for fields in [DECIDE, PLAN, LEAD, SAME, TOGETHER] {
        assert_eq!(
            problems_of(&ticket(fields, BODY), ""),
            Vec::<String>::new(),
            "{fields}"
        );
        let task = item(fields).task;
        assert_eq!(
            (task.primary.as_str(), task.fallback),
            ("orchestrator", None)
        );
    }
}

#[test]
fn a_member_line_gives_the_harness_the_model_the_effort_and_the_skills() {
    let text = item(TOGETHER).task.ticket_snapshot.unwrap();
    let team = teams::read(&text).unwrap().unwrap();
    let member = &team.members[0];
    assert_eq!(member.choice.harness, Some(HarnessKind::Codex));
    assert_eq!(member.choice.model.as_deref(), Some("sol"));
    assert_eq!(member.choice.effort.as_deref(), Some("high"));
    assert_eq!(member.skills, ["tdd"]);
}

#[test]
fn a_ticket_that_no_teammate_claims_names_no_persona_and_no_seat() {
    let persona = "**Persona:** primary `opus` · **Parallel:** yes";
    for fields in [DECIDE, PLAN, SAME] {
        let named = format!("{persona}\n{fields}");
        assert_refused(&named, BODY, &["a.md:4", "Persona", "Remove"]);
    }
    let owned = "**Check:** `true`\n**Orchestrator:** decide";
    assert_refused(owned, BODY, &["a.md:4", "Check", "Remove"]);
    let owned = "**Own:** `src/a.rs`\n**Orchestrator:** decide";
    assert_refused(owned, BODY, &["a.md:4", "Own", "Remove"]);
}

#[test]
fn a_step_that_decides_plans_no_team_and_a_step_that_plans_needs_a_map() {
    let both = format!("{DECIDE}\n**Fan-out:** `x/MAP.md`\n**Member:** 2 x `opus`");
    assert_refused(&both, BODY, &["a.md:4", "Orchestrator: plan"]);
    let no_map =
        "**Kind:** report\n**Orchestrator:** plan\n**Member:** 2 x `opus`\n**Teamwork:** together";
    assert_refused(no_map, BODY, &["a.md:5", "Fan-out"]);
    assert_refused("**Orchestrator:** think", BODY, &["decide or plan"]);
}

#[test]
fn a_gate_on_a_decision_goes_to_the_next_ticket() {
    let text = ticket(DECIDE, BODY);
    let found = problems_of(&text, "operator: Go?");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("MAP.md:3"), "{found:?}");
    assert!(found[0].contains("no approval"), "{found:?}");
    let found = problems_of(&ticket(PLAN, BODY), "operator: Go?");
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_team_with_no_planner_has_fixed_numbers_and_writes_reports_with_their_own_names() {
    let split = SAME.replace("same", "split");
    assert_refused(&split, BODY, &["split needs Fan-out"]);
    let range = SAME.replace("3 x", "2 to 3 x");
    assert_refused(&range, BODY, &["nobody plans", "2 to 3"]);
    let code = SAME.replace("Kind:** report", "Kind:** feature");
    assert_refused(&code, BODY, &["reports only"]);
    for body in [
        "Write `docs/answer.md`.",
        "You are member {member}. Write `docs/answer.md`.",
        "You are member `{member}`. Write docs/answer.md.",
    ] {
        assert_refused(SAME, body, &["{member}", "name of its report"]);
    }
    for body in ["Write docs/answer-{member}.md.", "Write `{member}.md`."] {
        assert_eq!(problems_of(&ticket(SAME, body), ""), Vec::<String>::new());
    }
}

#[test]
fn each_path_that_a_team_with_no_planner_owns_holds_the_number_of_the_member() {
    let owns = |own: &str| SAME.replace("none\n", &format!("none\n**Own:** {own}\n"));
    let shared = owns("`docs/answer-{member}.md`, `docs/all.md`");
    assert_refused(&shared, BODY, &["a.md:6", "docs/all.md", "{member}"]);
    let own = owns("`docs/answer-{member}.md`");
    assert_eq!(problems_of(&ticket(&own, BODY), ""), Vec::<String>::new());
}

fn problems_of_a_loop(fix: &str, phases: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let review = format!(
        "**Persona:** primary `opus`\n**Kind:** report\n**Phase:** `wf-a/09`\n**Loop:** fix {fix} · max 3"
    );
    let mut map = String::from("| # | Title |\n|---|---|\n| 01 | [R](review.md) |\n");
    std::fs::write(dir.path().join("review.md"), ticket(&review, BODY)).unwrap();
    for (phase, fields) in phases {
        let at = fields.find("**Orchestrator").unwrap_or(fields.len());
        let (head, tail) = fields.split_at(at);
        let fields = format!("{}\n**Phase:** `wf-a/{phase}`\n{tail}", head.trim_end());
        std::fs::write(
            dir.path().join(format!("{phase}.md")),
            ticket(fields.trim(), BODY),
        )
        .unwrap();
        map.push_str(&format!("| {phase} | [P]({phase}.md) |\n"));
    }
    let path = dir.path().join("MAP.md");
    std::fs::write(&path, map).unwrap();
    let (_, problems) = SELECTOR.with(|selector| check(&path, dir.path(), selector).unwrap());
    problems.iter().map(Problem::to_string).collect()
}

#[test]
fn a_loop_that_names_only_a_decision_is_refused_because_nobody_can_fix_it() {
    let work = "**Persona:** primary `opus`\n**Kind:** report";
    let found = problems_of_a_loop("`04`", &[("04", DECIDE)]);
    assert_eq!(found.len(), 1, "{found:?}");
    for part in ["MAP.md:3", "wf-a/04", "Orchestrator: decide", "no teammate"] {
        assert!(found[0].contains(part), "{part}: {found:?}");
    }
    let mixed = problems_of_a_loop("`04`, `05`", &[("04", DECIDE), ("05", work)]);
    assert_eq!(mixed, Vec::<String>::new());
    assert_eq!(
        problems_of_a_loop("`05`", &[("04", DECIDE)]),
        Vec::<String>::new()
    );
}

#[test]
fn the_same_task_for_each_member_takes_no_map() {
    let mapped = LEAD.replace("feature", "report") + "\n**Teamwork:** same";
    assert_refused(&mapped, BODY, &["Teamwork same", "Fan-out"]);
}

#[test]
fn a_team_and_members_are_2_ways_to_say_the_same() {
    let both =
        "**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Team:** `opus`\n**Member:** 2 x `opus`";
    assert_refused(both, BODY, &["Team or Member"]);
    let twice = "**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** 2 x `opus`\n**Member:** 1 x `opus`";
    assert_refused(twice, BODY, &["1 line for each teammate"]);
    assert_refused(
        "**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** opus",
        BODY,
        &["a.md:6", "2 to 6 x"],
    );
}

#[test]
fn a_member_that_cannot_start_is_refused_with_its_line() {
    for (line, says) in [
        ("2 x `no-such-one`", "not in the roster"),
        ("2 x `opus` · skills `no-such-skill`", "skill catalog"),
        ("2 x `opus` · model `no-such-model`", "no-such-model"),
        ("2 x `opus` · harness codex", "harness"),
        ("2 x `opus` · model `fable`", "fable"),
    ] {
        let fields = format!("**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** {line}");
        assert_refused(&fields, BODY, &["a.md:6", says]);
    }
    let approved = "**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** 2 x `opus` · model `fable` · **Approved:** `fable`";
    assert_eq!(
        problems_of(&ticket(approved, BODY), ""),
        Vec::<String>::new()
    );
}

#[test]
fn a_person_does_not_write_the_field_that_horch_writes() {
    let fields = "**Persona:** primary `opus`\n**Kind:** report\n**In team:** `T-4`";
    assert_refused(fields, BODY, &["unknown field 'In team'"]);
}
