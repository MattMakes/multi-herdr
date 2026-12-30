use std::collections::BTreeSet;

use horch_core::roster::hooks::{merge, BuiltinHook, HookAction, HookEvent, HookMap};
use horch_core::roster::{Roster, Teammate};
use horch_core::skills::SkillCatalog;
use horch_core::workflows::answers::{combinations, Answers};
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::flow::holds;
use horch_core::workflows::plan::{plan, PlanOptions, PlannedPhase};
use horch_core::workflows::schema::{
    FinalStep, FinalSteps, Phase, QuestionType, Workflow, DEMO_STEP,
};

const IDS: [&str; 31] = [
    "wf-apple-app",
    "wf-architecture-optimization",
    "wf-backend-service",
    "wf-blender-assets",
    "wf-bug-fix",
    "wf-create-app",
    "wf-create-website",
    "wf-data-model",
    "wf-ddd-design",
    "wf-design-code-architecture",
    "wf-game-overhaul",
    "wf-godot-game",
    "wf-import-skill",
    "wf-improve-app",
    "wf-improve-code-quality",
    "wf-improve-website",
    "wf-new-feature",
    "wf-performance-fix",
    "wf-product-discovery",
    "wf-recreate-app",
    "wf-redesign",
    "wf-refactor",
    "wf-release-readiness",
    "wf-remove-technical-debt",
    "wf-research",
    "wf-rust-feature",
    "wf-security-audit",
    "wf-trust-the-tests",
    "wf-unreal-game",
    "wf-video",
    "wf-web-app",
];

const WEB: [&str; 10] = [
    "wf-bug-fix",
    "wf-create-app",
    "wf-create-website",
    "wf-improve-app",
    "wf-improve-website",
    "wf-new-feature",
    "wf-performance-fix",
    "wf-recreate-app",
    "wf-redesign",
    "wf-web-app",
];

const BASE: &str = "fleet-worker";

const BASE_HOOKS: [(HookEvent, BuiltinHook); 3] = [
    (HookEvent::PreFinish, BuiltinHook::KeepLandedWork),
    (HookEvent::PreFinish, BuiltinHook::RustFormat),
    (HookEvent::PostCheck, BuiltinHook::CheckRanTests),
];

const FINAL_YAML: &str = include_str!("../../../workflows/_final.yaml");

struct Exceptions {
    file: &'static str,
    text: &'static str,
    lacks: &'static str,
    way_out: &'static str,
}

const WITHOUT_HOOKS: Exceptions = Exceptions {
    file: "teammates-without-hooks.txt",
    text: include_str!("fixtures/workflow_coverage/teammates-without-hooks.txt"),
    lacks: "does not have the 3 built-in hooks of the base",
    way_out: "give it the hooks",
};

const WITHOUT_WORKFLOW: Exceptions = Exceptions {
    file: "teammates-without-workflow.txt",
    text: include_str!("fixtures/workflow_coverage/teammates-without-workflow.txt"),
    lacks: "is in no workflow",
    way_out: "add it to a workflow",
};

const SKILLS_WITHOUT_WORKFLOW: Exceptions = Exceptions {
    file: "skills-without-workflow.txt",
    text: include_str!("fixtures/workflow_coverage/skills-without-workflow.txt"),
    lacks: "is in no workflow",
    way_out: "add it to a workflow",
};

impl Exceptions {
    fn faults(&self, known: &BTreeSet<String>, lacking: &BTreeSet<String>) -> Vec<String> {
        let mut listed = BTreeSet::new();
        let mut faults = Vec::new();
        for line in self.text.lines().filter(|line| !line.trim().is_empty()) {
            let (name, reason) = line.split_once(':').unwrap_or((line, ""));
            let name = name.trim().to_string();
            let problem = if !listed.insert(name.clone()) {
                "is there 2 times: delete 1 line"
            } else if reason.trim().is_empty() {
                "has no reason: write the reason after the colon"
            } else if !known.contains(&name) {
                "is an unknown name: delete the line"
            } else if !lacking.contains(&name) {
                "is no longer an exception: delete the line"
            } else {
                continue;
            };
            faults.push(format!("{name} in {} {problem}", self.file));
        }
        faults.extend(lacking.difference(&listed).map(|name| {
            format!(
                "{name} {}: {}, or add it to {} with a reason",
                self.lacks, self.way_out, self.file
            )
        }));
        faults
    }
}

