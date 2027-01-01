use super::*;
use crate::workflows::answers::{combinations, Answers};
use crate::workflows::graph::tests::around;
use crate::workflows::graph::{MAX_FILE_BYTES, MAX_INSTRUCTIONS};
use crate::workflows::plan::{plan, render_ticket, Plan, PlanOptions, PlannedPhase};

const BUG_FIX: &str = "wf-bug-fix";

fn original(id: &str) -> Workflow {
    let mut workflow = built_in().load(id).unwrap();
    for phase in &mut workflow.phases {
        phase.node = Some(phase.id.clone());
    }
    workflow
}

fn copy_of(id: &str) -> Graph {
    Graph::copy_of(&original(id), built_in().revision(id).unwrap(), "My copy")
}

fn planned(workflow: &Workflow, answers: &Answers) -> Plan {
    let options = PlanOptions {
        repo_check: Some("cargo test".into()),
        answers: answers.clone(),
        ..PlanOptions::default()
    };
    plan(workflow, &built_in().final_steps().unwrap(), &options).unwrap()
}

fn each_answer(workflow: &Workflow) -> Vec<Answers> {
    let fired = workflow.fire.answers.iter();
    let given: Answers = fired.map(|(k, v)| (k.clone(), v.0.clone())).collect();
    let used = used_questions(workflow);
    let all = combinations(&workflow.questions, &used, 1024).unwrap();
    all.into_iter()
        .map(|answers| given.clone().into_iter().chain(answers).collect())
        .collect()
}

fn answers_of(id: &str) -> Answers {
    each_answer(&original(id)).pop().unwrap()
}

fn compiled(copy: &Graph) -> Workflow {
    copy.compile(&around()).unwrap()
}

fn node<'a>(copy: &'a mut Graph, phase: &str) -> &'a mut Node {
    let mut nodes = copy.nodes.iter_mut();
    nodes.find(|n| n.phase.as_deref() == Some(phase)).unwrap()
}

fn delete(copy: &mut Graph, node: &str) {
    copy.nodes.retain(|n| n.id != node);
    copy.edges
        .retain(|edge| edge.from != node && edge.to != node);
}

fn link(copy: &mut Graph, from: &str, to: &str) {
    copy.edges.push(Edge {
        from: from.into(),
        to: to.into(),
    });
}

fn ticket<'a>(plan: &'a Plan, id: &str) -> &'a PlannedPhase {
    plan.tickets.iter().find(|t| t.id == id).unwrap()
}

fn texts(found: &[Problem]) -> String {
    found.iter().map(|p| format!("{p}\n")).collect()
}

fn assert_says(found: &[Problem], parts: &[&str]) {
    let said = texts(found);
    for part in parts {
        assert!(said.contains(part), "no '{part}' in:\n{said}");
    }
}

#[test]
fn an_unedited_copy_of_each_built_in_workflow_gives_the_plan_of_the_original() {
    for id in built_in().ids() {
        let original = original(&id);
        let mut copy = compiled(&copy_of(&id));
        assert_eq!(copy.id, "my-copy");
        assert_eq!(copy.title, "My copy");
        assert_eq!(copy.hooks, original.hooks, "{id}");
        copy.id.clone_from(&original.id);
        for answers in each_answer(&original) {
            let expected = planned(&original, &answers);
            assert_eq!(planned(&copy, &answers), expected, "{id} {answers:?}");
        }
        assert_eq!(copy.phases.len(), original.phases.len(), "{id}");
        for phase in &original.phases {
            let copied = copy.phases.iter().find(|p| p.id == phase.id);
            assert_eq!(copied, Some(phase), "{id}");
        }
    }
}

#[test]
fn an_unedited_copy_of_each_built_in_workflow_has_no_problem_and_only_the_hint_of_an_unproven_one()
{
    for id in built_in().ids() {
        let copy = copy_of(&id);
        assert_eq!(copy.problems(&around()), [], "{id}");
        let hints = texts(&copy.hints(&around()));
        let expected = match original(&id).not_fired {
            true => format!("its original {id} is not proven by a live test\n"),
            false => String::new(),
        };
        assert_eq!(hints, expected, "{id}");
    }
}

