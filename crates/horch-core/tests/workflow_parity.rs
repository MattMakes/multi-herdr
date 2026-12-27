use std::collections::BTreeMap;

use horch_core::skills::workflow as legacy;
use horch_core::skills::SkillCatalog;
use horch_core::workflows::answers::Answers;
use horch_core::workflows::catalog::{spec_path, WorkflowCatalog};
use horch_core::workflows::plan::{plan, render_map, render_ticket, PlanOptions};
use horch_core::workflows::schema::{FinalSteps, Workflow};

const REPO_CHECK: &str = "cargo test";

struct AddedChecks {
    verdict: &'static str,
    repo: &'static [&'static str],
}

type Files = BTreeMap<String, Vec<String>>;

#[test]
fn parity_architecture_optimization() {
    same_plans(
        "wf-architecture-optimization",
        AddedChecks {
            verdict: "08",
            repo: &[],
        },
    );
}

#[test]
fn parity_create_app() {
    same_plans(
        "wf-create-app",
        AddedChecks {
            verdict: "11",
            repo: &[],
        },
    );
}

#[test]
fn parity_create_website() {
    same_plans(
        "wf-create-website",
        AddedChecks {
            verdict: "11",
            repo: &[],
        },
    );
}

#[test]
fn parity_design_code_architecture() {
    same_plans(
        "wf-design-code-architecture",
        AddedChecks {
            verdict: "10",
            repo: &[],
        },
    );
}

#[test]
fn parity_improve_app() {
    same_plans(
        "wf-improve-app",
        AddedChecks {
            verdict: "09",
            repo: &["04", "06"],
        },
    );
}

#[test]
fn parity_improve_code_quality() {
    same_plans(
        "wf-improve-code-quality",
        AddedChecks {
            verdict: "08",
            repo: &[],
        },
    );
}

#[test]
fn parity_improve_website() {
    same_plans(
        "wf-improve-website",
        AddedChecks {
            verdict: "08",
            repo: &["03", "04", "05", "07"],
        },
    );
}

#[test]
fn parity_release_readiness() {
    same_plans(
        "wf-release-readiness",
        AddedChecks {
            verdict: "05",
            repo: &["04"],
        },
    );
}

#[test]
fn parity_remove_technical_debt() {
    same_plans(
        "wf-remove-technical-debt",
        AddedChecks {
            verdict: "05",
            repo: &["06"],
        },
    );
}

#[test]
fn parity_trust_the_tests() {
    same_plans(
        "wf-trust-the-tests",
        AddedChecks {
            verdict: "04",
            repo: &[],
        },
    );
}

fn same_plans(id: &str, added: AddedChecks) {
    let old = legacy::load(&SkillCatalog::bundled().unwrap(), id).unwrap();
    let catalog = WorkflowCatalog::bundled();
    let new = catalog.load(id).unwrap();
    let steps = catalog.final_steps().unwrap();
    assert_eq!(intake_of_yaml(&new), intake_of_legacy(&old), "{id}");
    let conditional: Vec<&str> = old
        .phases
        .iter()
        .filter(|p| p.add_when.is_some())
        .map(|p| p.id.as_str())
        .collect();
    for include in subsets(&conditional) {
        let wanted = legacy_files(id, &old, &include, &added);
        let by_flag = yaml_files(&new, &steps, answers(&new, &[]), &include);
        assert_eq!(by_flag, wanted, "{id} --include {include:?}");
        let by_answer = yaml_files(&new, &steps, answers(&new, &include), &[]);
        assert_eq!(by_answer, wanted, "{id} answers for {include:?}");
    }
}

fn subsets(ids: &[&str]) -> Vec<Vec<String>> {
    ids.iter().fold(vec![Vec::new()], |sets, id| {
        let with_id = sets.iter().map(|set| {
            let mut set = set.clone();
            set.push(id.to_string());
            set
        });
        sets.iter().cloned().chain(with_id).collect()
    })
}

fn intake_of_legacy(workflow: &legacy::Workflow) -> Vec<(String, Vec<String>)> {
    let every: Vec<String> = workflow.phases.iter().map(|p| p.id.clone()).collect();
    let informs = |gates: &[String]| match gates {
        [all] if all == "all" => every.clone(),
        ids => ids.to_vec(),
    };
    workflow
        .intake
        .iter()
        .map(|q| (q.text.clone(), informs(&q.gates)))
        .collect()
}

