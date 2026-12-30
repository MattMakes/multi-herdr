use std::collections::BTreeSet;

use super::{Problem, Spot, Subject};
use crate::roster::hooks::{merge, BuiltinHook, HookAction, HookEntry, HookEvent, HookMap};
use crate::roster::repository::FileOrigin;
use crate::roster::validation::{
    access_problems, entries, run_origin_problem, unenforced_block_problems,
};
use crate::roster::Teammate;
use crate::workflows::schema::Phase;

pub(super) fn problems(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let spot = subject.spot();
    let steps: Vec<(&str, &Phase)> = subject
        .tickets()
        .map(|(name, ticket)| (name, &ticket.phase))
        .collect();
    let everyone = workflow
        .phases
        .iter()
        .chain(steps.iter().map(|(_, phase)| *phase))
        .flat_map(|phase| teammates(subject, phase));
    let earlier: Vec<HookMap> = everyone
        .map(|t| subject.around.roster.merged_hooks(t))
        .collect();
    let mut found = level_problems(&spot, &workflow.hooks, &earlier);
    for phase in &workflow.phases {
        found.extend(phase_problems(subject, phase));
    }
    for (name, step) in steps {
        let spot = Spot {
            at: format!("step {name}"),
            ..subject.spot()
        };
        found.extend(limit_problems(subject, &spot, step, &workflow.hooks));
    }
    found
}

fn phase_problems(subject: &Subject, phase: &Phase) -> Vec<Problem> {
    let spot = subject.phase_spot(&phase.id);
    let workflow = &subject.workflow.hooks;
    let mut earlier: Vec<HookMap> = teammates(subject, phase)
        .into_iter()
        .map(|t| subject.around.roster.merged_hooks(t))
        .collect();
    earlier.push(merge(&[workflow]));
    let mut found = level_problems(&spot, &phase.hooks, &earlier);
    let repeated = entries(&phase.hooks).filter(|(event, entry)| {
        workflow
            .get(event)
            .is_some_and(|entries| entries.contains(entry))
    });
    found.extend(repeated.map(|(event, entry)| {
        let text = format!(
            "{} repeats its workflow; delete the line",
            name(event, entry)
        );
        problem(&spot, text)
    }));
    let brought = merge(&[workflow, &phase.hooks]);
    found.extend(limit_problems(subject, &spot, phase, &brought));
    found
}

fn level_problems(spot: &Spot, level: &HookMap, earlier: &[HookMap]) -> Vec<Problem> {
    let unknown_skips = entries(level)
        .filter(|(event, entry)| {
            matches!(entry.action, HookAction::Skip(_))
                && !is_built_in(&entry.id)
                && !earlier.iter().any(|hooks| has(hooks, *event, &entry.id))
        })
        .map(|(event, entry)| {
            format!(
                "{} has skip, but it is not a built-in hook and no earlier level has it in this \
                 event",
                name(event, entry)
            )
        });
    run_origin_problem(level, FileOrigin::Builtin)
        .into_iter()
        .chain(unknown_skips)
        .map(|text| problem(spot, text))
        .collect()
}

fn limit_problems(subject: &Subject, spot: &Spot, phase: &Phase, hooks: &HookMap) -> Vec<Problem> {
    teammates(subject, phase)
        .into_iter()
        .flat_map(|t| {
            [
                access_problems(t, hooks),
                unenforced_block_problems(t, hooks),
                uninstalled_turn_end_problems(subject, t, hooks),
            ]
            .concat()
        })
        .map(|text| problem(spot, text))
        .collect()
}

fn uninstalled_turn_end_problems(subject: &Subject, t: &Teammate, hooks: &HookMap) -> Vec<String> {
    let event = HookEvent::TurnEnd;
    let installed = subject.around.roster.merged_hooks(t);
    if installed.contains_key(&event) {
        return Vec::new();
    }
    let brought = hooks.get(&event).into_iter().flatten();
    brought
        .map(|entry| {
            format!(
                "{}: {} runs only in a pane whose teammate has a turn_end hook too; \
                 name it in the teammate file",
                t.name,
                name(event, entry)
            )
        })
        .collect()
}

