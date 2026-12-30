#![cfg(unix)]

use std::path::Path;

use horch_core::harness::HarnessKind;
use horch_core::hooks::spec::{TaskFile, TaskLevels};
use horch_core::hooks::{Host, Level};
use horch_core::roster::hooks::{HookEvent, HookMap};
use horch_core::roster::Roster;
use horch_core::taskledger::finish::hooks::{after_claim, LedgerHooks};
use horch_core::taskledger::finish::{CodexSandbox, Tools};
use horch_core::taskledger::git::Git;
use horch_core::telemetry::hook_runs::{read_all, HookOutcome, HookRun};
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::graph::Graph;
use horch_core::workflows::named::NamedWorkflows;
use serde_json::{json, Value};

use super::hook_ledger_cli::World;

const WORKFLOW: &str = "wf-refactor";
const PHASE: &str = "**Phase:** `wf-refactor/04`";
const MAP: &str =
    "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n| 01 | [A](a.md) | | 1 |\n";

fn ticket(title: &str, fields: &str) -> String {
    format!(
        "# 01: {title}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus` · **Parallel:** yes\n\
         **Kind:** feature\n**Review:** none\n**Check:** `true`\n**Own:** `src/a.rs`\n{fields}\n\n\
         ## Goal\n\nDo {title}.\n"
    )
}

fn queued(ticket_text: &str) -> World {
    let mut world = World::with_run();
    std::fs::create_dir_all(world.project().join("tickets/parts")).unwrap();
    let files = [
        ("tickets/a.md", ticket_text),
        ("tickets/MAP.md", MAP),
        ("tickets/parts/a.md", &ticket("Part", "")),
        ("tickets/parts/MAP.md", MAP),
    ];
    world.commit(&world.project(), &files);
    world.ok(&["ledger", "add-map", "tickets/MAP.md"]);
    world.add_worker();
    world
}

fn phase_world() -> World {
    let world = queued(&ticket("A", PHASE));
    world.launch(HarnessKind::Claude, json!({}));
    world
}

fn fan_out_world() -> World {
    let fan_out = "**Fan-out:** `tickets/parts/MAP.md`\n**Team:** `opus`";
    let world = queued(&ticket("A", &format!("{PHASE}\n{fan_out}")));
    world.launch(HarnessKind::Claude, json!({}));
    world.ok(&["ledger", "add-map", "tickets/parts/MAP.md", "--into", "T-1"]);
    world
}

fn catalog_with_phase_hooks(world: &World, hooks: &Value) -> WorkflowCatalog {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../workflows");
    let read = |file: &str| std::fs::read_to_string(shipped.join(file)).unwrap();
    let phase = "  - id: \"04\"\n";
    let yaml = read("wf-refactor/workflow.yaml");
    assert!(yaml.contains(phase), "{yaml}");
    let yaml = yaml.replace(phase, &format!("{phase}    hooks: {hooks}\n"));
    let dir = world.path("workflows");
    std::fs::create_dir_all(dir.join(WORKFLOW)).unwrap();
    std::fs::write(dir.join("_final.yaml"), read("_final.yaml")).unwrap();
    std::fs::write(dir.join(WORKFLOW).join("workflow.yaml"), yaml).unwrap();
    WorkflowCatalog::from_dir(&dir).unwrap()
}

fn tools(world: &World) -> Tools {
    let host = Host {
        data_root: world.path("data/horch"),
        state_root: world.path("state"),
        config_root: world.path("home/.config/horch"),
        ledger: world.path("ledger.sqlite3"),
        workdir: world.project(),
        codex: "codex".into(),
        git: "git".into(),
        rustfmt: "rustfmt".into(),
        pane_check: None,
    };
    let roster = Roster::builtin().unwrap();
    Tools {
        git: Git::new(Path::new("git")),
        gh: "gh".into(),
        node: "node".into(),
        complexity_cli: None,
        gdcomplexity_cli: None,
        code_sweep_dir: None,
        evidence_root: world.path("evidence"),
        shell: "/bin/sh".into(),
        reviewers_down: Vec::new(),
        codex: CodexSandbox::default(),
        broker: None,
        hooks: Some(LedgerHooks { host, roster }),
    }
}

fn after_claim_with(world: &World, workflows: &WorkflowCatalog) -> Vec<String> {
    after_claim(&world.store(), &tools(world), workflows, &world.worker).unwrap()
}

fn task_file(world: &World) -> TaskFile {
    let text = std::fs::read(world.pane_folder().join("task.json")).unwrap();
    serde_json::from_slice(&text).unwrap()
}

fn hook_map(hooks: &Value) -> HookMap {
    serde_json::from_value(hooks.clone()).unwrap()
}

fn runs(world: &World) -> Vec<HookRun> {
    read_all(&world.path("state")).unwrap()
}

fn hooks_of_every_workflow() -> Value {
    json!({
        "pre_finish": [{"use": "keep-landed-work"}],
        "post_check": [{"use": "check-ran-tests"}],
    })
}

