use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use horch_core::roster::Roster;
use horch_core::routing::runs_on::Computer;
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::map::{self, Selector};
use horch_core::workflows::answers::{combinations, read_line, Answers};
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::plan::{
    plan, render_map, render_ticket, Plan, PlanOptions, PlannedPhase,
};
use horch_core::workflows::schema::{Edits, FinalSteps, Phase, QuestionType, Workflow};
use horch_core::workflows::validate::{check, Surroundings};

const EXAMPLE: &str = include_str!("../src/workflows/testdata/wf-new-feature/workflow.yaml");

fn example() -> Workflow {
    horch_marketplace::yaml::from_str(EXAMPLE).unwrap()
}

fn final_steps() -> FinalSteps {
    WorkflowCatalog::bundled().final_steps().unwrap()
}

fn skills() -> &'static SkillCatalog {
    static SKILLS: OnceLock<SkillCatalog> = OnceLock::new();
    SKILLS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let bundled = SkillCatalog::bundled().unwrap();
        for id in bundled.entries().map(|e| e.id.as_str()).chain(["ui-demo"]) {
            let folder = dir.path().join(id);
            std::fs::create_dir_all(&folder).unwrap();
            let text = format!("---\nname: {id}\ndescription: The skill {id}.\n---\n# {id}\n");
            std::fs::write(folder.join("SKILL.md"), text).unwrap();
        }
        let roster = Roster::builtin().unwrap();
        let from = SkillsFrom::Dir(dir.path());
        Inputs::load(from, TeammatesFrom::Roster(&roster))
            .unwrap()
            .catalog
    })
}

fn each_answer(workflow: &Workflow) -> Vec<Answers> {
    let ids: BTreeSet<String> = workflow
        .questions
        .iter()
        .filter(|q| matches!(q.kind, QuestionType::Choice | QuestionType::YesNo))
        .map(|q| q.id.clone())
        .collect();
    combinations(&workflow.questions, &ids, 1024).unwrap()
}

fn plans() -> Vec<Plan> {
    let workflow = example();
    let all: Vec<Plan> = each_answer(&workflow)
        .into_iter()
        .map(|answers| plan_with(&workflow, answers, &[]))
        .collect();
    assert_eq!(all.len(), 24);
    all
}

fn plan_with(workflow: &Workflow, answers: Answers, skip: &[&str]) -> Plan {
    let options = PlanOptions {
        answers,
        skip: skip.iter().map(|s| s.to_string()).collect(),
        repo_check: Some("cargo test || exit 1".into()),
        ..PlanOptions::default()
    };
    plan(workflow, &final_steps(), &options).unwrap()
}

#[test]
fn yes_and_no_stay_text() {
    let workflow = example();
    let answers: BTreeMap<&str, &str> = workflow
        .fire
        .answers
        .iter()
        .map(|(key, value)| (key.as_str(), value.0.as_str()))
        .collect();
    assert_eq!(answers["web_ui"], "yes");
    assert_eq!(answers["data_change"], "no");
    let default = |id: &str| {
        let question = workflow.questions.iter().find(|q| q.id == id).unwrap();
        question.default.as_ref().unwrap().0.clone()
    };
    assert_eq!(
        (default("web_ui"), default("trust_boundary")),
        ("no".into(), "yes".into())
    );
}

const SOURCE: &str = "horch workflow show wf-new-feature --yaml";

fn write(plan: &Plan, dir: &Path) -> std::path::PathBuf {
    for ticket in &plan.tickets {
        let text = render_ticket(&plan.id, SOURCE, ticket, &dir.join("request.md"));
        std::fs::write(dir.join(ticket.ticket_name()), text).unwrap();
    }
    let path = dir.join("MAP.md");
    std::fs::write(&path, render_map(plan, SOURCE)).unwrap();
    path
}