fn teammates<'a>(subject: &Subject<'a>, phase: &Phase) -> Vec<&'a Teammate> {
    let team = phase.fan_out.iter().flat_map(|fan_out| &fan_out.team);
    let names: BTreeSet<&String> = [&phase.teammate.primary, &phase.teammate.fallback]
        .into_iter()
        .chain(team)
        .collect();
    let roster = subject.around.roster;
    names.into_iter().filter_map(|n| roster.get(n)).collect()
}

fn is_built_in(id: &str) -> bool {
    BuiltinHook::ALL.iter().any(|hook| hook.id() == id)
}

fn has(hooks: &HookMap, event: HookEvent, id: &str) -> bool {
    hooks
        .get(&event)
        .is_some_and(|entries| entries.iter().any(|entry| entry.id == id))
}

fn name(event: HookEvent, entry: &HookEntry) -> String {
    format!("{} '{}'", event.as_str(), entry.id)
}

fn problem(spot: &Spot, text: String) -> Problem {
    spot.problem("V20", "hooks", text)
}

#[cfg(test)]
mod tests {
    use crate::roster::Roster;
    use crate::workflows::catalog::FINAL_FILE;
    use crate::workflows::testkit::{computer, example_catalog, roster, skills, EXAMPLE};
    use crate::workflows::validate::tests::{assert_found, planted, planted_in, problems_of};
    use crate::workflows::validate::{check, Problem, Surroundings};

    const NO_HOOKS: &str = "hooks: {}";
    const PHASE_02: &str = "  - id: \"02\"\n";
    const PRIMARY_02: &str = "primary: spec-writer";
    const LANDED: &str = "{pre_finish: [{use: keep-landed-work}]}";
    const RUN: &str = "{pre_finish: [{id: mine, run: [make, hooks]}]}";

    fn at_the_workflow(hooks: &str) -> Vec<Problem> {
        planted(&[(NO_HOOKS, &format!("hooks: {hooks}"))])
    }

    fn at_phase_02(workflow: &str, hooks: &str, teammate: &str) -> Vec<Problem> {
        planted(&[
            (NO_HOOKS, &format!("hooks: {workflow}")),
            (PHASE_02, &format!("{PHASE_02}    hooks: {hooks}\n")),
            (PRIMARY_02, &format!("primary: {teammate}")),
        ])
    }

    #[test]
    fn the_2_hooks_of_every_workflow_have_no_problem_though_the_base_has_them_too() {
        let both = "{pre_finish: [{use: keep-landed-work}], post_check: [{use: check-ran-tests}]}";
        assert_eq!(at_the_workflow(both), []);
    }

    #[test]
    fn a_skip_needs_a_built_in_id_or_an_id_of_an_earlier_level() {
        let skip = |id: &str| format!("{{pre_finish: [{{id: {id}, skip: not here}}]}}");
        let says = "'mine' has skip, but";
        assert_found(&at_the_workflow(&skip("mine")), "V20", "hooks", says);
        let alone = at_phase_02("{}", &skip("mine"), "spec-writer");
        assert_found(&alone, "V20", "phase 02 hooks", says);
        assert_eq!(at_phase_02(RUN, &skip("mine"), "spec-writer"), []);
        assert_eq!(at_the_workflow(&skip("turn-gate")), []);
    }

    #[test]
    fn a_phase_that_repeats_its_workflow_is_refused_and_one_that_changes_it_is_not() {
        let repeated = at_phase_02(LANDED, LANDED, "spec-writer");
        assert_found(&repeated, "V20", "phase 02 hooks", "repeats its workflow");
        let warns = "{pre_finish: [{use: keep-landed-work, on_fail: warn}]}";
        assert_eq!(at_phase_02(LANDED, warns, "spec-writer"), []);
    }

