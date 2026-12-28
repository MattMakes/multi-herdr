mod engine_harness;

use engine_harness::{fake, plain, Outcome, Workspace, MACHINE};
use serde_json::json;
use ui_prop_tester::trace::Trace;

fn verdict(body: &str, actions: &str) -> (i32, Vec<ui_prop_tester::trace::Violation>, String) {
    let workspace = Workspace::new();
    let spec = workspace.spec(&format!("export const go = step(\"a\");\n{body}"));
    let (outcome, trace) =
        workspace.test(&plain(), &spec, &["--actions-max", actions, "--seed", "1"]);
    let summary = trace.summary.clone().unwrap();
    (outcome.code, summary.violations, outcome.all())
}

#[test]
fn always_fails_at_the_first_counterexample_and_reports_its_cells() {
    let (code, violations, all) =
        verdict("export const small = always(() => count.current < 3);", "6");
    assert_eq!(code, 2, "{all}");
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].property, "small");
    assert_eq!(violations[0].state_index, 3);
    assert_eq!(violations[0].path, "always > now");
    assert_eq!(violations[0].cells, json!({"count": 3}));
    assert!(all.contains("violation of small at state 3"), "{all}");
}

#[test]
fn a_bare_now_checks_only_the_first_state() {
    let (code, _, all) = verdict("export const first = now(() => count.current === 0);", "4");
    assert_eq!(code, 0, "{all}");
    let (code, violations, _) =
        verdict("export const first = now(() => count.current === 1);", "4");
    assert_eq!(code, 2);
    assert_eq!(violations[0].state_index, 0);
}

#[test]
fn always_that_never_fails_holds_at_the_end_of_the_trace() {
    let (code, violations, all) =
        verdict("export const fine = always(() => count.current >= 0);", "5");
    assert_eq!(code, 0, "{all}");
    assert!(violations.is_empty());
}

#[test]
fn eventually_passes_once_reached_and_fails_when_still_pending_at_the_end() {
    let (code, _, all) = verdict(
        "export const reach = eventually(() => count.current === 3);",
        "5",
    );
    assert_eq!(code, 0, "{all}");
    let (code, violations, all) = verdict(
        "export const reach = eventually(() => count.current === 9);",
        "5",
    );
    assert_eq!(code, 2, "{all}");
    assert_eq!(violations[0].state_index, 5);
    assert_eq!(
        violations[0].message.as_deref(),
        Some("still pending when the trace ended")
    );
    assert_eq!(violations[0].cells, json!({"count": 5}));
}

const LOADING_PAGE: &str = r#"{
  "transitions": [
    {"from": "start", "action": "open", "to": "loading"},
    {"from": "loading", "action": "pause", "to": "half"},
    {"from": "half", "action": "pause", "to": "ready"}
  ]
}"#;

const STUCK_PAGE: &str =
    r#"{"transitions": [{"from": "start", "action": "open", "to": "loading"}]}"#;

const BLINKING_PAGE: &str = r#"{
  "transitions": [
    {"from": "start", "action": "open", "to": "on"},
    {"from": "on", "action": "pause", "to": "off"},
    {"from": "off", "action": "pause", "to": "on"}
  ]
}"#;

const READY_WITHIN_1_SECOND: &str = "export const loads = always(implies(() => screen.current === \"loading\", eventually(() => screen.current === \"ready\").within(1, \"seconds\")));";

fn open_as_last_action(page: &str, properties: &str) -> (Outcome, Trace) {
    let workspace = Workspace::new();
    let spec = workspace.spec(&format!("export const go = step(\"open\");\n{properties}"));
    workspace.test(&fake(page), &spec, &["--actions-max", "1"])
}

#[test]
fn a_state_that_the_last_action_starts_can_settle_inside_its_time_limit() {
    let (outcome, trace) = open_as_last_action(LOADING_PAGE, READY_WITHIN_1_SECOND);
    assert_eq!(outcome.code, 0, "{}", outcome.all());
    assert!(
        outcome
            .out
            .contains("4 states, 1 actions; the action limit was reached"),
        "{}",
        outcome.out
    );
    assert_eq!(trace.states[3].cells["screen"], json!("ready"));
    assert_eq!(trace.states[3].action, None);
}

#[test]
fn a_time_limit_that_passes_after_the_last_action_is_a_violation() {
    let (outcome, trace) = open_as_last_action(STUCK_PAGE, READY_WITHIN_1_SECOND);
    assert_eq!(outcome.code, 2, "{}", outcome.all());
    let violations = trace.summary.unwrap().violations;
    assert_eq!(violations.len(), 1);
    assert_eq!(
        violations[0].message.as_deref(),
        Some("did not hold within 1 seconds")
    );
    let failed = &trace.states[violations[0].state_index as usize];
    assert_eq!(failed.timestamp_ms, 1200);
}