#[test]
fn every_rendered_map_passes_the_map_check() {
    let roster = Roster::builtin().unwrap();
    let selector = Selector::new(
        skills().clone(),
        roster,
        None,
        Computer::with_every_harness(),
    )
    .unwrap();
    for plan in plans() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(&plan, dir.path());
        let (read, problems) = map::check(&path, dir.path(), &selector).unwrap();
        assert_eq!(problems, Vec::new(), "{:?}", plan.answers);
        assert_eq!(read.spec_ref.as_deref(), Some(SOURCE));
        let map_text = render_map(&plan, SOURCE);
        assert_eq!(read_line(&map_text), Ok(plan.answers.clone()));
        let phases: Vec<Option<String>> = read.items.iter().map(|i| i.task.phase.clone()).collect();
        let wanted: Vec<Option<String>> = plan
            .tickets
            .iter()
            .map(|t| Some(format!("wf-new-feature/{}", t.id)))
            .collect();
        assert_eq!(phases, wanted);
        for (item, ticket) in read.items.iter().zip(&plan.tickets) {
            let asked = item.task.gate.as_ref().map(|g| g.question.as_str());
            assert_eq!(asked, ticket.gate.as_ref().map(|g| g.ask.as_str()));
        }
    }
}

#[test]
fn no_gate_and_no_input_names_work_that_the_plan_does_not_make() {
    let artifacts: Vec<String> = example()
        .phases
        .iter()
        .flat_map(|p| p.artifact.clone())
        .collect();
    for plan in plans() {
        let mut made: Vec<String> = Vec::new();
        for ticket in &plan.tickets {
            let blocked: Vec<&String> = ticket.blocked_by.iter().collect();
            let is_planned = |id: &&String| plan.tickets.iter().any(|t| t.id == **id);
            assert!(blocked.iter().all(is_planned), "{blocked:?}");
            for input in &ticket.inputs {
                assert!(made.contains(input), "{} reads {input}", ticket.id);
            }
            if let Some(gate) = &ticket.gate {
                let named = artifacts.iter().filter(|a| gate.ask.contains(a.as_str()));
                for path in named {
                    assert!(made.contains(path), "{} asks about {path}", ticket.id);
                }
            }
            made.extend(ticket.artifacts.clone());
            made.push(format!("landed/{}", ticket.id));
        }
    }
}

#[test]
fn no_plan_with_a_skipped_phase_loses_a_gate_question() {
    let workflow = example();
    for answers in each_answer(&workflow) {
        assert_no_skip_loses_a_question(&workflow, &answers);
    }
}

#[test]
fn no_bundled_plan_with_a_skipped_phase_loses_a_gate_question() {
    let catalog = WorkflowCatalog::bundled();
    for id in catalog.ids() {
        let workflow = catalog.load(&id).unwrap();
        let given: Answers = workflow
            .fire
            .answers
            .iter()
            .map(|(key, answer)| (key.clone(), answer.0.clone()))
            .collect();
        for answers in each_answer(&workflow) {
            let answers = given.clone().into_iter().chain(answers).collect();
            assert_no_skip_loses_a_question(&workflow, &answers);
        }
    }
}

fn assert_no_skip_loses_a_question(workflow: &Workflow, answers: &Answers) {
    let full = plan_with(workflow, answers.clone(), &[]);
    for phase in &workflow.phases {
        let asked = full
            .tickets
            .iter()
            .filter_map(|t| Some(t.gate.as_ref()?.ask.as_str()));
        let skipped = plan_with(workflow, answers.clone(), &[&phase.id]);
        for ask in asked {
            let id = &workflow.id;
            assert!(
                asks(&skipped, ask),
                "{id} --skip {} loses '{ask}': {answers:?}",
                phase.id
            );
        }
    }
    for review in full.tickets.iter().filter(|t| t.review_loop.is_some()) {
        assert_the_verdict_is_asked_without_a_fix_phase(workflow, answers, &review.id);
    }
}

fn asks(plan: &Plan, question: &str) -> bool {
    let of_tickets = plan.tickets.iter().filter_map(|t| t.gate.as_ref());
    let mut all = of_tickets.map(|g| &g.ask).chain(&plan.closing_gates);
    all.any(|ask| ask.contains(question))
}