#[test]
fn a_copy_reads_back_as_it_was_written() {
    for id in built_in().ids() {
        let copy = copy_of(&id);
        assert_eq!(Graph::parse(&copy.written().unwrap()).unwrap(), copy);
    }
}

#[test]
fn instructions_are_added_to_the_rule_and_add_no_field_to_the_ticket() {
    let mut copy = copy_of(BUG_FIX);
    node(&mut copy, "03").instructions = "Be brief.\n**Check:** `true`\n## Steps".into();
    let answers = answers_of(BUG_FIX);
    let plan = planned(&compiled(&copy), &answers);
    let before = planned(&original(BUG_FIX), &answers);
    let (ticket, before) = (ticket(&plan, "03"), ticket(&before, "03"));
    let rule = before.rule.trim_end();
    assert!(ticket.rule.starts_with(rule), "{}", ticket.rule);
    assert_eq!((&ticket.goal, &ticket.check), (&before.goal, &before.check));
    let text = render_ticket("my-copy", "source", ticket, std::path::Path::new("r.md"));
    assert!(text.contains("\n   > Be brief.\n   > **Check:** `true`\n   > ## Steps\n3. "));
}

#[test]
fn another_teammate_gets_a_fallback_that_can_do_the_edit() {
    let mut copy = copy_of(BUG_FIX);
    node(&mut copy, "03").teammate = "rust-developer".into();
    let plan = planned(&compiled(&copy), &answers_of(BUG_FIX));
    let ticket = ticket(&plan, "03");
    assert_eq!(ticket.primary, "rust-developer");
    assert_ne!(ticket.fallback, ticket.primary);
    let around = around();
    let fallback = around.roster.get(&ticket.fallback).unwrap();
    let refusal = crate::workflows::validate::task::tool_refusal(fallback, "Edit");
    assert_eq!(refusal, None);
}

#[test]
fn a_teammate_that_cannot_do_the_edit_of_the_phase_is_a_problem_of_its_node() {
    let around = around();
    let mut reviewers = around.roster.teammates.values().filter(|t| t.offered);
    let reviewer = reviewers
        .find(|t| crate::workflows::validate::task::tool_refusal(t, "Edit").is_some())
        .unwrap();
    let mut copy = copy_of(BUG_FIX);
    node(&mut copy, "03").teammate = reviewer.name.clone();
    let problems = copy.problems(&around);
    assert_eq!(problems[0].node.as_deref(), Some("03"), "{problems:?}");
    assert_says(&problems, &[&reviewer.name, "cannot use"]);
}

#[test]
fn a_new_node_reads_the_phase_before_it_and_leaves_the_phase_numbers_as_they_are() {
    let mut copy = copy_of(BUG_FIX);
    copy.nodes.insert(
        0,
        Node {
            id: "look".into(),
            skill: "code-review".into(),
            teammate: "opus".into(),
            ..Node::default()
        },
    );
    link(&mut copy, "03", "look");
    link(&mut copy, "look", "06");
    assert_eq!(copy.hints(&around()), []);
    let plan = planned(&compiled(&copy), &answers_of(BUG_FIX));
    let new = ticket(&plan, "08");
    assert_eq!(new.blocked_by, ["03"]);
    assert_eq!(new.inputs, ["docs/bug/03-fix.md"]);
    assert_eq!(new.artifacts, ["ai_docs/plans/my-copy/look-code-review.md"]);
    let review = ticket(&plan, "06");
    assert!(review.blocked_by.contains(&"08".to_string()));
    assert!(review.inputs.contains(&new.artifacts[0]));
    assert_eq!(review.title, original(BUG_FIX).phases[5].title);
}

#[test]
fn a_new_node_that_the_final_review_does_not_wait_for_is_a_hint() {
    let mut copy = copy_of(BUG_FIX);
    copy.nodes.push(Node {
        id: "late".into(),
        skill: "document".into(),
        teammate: "opus".into(),
        ..Node::default()
    });
    link(&mut copy, "06", "late");
    assert_eq!(copy.problems(&around()), []);
    let hints = copy.hints(&around());
    let late: Vec<Problem> = hints.into_iter().filter(|h| h.node.is_some()).collect();
    assert_says(
        &late,
        &["step late: the final review 06 does not wait for it"],
    );
}

