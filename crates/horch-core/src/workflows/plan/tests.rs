use std::path::Path;

use rusqlite::Connection;

use super::*;
use crate::taskledger::model::Actor;
use crate::taskledger::runs::{self, NewRun, Run};
use crate::taskledger::tasks::{self, NewTask, Task};
use crate::taskledger::Store;
use crate::workflows::answers::parse_pairs;
use crate::workflows::schema::{Question, QuestionType, PRIVATE_QUESTION};
use crate::workflows::testkit::{example, final_steps, with_slug_in_each_path, EXAMPLE_YAML};

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|i| i.to_string()).collect()
}

fn options(answers: &[&str]) -> PlanOptions {
    PlanOptions {
        repo_check: Some("cargo test".into()),
        answers: parse_pairs(&strings(answers)).unwrap(),
        ..PlanOptions::default()
    }
}

fn planned(options: &PlanOptions) -> Plan {
    plan(&example(), &final_steps(), options).unwrap()
}

fn ids(plan: &Plan) -> Vec<&str> {
    plan.tickets.iter().map(|t| t.id.as_str()).collect()
}

fn ticket<'a>(plan: &'a Plan, id: &str) -> &'a PlannedPhase {
    plan.tickets.iter().find(|t| t.id == id).unwrap()
}

const SOURCE: &str = "horch workflow show wf-new-feature --yaml";

fn rendered(ticket: &PlannedPhase) -> String {
    rendered_from(SOURCE, ticket)
}

fn rendered_from(source: &str, ticket: &PlannedPhase) -> String {
    let request = Path::new("/plans/x/request.md");
    render_ticket("wf-new-feature", source, ticket, request)
}

fn asks(plan: &Plan) -> Vec<(&str, &str)> {
    plan.tickets
        .iter()
        .filter_map(|t| Some((t.id.as_str(), t.gate.as_ref()?.ask.as_str())))
        .collect()
}

const GATE_06: &str =
    "Approve the spec docs/feature/02-spec.md and the tickets in docs/feature/tickets/?";
const DEMO: &str = "Create a demo video of the changes?";

#[test]
fn the_defaults_plan_the_standard_change_and_are_named() {
    let plan = planned(&options(&["web_ui=yes"]));
    assert_eq!(
        ids(&plan),
        ["01", "02", "05", "06", "08", "09", "10", "11", "13"]
    );
    assert_eq!(plan.defaulted, ["size", "data_change", "trust_boundary"]);
    assert_eq!(ticket(&plan, "05").blocked_by, ["02"]);
    assert_eq!(ticket(&plan, "10").blocked_by, ["06", "02", "08", "09"]);
    assert_eq!(ticket(&plan, "10").wave, 6);
    assert_eq!(
        plan.toolchain,
        ["node", "ui-prop-tester", "chrome", "ffmpeg", "python3"]
    );
}

#[test]
fn a_small_change_drops_the_gate_of_the_phase_that_is_off_and_names_it() {
    let plan = planned(&options(&["size=small"]));
    assert_eq!(ids(&plan), ["07", "08", "10", "11"]);
    assert_eq!(asks(&plan), []);
    let dropped = |phase: &str, step: Option<&str>, ask: &str| DroppedGate {
        phase: phase.into(),
        step: step.map(str::to_string),
        ask: ask.into(),
    };
    assert_eq!(
        plan.dropped_gates,
        [
            dropped("06", None, GATE_06),
            dropped("13", Some("demo"), DEMO)
        ]
    );
    assert_eq!(plan.toolchain, ["node", "ui-prop-tester"]);
}

#[test]
fn a_phase_that_is_not_in_the_plan_needs_no_program_for_its_skill() {
    let plan = planned(&PlanOptions {
        skip: strings(&["10"]),
        ..options(&[])
    });
    assert_eq!(plan.toolchain, ["node"]);
}