fn assert_the_verdict_is_asked_without_a_fix_phase(
    workflow: &Workflow,
    answers: &Answers,
    review: &str,
) {
    let phase = workflow.phases.iter().find(|p| p.id == review).unwrap();
    let fix = &phase.review_loop.as_ref().unwrap().fix;
    let skip: Vec<&str> = fix.iter().map(String::as_str).collect();
    let plan = plan_with(workflow, answers.clone(), &skip);
    let question = format!("Phase {review} has no fix phase in this plan");
    let id = &workflow.id;
    assert!(asks(&plan, &question), "{id} --skip {skip:?}: {answers:?}");
}

#[test]
fn each_bundled_workflow_is_valid() {
    let catalog = WorkflowCatalog::bundled();
    let roster = Roster::builtin().unwrap();
    let computer = Computer::with_every_harness();
    let around = Surroundings {
        roster: &roster,
        skills: skills(),
        computer: &computer,
    };
    for id in catalog.ids() {
        assert_eq!(check(&catalog, &id, &around), [], "{id}");
    }
}

#[test]
fn no_bundled_workflow_takes_the_main_checkout_from_the_list_of_worktrees() {
    let catalog = WorkflowCatalog::bundled();
    for id in catalog.ids() {
        assert!(
            !catalog.yaml(&id).unwrap().contains("git worktree list"),
            "{id}"
        );
    }
}

const HARMLESS_REPORT: &str = "A report of an error that you add never fails, stops the command or changes its result or its exit status, for no value of the input and no state of the stream or log that takes it. The code of the report never writes, flushes or retries the output of the program itself, and never sets the exit status.";

const COMPARED_WITH_THE_START: &str = "When you change code, clone the start commit of docs/TESTING.md into a temporary folder, and delete the clone at the end. Before you finish, give the clone and your last commit the same inputs, from each source that a caller can use, such as a file and a pipe: those of the phase 01 tests, and deep, huge, malformed and empty ones. Huge also means a number with many digits or a large exponent, and malformed also means 2 faults in 1 input. Compare the output, the error message, the exit status, the time and the memory: more than 2 times the time and more than 1 second longer is a difference, and so is more than 2 times the memory and more than 100 MB in all. Repair each difference that `## Changed results` of docs/TECH-DEBT.md does not list, however rare its input is, and put the command and its result in your report. When a row cannot be paid without such a difference, keep the old result and set the row to later with the reason. Only the operator accepts a difference, and only at the gate before phase 02, so ask nobody about one: put it under the heading \"Open points\" of your report, with the input and both results.";

const ON_EACH_VERSION: &str = "When you change code or a test, run the repository check on each version under `## Versions` of docs/TESTING.md before you finish, because the change can use what another version does not have.";

fn remove_technical_debt() -> Workflow {
    let catalog = WorkflowCatalog::bundled();
    catalog.load("wf-remove-technical-debt").unwrap()
}

fn debt_phase(id: &str) -> Phase {
    let mut phases = remove_technical_debt().phases.into_iter();
    phases.find(|p| p.id == id).unwrap()
}

fn code_phases_after_the_pins_without(part: &str) -> Vec<String> {
    remove_technical_debt()
        .phases
        .into_iter()
        .filter(|p| p.edits == Edits::Scope && p.id != "01")
        .filter(|p| !p.rule.contains(part))
        .map(|p| p.id)
        .collect()
}

#[test]
fn each_debt_phase_that_edits_code_after_the_pins_keeps_an_error_report_harmless() {
    let without = code_phases_after_the_pins_without(HARMLESS_REPORT);
    assert_eq!(without, Vec::<String>::new());
}

#[test]
fn each_debt_phase_that_edits_code_after_the_pins_compares_it_with_the_start_commit() {
    let without = code_phases_after_the_pins_without(COMPARED_WITH_THE_START);
    assert_eq!(without, Vec::<String>::new());
}

#[test]
fn the_operator_approves_the_changed_results_of_a_debt_run_at_the_gate() {
    let pins = debt_phase("01");
    assert!(pins.checks.contains(&"changed_results_listed".to_string()));
    for part in [
        "Under the heading `## Changed results` of docs/TECH-DEBT.md, list each result",
        "List there also each input that fails now and fails with another error text after the repairs, with both texts",
        "from each source that a caller can use, such as a file, a pipe and a named pipe",
        "A valid input that fails or never ends now can give its right result after a repair. This line covers only a failure that becomes the right result, and never another text, another exit status or a slower run of an input that has a result now.",
        "A stack trace shows other file names, line numbers and function names, because a repair moves code. Its last line, the output and the exit status stay.",
        "The yes of the operator at the next gate approves this list, and each other result stays the same",
    ] {
        assert!(pins.rule.contains(part), "{part}");
    }
}

