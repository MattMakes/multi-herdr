#[path = "architecture_doc.rs"]
mod architecture_doc;
#[path = "browser_endpoint.rs"]
mod browser_endpoint;
#[path = "browser_guard.rs"]
mod browser_guard;
#[path = "browser_supervisor.rs"]
mod browser_supervisor;
#[path = "cms_comment_sweep.rs"]
mod cms_comment_sweep;
#[path = "command_templates.rs"]
mod command_templates;
#[path = "common/mod.rs"]
mod common;
#[path = "compaction.rs"]
mod compaction;
#[path = "context_launch.rs"]
mod context_launch;
#[path = "context_prime.rs"]
mod context_prime;
#[path = "context_readers.rs"]
mod context_readers;
#[path = "context_roster.rs"]
mod context_roster;
#[path = "ddd_fleet.rs"]
mod ddd_fleet;
#[path = "event_storm.rs"]
mod event_storm;
#[path = "execution_plan.rs"]
mod execution_plan;
#[path = "execution_store.rs"]
mod execution_store;
#[path = "fleet_contracts.rs"]
mod fleet_contracts;
#[path = "godot_rust_support.rs"]
mod godot_rust_support;
#[path = "godot_wave.rs"]
mod godot_wave;
#[path = "golden_prompts.rs"]
mod golden_prompts;
#[path = "harness.rs"]
mod harness;
#[path = "harness_defaults.rs"]
mod harness_defaults;
#[path = "heartbeat_transcript.rs"]
mod heartbeat_transcript;
#[path = "hook_builtins.rs"]
mod hook_builtins;
#[path = "hooks.rs"]
mod hooks;
#[path = "i308_support/mod.rs"]
mod i308_support;
#[path = "i308_triage_apply.rs"]
mod i308_triage_apply;
#[path = "i308_triage_facts.rs"]
mod i308_triage_facts;
#[path = "i308_triage_reply.rs"]
mod i308_triage_reply;
#[path = "intake_roster.rs"]
mod intake_roster;
#[path = "ledger_contention.rs"]
mod ledger_contention;
#[path = "messaging.rs"]
mod messaging;
#[path = "nfr.rs"]
mod nfr;
#[path = "no_greedy_kills.rs"]
mod no_greedy_kills;
#[path = "parallel_map/mod.rs"]
mod parallel_map;
#[path = "pi_compact.rs"]
mod pi_compact;
#[path = "procid.rs"]
mod procid;
#[path = "quota_override.rs"]
mod quota_override;
#[path = "r_execution_service.rs"]
mod r_execution_service;
#[path = "r_execution_store.rs"]
mod r_execution_store;
#[path = "r_routing_assess.rs"]
mod r_routing_assess;
#[path = "r_routing_parsers.rs"]
mod r_routing_parsers;
#[path = "r_runtime_skills_materialize.rs"]
mod r_runtime_skills_materialize;
#[path = "r_telemetry_core_collect.rs"]
mod r_telemetry_core_collect;
#[path = "r_telemetry_core_context.rs"]
mod r_telemetry_core_context;
#[path = "r_workspace_arrange.rs"]
mod r_workspace_arrange;
#[path = "rf_facts.rs"]
mod rf_facts;
#[path = "rf_land_evidence.rs"]
mod rf_land_evidence;
#[path = "rf_run_merge.rs"]
mod rf_run_merge;
#[path = "rf_searches.rs"]
mod rf_searches;
#[path = "rf_wait_run_state.rs"]
mod rf_wait_run_state;
#[path = "routing.rs"]
mod routing;
#[path = "run_board/mod.rs"]
mod run_board;
#[path = "skill_graph/mod.rs"]
mod skill_graph;
#[path = "skills_bundle_files.rs"]
mod skills_bundle_files;
#[path = "skill_search_rank.rs"]
mod skill_search_rank;
#[path = "skills_catalog.rs"]
mod skills_catalog;
#[path = "start_together_rank.rs"]
mod start_together_rank;
#[path = "status_parked_disk.rs"]
mod status_parked_disk;
#[path = "taskledger_debug.rs"]
mod taskledger_debug;
#[path = "taskledger_queue.rs"]
mod taskledger_queue;
#[path = "taskledger_safeguard.rs"]
mod taskledger_safeguard;
#[path = "telemetry_collect.rs"]
mod telemetry_collect;
#[path = "telemetry_executions.rs"]
mod telemetry_executions;
#[path = "telemetry_idle_cost.rs"]
mod telemetry_idle_cost;
#[path = "telemetry_hooks.rs"]
mod telemetry_hooks;
#[path = "telemetry_invocations.rs"]
mod telemetry_invocations;
#[path = "telemetry_journal.rs"]
mod telemetry_journal;
#[path = "telemetry_query_agents.rs"]
mod telemetry_query_agents;
#[path = "telemetry_query_events.rs"]
mod telemetry_query_events;
#[path = "telemetry_query_invocations.rs"]
mod telemetry_query_invocations;
#[path = "telemetry_query_sessions.rs"]
mod telemetry_query_sessions;
#[path = "telemetry_readers.rs"]
mod telemetry_readers;
#[path = "telemetry_shared.rs"]
mod telemetry_shared;
#[path = "trf_02_ticket_template.rs"]
mod trf_02_ticket_template;
#[path = "trf_18_shared_diff_base.rs"]
mod trf_18_shared_diff_base;
#[path = "trf_27_domain_reviewer.rs"]
mod trf_27_domain_reviewer;
#[path = "trf_27_review_loop.rs"]
mod trf_27_review_loop;
#[path = "trf_35_park_unlanded.rs"]
mod trf_35_park_unlanded;
#[path = "trf_46_briefings.rs"]
mod trf_46_briefings;
#[path = "trf_48_ledger_guard.rs"]
mod trf_48_ledger_guard;
#[path = "vcs.rs"]
mod vcs;
#[path = "video_pipeline_wave.rs"]
mod video_pipeline_wave;
#[path = "w3_finish_steps.rs"]
mod w3_finish_steps;
#[path = "w3_taskledger_core_import.rs"]
mod w3_taskledger_core_import;
#[path = "w3_taskledger_core_runs.rs"]
mod w3_taskledger_core_runs;
#[path = "w3_taskledger_core_status.rs"]
mod w3_taskledger_core_status;
#[path = "w3_taskledger_core_tasks.rs"]
mod w3_taskledger_core_tasks;
#[path = "w3_vcs_fsx_git_env.rs"]
mod w3_vcs_fsx_git_env;
#[path = "w4_145_build_script_pins.rs"]
mod w4_145_build_script_pins;
#[path = "w5_status_words_scan.rs"]
mod w5_status_words_scan;
#[path = "common/warm.rs"]
mod warm;
#[path = "workflow_coverage.rs"]
mod workflow_coverage;
#[path = "workflow_gates.rs"]
mod workflow_gates;
#[path = "workflow_yaml.rs"]
mod workflow_yaml;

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