#[test]
fn the_release_check_reads_the_reviews_of_the_plan() {
    let reports = |answers: &[&str]| {
        let plan = planned(&options(answers));
        let is_release_check = |t: &&PlannedPhase| t.step.as_deref() == Some("release-check");
        let release_check = plan.tickets.iter().find(is_release_check).unwrap();
        let text = rendered(release_check);
        let read = text.lines().find(|l| l.starts_with("1. Read")).unwrap();
        read.split_once("word for word), ").unwrap().1.to_string()
    };
    assert_eq!(
        reports(&["size=large", "web_ui=yes"]),
        "`docs/feature/08-security.md`, `docs/feature/09-ui-review.md`, `docs/feature/10-acceptance.md`."
    );
    assert_eq!(
        reports(&["size=large", "web_ui=no", "trust_boundary=no"]),
        "`docs/feature/10-acceptance.md`."
    );
}

#[test]
fn skip_moves_the_gate_and_wins_over_include_which_wins_over_when() {
    let skipped = planned(&PlanOptions {
        skip: strings(&["06"]),
        ..options(&[])
    });
    assert_eq!(asks(&skipped)[0], ("08", GATE_06));
    assert_eq!(ticket(&skipped, "08").blocked_by, ["05", "02"]);
    let included = planned(&PlanOptions {
        include: strings(&["03", "04"]),
        skip: strings(&["04"]),
        ..options(&[])
    });
    assert_eq!(
        ids(&included),
        ["01", "02", "03", "05", "06", "08", "10", "11"]
    );
}

#[test]
fn a_gate_that_moves_to_a_gated_phase_joins_it_and_loses_the_default() {
    let mut workflow = example();
    let last = workflow.phases.last_mut().unwrap();
    last.gate = Some(Gate {
        ask: "Start the proof?".into(),
        default: Some("yes".into()),
        timeout_s: Some(30),
    });
    let options = PlanOptions {
        skip: strings(&["06", "08"]),
        ..options(&[])
    };
    let plan = plan(&workflow, &final_steps(), &options).unwrap();
    let joined = Gate {
        ask: format!("{GATE_06} Start the proof?"),
        default: None,
        timeout_s: None,
    };
    assert_eq!(ticket(&plan, "10").gate, Some(joined));
}

#[test]
fn the_gate_of_a_skipped_last_phase_moves_to_the_first_final_ticket() {
    let mut workflow = example();
    let last = workflow.phases.last_mut().unwrap();
    last.gate = Some(Gate {
        ask: "Start the proof?".into(),
        default: None,
        timeout_s: None,
    });
    let options = PlanOptions {
        skip: strings(&["10"]),
        ..options(&["web_ui=yes"])
    };
    let plan = plan(&workflow, &final_steps(), &options).unwrap();
    assert_eq!(
        asks(&plan),
        [("06", GATE_06), ("11", "Start the proof?"), ("13", DEMO)]
    );
    assert_eq!(ticket(&plan, "11").blocked_by, ["08", "09"]);
}

#[test]
fn an_input_of_an_absent_phase_becomes_the_input_of_that_phase() {
    let plan = planned(&options(&[]));
    assert_eq!(ticket(&plan, "05").inputs, ["docs/feature/02-spec.md"]);
    let small = planned(&options(&["size=small", "data_change=yes"]));
    assert_eq!(ticket(&small, "04").inputs, Vec::<String>::new());
    assert_eq!(ticket(&small, "07").inputs, ["docs/feature/04-data.md"]);
    assert_eq!(
        ticket(&small, "08").inputs,
        ["docs/feature/04-data.md", "docs/feature/07-change.md"]
    );
}

#[test]
fn the_phases_are_sorted_by_after_and_then_by_the_file() {
    let mut workflow = example();
    workflow.phases.reverse();
    let options = options(&["size=large", "web_ui=yes", "data_change=yes"]);
    let plan = plan(&workflow, &final_steps(), &options).unwrap();
    assert_eq!(
        ids(&plan),
        ["01", "02", "03", "04", "05", "06", "09", "08", "10", "11", "12", "13"]
    );
}

#[test]
fn the_demo_is_the_last_ticket_and_the_final_ids_are_the_same_for_all_answers() {
    let plan = planned(&options(&["size=large", "web_ui=yes"]));
    let tail: Vec<(&str, &str, &[String])> = plan
        .tickets
        .iter()
        .filter_map(|t| Some((t.id.as_str(), t.step.as_deref()?, &t.blocked_by[..])))
        .collect();
    assert_eq!(
        tail,
        [
            ("11", "docs", &strings(&["10"])[..]),
            ("12", "release-check", &strings(&["11"])[..]),
            ("13", "demo", &strings(&["12"])[..]),
        ]
    );
    let demo = ticket(&plan, "13").gate.as_ref().unwrap();
    assert_eq!(
        (demo.default.as_deref(), demo.timeout_s),
        (Some("yes"), Some(30))
    );
    let closing: Vec<&str> = plan.closing.iter().map(|c| c.step.as_str()).collect();
    assert_eq!(closing, ["run-gate", "run-pr"]);
}