#[test]
fn a_pending_property_with_no_time_limit_fails_at_the_last_action() {
    let (outcome, trace) = open_as_last_action(
        LOADING_PAGE,
        "export const loads = eventually(() => screen.current === \"ready\");",
    );
    assert_eq!(outcome.code, 2, "{}", outcome.all());
    assert_eq!(trace.states.len(), 2);
    assert_eq!(
        trace.summary.unwrap().violations[0].message.as_deref(),
        Some("still pending when the trace ended")
    );
}

#[test]
fn a_negated_always_with_a_time_limit_gets_its_time_after_the_last_action() {
    let (outcome, _) = open_as_last_action(
        LOADING_PAGE,
        "export const leaves = not(always(() => screen.current !== \"ready\").within(1, \"seconds\"));",
    );
    assert_eq!(outcome.code, 0, "{}", outcome.all());
}

#[test]
fn states_after_the_last_action_start_no_new_wait() {
    let (outcome, trace) = open_as_last_action(
        BLINKING_PAGE,
        "export const turnsOff = always(implies(() => screen.current === \"on\", eventually(() => screen.current === \"off\").within(1, \"seconds\")));\nexport const turnsOn = always(implies(() => screen.current === \"off\", eventually(() => screen.current === \"on\").within(1, \"seconds\")));",
    );
    assert_eq!(outcome.code, 0, "{}", outcome.all());
    assert_eq!(trace.states.len(), 3);
}

#[test]
fn an_invariant_with_a_time_limit_starts_no_new_wait_after_the_last_action() {
    let turns_off = "implies(() => screen.current === \"on\", eventually(() => screen.current === \"off\").within(1, \"seconds\"))";
    let turns_on = "implies(() => screen.current === \"off\", eventually(() => screen.current === \"on\").within(1, \"seconds\"))";
    for (open, close) in [
        ("always(", ").within(30, \"seconds\")"),
        ("not(eventually(not(", ")).within(30, \"seconds\"))"),
    ] {
        let (outcome, trace) = open_as_last_action(
            BLINKING_PAGE,
            &format!(
                "export const turnsOff = {open}{turns_off}{close};\nexport const turnsOn = {open}{turns_on}{close};"
            ),
        );
        assert_eq!(outcome.code, 0, "{}", outcome.all());
        assert_eq!(trace.states.len(), 3, "{open}");
    }
}

#[test]
fn a_goal_with_a_time_limit_still_starts_a_wait_after_the_last_action() {
    let stays_ready = "always(() => screen.current === \"ready\").within(200, \"milliseconds\")";
    for goal in [
        format!("eventually({stays_ready}).within(1, \"seconds\")"),
        format!("not(always(not({stays_ready})).within(1, \"seconds\"))"),
        format!("eventually(not(always(not({stays_ready})).within(0, \"seconds\"))).within(1, \"seconds\")"),
        format!("eventually(implies(always(not({stays_ready})).within(0, \"seconds\"), () => false)).within(1, \"seconds\")"),
    ] {
        let (outcome, _) =
            open_as_last_action(LOADING_PAGE, &format!("export const settles = {goal};"));
        assert_eq!(outcome.code, 0, "{goal}\n{}", outcome.all());
    }
}

#[test]
fn next_does_not_read_a_state_that_no_action_led_to() {
    let (outcome, _) = open_as_last_action(
        LOADING_PAGE,
        &format!("{READY_WITHIN_1_SECOND}\nexport const stepsByOne = always(() => {{ const before = count.current; return next(() => count.current === before + 1); }});\nexport const neverJumps = always(() => {{ const before = count.current; return not(next(() => count.current === before)); }});"),
    );
    assert_eq!(outcome.code, 0, "{}", outcome.all());
}

#[test]
fn a_state_after_the_last_action_can_break_an_invariant() {
    let (outcome, trace) = open_as_last_action(
        LOADING_PAGE,
        &format!("{READY_WITHIN_1_SECOND}\nexport const neverHalf = always(() => screen.current !== \"half\");"),
    );
    assert_eq!(outcome.code, 2, "{}", outcome.all());
    let violations = trace.summary.unwrap().violations;
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].property, "neverHalf");
    assert_eq!(violations[0].state_index, 2);
}

#[test]
fn a_replay_waits_after_its_last_action_as_the_recorded_run_did() {
    let workspace = Workspace::new();
    let spec = workspace.spec(&format!(
        "export const go = step(\"open\");\n{READY_WITHIN_1_SECOND}"
    ));
    workspace.test(&fake(LOADING_PAGE), &spec, &["--actions-max", "1"]);
    let recorded = workspace.path("recorded.trace");
    std::fs::rename(workspace.path("run.trace"), &recorded).unwrap();
    let recorded = recorded.to_string_lossy().into_owned();
    let (outcome, _) = workspace.test(&fake(LOADING_PAGE), &spec, &["--reproduce", &recorded]);
    assert_eq!(outcome.code, 0, "{}", outcome.all());
}

