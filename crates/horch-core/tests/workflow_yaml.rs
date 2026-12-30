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
use horch_core::workflows::schema::{FinalSteps, QuestionType, Workflow};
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