fn assert_no_faults(faults: Vec<String>) {
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}

fn workflows() -> Vec<Workflow> {
    let catalog = WorkflowCatalog::bundled();
    let ids = catalog.ids();
    ids.iter().map(|id| catalog.load(id).unwrap()).collect()
}

fn final_steps() -> FinalSteps {
    WorkflowCatalog::bundled().final_steps().unwrap()
}

fn roster() -> Roster {
    Roster::builtin().unwrap()
}

fn teammate_names(roster: &Roster) -> BTreeSet<String> {
    roster.names().into_iter().map(str::to_string).collect()
}

fn listed_steps(workflows: &[Workflow]) -> BTreeSet<&str> {
    let steps = workflows.iter().flat_map(|w| &w.final_steps);
    steps.map(|step| step.step.as_str()).collect()
}

fn ticket_phases(workflows: &[Workflow]) -> Vec<Phase> {
    let steps = final_steps();
    let of_steps = listed_steps(workflows)
        .into_iter()
        .filter_map(|step| match &steps[step] {
            FinalStep::Ticket(ticket) => Some(ticket.phase.clone()),
            FinalStep::Orchestrator { .. } => None,
        });
    let of_workflows = workflows.iter().flat_map(|w| w.phases.clone());
    of_workflows.chain(of_steps).collect()
}

fn workflow_teammates(phases: &[Phase]) -> BTreeSet<String> {
    let of_phase = |phase: &Phase| {
        let team = phase.fan_out.iter().flat_map(|f| f.team.clone());
        let mut names = vec![
            phase.teammate.primary.clone(),
            phase.teammate.fallback.clone(),
        ];
        names.extend(team.chain(phase.reviewers.clone()));
        names
    };
    phases.iter().flat_map(of_phase).collect()
}

fn skills_of_final_steps(workflows: &[Workflow]) -> Vec<String> {
    let steps: serde_json::Value = horch_marketplace::yaml::from_str(FINAL_YAML).unwrap();
    let of_step = |step: &str| {
        let skills = steps[step]["skills"].clone();
        serde_json::from_value::<Vec<String>>(skills).unwrap()
    };
    listed_steps(workflows)
        .into_iter()
        .flat_map(of_step)
        .collect()
}

fn linked_skills(teammate: &Teammate) -> impl Iterator<Item = &String> {
    let offered = teammate.skills.iter().chain(&teammate.available_skills);
    let conditional = teammate.skills_when.values().flatten();
    offered
        .chain(teammate.skill_links.keys())
        .chain(conditional)
}

fn covered_skills(workflows: &[Workflow], roster: &Roster) -> BTreeSet<String> {
    let phases = ticket_phases(workflows);
    let mut skills: BTreeSet<String> = phases.iter().flat_map(|p| p.skills.clone()).collect();
    skills.extend(skills_of_final_steps(workflows));
    for name in workflow_teammates(&phases) {
        let teammate = roster.get(&name).unwrap();
        skills.extend(linked_skills(teammate).cloned());
    }
    skills
}

fn has_hook(hooks: &HookMap, event: HookEvent) -> bool {
    hooks.get(&event).is_some_and(|entries| {
        entries
            .iter()
            .any(|entry| !matches!(entry.action, HookAction::Skip(_)))
    })
}

fn events_without_hooks(who: &str, hooks: &HookMap) -> Vec<String> {
    [HookEvent::PreFinish, HookEvent::PostCheck]
        .into_iter()
        .filter(|event| !has_hook(hooks, *event))
        .map(|event| format!("{who} has no {} hook: add 1", event.as_str()))
        .collect()
}