#[test]
fn a_loop_fixes_only_the_phases_of_the_plan() {
    let fix = |answers: &[&str], skip: &[&str]| {
        let plan = planned(&PlanOptions {
            skip: strings(skip),
            ..options(answers)
        });
        let review_loop = ticket(&plan, "08").review_loop.clone();
        review_loop.map(|l| l.fix)
    };
    assert_eq!(fix(&[], &[]), Some(strings(&["06"])));
    assert_eq!(fix(&["size=small"], &[]), Some(strings(&["07"])));
}

#[test]
fn a_review_whose_fix_phases_are_all_skipped_leaves_a_gate_for_the_operator() {
    let skipped = |skip: &[&str]| {
        planned(&PlanOptions {
            skip: strings(skip),
            ..options(&[])
        })
    };
    let ask = "Phase 08 has no fix phase in this plan, so horch queues no fix. Does docs/feature/08-security.md accept the work?";
    let plan = skipped(&["06"]);
    assert_eq!(ticket(&plan, "08").review_loop, None);
    assert_eq!(asks(&plan)[1].0, "10");
    assert!(asks(&plan)[1].1.starts_with(ask), "{:?}", asks(&plan));
    let asks_of_a_later_skip = asks(&skipped(&["06", "10"]))
        .iter()
        .filter(|(_, text)| text.contains(ask))
        .map(|(id, _)| id.to_string())
        .collect::<Vec<_>>();
    assert_eq!(asks_of_a_later_skip, ["11"]);
}

#[test]
fn a_plan_that_cannot_be_made_is_a_typed_error() {
    let error = |workflow: &Workflow, options: &PlanOptions| {
        plan(workflow, &final_steps(), options).unwrap_err()
    };
    let unknown = PlanOptions {
        include: strings(&["99"]),
        ..options(&[])
    };
    let id = "99".to_string();
    assert_eq!(
        error(&example(), &unknown),
        PlanError::UnknownPhase {
            flag: "--include",
            id
        }
    );
    let no_check = PlanOptions::default();
    let phase = "06".to_string();
    assert_eq!(
        error(&example(), &no_check),
        PlanError::NoRepoCheck { phase }
    );
    let mut cycle = example();
    cycle.phases[0].after = strings(&["02"]);
    let ids = strings(&["01", "02", "01"]);
    assert_eq!(error(&cycle, &options(&[])), PlanError::Cycle(Cycle(ids)));
    let mut unknown_step = example();
    unknown_step.final_steps[0].step = "dosc".into();
    let step = "dosc".to_string();
    assert_eq!(
        error(&unknown_step, &options(&[])),
        PlanError::UnknownStep { step }
    );
}

#[test]
fn a_phase_of_a_workflow_cannot_ask_for_the_review_reports() {
    let phase = "    edits: artifact\n";
    let asks = EXAMPLE_YAML.replacen(phase, &format!("{phase}    reads_reviews: true\n"), 1);
    let error = horch_marketplace::yaml::from_str::<Workflow>(&asks).unwrap_err();
    let says = error.to_string();
    assert!(says.contains("unknown field `reads_reviews`"), "{says}");
}

fn asking() -> Workflow {
    let mut workflow = example();
    workflow.questions.push(Question {
        id: "source".into(),
        ask: "Which source?".into(),
        kind: QuestionType::Text,
        options: Vec::new(),
        default: None,
        required: true,
        informs: strings(&["01"]),
    });
    workflow
}

#[test]
fn a_required_question_needs_an_answer_only_when_the_plan_is_written() {
    let source = ("source".to_string(), "Which source?".to_string());
    let missing = AnswerError::Missing {
        questions: vec![source],
    };
    let refused = plan(&asking(), &final_steps(), &options(&[]));
    assert_eq!(refused, Err(PlanError::Answer(missing)));
    let progress = PlanOptions {
        allow_missing_answers: true,
        ..options(&[])
    };
    assert!(plan(&asking(), &final_steps(), &progress).is_ok());
}