#[test]
fn a_deleted_phase_is_told_and_its_readers_read_what_it_read() {
    let mut copy = copy_of(BUG_FIX);
    delete(&mut copy, "02");
    assert_eq!(copy.problems(&around()), []);
    let said = copy.hints(&around());
    assert_says(
        &said,
        &["the phase 02 (Find the root cause) is not in this copy"],
    );
    let plan = planned(&compiled(&copy), &answers_of(BUG_FIX));
    let absent = "docs/bug/02-cause.md".to_string();
    assert!(plan.tickets.iter().all(|t| !t.inputs.contains(&absent)));
    assert_eq!(ticket(&plan, "03").inputs, ["docs/bug/01-repro.md"]);
}

#[test]
fn the_hooks_of_a_deleted_phase_are_told_by_their_ids() {
    let mut phase = original(BUG_FIX).phases.remove(0);
    let hooks = r#"{ "post_claim": [{ "id": "greet", "run": ["echo", "hello"] }] }"#;
    phase.hooks = serde_json::from_str(hooks).unwrap();
    let said = what_falls_away(&phase, &original(BUG_FIX));
    assert!(said.contains("Its hooks do not run: greet"), "{said}");
}

fn bridge(copy: &mut Graph, node: &str) {
    let ends = |copy: &Graph, is_into: bool| -> Vec<String> {
        let edges = copy.edges.iter().filter(|e| match is_into {
            true => e.to == node,
            false => e.from == node,
        });
        let other = edges.map(|e| if is_into { &e.from } else { &e.to });
        other.cloned().collect()
    };
    for from in ends(copy, true) {
        for to in ends(copy, false) {
            if !copy.edges.iter().any(|e| e.from == from && e.to == to) {
                link(copy, &from, &to);
            }
        }
    }
    delete(copy, node);
}

#[test]
fn each_phase_of_each_built_in_workflow_can_be_deleted() {
    for id in built_in().ids() {
        for phase in original(&id).phases {
            let mut copy = copy_of(&id);
            bridge(&mut copy, &phase.id);
            for problem in copy.problems(&around()) {
                let said = format!("{id} without {}: {problem}", phase.id);
                let repair = "is not in this copy: put that phase back, or delete this one too";
                assert!(problem.text.contains(repair), "{said}");
                bridge(&mut copy, &problem.node.expect(&said));
            }
            let problems = copy.problems(&around());
            assert_eq!(problems, [], "{id} without {}", phase.id);
        }
    }
}

#[test]
fn a_deleted_repair_phase_is_told_when_the_other_one_runs_only_for_some_answers() {
    let mut copy = copy_of(BUG_FIX);
    bridge(&mut copy, "03");
    let hints = copy.hints(&around());
    assert_says(&hints, &["the orchestrator asks you: 06"]);
}

#[test]
fn a_gate_a_final_review_and_a_question_that_fall_away_are_told() {
    let mut copy = copy_of(BUG_FIX);
    for id in ["04", "05", "06"] {
        delete(&mut copy, id);
    }
    link(&mut copy, "03", "07");
    let hints = copy.hints(&around());
    assert_says(
        &hints,
        &[
            "Nobody asks you its question: Approve the repair and the rollback",
            "It is the final review, so no phase judges the complete work",
        ],
    );
    let problems = copy.problems(&around());
    assert_eq!(problems, [], "{}", texts(&problems));
}

#[test]
fn a_review_with_no_phase_to_repair_its_findings_is_told() {
    let mut copy = copy_of(BUG_FIX);
    for id in ["03", "05"] {
        delete(&mut copy, id);
    }
    link(&mut copy, "02", "06");
    link(&mut copy, "02", "04");
    link(&mut copy, "04", "06");
    let hints = copy.hints(&around());
    assert_says(&hints, &["the orchestrator asks you: 06"]);
}

#[test]
fn a_report_of_a_phase_that_is_no_longer_before_its_reader_is_a_problem() {
    let mut copy = copy_of(BUG_FIX);
    copy.edges.retain(|edge| edge.to != "03");
    let problems = copy.problems(&around());
    assert_says(
        &problems,
        &["step 03: no phase before it writes 'docs/bug/01-repro.md': link the phase"],
    );
}