fn has_base_hooks(roster: &Roster, teammate: &Teammate) -> bool {
    let base = roster.base_hooks(teammate).cloned().unwrap_or_default();
    let hooks = merge(&[&base, &teammate.hooks]);
    BASE_HOOKS.iter().all(|(event, builtin)| {
        let entries = hooks.get(event).into_iter().flatten();
        entries
            .map(|entry| &entry.action)
            .any(|action| *action == HookAction::Builtin(*builtin))
    })
}

fn each_answer(workflow: &Workflow) -> Vec<Answers> {
    let is_closed = |kind| matches!(kind, QuestionType::Choice | QuestionType::YesNo);
    let closed: BTreeSet<String> = workflow
        .questions
        .iter()
        .filter(|q| is_closed(q.kind))
        .map(|q| q.id.clone())
        .collect();
    let fired = workflow.fire.answers.iter();
    let given: Answers = fired.map(|(k, v)| (k.clone(), v.0.clone())).collect();
    let all = combinations(&workflow.questions, &closed, 1024).unwrap();
    all.into_iter()
        .map(|answers| given.clone().into_iter().chain(answers).collect())
        .collect()
}

fn last_ticket(workflow: &Workflow, answers: Answers) -> PlannedPhase {
    let options = PlanOptions {
        answers,
        repo_check: Some("cargo test || exit 1".into()),
        ..PlanOptions::default()
    };
    let mut plan = plan(workflow, &final_steps(), &options).unwrap();
    plan.tickets.pop().unwrap()
}

fn demo_fault(last: &PlannedPhase) -> Option<String> {
    if last.step.as_deref() != Some(DEMO_STEP) {
        return Some(format!("the last ticket is '{}', not the demo", last.title));
    }
    let gate = last
        .gate
        .as_ref()
        .map(|g| (g.ask.as_str(), g.default.as_deref(), g.timeout_s));
    let wanted = ("Create a demo video of the changes?", Some("yes"), Some(30));
    (gate != Some(wanted)).then(|| format!("the gate of the demo is {gate:?}, not {wanted:?}"))
}

fn demo_faults(workflow: &Workflow) -> Option<String> {
    let id = &workflow.id;
    let Some(demo) = workflow.final_steps.iter().find(|s| s.step == DEMO_STEP) else {
        return Some(format!("{id} is a web workflow and has no step demo"));
    };
    let is_on = |answers: &Answers| holds(demo.when.as_deref(), answers).unwrap();
    let active: Vec<Answers> = each_answer(workflow).into_iter().filter(is_on).collect();
    if active.is_empty() {
        return Some(format!("{id}: no answers switch the demo on"));
    }
    active.into_iter().find_map(|answers| {
        let fault = demo_fault(&last_ticket(workflow, answers.clone()))?;
        Some(format!("{id}: {fault} ({answers:?})"))
    })
}

#[test]
fn the_catalog_has_the_31_workflow_ids() {
    assert_eq!(WorkflowCatalog::bundled().ids(), IDS);
}

#[test]
fn each_workflow_has_a_hook_before_the_finish_and_after_the_check() {
    let faults = workflows()
        .iter()
        .flat_map(|w| events_without_hooks(&w.id, &w.hooks))
        .collect();
    assert_no_faults(faults);
}

#[test]
fn each_phase_keeps_the_hooks_of_both_events_after_the_merge() {
    let roster = roster();
    let mut checked = 0;
    let mut faults = Vec::new();
    for workflow in workflows() {
        for phase in &workflow.phases {
            let teammate = roster.get(&phase.teammate.primary).unwrap();
            if teammate.base.as_deref() != Some(BASE) {
                continue;
            }
            let base = roster.base_hooks(teammate).unwrap();
            let hooks = merge(&[base, &teammate.hooks, &workflow.hooks, &phase.hooks]);
            let who = format!("{} phase {} ({})", workflow.id, phase.id, teammate.name);
            faults.extend(events_without_hooks(&who, &hooks));
            checked += 1;
        }
    }
    assert!(checked > 0, "no phase has a teammate with the base {BASE}");
    assert_no_faults(faults);
}

