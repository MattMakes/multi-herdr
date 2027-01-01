#[path = "add_map_run_branch_cli.rs"]
mod add_map_run_branch_cli;
#[path = "agent_list.rs"]
mod agent_list;
#[path = "baseline_cli.rs"]
mod baseline_cli;
#[path = "briefing_commands.rs"]
mod briefing_commands;
#[path = "browser_cli.rs"]
mod browser_cli;
#[path = "browser_exclusive.rs"]
mod browser_exclusive;
#[path = "browser_mcp.rs"]
mod browser_mcp;
#[path = "builds.rs"]
mod builds;
#[path = "claim_gate_answer_cli.rs"]
mod claim_gate_answer_cli;
#[path = "compact_native_race.rs"]
mod compact_native_race;
#[path = "context_cli.rs"]
mod context_cli;
#[path = "context_policy_check.rs"]
mod context_policy_check;
#[path = "debug_cli.rs"]
mod debug_cli;
#[path = "done_exit.rs"]
mod done_exit;
#[path = "fleet_compete_briefing.rs"]
mod fleet_compete_briefing;
#[path = "hook_cli.rs"]
mod hook_cli;
#[path = "hook_ledger_cli.rs"]
mod hook_ledger_cli;
#[path = "hook_record_cli.rs"]
mod hook_record_cli;
#[path = "hook_run_exit.rs"]
mod hook_run_exit;
#[path = "hook_workflow_cli.rs"]
mod hook_workflow_cli;
#[path = "install_cli.rs"]
mod install_cli;
#[path = "hooks_cli.rs"]
mod hooks_cli;
#[path = "journal_cli.rs"]
mod journal_cli;
#[path = "ledger_cli.rs"]
mod ledger_cli;
#[path = "ledger_facts.rs"]
mod ledger_facts;
#[path = "ledger_step_back.rs"]
mod ledger_step_back;
#[path = "named_workflow_cli.rs"]
mod named_workflow_cli;
#[path = "orchestrator_steps_cli.rs"]
mod orchestrator_steps_cli;
#[path = "parallel_map_cli.rs"]
mod parallel_map_cli;
#[path = "printed_commands_cli.rs"]
mod printed_commands_cli;
#[path = "quota_override_cli.rs"]
mod quota_override_cli;
#[path = "r_cli_cmds_ledger.rs"]
mod r_cli_cmds_ledger;
#[path = "r_cli_cmds_selfupdate.rs"]
mod r_cli_cmds_selfupdate;
#[path = "review_without_step.rs"]
mod review_without_step;
#[path = "rf_autospawn_cli.rs"]
mod rf_autospawn_cli;
#[path = "rf_facts_cli.rs"]
mod rf_facts_cli;
#[path = "rf_handoff_nocommit_cli.rs"]
mod rf_handoff_nocommit_cli;
#[path = "rf_merge_cli.rs"]
mod rf_merge_cli;
#[path = "rf_messaging_cli.rs"]
mod rf_messaging_cli;
#[path = "rf_searches_cli.rs"]
mod rf_searches_cli;
#[path = "roster_resilience.rs"]
mod roster_resilience;
#[path = "rules_claim.rs"]
mod rules_claim;
#[path = "rules_cli.rs"]
mod rules_cli;
#[path = "rules_evaluate.rs"]
mod rules_evaluate;
#[path = "rules_general.rs"]
mod rules_general;
#[path = "rules_proposals.rs"]
mod rules_proposals;
#[path = "self_update_cli.rs"]
mod self_update_cli;
#[path = "shared_worktree_cli.rs"]
mod shared_worktree_cli;
#[path = "skills_cli.rs"]
mod skills_cli;
#[path = "skills_path.rs"]
mod skills_path;
#[path = "skills_read_cli.rs"]
mod skills_read_cli;
#[path = "stack_check_cli.rs"]
mod stack_check_cli;
#[path = "teammates_search_cli.rs"]
mod teammates_search_cli;
#[path = "telemetry_open_cli.rs"]
mod telemetry_open_cli;
#[path = "trf_11_add_map_cli.rs"]
mod trf_11_add_map_cli;
#[path = "trf_37_ledger_handoff_cli.rs"]
mod trf_37_ledger_handoff_cli;
#[path = "w3_ledger_cli_pins.rs"]
mod w3_ledger_cli_pins;
#[path = "w4_145_usage_pins.rs"]
mod w4_145_usage_pins;
#[path = "w4_145_worktree_list_pins.rs"]
mod w4_145_worktree_list_pins;
#[cfg(unix)]
#[path = "../../horch-core/tests/common/warm.rs"]
mod warm;
#[path = "workflow_cli.rs"]
mod workflow_cli;
#[path = "workflow_old_reports_cli.rs"]
mod workflow_old_reports_cli;

#[test]
fn every_test_file_is_built() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let all = std::fs::read_to_string(root.join("tests/all.rs")).unwrap();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut missing: Vec<String> = std::fs::read_dir(root.join("tests"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|file| file.ends_with(".rs") && file != "all.rs")
        .filter(|file| !all.contains(&format!("#[path = \"{file}\"]\nmod ")))
        .filter(|file| !manifest.contains(&format!("path = \"tests/{file}\"")))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "no test target builds these tests/*.rs files: {missing:?}"
    );
}