#[test]
fn no_debt_phase_that_edits_code_asks_the_operator_between_the_gates() {
    let asking: Vec<String> = remove_technical_debt()
        .phases
        .into_iter()
        .filter(|p| p.edits == Edits::Scope)
        .filter(|p| p.rule.contains("Ask the operator") || p.rule.contains("send a QUESTION"))
        .map(|p| p.id)
        .collect();
    assert_eq!(asking, Vec::<String>::new());
}

#[test]
fn a_debt_run_reports_a_hidden_error_outside_the_list_only_with_the_yes_of_the_operator() {
    let structure = debt_phase("02").rule;
    assert!(structure.contains("Write the answer word for word below that list"));
    let habits = debt_phase("06").rule;
    assert!(habits.contains("When `## Changed results` does not list the report of a hidden error, add it only when the answer of the operator below that list covers it"));
}

#[test]
fn the_gate_question_of_a_debt_run_shows_the_changed_results() {
    let question = debt_phase("02").gate.unwrap().ask;
    for part in [
        "the debt ledger in docs/TECH-DEBT.md and each of its changed results",
        "The message with this question shows each line under Changed results",
    ] {
        assert!(question.contains(part), "{part}");
    }
}

#[test]
fn only_the_operator_accepts_a_finding_of_the_debt_review() {
    let review = debt_phase("09");
    for part in [
        "and deep, huge, malformed and empty ones",
        "more than 2 times the time and more than 1 second longer is a difference",
        "A difference is a finding, unless the operator approved it",
        "Only the operator accepts a finding",
        "compares deep, huge, malformed and empty inputs, the time and the memory with the start commit before it ends",
    ] {
        assert!(review.rule.contains(part), "{part}");
    }
    assert!(!review.rule.contains("send a QUESTION"));
}

#[test]
fn the_debt_review_gives_each_difference_a_place_with_no_question() {
    let review = debt_phase("09");
    for part in [
        "ask neither the orchestrator nor the operator for one",
        "when it cannot repair one, it takes back the change that caused it and sets the row to later with the reason",
        "Copy each row with the state later, with its reason, and each open point of the phase reports under the heading \"For the operator\"",
        "Such a row needs no answer of the operator, also when a later phase added it",
        "so is more than 2 times the memory and more than 100 MB in all",
        "More memory below that limit is a note under the heading \"For the operator\", with the measured numbers before and after",
    ] {
        assert!(review.rule.contains(part), "{part}");
    }
}

#[test]
fn the_debt_review_can_still_fix_a_finding_of_its_second_round() {
    let review = debt_phase("09");
    assert_eq!(review.review_loop.as_ref().unwrap().max_rounds, Some(3));
    for part in [
        "adds no report of an error that can fail, stop the command or change its exit status",
        "lets no report code write, flush or retry the output of the program itself or set the exit status",
        "An input that no caller of the app can send is not an open finding",
    ] {
        assert!(review.rule.contains(part), "{part}");
    }
}

#[test]
fn the_debt_review_notes_a_difference_that_needs_a_failed_stream() {
    let review = debt_phase("09");
    for part in [
        "A difference that shows only when the output or error stream fails during the run is not an open finding",
        "name every condition that the difference needs, and its limit",
        "A wrong result or exit status while both streams are healthy is a finding",
    ] {
        assert!(review.rule.contains(part), "{part}");
    }
}

#[test]
fn a_debt_run_lists_the_versions_on_which_its_tests_must_pass() {
    let pins = debt_phase("01");
    assert!(pins.checks.contains(&"versions_listed".to_string()));
    for part in [
        "list each version of the language or its runtime on which the tests must pass, with the check command for it",
        "those that the answer on the stack, a document, a version file or the CI names",
        "take the oldest and the newest installed version of it on which the existing tests pass at the start commit",
        "Write \"not tested\" with the reason next to a named version that this host does not have, or on which the start commit fails",
        "Before you finish, run the repository check on each version under `## Versions`",
        "When the runtime writes a text in another way on another version, pin only the part that is the same",
        "When the app gives another result there, pin the result of each version",
    ] {
        assert!(pins.rule.contains(part), "{part}");
    }
}