#[test]
fn each_web_workflow_ends_its_plan_with_the_demo_and_its_gate() {
    let workflows = workflows();
    let web = workflows.iter().filter(|w| WEB.contains(&w.id.as_str()));
    assert_eq!(web.clone().count(), WEB.len());
    assert_no_faults(web.filter_map(demo_faults).collect());
}

#[test]
fn no_other_workflow_has_a_demo() {
    let faults = workflows()
        .iter()
        .filter(|w| !WEB.contains(&w.id.as_str()))
        .filter(|w| w.final_steps.iter().any(|s| s.step == DEMO_STEP))
        .map(|w| {
            format!(
                "{} has the step demo: delete it, or add the id to WEB",
                w.id
            )
        })
        .collect();
    assert_no_faults(faults);
}

#[test]
fn each_teammate_has_the_base_hooks_or_a_reason() {
    let roster = roster();
    let known = teammate_names(&roster);
    let lacking = known
        .iter()
        .filter(|name| !has_base_hooks(&roster, roster.get(name).unwrap()))
        .cloned()
        .collect();
    assert_no_faults(WITHOUT_HOOKS.faults(&known, &lacking));
}

#[test]
fn the_base_leaves_turn_gate_off() {
    let base = roster().base(BASE).unwrap().hooks.clone();
    let mut entries = base.values().flatten();
    let is_on = entries.any(|entry| entry.id == BuiltinHook::TurnGate.id());
    assert!(!is_on, "turn-gate is off by default (ADR 0284)");
}

#[test]
fn each_teammate_is_in_a_workflow_or_has_a_reason() {
    let known = teammate_names(&roster());
    let used = workflow_teammates(&ticket_phases(&workflows()));
    let lacking = known.difference(&used).cloned().collect();
    assert_no_faults(WITHOUT_WORKFLOW.faults(&known, &lacking));
}

#[test]
fn each_skill_is_in_a_workflow_or_has_a_reason() {
    let catalog = SkillCatalog::bundled().unwrap();
    let ids = catalog.entries().map(|entry| entry.id.as_str().to_string());
    let known: BTreeSet<String> = ids.collect();
    let used = covered_skills(&workflows(), &roster());
    let lacking = known.difference(&used).cloned().collect();
    assert_no_faults(SKILLS_WITHOUT_WORKFLOW.faults(&known, &lacking));
}

fn phase_of_video(id: &str) -> Phase {
    let video = WorkflowCatalog::bundled().load("wf-video").unwrap();
    video.phases.into_iter().find(|p| p.id == id).unwrap()
}

#[test]
fn wf_video_waits_for_no_look_pick_and_no_plan_approval_before_its_gate() {
    for id in ["01", "02"] {
        let rule = phase_of_video(id).rule;
        let goes_on = rule.contains("do not wait, also when a skill says to wait");
        assert!(goes_on, "phase {id} of wf-video waits: {rule}");
    }
}

#[test]
fn the_gate_of_wf_video_names_the_3_key_frames_and_offers_another_pick() {
    let ask = phase_of_video("04").gate.unwrap().ask;
    for part in ["its 3 key frames", "you can pick another one here"] {
        assert!(ask.contains(part), "the gate does not say '{part}': {ask}");
    }
}

#[test]
fn a_list_fails_on_each_wrong_line_and_on_an_item_that_it_does_not_name() {
    let list = Exceptions {
        file: "list.txt",
        text: "kept: a reason\nold: a reason\nbare:\nghost: a reason\nkept: again\n",
        lacks: "is in no workflow",
        way_out: "add it to a workflow",
    };
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    let known = names(&["absent", "bare", "kept", "old"]);
    let lacking = names(&["absent", "bare", "kept"]);
    assert_eq!(
        list.faults(&known, &lacking),
        [
            "old in list.txt is no longer an exception: delete the line",
            "bare in list.txt has no reason: write the reason after the colon",
            "ghost in list.txt is an unknown name: delete the line",
            "kept in list.txt is there 2 times: delete 1 line",
            "absent is in no workflow: add it to a workflow, or add it to list.txt with a reason",
        ]
    );
}