#[test]
fn a_ticket_that_a_question_informs_has_the_answer() {
    let options = options(&["source=a, b"]);
    let plan = plan(&asking(), &final_steps(), &options).unwrap();
    let text = rendered(ticket(&plan, "01"));
    let lines = "Spec: `horch workflow show wf-new-feature --yaml` (phase 01).\nAnswers: source=\"a, b\"\n\n## Goal\n";
    assert!(text.contains(lines), "{text}");
    let other = rendered(ticket(&plan, "02"));
    assert!(!other.contains("Answers:"), "{other}");
}

fn named_by_slug() -> Workflow {
    let yaml = with_slug_in_each_path(EXAMPLE_YAML);
    let mut workflow: Workflow = horch_marketplace::yaml::from_str(&yaml).unwrap();
    workflow.phases[0].goal = "{slug}".into();
    let mut question = asking().questions.pop().unwrap();
    question.id = "slug".into();
    workflow.questions.push(question);
    workflow
}

#[test]
fn the_answer_slug_goes_into_each_path_and_text_of_the_plan() {
    let workflow = named_by_slug();
    let plan = plan(&workflow, &final_steps(), &options(&["slug=tree-cooling"])).unwrap();
    let texts = plan.tickets.iter().map(rendered);
    for text in texts.chain([render_map(&plan, SOURCE)]) {
        assert!(!text.contains("{slug}"), "{text}");
    }
    let spec = ticket(&plan, "02");
    assert_eq!(spec.artifacts, ["docs/tree-cooling/02-spec.md"]);
    assert_eq!(spec.inputs, ["docs/tree-cooling/01-research.md"]);
    assert_eq!(ticket(&plan, "01").goal, "tree-cooling");
    let map = &ticket(&plan, "06").fan_out.as_ref().unwrap().map;
    assert_eq!(map, "docs/tree-cooling/tickets/MAP.md");
}

#[test]
fn a_gate_warning_names_the_path_with_the_answer_slug() {
    let options = PlanOptions {
        skip: strings(&["02"]),
        ..options(&["slug=tree-cooling"])
    };
    let workflow = named_by_slug();
    let plan = plan(&workflow, &final_steps(), &options).unwrap();
    let warnings = gate_warnings(&workflow, &plan);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("names docs/tree-cooling/02-spec.md, which phase 02 writes"),
        "{warnings:?}"
    );
}

#[test]
fn a_scope_path_makes_the_edit_phases_parallel_and_gives_a_reason_for_a_folder() {
    let own = |scope: &[&str], id: &str| {
        let plan = planned(&PlanOptions {
            scope: strings(scope),
            ..options(&["size=small"])
        });
        let text = rendered(ticket(&plan, id));
        let line = text.lines().find(|l| l.starts_with("**Own:**")).unwrap();
        (ticket(&plan, id).parallel, line.to_string())
    };
    let whole = (false, "**Own:** `docs/feature/07-change.md`".to_string());
    for scope in [&[][..], &["."], &["./"]] {
        assert_eq!(own(scope, "07"), whole);
    }
    let paths = "**Own:** `docs/feature/07-change.md`, `src`, `lib/` (workflow --scope)";
    assert_eq!(own(&["./src", "src", "lib/"], "07"), (true, paths.into()));
    assert!(own(&[], "08").0);
}

fn fields_of_phase_02(checks: &[&str], artifact: &[&str]) -> Vec<String> {
    let mut workflow = example();
    let phase = workflow.phases.iter_mut().find(|p| p.id == "02").unwrap();
    phase.checks = strings(checks);
    phase.artifact = strings(artifact);
    let plan = plan(&workflow, &final_steps(), &options(&[])).unwrap();
    fields_that_depend_on_git(&rendered(ticket(&plan, "02")))
}