#[test]
fn next_checks_the_following_state() {
    let (code, _, all) = verdict(
        "export const steps1 = always(now(() => { const before = count.current; return next(() => count.current === before + 1); })).within(250, \"milliseconds\");",
        "5",
    );
    assert_eq!(code, 0, "{all}");
    let (code, violations, _) = verdict(
        "export const second = next(() => count.current === 7);",
        "3",
    );
    assert_eq!(code, 2);
    assert_eq!(violations[0].state_index, 1);
    assert_eq!(violations[0].path, "next > now");
}

#[test]
fn a_next_with_no_following_state_is_not_a_violation() {
    let (code, _, all) = verdict(
        "export const guarded = always(implies(() => count.current === 3, next(() => count.current === 4)));",
        "3",
    );
    assert_eq!(code, 0, "{all}");
    let (code, _, all) = verdict(
        "export const stepsByOne = always(now(() => { const before = count.current; return next(() => count.current === before + 1); }));",
        "5",
    );
    assert_eq!(code, 0, "{all}");
    let (code, violations, all) = verdict(
        "export const stepsByTwo = always(now(() => { const before = count.current; return next(() => count.current === before + 2); }));",
        "5",
    );
    assert_eq!(code, 2, "{all}");
    assert_eq!(violations[0].state_index, 1);
    let (code, _, all) = verdict(
        "export const neverJumps = always(now(() => { const before = count.current; return not(next(() => count.current === before + 2)); }));",
        "5",
    );
    assert_eq!(code, 0, "{all}");
}

#[test]
fn closures_capture_cell_values_across_states() {
    let (code, _, all) = verdict(
        "export const grows = always(() => { const before = count.current; return implies(() => count.current < 4, next(() => count.current === before + 1)); });",
        "4",
    );
    assert_eq!(code, 0, "{all}");
    let (code, violations, all) = verdict(
        "export const jumps = always(() => { const before = count.current; return next(() => count.current === before + 2); });",
        "4",
    );
    assert_eq!(code, 2, "{all}");
    assert_eq!(violations[0].state_index, 1);
    assert_eq!(violations[0].path, "always > now > next > now");
    assert_eq!(violations[0].cells, json!({"count": 1, "count@0": 0}));
}

#[test]
fn logical_operators_combine_with_three_valued_results() {
    let cases = [
        ("and(() => true, () => count.current < 2)", 2),
        ("and(() => true, () => true)", 0),
        ("or(() => false, () => count.current < 9)", 0),
        ("or(() => false, () => count.current < 2)", 2),
        ("not(() => count.current === 2)", 2),
        ("not(() => false)", 0),
        ("implies(() => count.current === 2, () => false)", 2),
        ("implies(() => false, () => false)", 0),
    ];
    for (formula, expected) in cases {
        let (code, _, all) = verdict(&format!("export const p = always({formula});"), "4");
        assert_eq!(code, expected, "{formula}: {all}");
    }
    let (code, _, all) = verdict(
        "export const p = not(eventually(() => count.current === 9));",
        "3",
    );
    assert_eq!(code, 0, "{all}");
    let (code, _, all) = verdict(
        "export const p = or(eventually(() => count.current === 9), always(() => true));",
        "3",
    );
    assert_eq!(code, 0, "{all}");
}

#[test]
fn within_bounds_use_state_timestamps_in_milliseconds_and_seconds() {
    let (code, violations, all) = verdict(
        "export const quick = eventually(() => count.current === 3).within(250, \"milliseconds\");",
        "6",
    );
    assert_eq!(code, 2, "{all}");
    assert_eq!(violations[0].state_index, 3);
    assert_eq!(
        violations[0].message.as_deref(),
        Some("did not hold within 250 milliseconds")
    );
    assert_eq!(violations[0].path, "eventually within 250 milliseconds");
    let (code, _, all) = verdict(
        "export const slow = eventually(() => count.current === 3).within(1, \"seconds\");",
        "6",
    );
    assert_eq!(code, 0, "{all}");
    let (code, _, all) = verdict(
        "export const early = always(() => count.current < 3).within(250, \"milliseconds\");",
        "6",
    );
    assert_eq!(code, 0, "{all}");
    let (code, violations, all) = verdict(
        "export const early = always(() => count.current < 3).within(0.3, \"seconds\");",
        "6",
    );
    assert_eq!(code, 2, "{all}");
    assert_eq!(violations[0].state_index, 3);
}

#[test]
fn a_bad_within_unit_is_a_setup_error() {
    let (code, _, all) = verdict(
        "export const bad = always(() => true).within(3, \"hours\");",
        "2",
    );
    assert_eq!(code, 1);
    assert!(all.contains("unit must be"), "{all}");
}