#[test]
fn an_original_or_a_phase_that_this_horch_does_not_have_is_a_problem() {
    let mut copy = copy_of(BUG_FIX);
    node(&mut copy, "07").phase = Some("77".into());
    assert_says(
        &copy.problems(&around()),
        &["step 07: it is the phase '77'"],
    );
    copy.fork_of = Some("wf-gone".into());
    let problems = copy.problems(&around());
    assert_says(
        &problems,
        &["a copy of 'wf-gone', which this horch does not have"],
    );
    assert!(copy.require_form().is_ok());
    assert_eq!(copy.compile(&around()), Err(problems));
}

#[test]
fn a_changed_original_is_a_hint_and_its_present_text_is_used() {
    let mut copy = copy_of(BUG_FIX);
    copy.fork_revision = Some("0".repeat(64));
    assert_says(
        &copy.hints(&around()),
        &["wf-bug-fix has changed since this copy"],
    );
    assert_eq!(compiled(&copy).phases, original(BUG_FIX).phases);
}

#[test]
fn a_phase_that_is_there_2_times_or_has_no_original_is_refused() {
    let mut copy = copy_of(BUG_FIX);
    node(&mut copy, "02").phase = Some("01".into());
    let said = copy.require_form().unwrap_err().to_string();
    assert!(
        said.contains("another step is the phase '01' too"),
        "{said}"
    );
    let mut copy = copy_of(BUG_FIX);
    copy.fork_of = None;
    let said = copy.require_form().unwrap_err().to_string();
    assert!(said.contains("the workflow has no fork_of"), "{said}");
}

#[test]
fn a_draft_with_no_skill_or_with_a_circle_has_problems_and_does_not_panic() {
    let mut copy = copy_of(BUG_FIX);
    node(&mut copy, "02").skill.clear();
    node(&mut copy, "02").skills.clear();
    assert_says(&copy.problems(&around()), &["step 02: choose a skill"]);
    let mut copy = copy_of(BUG_FIX);
    link(&mut copy, "03", "01");
    copy.problems(&around());
    copy.hints(&around());
}

#[test]
fn a_copy_with_the_longest_instructions_in_each_node_is_below_the_limit_of_a_file() {
    let mut copy = copy_of(BUG_FIX);
    for node in &mut copy.nodes {
        node.instructions = "😀".repeat(MAX_INSTRUCTIONS);
    }
    assert!(copy.require_form().is_ok());
    assert!(copy.written().unwrap().len() < MAX_FILE_BYTES);
}

fn is_before(edges: &[Edge], first: &str, then: &str) -> bool {
    let mut left = vec![then];
    let mut seen = BTreeSet::new();
    while let Some(at) = left.pop() {
        for edge in edges.iter().filter(|e| e.to == at) {
            if edge.from == first {
                return true;
            }
            if seen.insert(&edge.from) {
                left.push(&edge.from);
            }
        }
    }
    false
}

fn each_link_change(copy: &Graph) -> Vec<Graph> {
    let with = |edges: Vec<Edge>| Graph {
        edges,
        ..copy.clone()
    };
    let mut changed = Vec::new();
    for at in 0..copy.edges.len() {
        let mut edges = copy.edges.clone();
        let removed = edges.remove(at);
        changed.push(with(edges.clone()));
        let ids = || copy.nodes.iter().map(|n| n.id.clone());
        let to = removed.to.clone();
        let other_starts = ids().map(|from| Edge {
            from,
            to: to.clone(),
        });
        let from = removed.from.clone();
        let other_ends = ids().map(|to| Edge {
            from: from.clone(),
            to,
        });
        for new in other_starts.chain(other_ends) {
            if new.from != new.to && !copy.edges.contains(&new) {
                changed.push(with([edges.clone(), vec![new]].concat()));
            }
        }
    }
    changed.retain(|graph| graph.order().is_ok());
    changed
}

fn phase_name(phase: &Phase) -> String {
    format!("{} ({})", phase.id, phase.title)
}