fn intake_of_yaml(workflow: &Workflow) -> Vec<(String, Vec<String>)> {
    workflow
        .questions
        .iter()
        .filter(|q| q.required)
        .map(|q| (q.ask.clone(), q.informs.clone()))
        .collect()
}

fn answers(workflow: &Workflow, active: &[String]) -> Answers {
    let mut answers: Answers = workflow
        .fire
        .answers
        .iter()
        .map(|(key, value)| (key.clone(), value.0.clone()))
        .collect();
    for phase in &workflow.phases {
        let Some(when) = &phase.when else { continue };
        let question = when.strip_suffix(" = yes").unwrap();
        let answer = if active.contains(&phase.id) {
            "yes"
        } else {
            "no"
        };
        answers.insert(question.to_string(), answer.to_string());
    }
    answers
}

fn legacy_files(
    id: &str,
    workflow: &legacy::Workflow,
    include: &[String],
    added: &AddedChecks,
) -> Files {
    let options = legacy::PlanOptions {
        include: include.to_vec(),
        repo_check: Some(REPO_CHECK.into()),
        ..legacy::PlanOptions::default()
    };
    let mut phases = legacy::plan(workflow, &options).unwrap();
    for planned in &mut phases {
        let phase = &mut planned.phase;
        let check = phase.check.take().unwrap();
        phase.check = Some(added.to(&phase.id, &phase.artifacts, check));
    }
    let lines = |text: String| -> Vec<String> {
        text.replace(&legacy::spec_path(id), &spec_path(id))
            .lines()
            .map(str::to_string)
            .collect()
    };
    let map = ("MAP.md".to_string(), lines(legacy::render_map(id, &phases)));
    phases
        .iter()
        .map(|p| (p.ticket_name(), lines(legacy::render_ticket(id, p))))
        .chain([map])
        .collect()
}

impl AddedChecks {
    fn to(&self, phase: &str, artifacts: &[String], check: String) -> String {
        let check = if self.repo.contains(&phase) {
            format!("{REPO_CHECK} && {check}")
        } else {
            check
        };
        if self.verdict != phase {
            return check;
        }
        let check = if check.contains(';') {
            format!("{{ {check}; }}")
        } else {
            check
        };
        let report = &artifacts[0];
        format!(
            "{check} && {{ if grep -q '^- \\[ \\]' {report}; then w='changes|HOLD|no-go'; else w='accept|PASS|go'; fi && tail -n 1 {report} | grep -Eqx \"Verdict: ($w)\"; }}"
        )
    }
}

fn yaml_files(
    workflow: &Workflow,
    steps: &FinalSteps,
    answers: Answers,
    include: &[String],
) -> Files {
    let options = PlanOptions {
        include: include.to_vec(),
        repo_check: Some(REPO_CHECK.into()),
        answers,
        ..PlanOptions::default()
    };
    let plan = plan(workflow, steps, &options).unwrap();
    let map = without_answers(&render_map(&plan));
    plan.tickets
        .iter()
        .map(|ticket| {
            let text = render_ticket(&plan.id, ticket);
            let own_lines = [
                "**Review:** none".to_string(),
                format!("**Phase:** `{}/{}`", plan.id, ticket.id),
            ];
            let mut lines = without_answers(&text);
            for own in &own_lines {
                let before = lines.len();
                lines.retain(|line| line != own);
                assert_eq!(lines.len() + 1, before, "{own}: {text}");
            }
            if !ticket.inputs.is_empty() {
                lines = without_read_step(lines);
            }
            (ticket.ticket_name(), lines)
        })
        .chain([("MAP.md".to_string(), map)])
        .collect()
}

fn without_answers(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.starts_with("Answers: "))
        .map(str::to_string)
        .collect()
}

fn without_read_step(lines: Vec<String>) -> Vec<String> {
    let read = lines.iter().position(|l| l.starts_with("1. Read `"));
    let read = read.expect("a ticket with inputs starts with the step Read");
    lines
        .into_iter()
        .enumerate()
        .filter(|(at, _)| *at != read)
        .map(|(at, line)| match at.checked_sub(read) {
            Some(step @ 1..=3) => {
                let rest = line.strip_prefix(&format!("{}. ", step + 1)).unwrap();
                format!("{step}. {rest}")
            }
            _ => line,
        })
        .collect()
}