#[test]
fn several_violations_are_all_reported_unless_exit_on_violation() {
    let workspace = Workspace::new();
    let spec = workspace.spec(
        "export const go = step(\"a\");\nexport const below2 = always(() => count.current < 2);\nexport const below4 = always(() => count.current < 4);",
    );
    let (outcome, trace) = workspace.test(&plain(), &spec, &["--actions-max", "6"]);
    assert_eq!(outcome.code, 2, "{}", outcome.all());
    let summary = trace.summary.unwrap();
    assert_eq!(summary.violations.len(), 2);
    assert_eq!(trace.states.len(), 7);
    assert_eq!(trace.states[2].violations.len(), 1);
    assert_eq!(trace.states[4].violations.len(), 1);

    let (outcome, trace) = workspace.test(
        &plain(),
        &spec,
        &["--actions-max", "6", "--exit-on-violation"],
    );
    assert_eq!(outcome.code, 2);
    let summary = trace.summary.unwrap();
    assert_eq!(summary.violations.len(), 1);
    assert_eq!(summary.violations[0].property, "below2");
    assert_eq!(trace.states.len(), 3);
}

#[test]
fn an_extractor_reading_another_cell_aborts_with_exit_1() {
    let workspace = Workspace::new();
    let spec = workspace
        .spec("export const go = step(\"a\");\nexport const bad = extract((s) => count.current);");
    let (outcome, _) = workspace.test(&plain(), &spec, &["--actions-max", "2"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome
            .err
            .contains("an extractor cannot read another extractor's cell"),
        "{}",
        outcome.err
    );
}

#[test]
fn an_extractor_exception_aborts_with_its_javascript_stack() {
    let workspace = Workspace::new();
    let spec = workspace.spec(
        "export const go = step(\"a\");\nfunction failAt(s) {\n  if (s.steps === 2) { throw new RangeError(\"too far\"); }\n  return s.steps;\n}\nexport const risky = extract((s) => failAt(s));",
    );
    let (outcome, trace) = workspace.test(&plain(), &spec, &["--actions-max", "5"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome
            .err
            .contains("the extractor risky threw RangeError: too far"),
        "{}",
        outcome.err
    );
    assert!(outcome.err.contains("failAt"), "{}", outcome.err);
    assert!(outcome.err.contains("spec.js:8"), "{}", outcome.err);
    assert_eq!(trace.summary.unwrap().outcome, "error");
    assert_eq!(trace.states.len(), 2);
}

#[test]
fn remote_extraction_fills_cells_and_reports_page_side_exceptions() {
    let workspace = Workspace::new();
    let drivers = fake(r#"{"remote": true}"#);
    let spec = workspace.spec("export const go = step(\"a\");\nexport const doubled = extract((s) => s.steps * 2);\nexport const small = always(() => doubled.current < 4);");
    let (outcome, trace) = workspace.test(&drivers, &spec, &["--actions-max", "4"]);
    assert_eq!(outcome.code, 2, "{}", outcome.all());
    assert_eq!(trace.states[1].cells["doubled"], json!(2));
    assert_eq!(trace.summary.unwrap().violations[0].state_index, 2);

    let spec = workspace.spec("export const go = step(\"a\");\nconst limit = 3;\nexport const closes = extract((s) => s.steps < limit);");
    let (outcome, _) = workspace.test(&drivers, &spec, &["--actions-max", "4"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome.err.contains("the extractor closes threw"),
        "{}",
        outcome.err
    );
    assert!(outcome.err.contains("limit"), "{}", outcome.err);
}

#[test]
fn a_predicate_that_throws_aborts_and_names_the_property() {
    let workspace = Workspace::new();
    let spec = workspace.spec("export const go = step(\"a\");\nexport const broken = always(() => { if (count.current === 1) { throw new Error(\"nope\"); } return true; });");
    let (outcome, _) = workspace.test(&plain(), &spec, &["--actions-max", "3"]);
    assert_eq!(outcome.code, 1);
    assert!(
        outcome
            .err
            .contains("the property broken threw Error: nope"),
        "{}",
        outcome.err
    );
}

#[test]
fn the_ended_state_stops_the_walk_and_resolves_obligations() {
    let workspace = Workspace::new();
    let drivers = fake(MACHINE);
    let spec = workspace.spec("export const go = step(\"quit\");\nexport const fixes = eventually(() => screen.current === \"broken\");");
    let (outcome, trace) = workspace.test(&drivers, &spec, &[]);
    assert_eq!(outcome.code, 2, "{}", outcome.all());
    assert_eq!(trace.states.len(), 2);
    assert!(outcome.out.contains("the target ended"), "{}", outcome.out);
}