fn fields_that_depend_on_git(ticket: &str) -> Vec<String> {
    let names = ["**Kind:**", "**Check:**", "**Own:**"];
    ticket
        .lines()
        .filter(|line| names.iter().any(|name| line.starts_with(name)))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_phase_with_all_outputs_in_ai_docs_is_a_report_that_owns_nothing() {
    let outputs = ["ai_docs/spec.md", "ai_docs/notes/"];
    let tests = &outputs.map(checks::output_test).join(" && ");
    let expected = |check: &str| {
        [
            "**Kind:** report".to_string(),
            format!("**Check:** `{check}`"),
        ]
    };
    assert_eq!(
        fields_of_phase_02(&["artifacts"], &outputs),
        expected(tests)
    );
    assert_eq!(fields_of_phase_02(&[], &outputs), expected(tests));
    assert_eq!(
        fields_of_phase_02(&["repo"], &outputs),
        expected(&format!("{tests} && cargo test"))
    );
}

#[test]
fn a_phase_with_an_output_in_ai_docs_and_in_git_owns_only_the_path_in_git() {
    let outputs = ["ai_docs/log.md", "ai_docs_old/spec.md"];
    let log = checks::output_test("ai_docs/log.md");
    assert_eq!(
        fields_of_phase_02(&["repo"], &outputs),
        [
            "**Kind:** feature",
            &format!("**Check:** `{log} && test -s ai_docs_old/spec.md && cargo test`"),
            "**Own:** `ai_docs_old/spec.md`",
        ]
    );
}

#[test]
fn a_fan_out_with_its_map_in_ai_docs_owns_nothing() {
    let mut workflow = example();
    let phase = workflow.phases.iter_mut().find(|p| p.id == "06").unwrap();
    phase.fan_out.as_mut().unwrap().map = "ai_docs/tickets/MAP.md".into();
    let plan = plan(&workflow, &final_steps(), &options(&[])).unwrap();
    assert_eq!(
        fields_that_depend_on_git(&rendered(ticket(&plan, "06"))),
        ["**Kind:** report", "**Check:** `cargo test`"]
    );
}

#[test]
fn a_fan_out_ticket_has_its_map_its_team_and_the_strongest_review() {
    let plan = planned(&options(&[]));
    let text = rendered(ticket(&plan, "06"));
    for line in [
        "**Persona:** primary `opus`, fallback `sonnet-feature` · **Parallel:** yes",
        "**Review:** full",
        "**Check:** `cargo test`",
        "**Own:** `docs/feature/tickets/MAP.md`",
        "**Phase:** `wf-new-feature/06`",
        "**Fan-out:** `docs/feature/tickets/MAP.md`",
        "1. Read `/plans/x/request.md` (the request of the operator, word for word), `docs/feature/tickets/`.",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}: {text}");
    }
    assert!(text.contains("**Team:** `backend-developer`, "), "{text}");
    let tickets = rendered(ticket(&plan, "05"));
    let own = "**Own:** `docs/feature/tickets/` (output of the phase)";
    assert!(tickets.contains(own), "{tickets}");
}

#[test]
fn a_review_ticket_has_its_loop_its_reviewers_and_the_landed_work() {
    let mut workflow = example();
    let reviewed = workflow.phases.iter_mut().find(|p| p.id == "08").unwrap();
    reviewed.reviewers = strings(&["rust-reviewer"]);
    let plan = plan(&workflow, &final_steps(), &options(&[])).unwrap();
    let text = rendered(ticket(&plan, "08"));
    for line in [
        "**Review:** none",
        "**Reviewers:** `rust-reviewer`",
        "**Loop:** fix `06` · max 3",
        "1. Read `/plans/x/request.md` (the request of the operator, word for word), the landed work of phase 06, `docs/feature/02-spec.md`.",
        "3. Write `docs/feature/08-security.md`.",
        "4. Run the Check.",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}: {text}");
    }
}

#[test]
fn the_map_has_the_answers_the_gate_forms_and_the_closing_steps() {
    let map = render_map(&planned(&options(&["web_ui=yes"])), SOURCE);
    let head = "# Map: wf-new-feature\n\nSpec: `horch workflow show wf-new-feature --yaml`\nAnswers: data_change=no, size=standard, trust_boundary=yes, web_ui=yes\n\n| # |";
    assert!(map.starts_with(head), "{map}");
    for text in [
        &format!(
            "| 06 | [Build the slices](06-build-the-slices.md) | 05 | 4 | operator: {GATE_06} |"
        ),
        &format!("| 11 | 8 | operator (default yes after 30s): {DEMO} |"),
        "## Critical path\n\n01 -> 02 -> 05 -> 06 -> 08 -> 10 -> 11 -> 13\n",
        "## Steps of the orchestrator after the last ticket\n\n1. Run the gate of the run: ",
        "\n2. Open the run pull request: ",
    ] {
        assert!(map.contains(text), "{text}: {map}");
    }
}