fn assert_both_levels_reach_the_task_file(world: &World, task: &str) {
    let phase = json!({"post_claim": [{"id": "greet", "run": ["echo", "hello from the phase"]}]});
    let workflows = catalog_with_phase_hooks(world, &phase);
    world.ok(&["ledger", "claim"]);
    let said = after_claim_with(world, &workflows);
    assert_eq!(said, ["hook greet: hello from the phase"]);
    let file = task_file(world);
    assert_eq!(file.task, task);
    let levels = TaskLevels {
        workflow: hook_map(&hooks_of_every_workflow()),
        phase: hook_map(&phase),
    };
    assert_eq!(file.levels, levels);
}

#[test]
fn a_claimed_phase_has_the_workflow_and_the_phase_level_in_its_task_file() {
    assert_both_levels_reach_the_task_file(&phase_world(), "T-1");
}

#[test]
fn a_claimed_fan_out_ticket_has_the_levels_of_the_phase_that_it_came_from() {
    assert_both_levels_reach_the_task_file(&fan_out_world(), "T-2");
}

fn claimed_levels(workflow: &str) -> TaskLevels {
    let world = queued(&ticket("A", &format!("**Phase:** `{workflow}/04`")));
    let named = NamedWorkflows::in_data_root(&world.path("data/horch"));
    let original = WorkflowCatalog::bundled().load(WORKFLOW).unwrap();
    let copy = Graph::copy_of(&original, String::new(), "My refactor");
    named.create(copy).unwrap();
    world.launch(HarnessKind::Claude, json!({}));
    let claimed = world.ok(&["ledger", "claim"]);
    assert!(!claimed.contains("no hook ran"), "{claimed}");
    task_file(&world).levels
}

#[test]
fn a_claimed_task_of_a_copy_has_the_hooks_of_the_original() {
    let levels = claimed_levels("my-refactor");
    assert!(!levels.workflow.is_empty());
    assert_eq!(levels, claimed_levels(WORKFLOW));
}

#[test]
fn a_workflow_hook_that_the_teammate_has_too_runs_1_time_at_the_level_of_the_workflow() {
    let world = phase_world();
    world.launch(HarnessKind::Claude, hooks_of_every_workflow());
    world.ok(&["ledger", "claim"]);
    world.ok(&["ledger", "worktree", "new", "feat"]);
    world.commit(&world.worktree(), &[("mine.txt", "mine\n")]);
    let finished = world.finish();
    assert_eq!(finished.code, 0, "{}{}", finished.out, finished.err);
    let ran: Vec<_> = runs(&world)
        .into_iter()
        .map(|run| (run.hook, run.level))
        .collect();
    let workflow = Some(Level::Workflow);
    assert_eq!(
        ran,
        [
            ("keep-landed-work".to_string(), workflow),
            ("check-ran-tests".to_string(), workflow),
        ]
    );
}

fn guard(event: HookEvent) -> Value {
    json!({event.as_str(): [{"id": "guard", "run": ["guard"]}]})
}

#[test]
fn a_tool_hook_of_a_phase_that_the_pane_did_not_install_prints_1_note_and_is_recorded() {
    let world = phase_world();
    world.ok(&["ledger", "claim"]);
    let workflows = catalog_with_phase_hooks(&world, &guard(HookEvent::PreTool));
    let said = after_claim_with(&world, &workflows);
    let note = "NOTE: this pane started without the native events of these hooks of the workflow, \
                so they do not run: guard (pre_tool).";
    assert_eq!(said, [note]);
    let recorded: Vec<_> = runs(&world)
        .into_iter()
        .map(|run| (run.event, run.hook, run.level, run.outcome, run.task))
        .collect();
    let guard = (
        HookEvent::PreTool,
        "guard".to_string(),
        Some(Level::Phase),
        HookOutcome::Unsupported,
        Some("T-1".to_string()),
    );
    assert_eq!(recorded, [guard]);
}

#[test]
fn a_tool_hook_of_a_phase_prints_no_note_when_the_pane_installed_its_event() {
    let world = phase_world();
    let own = json!({"pre_tool": [{"id": "own", "run": ["own"]}]});
    world.launch(HarnessKind::Claude, own);
    world.ok(&["ledger", "claim"]);
    let installed = catalog_with_phase_hooks(&world, &guard(HookEvent::PreTool));
    assert_eq!(after_claim_with(&world, &installed), Vec::<String>::new());
    let other = catalog_with_phase_hooks(&world, &guard(HookEvent::PostTool));
    let said = after_claim_with(&world, &other);
    assert!(said[0].ends_with("guard (post_tool)."), "{said:?}");
}

#[test]
fn a_phase_of_a_workflow_that_horch_does_not_have_is_claimed_and_reported() {
    let world = queued(&ticket("A", "**Phase:** `wf-not-shipped/01`"));
    world.launch(HarnessKind::Claude, json!({}));
    let claimed = world.ok(&["ledger", "claim"]);
    let line = "hook workflow: no hook ran: the hooks of phase wf-not-shipped/01: \
                'wf-not-shipped' is not a workflow";
    assert!(claimed.contains(line), "{claimed}");
    assert_eq!(task_file(&world).levels, TaskLevels::default());
    assert_eq!(runs(&world)[0].outcome, HookOutcome::Error);
}