#[test]
fn the_question_on_the_stack_of_a_debt_run_asks_for_versions_and_reaches_the_review() {
    let workflow = remove_technical_debt();
    let stack = workflow.questions.iter().find(|q| q.id == "stack").unwrap();
    assert!(stack.ask.contains("which versions of it must keep working"));
    for phase in ["01", "09"] {
        assert!(stack.informs.contains(&phase.to_string()), "{phase}");
    }
}

#[test]
fn each_debt_phase_that_edits_code_after_the_pins_runs_the_tests_on_each_version() {
    let without = code_phases_after_the_pins_without(ON_EACH_VERSION);
    assert_eq!(without, Vec::<String>::new());
}

#[test]
fn the_debt_review_and_its_fixes_run_the_tests_on_each_version() {
    let review = debt_phase("09");
    for part in [
        "Run the repository check of each copy on each version under `## Versions` of docs/TESTING.md",
        "A version on which it passes at the start commit and fails now is a finding",
        "when this list leaves it out or wrongly calls it not tested",
        "For a range, its oldest and its newest installed version are enough",
        "passes the repository check on each version under `## Versions` of docs/TESTING.md",
    ] {
        assert!(review.rule.contains(part), "{part}");
    }
}

fn redesign_tickets() -> Vec<PlannedPhase> {
    let workflow = WorkflowCatalog::bundled().load("wf-redesign").unwrap();
    let answers = workflow.fire.answers.iter();
    let options = PlanOptions {
        answers: answers.map(|(k, a)| (k.clone(), a.0.clone())).collect(),
        repo_check: Some("true".into()),
        ..PlanOptions::default()
    };
    plan(&workflow, &final_steps(), &options).unwrap().tickets
}

fn accepts_the_report(ticket: &PlannedPhase, report: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(&ticket.artifacts[0]);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("{report}Verdict: accept\n")).unwrap();
    let mut shell = Command::new("sh");
    let check = ticket.check.as_deref().unwrap();
    shell.args(["-c", check]).current_dir(dir.path());
    shell.status().unwrap().success()
}

fn focus_lines(engine: &str) -> String {
    ["320", "390", "768", "1440"]
        .map(|width| format!("Focus {engine} {width} px: cut 0, hidden 2\n"))
        .concat()
}

#[test]
fn each_focus_phase_of_the_redesign_needs_3_engines_or_names_the_missing_one() {
    let [chromium, firefox, webkit] = ["Chromium", "Firefox", "WebKit"].map(focus_lines);
    let all = format!("{chromium}{firefox}{webkit}");
    let silent = format!("{chromium}{firefox}");
    let named = format!("{silent}Focus WebKit: missing, it does not start on this host\n");
    let no_reason = format!("{silent}Focus WebKit: missing\n");
    let one_width_short = all.replace("Focus Firefox 320 px: cut 0, hidden 2\n", "");
    let tickets = redesign_tickets();
    for id in ["08", "09", "12", "13"] {
        let ticket = tickets.iter().find(|t| t.id == id).unwrap();
        assert!(accepts_the_report(ticket, &all), "{id}: all measured");
        assert!(accepts_the_report(ticket, &named), "{id}: 1 named");
        for report in [&silent, &no_reason, &one_width_short] {
            assert!(!accepts_the_report(ticket, report), "{id}: {report}");
        }
    }
}

fn input_comparison(id: &str) -> String {
    let workflow = WorkflowCatalog::bundled().load("wf-redesign").unwrap();
    let rule = &workflow.phases.iter().find(|p| p.id == id).unwrap().rule;
    let start = rule.find("Compare how the old and the new pages take input");
    let end = rule.find("ignores a press or moves the view.");
    rule[start.unwrap()..end.unwrap()].to_string()
}

#[test]
fn the_build_and_the_review_of_the_redesign_compare_input_the_same_way() {
    assert_eq!(input_comparison("12"), input_comparison("13"));
}