    #[test]
    fn a_run_hook_is_refused_for_a_teammate_with_a_sandbox_or_with_report_access() {
        for (teammate, limit) in [
            ("app-release-preparer", "a sandbox"),
            ("intake-analyst", "a sandbox"),
        ] {
            for (workflow, phase) in [(RUN, "{}"), ("{}", RUN)] {
                let problems = at_phase_02(workflow, phase, teammate);
                let says = format!("{teammate}: hooks pre_finish 'mine' has run, which starts outside the limits of {limit}");
                assert_found(&problems, "V20", "phase 02 hooks", &says);
            }
        }
        assert_eq!(at_the_workflow(RUN), []);
    }

    #[test]
    fn a_blocking_native_run_hook_is_refused_for_a_harness_without_native_hooks() {
        let blocks = "{pre_tool: [{id: guard, run: [guard], on_fail: block}]}";
        let problems = at_phase_02("{}", blocks, "opencode-lightning");
        let says = "opencode has no native hooks";
        assert_found(&problems, "V20", "phase 02 hooks", says);
        assert_eq!(at_phase_02("{}", blocks, "spec-writer"), []);
    }

    const GATED: &str = "{turn_end: [{use: turn-gate}]}";

    #[test]
    fn a_turn_end_hook_is_refused_when_a_teammate_of_the_phase_has_none() {
        let says = "spec-writer: turn_end 'turn-gate' runs only in a pane whose teammate has a turn_end hook too";
        for (workflow, phase) in [(GATED, "{}"), ("{}", GATED)] {
            let problems = at_phase_02(workflow, phase, "spec-writer");
            assert_found(&problems, "V20", "phase 02 hooks", says);
        }
        let skipped = "{turn_end: [{use: turn-gate, skip: not here}]}";
        assert_eq!(at_phase_02("{}", skipped, "spec-writer"), []);
    }

    #[test]
    fn a_turn_end_hook_is_valid_when_each_teammate_has_one() {
        let mut gated = roster().clone();
        for teammate in gated.teammates.values_mut() {
            teammate.hooks = horch_marketplace::yaml::from_str(GATED).unwrap();
        }
        assert_ne!(gated_workflow_with(roster()), []);
        assert_eq!(gated_workflow_with(&gated), []);
    }

    fn gated_workflow_with(roster: &Roster) -> Vec<Problem> {
        let catalog = example_catalog(|path, text| {
            if path.ends_with("workflow.yaml") {
                text.replace(NO_HOOKS, &format!("hooks: {GATED}"))
            } else {
                text.to_string()
            }
        });
        let around = Surroundings {
            roster,
            skills: skills(),
            computer: computer(),
        };
        check(&catalog, EXAMPLE, &around)
    }

    #[test]
    fn a_relative_path_in_run_is_refused_because_a_workflow_has_no_folder() {
        let relative = "{pre_finish: [{id: mine, run: [./mine.sh]}]}";
        let says = "'mine' has a relative path in run";
        assert_found(&at_the_workflow(relative), "V20", "hooks", says);
        let phase = at_phase_02("{}", relative, "spec-writer");
        assert_found(&phase, "V20", "phase 02 hooks", says);
    }

    #[test]
    fn an_event_that_does_not_exist_is_refused_at_both_levels() {
        let refused = "{session_start: [{use: turn-gate}]}";
        for problems in [
            at_the_workflow(refused),
            at_phase_02("{}", refused, "spec-writer"),
        ] {
            assert_found(&problems, "V1", "", "session_start");
        }
    }

    #[test]
    fn the_key_hooks_is_refused_in_the_final_steps() {
        assert_eq!(problems_of(|_, text| text.to_string()), []);
        let planted = planted_in(FINAL_FILE, &[("goal:", "hooks: {}\n  goal:")]);
        assert_found(&planted, "V1", "", "unknown field `hooks`");
    }
}