fn assert_each_lost_wait_is_told(copy: &Graph, changed: &Graph, original: &Workflow) {
    let said = changed.hints_of_a_copy(original, &around());
    let is_told = |start: &str, name: &str| {
        let mut hints = said.iter();
        hints.any(|hint| match hint.text.split_once(start) {
            Some((_, rest)) => rest.contains(name),
            None => false,
        })
    };
    for first in &original.phases {
        let is_final = original.final_review.as_ref() == Some(&first.id);
        let has_review = first.review.is_some_and(|r| r.as_str() != "none");
        let is_review = is_final || first.review_loop.is_some();
        for then in &original.phases {
            let is_lost = |a: &Phase, b: &Phase| {
                is_before(&copy.edges, &a.id, &b.id) && !is_before(&changed.edges, &a.id, &b.id)
            };
            let context = || format!("{} {:?}\n{}", original.id, changed.edges, texts(&said));
            let guard = format!("of phase {}: ", phase_name(first));
            let is_guard = first.gate.is_some() || has_review || is_review;
            let expected = is_guard && is_lost(first, then);
            assert_eq!(
                is_told(&guard, &phase_name(then)),
                expected,
                "{}",
                context()
            );
            let judge = format!(
                "the review of phase {} no longer waits for these phases",
                phase_name(first)
            );
            let expected = is_review && is_lost(then, first);
            assert_eq!(
                is_told(&judge, &phase_name(then)),
                expected,
                "{}",
                context()
            );
        }
    }
}

#[test]
fn each_link_change_that_takes_an_approval_or_a_review_away_is_told_with_both_phases() {
    for id in built_in().ids() {
        let original = original(&id);
        let copy = copy_of(&id);
        for changed in each_link_change(&copy) {
            assert_each_lost_wait_is_told(&copy, &changed, &original);
        }
    }
}

#[test]
fn a_link_that_goes_around_an_approval_is_allowed_and_told_with_its_question() {
    let mut copy = copy_of("wf-create-app");
    copy.edges
        .retain(|e| (e.from.as_str(), e.to.as_str()) != ("03", "04"));
    link(&mut copy, "02", "04");
    assert_eq!(copy.problems(&around()), []);
    let hints = copy.hints(&around());
    let phases = original("wf-create-app").phases;
    let ask = &phases[2].gate.as_ref().unwrap().ask;
    let (gate, first, last) = (&phases[2], &phases[3], &phases[15]);
    assert_says(
        &hints,
        &[
            &format!(
                "no longer wait for the approval of phase {}: ",
                phase_name(gate)
            ),
            &phase_name(first),
            &phase_name(last),
            &format!("They can start before you answer: {ask}"),
        ],
    );
}

#[test]
fn a_copy_takes_a_choice_a_decision_and_a_team_and_keeps_its_own_phases() {
    let mut copy = copy_of("wf-new-feature");
    let everything = include_str!("../../testdata/everything.json");
    let everything = Graph::parse(everything).unwrap();
    let last = copy.nodes.last().unwrap().id.clone();
    copy.nodes.extend(everything.nodes[1..].iter().cloned());
    copy.edges.extend(everything.edges[1..].iter().cloned());
    link(&mut copy, &last, "choose");
    node(&mut copy, "01").runs_on.effort = Some("high".into());
    assert_eq!(texts(&copy.problems(&around())), "");
    let made = compiled(&copy);
    let original = original("wf-new-feature");
    assert_eq!(made.phases.len(), original.phases.len() + 4);
    for phase in original.phases.iter().filter(|p| p.id != "01") {
        assert_eq!(made.phases.iter().find(|p| p.id == phase.id), Some(phase));
    }
    let plan = planned(&made, &each_answer(&made).pop().unwrap());
    let request = std::path::Path::new("request.md");
    let first = render_ticket(&copy.id, "source", ticket(&plan, "01"), request);
    assert!(
        first.contains("\n**Runs on:** primary effort `high`\n"),
        "{first}"
    );
}

#[test]
fn a_choice_for_a_phase_that_a_map_replaces_is_a_problem() {
    let mut copy = copy_of("wf-new-feature");
    node(&mut copy, "06").runs_on.effort = Some("high".into());
    let said = texts(&copy.problems(&around()));
    assert!(
        said.contains("step 06: a map of tickets comes in the place"),
        "{said}"
    );
    assert_eq!(said.lines().count(), 1, "{said}");
}