#[test]
fn a_skipped_phase_that_a_gate_names_gives_a_warning() {
    let options = PlanOptions {
        skip: strings(&["02"]),
        ..options(&[])
    };
    let warnings = gate_warnings(&example(), &planned(&options));
    assert_eq!(warnings, [format!("the gate '{GATE_06}' names docs/feature/02-spec.md, which phase 02 writes, and phase 02 is not in the plan")]);
    assert_eq!(
        gate_warnings(&example(), &planned(&super::tests::options(&[]))),
        Vec::<String>::new()
    );
}

#[test]
fn only_the_files_of_a_plan_are_known_as_written_by_it() {
    let plan = planned(&options(&["web_ui=yes"]));
    for source in [
        SOURCE,
        "workflows/wf-new-feature/workflow.yaml",
        "/flows/wf-new-feature/workflow.yaml",
    ] {
        let tickets = plan.tickets.iter().map(|t| rendered_from(source, t));
        for text in tickets.chain([render_map(&plan, source)]) {
            assert!(is_of_a_plan(&text), "{text}");
            assert!(is_unchanged_since_the_plan(&text), "{text}");
            for changed in [format!("{text}\n"), text.replacen("# ", "#  ", 1)] {
                assert!(!is_unchanged_since_the_plan(&changed), "{changed}");
            }
        }
        for text in [
            format!("# Notes\n\nSpec: `{source}`\n"),
            format!("# Notes\n\nSpec: `{source}` (phase 01).\n"),
        ] {
            assert!(!is_of_a_plan(&text), "{text}");
            assert!(!is_unchanged_since_the_plan(&text), "{text}");
        }
    }
    let of_a_person =
        "# 01: Mine\n\n<!-- horch-ticket: 1 -->\n\nSpec: `docs/spec.md` (phase 01).\n";
    assert!(!is_of_a_plan(of_a_person));
    assert!(!is_unchanged_since_the_plan(of_a_person));
}

fn tasks_with(rows: &[(&str, &str, Option<&str>)]) -> Vec<Task> {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let new_run = NewRun {
        slug: "wf".into(),
        ..Default::default()
    };
    let run = store
        .immediate(|tx| runs::create(tx, dir.path(), &new_run))
        .unwrap();
    for (phase, status, held) in rows {
        let new = NewTask {
            phase: Some(format!("wf-new-feature/{phase}")),
            ..NewTask::work("The same title", "x.md", "opus")
        };
        let task = store
            .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = ?2, held_reason = ?3 WHERE task_id = ?1",
                rusqlite::params![task.task_id, status, held],
            )
            .unwrap();
    }
    tasks::of_run(store.conn(), &run.run_id).unwrap()
}

fn progress_of(id: &str, rows: &[(&str, &str, Option<&str>)]) -> (String, Option<String>) {
    let rows = progress(&planned(&options(&[])), &tasks_with(rows));
    let row = rows.into_iter().find(|r| r.id == id).unwrap();
    (row.state, row.task)
}

#[test]
fn progress_shows_the_newest_task_of_a_phase() {
    let second = |state: &str| (state.to_string(), Some("T-2".to_string()));
    let rounds = [("08", "done", None), ("08", "running", None)];
    assert_eq!(progress_of("08", &rounds), second("active"));
    let gated = [("05", "done", None), ("06", "queued", Some("gate: Go?"))];
    assert_eq!(progress_of("06", &gated), second("gate-waiting"));
    assert_eq!(progress_of("10", &gated), ("unqueued".to_string(), None));
}

#[test]
fn a_fan_out_is_active_until_each_of_its_tickets_is_done() {
    let third = |state: &str| (state.to_string(), Some("T-3".to_string()));
    let open = [
        ("06", "done", None),
        ("06", "queued", None),
        ("06", "done", None),
    ];
    assert_eq!(progress_of("06", &open), third("active"));
    let closed = [
        ("06", "done", None),
        ("06", "cancelled", None),
        ("06", "done", None),
    ];
    assert_eq!(progress_of("06", &closed), third("completed"));
}

