#[path = "agy_model_check.rs"]
mod agy_model_check;
#[path = "base_hooks.rs"]
mod base_hooks;
#[path = "brief.rs"]
mod brief;
#[path = "broker_client.rs"]
mod broker_client;
#[path = "channel.rs"]
mod channel;
#[path = "claude_project_settings.rs"]
mod claude_project_settings;
#[path = "codex_hook_trust.rs"]
mod codex_hook_trust;
#[path = "ddd_fleet_gate1.rs"]
mod ddd_fleet_gate1;
#[path = "doctor_extras_reviewer.rs"]
mod doctor_extras_reviewer;
#[path = "done_budget.rs"]
mod done_budget;
#[path = "e2e.rs"]
mod e2e;
#[path = "fakes.rs"]
mod fakes;
#[path = "fleet18_brief_worktree.rs"]
mod fleet18_brief_worktree;
#[path = "fleet18_delivery_probe.rs"]
mod fleet18_delivery_probe;
#[path = "fleet18_observability.rs"]
mod fleet18_observability;
#[path = "fleet_start.rs"]
mod fleet_start;
#[path = "hc_controller_spawn.rs"]
mod hc_controller_spawn;
#[path = "hc_courier.rs"]
mod hc_courier;
#[path = "hc_doctor.rs"]
mod hc_doctor;
#[path = "hc_fleet_start.rs"]
mod hc_fleet_start;
#[path = "heartbeat_watch.rs"]
mod heartbeat_watch;
#[path = "i308_fleet_steward.rs"]
mod i308_fleet_steward;
#[path = "i308_triage.rs"]
mod i308_triage;
#[path = "ledger_done_reports.rs"]
mod ledger_done_reports;
#[path = "journal_launch.rs"]
mod journal_launch;
#[path = "journal_summary.rs"]
mod journal_summary;
#[path = "lifecycle.rs"]
mod lifecycle;
#[path = "support/linux_sandbox.rs"]
mod linux_sandbox;
#[path = "long_launch_command.rs"]
mod long_launch_command;
#[path = "mail.rs"]
mod mail;
#[path = "mail_courier.rs"]
mod mail_courier;
#[path = "mail_questions.rs"]
mod mail_questions;
#[path = "marketplace.rs"]
mod marketplace;
#[path = "messaging.rs"]
mod messaging;
#[path = "model_family.rs"]
mod model_family;
#[path = "orchestrator_restart.rs"]
mod orchestrator_restart;
#[path = "orchestrator_resume.rs"]
mod orchestrator_resume;
#[path = "pane_commands.rs"]
mod pane_commands;
#[path = "pane_host_contract.rs"]
mod pane_host_contract;
#[path = "project_files_other_harnesses.rs"]
mod project_files_other_harnesses;
#[path = "quota.rs"]
mod quota;
#[path = "relay_first_delivery.rs"]
mod relay_first_delivery;
#[path = "restored_pane.rs"]
mod restored_pane;
#[path = "review.rs"]
mod review;
#[path = "routing_gate.rs"]
mod routing_gate;
#[path = "routing_provenance.rs"]
mod routing_provenance;
#[path = "run_board_api.rs"]
mod run_board_api;
#[path = "run_facts_e2e.rs"]
mod run_facts_e2e;
#[path = "sandboxed_finish.rs"]
mod sandboxed_finish;
#[path = "sandboxed_pane.rs"]
mod sandboxed_pane;
#[path = "sandboxed_worktree.rs"]
mod sandboxed_worktree;
#[path = "scenario.rs"]
mod scenario;
#[path = "skill_intake_spawn.rs"]
mod skill_intake_spawn;
#[path = "skills_exposure.rs"]
mod skills_exposure;
#[path = "smoke.rs"]
mod smoke;
#[path = "startup_error.rs"]
mod startup_error;
#[path = "taskledger/mod.rs"]
mod taskledger;
#[path = "telemetry_collector.rs"]
mod telemetry_collector;
#[path = "telemetry_hc_restart.rs"]
mod telemetry_hc_restart;
#[path = "telemetry_server_smoke.rs"]
mod telemetry_server_smoke;
#[path = "telemetry_sigterm.rs"]
mod telemetry_sigterm;
#[path = "telemetry_skill_graph_prop.rs"]
mod telemetry_skill_graph_prop;
#[path = "telemetry_start_handshake.rs"]
mod telemetry_start_handshake;
#[path = "telemetry_ui_api/mod.rs"]
mod telemetry_ui_api;
#[path = "telemetry_ui_invocations.rs"]
mod telemetry_ui_invocations;
#[path = "telemetry_ui_overrides.rs"]
mod telemetry_ui_overrides;
#[path = "telemetry_ui_security.rs"]
mod telemetry_ui_security;
#[path = "telemetry_ui_start.rs"]
mod telemetry_ui_start;
#[path = "tell_grace.rs"]
mod tell_grace;
#[path = "update.rs"]
mod update;
#[path = "watchdog_liveness.rs"]
mod watchdog_liveness;
#[path = "watchdog_waits.rs"]
mod watchdog_waits;
#[path = "workflow_e2e.rs"]
mod workflow_e2e;
#[path = "worktree.rs"]
mod worktree;

fn names_in(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn files_and_folder_files(tests: &std::path::Path) -> Vec<String> {
    names_in(tests)
        .into_iter()
        .flat_map(|name| {
            let path = tests.join(&name);
            if path.is_dir() {
                let files = names_in(&path).into_iter();
                files.map(|file| format!("{name}/{file}")).collect()
            } else {
                vec![name]
            }
        })
        .collect()
}

fn folder_list_names(tests: &std::path::Path, file: &str) -> bool {
    let Some((folder, module)) = file.split_once('/') else {
        return false;
    };
    let list = std::fs::read_to_string(tests.join(folder).join("mod.rs")).unwrap_or_default();
    let line = format!("mod {};", module.trim_end_matches(".rs"));
    list.lines()
        .any(|l| l.trim_start_matches("pub(crate) ") == line)
}

#[test]
fn every_test_file_is_built() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let tests = root.join("tests");
    let all = std::fs::read_to_string(tests.join("all.rs")).unwrap();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut missing: Vec<String> = files_and_folder_files(&tests)
        .into_iter()
        .filter(|file| file.ends_with(".rs") && file != "all.rs")
        .filter(|file| !all.contains(&format!("#[path = \"{file}\"]\nmod ")))
        .filter(|file| !manifest.contains(&format!("path = \"tests/{file}\"")))
        .filter(|file| !folder_list_names(&tests, file))
        .collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "no test target builds these files of tests/: {missing:?}"
    );
}