fn planned_as_private(answer: &str) -> Plan {
    let mut workflow = asking();
    let question = workflow.questions.last_mut().unwrap();
    question.id = PRIVATE_QUESTION.into();
    question.kind = QuestionType::YesNo;
    let answer = format!("{PRIVATE_QUESTION}={answer}");
    plan(
        &workflow,
        &final_steps(),
        &options(&["size=small", &answer]),
    )
    .unwrap()
}

#[test]
fn the_map_of_a_private_plan_names_each_file_that_its_tickets_write() {
    let plan = planned_as_private("yes");
    let map = render_map(&plan, SOURCE);
    let private = map.lines().find(|l| l.starts_with("Private: ")).unwrap();
    for ticket in &plan.tickets {
        for path in ticket.artifacts.iter().chain(&ticket.own) {
            assert!(private.contains(&format!("`{path}`")), "{path}: {private}");
        }
    }
    assert!(private.contains("`./`"), "phase 07 edits code: {private}");
}

#[test]
fn the_map_of_a_plan_that_is_not_private_has_no_private_line() {
    let not_asked = planned(&options(&[]));
    for plan in [planned_as_private("no"), not_asked] {
        let map = render_map(&plan, SOURCE);
        assert!(!map.contains("\nPrivate:"), "{map}");
    }
}

fn graph_of(queue_tasks: impl FnOnce(&Connection, &Run)) -> RunGraph {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let new_run = NewRun {
        slug: "wf".into(),
        ..Default::default()
    };
    let run = store
        .immediate(|tx| runs::create(tx, dir.path(), &new_run))
        .unwrap();
    store
        .immediate(|tx| {
            queue_tasks(tx, &run);
            Ok(())
        })
        .unwrap();
    RunGraph::of_run(store.conn(), &run.run_id).unwrap()
}

fn queue(conn: &Connection, run: &Run, phase: Option<&str>, after: &[&str]) {
    let new = NewTask {
        phase: phase.map(str::to_string),
        blocked_by: strings(after),
        skills: vec!["tdd".into()],
        ..NewTask::work(phase.unwrap_or("other"), "x.md", "opus")
    };
    tasks::add(conn, run, &new, Actor::Orchestrator).unwrap();
}

fn set(conn: &Connection, seq: i64, status: &str, held: Option<&str>) {
    conn.execute(
        "UPDATE tasks SET status = ?2, held_reason = ?3 WHERE seq = ?1",
        rusqlite::params![seq, status, held],
    )
    .unwrap();
}

fn links(graph: &RunGraph) -> Vec<(&str, &str)> {
    let links = graph.edges.iter();
    links.map(|e| (e.from.as_str(), e.to.as_str())).collect()
}

fn states(graph: &RunGraph) -> Vec<&str> {
    let nodes = graph.nodes.iter();
    nodes.map(|n| n.progress.state.as_str()).collect()
}

#[test]
fn the_graph_of_a_run_has_its_phases_their_links_and_their_states() {
    let graph = graph_of(|conn, run| {
        queue(conn, run, Some("ship/01"), &[]);
        queue(conn, run, None, &[]);
        queue(conn, run, Some("ship/02"), &["T-1", "T-2"]);
        queue(conn, run, Some("ship/03"), &["T-1"]);
        queue(conn, run, Some("ship/04"), &["T-3", "T-4"]);
        set(conn, 1, "done", None);
        set(conn, 3, "running", None);
        set(conn, 4, "queued", Some("gate: Go?"));
    });
    assert_eq!(graph.workflows, ["ship"]);
    assert_eq!(
        states(&graph),
        ["completed", "active", "gate-waiting", "queued"]
    );
    assert_eq!(
        links(&graph),
        [
            ("ship/01", "ship/02"),
            ("ship/01", "ship/03"),
            ("ship/02", "ship/04"),
            ("ship/03", "ship/04"),
        ]
    );
    assert_eq!(graph.nodes[1].teammate.as_deref(), Some("opus"));
    assert_eq!(graph.nodes[1].skills, ["tdd"]);
    assert_eq!(graph.nodes[2].gate.as_deref(), Some("Go?"));
}

#[test]
fn a_second_round_of_a_phase_changes_its_state_and_adds_no_link_back() {
    let graph = graph_of(|conn, run| {
        queue(conn, run, Some("ship/01"), &[]);
        queue(conn, run, Some("ship/02"), &["T-1"]);
        queue(conn, run, Some("ship/01"), &["T-2"]);
        set(conn, 1, "done", None);
        set(conn, 2, "done", None);
        set(conn, 3, "running", None);
    });
    assert_eq!(links(&graph), [("ship/01", "ship/02")]);
    assert_eq!(states(&graph), ["active", "completed"]);
    assert_eq!(graph.nodes[0].tasks, ["T-1", "T-3"]);
}

#[test]
fn an_expanded_fan_out_is_active_in_the_graph_until_each_ticket_is_done() {
    let graph = graph_of(|conn, run| {
        for _ in 0..3 {
            queue(conn, run, Some("ship/01"), &[]);
        }
        let ticket = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Fan-out:** `docs/tickets/x/MAP.md`\n";
        conn.execute(
            "UPDATE tasks SET ticket_snapshot = ?1 WHERE seq = 1",
            [ticket],
        )
        .unwrap();
        set(conn, 1, "done", None);
        set(conn, 3, "done", None);
    });
    assert_eq!(states(&graph), ["active"]);
}

fn give_ticket(conn: &Connection, seq: i64, fields: &str, place: &str) {
    let ticket = format!(
        "# 01: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\nSpec: `{SOURCE}` ({place}).\n\n> Spec: `x` (phase 9, step fake).\n"
    );
    let update = "UPDATE tasks SET ticket_snapshot = ?1 WHERE seq = ?2";
    conn.execute(update, rusqlite::params![ticket, seq])
        .unwrap();
}

#[test]
fn a_run_shows_an_orchestrator_step_and_each_member_of_a_team() {
    let graph = graph_of(|conn, run| {
        let phases = ["ship/01", "ship/02", "ship/03", "ship/03", "ship/03"];
        for phase in phases {
            queue(conn, run, Some(phase), &[]);
        }
        let team = "**Kind:** report\n**Member:** 2 x `opus`\n**Teamwork:** same";
        give_ticket(conn, 1, "**Kind:** report", "phase 01");
        give_ticket(conn, 2, "**Orchestrator:** decide", "phase 02, step choose");
        give_ticket(conn, 3, team, "phase 03, step try");
        set(conn, 3, "cancelled", None);
        set(conn, 4, "done", None);
        set(conn, 5, "queued", Some("3 attempts failed"));
    });
    let kinds: Vec<PhaseKind> = graph.nodes.iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        [PhaseKind::Step, PhaseKind::Orchestrator, PhaseKind::Team]
    );
    let steps: Vec<_> = graph.nodes.iter().map(|n| n.node.as_deref()).collect();
    assert_eq!(steps, [None, Some("choose"), Some("try")]);
    let member = |task: &str, state: &str, failure: Option<&str>| MemberProgress {
        task: task.into(),
        teammate: Some("opus".into()),
        state: state.into(),
        failure: failure.map(str::to_string),
    };
    let failed = member("T-5", "queued", Some("3 attempts failed"));
    let expected = [member("T-4", "completed", None), failed];
    assert_eq!(graph.nodes[2].members, expected);
    assert!(graph.nodes[..2].iter().all(|n| n.members.is_empty()));
    assert_eq!(graph.nodes[2].progress.state, "active");
}

#[test]
fn a_phase_with_no_attempts_left_has_failed_and_a_held_one_has_not() {
    let graph = graph_of(|conn, run| {
        for phase in ["ship/01", "ship/02", "ship/03"] {
            queue(conn, run, Some(phase), &[]);
        }
        set(conn, 1, "queued", Some("3 attempts failed"));
        set(conn, 2, "queued", Some("operator: wait"));
        set(conn, 3, "queued", Some("gate: Go?"));
    });
    let failures: Vec<_> = graph.nodes.iter().map(|n| n.failure.as_deref()).collect();
    assert_eq!(failures, [Some("3 attempts failed"), None, None]);
}

#[test]
fn a_run_with_no_workflow_has_an_empty_graph() {
    let graph = graph_of(|conn, run| {
        queue(conn, run, None, &[]);
        queue(conn, run, Some("research"), &["T-1"]);
    });
    assert!(graph.workflows.is_empty() && graph.nodes.is_empty() && graph.edges.is_empty());
}
