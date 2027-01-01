use horch_core::execution::store::{ExecutionStore, STATE_DB};
use horch_core::messaging::mailbox::Mailbox;
use horch_core::runtime::Backend;
use horch_e2e::harness::{fixtures, Harness};
#[cfg(unix)]
use horch_e2e::{harness::DEADLINE, hc_fake::CoreDocuments};
use serde_json::Value;

fn err(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn out(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn harness(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    h.set(
        "HORCH_LEDGER_DB",
        h.root.join("ledger.sqlite3").to_string_lossy(),
    );
    h.set("HORCH_FAULT", "delivery-probe-ms:100");
    h.set("HORCH_NO_WAKE", "1")
        .set("HORCH_NO_WATCHDOG", "1")
        .set("HORCH_SPAWN_WAIT_MS", "0");
    h.set(
        "HORCH_QUOTA_FILE",
        fixtures().join("quota/all-ok.json").to_string_lossy(),
    );
    h
}

fn cwd(h: &Harness) -> String {
    h.project.to_string_lossy().into_owned()
}

fn app_actions(h: &Harness, action: &str) -> Vec<Value> {
    h.hc_calls()
        .into_iter()
        .filter(|c| c["program"].as_str() == Some("herdr-app"))
        .filter_map(|c| serde_json::from_value::<Vec<String>>(c["argv"].clone()).ok())
        .filter(|argv| argv.len() == 3 && argv[0] == "do" && argv[1] == action)
        .filter_map(|argv| serde_json::from_str(&argv[2]).ok())
        .collect()
}

fn fleet_space(h: &Harness) -> Value {
    let state = h.hc_state();
    let spaces: Vec<Value> = state["spaces"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s["name"].as_str() != Some("horch telemetry"))
        .collect();
    assert_eq!(spaces.len(), 1, "expected 1 fleet space, got: {spaces:#?}");
    spaces.into_iter().next().unwrap()
}

#[test]
fn hc_fleet_start_makes_a_space_and_records_the_backend() {
    let h = harness("hc-fleet-start");
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(&h),
    ]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(
        !err(&o).contains("resume_agents_on_restore"),
        "hc fleet must not warn about herdr's resume_agents_on_restore: {}",
        err(&o)
    );
    let herdr_mutations: Vec<Value> = h
        .calls_of("herdr")
        .into_iter()
        .filter(|c| {
            let argv: Vec<String> = serde_json::from_value(c["argv"].clone()).unwrap_or_default();
            argv.as_slice() != ["workspace", "list"]
        })
        .collect();
    assert!(
        herdr_mutations.is_empty(),
        "an hc fleet must not mutate or lay out on herdr: {herdr_mutations:?}"
    );

    let space = fleet_space(&h);
    let sp_id = space["id"].as_str().unwrap().to_string();
    assert_eq!(space["folder"].as_str(), Some(cwd(&h).as_str()));
    let root_term = space["tabs"][0]["terminals"][0]["terminal"]
        .as_str()
        .unwrap()
        .to_string();

    let records = ExecutionStore::in_db(&h.state, &h.state.join(STATE_DB), &cwd(&h))
        .read()
        .unwrap();
    let orch: Vec<_> = records.iter().filter(|r| r.is_orchestrator()).collect();
    assert_eq!(orch.len(), 1, "{records:#?}");
    assert_eq!(orch[0].backend, Backend::Hc);
    assert_eq!(orch[0].workspace_id.as_deref(), Some(sp_id.as_str()));

    let sends: Vec<Vec<String>> = h
        .hc_calls()
        .into_iter()
        .filter(|c| c["program"].as_str() == Some("hc"))
        .filter_map(|c| serde_json::from_value::<Vec<String>>(c["argv"].clone()).ok())
        .filter(|argv| {
            argv.first().map(String::as_str) == Some("send")
                && argv.iter().any(|a| a.contains("pane-launch"))
        })
        .collect();
    assert_eq!(sends.len(), 1, "{sends:?}");
    assert!(
        sends[0].iter().any(|a| a == &root_term),
        "pane-launch was not sent to root terminal {root_term}: {:?}",
        sends[0]
    );
    assert!(
        sends[0].iter().any(|a| a.contains("HORCH_BACKEND=hc")),
        "pane-launch command should carry HORCH_BACKEND=hc: {:?}",
        sends[0]
    );

    let cmdline = sends[0].last().unwrap();
    let canon_cwd = h
        .project
        .canonicalize()
        .unwrap_or_else(|_| h.project.clone());
    let mut launch = std::process::Command::new("/bin/sh");
    h.seal(&mut launch);
    launch
        .args(["-c", cmdline])
        .current_dir(&canon_cwd)
        .env_remove("HORCH_PROJECT_DIR")
        .env("HC_TERMINAL_ID", &root_term)
        .env_remove("HERDR_PANE_ID");
    let lo = launch.output().unwrap();
    assert!(lo.status.success(), "{}{}", out(&lo), err(&lo));

    let claude = h
        .calls_of("claude")
        .into_iter()
        .last()
        .expect("pane-launch ran fake-claude");
    let env_keys: Vec<String> = serde_json::from_value(claude["env_keys"].clone()).unwrap();
    assert!(
        env_keys.iter().any(|k| k == "HORCH_BACKEND"),
        "expected HORCH_BACKEND in {env_keys:?}"
    );
    assert!(
        !env_keys.iter().any(|k| k == "HERDR_PANE_ID"),
        "HERDR_PANE_ID must not be added on hc: {env_keys:?}"
    );
    let mailbox = Mailbox::under(&h.state, &sp_id);
    assert_eq!(
        mailbox.pane_for("orchestrator").as_deref(),
        Some(root_term.as_str())
    );
}

#[test]
fn hc_the_first_worker_opens_a_worker_tab_and_leaves_the_view_alone() {
    let mut h = harness("hc-spawn-right");
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(&h),
    ]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));

    let space = fleet_space(&h);
    let sp_id = space["id"].as_str().unwrap().to_string();
    let root_term = space["tabs"][0]["terminals"][0]["terminal"]
        .as_str()
        .unwrap()
        .to_string();
    let mailbox = Mailbox::under(&h.state, &sp_id);
    std::fs::create_dir_all(mailbox.dir()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    mailbox.register_role("orchestrator", &root_term).unwrap();

    h.set("HC_TERMINAL_ID", &root_term);
    let so = h.run(&["spawn", "sonnet", "--force"]);
    assert!(so.status.success(), "{}{}", out(&so), err(&so));
    let worker_term = out(&so).lines().last().unwrap().trim().to_string();
    assert_ne!(worker_term, root_term);

    let herdr_non_list: Vec<Value> = h
        .calls_of("herdr")
        .into_iter()
        .filter(|c| {
            let argv: Vec<String> = serde_json::from_value(c["argv"].clone()).unwrap_or_default();
            argv.as_slice() != ["workspace", "list"]
        })
        .collect();
    assert!(herdr_non_list.is_empty(), "{herdr_non_list:?}");
    assert!(app_actions(&h, "pane.split").is_empty());
    let tabs_made = app_actions(&h, "tab.new");
    assert_eq!(tabs_made.len(), 1, "{tabs_made:?}");
    assert_eq!(tabs_made[0]["name"].as_str(), Some("workers 1"));
    assert_eq!(tabs_made[0]["focus"].as_bool(), Some(false));
    let tabs = fleet_space(&h)["tabs"].clone();
    assert_eq!(tabs[0]["terminals"].as_array().unwrap().len(), 1);
    assert_eq!(tabs[0]["active"].as_bool(), Some(true));
    assert_eq!(
        tabs[1]["terminals"][0]["terminal"].as_str(),
        Some(worker_term.as_str())
    );

    let records = ExecutionStore::in_db(&h.state, &h.state.join(STATE_DB), &cwd(&h))
        .read()
        .unwrap();
    let worker = records
        .iter()
        .find(|r| r.role == "sonnet-1")
        .expect("worker record recorded");
    assert_eq!(worker.backend, Backend::Hc);
    assert_eq!(worker.pane_id.as_deref(), Some(worker_term.as_str()));

    let brief = mailbox.recorded_brief(worker).unwrap();
    assert_eq!(brief.backend, Backend::Hc);

    let mut wcmd = h.spawned_worker("sonnet-1");
    wcmd.env("HC_TERMINAL_ID", &worker_term)
        .env("HORCH_BACKEND", "hc")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HORCH_WORKSPACE_ID");
    let wo = wcmd.output().unwrap();
    assert!(wo.status.success(), "{}{}", out(&wo), err(&wo));
    assert_eq!(
        mailbox.pane_for("sonnet-1").as_deref(),
        Some(worker_term.as_str())
    );
    let claude = h
        .calls_of("claude")
        .into_iter()
        .last()
        .expect("worker launched fake-claude");
    let env_keys: Vec<String> = serde_json::from_value(claude["env_keys"].clone()).unwrap();
    assert!(env_keys.iter().any(|k| k == "HORCH_BACKEND"));
    assert!(!env_keys.iter().any(|k| k == "HERDR_PANE_ID"));
}

#[test]
fn hc_the_seventh_worker_opens_a_second_worker_tab() {
    let mut h = harness("hc-spawn-tab2");
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(&h),
    ]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));

    let space = fleet_space(&h);
    let sp_id = space["id"].as_str().unwrap().to_string();
    let root_term = space["tabs"][0]["terminals"][0]["terminal"]
        .as_str()
        .unwrap()
        .to_string();

    let mailbox = Mailbox::under(&h.state, &sp_id);
    std::fs::create_dir_all(mailbox.dir()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    mailbox.register_role("orchestrator", &root_term).unwrap();
    h.set("HC_TERMINAL_ID", &root_term);

    let mut spawned = Vec::new();
    for i in 1..=7 {
        let so = h.run(&["spawn", "sonnet", "--force"]);
        assert!(
            so.status.success(),
            "spawn {i} failed: {}{}",
            out(&so),
            err(&so)
        );
        let term = out(&so).lines().last().unwrap().trim().to_string();
        spawned.push(term);
    }

    let updated = fleet_space(&h);
    let tabs = updated["tabs"].as_array().unwrap();
    let shape: Vec<(&str, usize)> = tabs
        .iter()
        .map(|t| {
            let terminals = t["terminals"].as_array().unwrap();
            (t["name"].as_str().unwrap(), terminals.len())
        })
        .collect();
    assert_eq!(shape, [("1", 1), ("workers 1", 6), ("workers 2", 1)]);
    assert_eq!(
        tabs[2]["terminals"][0]["terminal"].as_str(),
        Some(spawned[6].as_str())
    );
}

#[cfg(unix)]
fn started_fleet(name: &str) -> (Harness, String) {
    let mut h = harness(name);
    let start = ["--backend", "hc", "fleet", "opus", "--no-update", "--cwd"];
    let o = h.run(&[&start[..], &[&cwd(&h)]].concat());
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let space = fleet_space(&h);
    let id = space["id"].as_str().unwrap().to_string();
    let root = &space["tabs"][0]["terminals"][0]["terminal"];
    h.set("HC_TERMINAL_ID", root.as_str().unwrap());
    (h, id)
}

#[cfg(unix)]
fn spawn_worker(h: &Harness) -> (String, String) {
    let o = h.run(&["spawn", "sonnet", "--force"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    (out(&o).lines().last().unwrap().trim().to_string(), err(&o))
}

#[cfg(unix)]
#[test]
fn hcb_15_a_worker_that_closes_its_own_pane_leaves_even_columns() {
    let (h, id) = started_fleet("grid-close-pane");
    CoreDocuments::Work.serve(&h.hc_socket(), &h.state);
    let workers: Vec<String> = (0..3).map(|_| spawn_worker(&h).0).collect();
    let layout = || out(&h.run(&["layout", "--workspace", &id]));
    let third = "column 3 row 1, 33% x 100%";
    assert!(layout().contains(third), "{}", layout());

    let closed = h
        .horch(&["close-pane", &workers[0]])
        .env("HC_TERMINAL_ID", &workers[0])
        .env("HORCH_WORKSPACE_ID", &id)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(closed.status.success(), "{}{}", out(&closed), err(&closed));

    let deadline = std::time::Instant::now() + DEADLINE;
    while layout().matches("50% x 100%").count() != 2 {
        assert!(std::time::Instant::now() < deadline, "{}", layout());
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(unix)]
#[test]
fn hcb_16_an_older_core_costs_1_line_and_not_the_spawn() {
    let (h, id) = started_fleet("grid-old-core");
    let (_, said) = spawn_worker(&h);
    let lines = said.lines().filter(|l| l.contains("could not even out"));
    assert_eq!(lines.count(), 1, "{said}");
    let tile = h.run(&["tile", "--workspace", &id]);
    assert!(tile.status.success());
    assert!(
        out(&tile).starts_with("no worker tab changed: "),
        "{}",
        out(&tile)
    );
}

#[test]
fn hc_spawn_with_the_window_closed_uses_a_labelled_run() {
    let mut h = harness("hc-spawn-closed");
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(&h),
    ]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));

    let space = fleet_space(&h);
    let sp_id = space["id"].as_str().unwrap().to_string();
    let root_term = space["tabs"][0]["terminals"][0]["terminal"]
        .as_str()
        .unwrap()
        .to_string();

    let mailbox = Mailbox::under(&h.state, &sp_id);
    std::fs::create_dir_all(mailbox.dir()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    mailbox.register_role("orchestrator", &root_term).unwrap();

    h.close_hc_window();
    h.set("HC_TERMINAL_ID", &root_term);
    let so = h.run(&["spawn", "sonnet", "--force"]);
    assert!(so.status.success(), "{}{}", out(&so), err(&so));
    let worker_term = out(&so).lines().last().unwrap().trim().to_string();

    let runs: Vec<Vec<String>> = h
        .hc_calls()
        .into_iter()
        .filter(|c| c["program"].as_str() == Some("hc"))
        .filter_map(|c| serde_json::from_value::<Vec<String>>(c["argv"].clone()).ok())
        .filter(|argv| argv.first().map(String::as_str) == Some("run"))
        .collect();
    assert_eq!(runs.len(), 1, "expected 1 labelled hc run: {runs:?}");
    let space_label = format!("herdr.space={sp_id}");
    assert!(runs[0].contains(&space_label), "{:?}", runs[0]);
    assert!(
        !runs[0].iter().any(|a| a.starts_with("herdr.tab=")),
        "{:?}",
        runs[0]
    );

    h.open_hc_window();
    let ls = h.horch(&["--backend", "hc", "sessions"]).output().unwrap();
    assert!(ls.status.success(), "{}{}", out(&ls), err(&ls));
    let state = h.hc_state();
    let found = state["terminals"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["address"].as_str() == Some(worker_term.as_str()));
    assert!(found, "worker terminal {worker_term} missing in {state:#?}");

    let layout = h.run(&["layout", "--workspace", &sp_id]);
    assert!(out(&layout).contains(&worker_term), "{}", out(&layout));
    let tabs = fleet_space(&h)["tabs"].clone();
    assert_eq!(tabs[0]["terminals"].as_array().unwrap().len(), 1);
    assert_eq!(
        tabs[1]["terminals"][0]["terminal"].as_str(),
        Some(worker_term.as_str())
    );
}

#[test]
fn hc_fleet_start_with_the_window_closed_fails_clearly() {
    let h = harness("hc-fleet-closed");
    h.close_hc_window();
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(&h),
    ]);
    assert!(!o.status.success(), "{}{}", out(&o), err(&o));
    assert!(
        err(&o).contains("the Herdr app window is not open"),
        "expected clear window-closed message, got: {}",
        err(&o)
    );
    let state = h.hc_state();
    assert!(
        state["spaces"].as_array().is_none_or(Vec::is_empty),
        "no space should exist when window is closed: {state:#?}"
    );
}

#[test]
fn hcb_12_e2e_spawn_refuses_opencode_on_hc_before_any_pane_and_channel_refuses_without_record() {
    let mut h = harness("hc-spawn-gate");
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(&h),
    ]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));

    let space = fleet_space(&h);
    let sp_id = space["id"].as_str().unwrap().to_string();
    let root_term = space["tabs"][0]["terminals"][0]["terminal"]
        .as_str()
        .unwrap()
        .to_string();
    let terms_before = h.hc_state()["terminals"].as_array().unwrap().len();

    let mailbox = Mailbox::under(&h.state, &sp_id);
    std::fs::create_dir_all(mailbox.dir()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    mailbox.register_role("orchestrator", &root_term).unwrap();

    h.set("HC_TERMINAL_ID", &root_term);
    let refused = h.run(&["spawn", "opencode-ultra", "--force"]);
    assert!(
        !refused.status.success(),
        "{}{}",
        out(&refused),
        err(&refused)
    );
    assert!(
        err(&refused).contains(
            "opencode does not report its status under hc, so horch cannot deliver to it there; run this fleet in the herdr TUI"
        ),
        "unexpected refusal message: {}",
        err(&refused)
    );
    let terms_after = h.hc_state()["terminals"].as_array().unwrap().len();
    assert_eq!(
        terms_after, terms_before,
        "no terminal may be created on a refused harness"
    );
}

#[cfg(unix)]
fn setup_fake_pi(
    h: &Harness,
    provider: &str,
    base_url: &str,
    model_id: &str,
) -> std::path::PathBuf {
    let agent_dir = h.home.join(".pi/agent");
    std::fs::create_dir_all(&agent_dir).unwrap();
    let settings = serde_json::json!({ "defaultProvider": provider, "defaultModel": model_id });
    std::fs::write(agent_dir.join("settings.json"), settings.to_string()).unwrap();
    std::fs::write(
        agent_dir.join("models.json"),
        serde_json::json!({
            "providers": {
                provider: {
                    "baseUrl": base_url,
                    "api": "openai-completions",
                    "models": [
                        { "id": model_id, "contextWindow": 65536 }
                    ]
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    let argv_log = h.root.join("pi-launch.argv");
    let script = format!(
        "#!/bin/sh\n\
         case \"$1\" in\n\
           warm) exit 0 ;;\n\
           --version) printf '1.10.0\\n'; exit 0 ;;\n\
           --list-models) printf 'provider   model\\n{provider}   {model_id}\\n'; exit 0 ;;\n\
         esac\n\
         printf '%s\\n' \"$@\" > \"{}\"\n\
         exit 0\n",
        argv_log.display()
    );
    h.write_warmed("pi", script.as_bytes());
    argv_log
}

#[cfg(unix)]
fn register_hc_orchestrator(h: &mut Harness) -> (String, String) {
    let o = h.run(&[
        "--backend",
        "hc",
        "fleet",
        "opus",
        "--no-update",
        "--cwd",
        &cwd(h),
    ]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let space = fleet_space(h);
    let sp_id = space["id"].as_str().unwrap().to_string();
    let root_term = space["tabs"][0]["terminals"][0]["terminal"]
        .as_str()
        .unwrap()
        .to_string();
    let mailbox = Mailbox::under(&h.state, &sp_id);
    std::fs::create_dir_all(mailbox.dir()).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(mailbox.dir(), std::fs::Permissions::from_mode(0o700)).unwrap();
    mailbox.register_role("orchestrator", &root_term).unwrap();
    h.set("HC_TERMINAL_ID", &root_term);
    (sp_id, root_term)
}

#[cfg(unix)]
#[test]
fn hc_spawn_pi_uses_models_json_provider_and_refuses_unknown_model() {
    let mut h = harness("hc-spawn-pi");
    let argv_log = setup_fake_pi(&h, "localbox", "http://127.0.0.1:19999/v1", "test-local-1");
    let (_sp_id, root_term) = register_hc_orchestrator(&mut h);
    let terms_before = h.hc_state()["terminals"].as_array().unwrap().len();

    let refused = h.run(&["spawn", "pi", "--model", "nosuch/missing-model"]);
    assert!(
        !refused.status.success(),
        "{}{}",
        out(&refused),
        err(&refused)
    );
    assert!(
        err(&refused).contains("nosuch/missing-model"),
        "{}",
        err(&refused)
    );
    assert!(
        err(&refused).contains("localbox/test-local-1"),
        "{}",
        err(&refused)
    );
    assert_eq!(
        h.hc_state()["terminals"].as_array().unwrap().len(),
        terms_before,
        "unknown pi model must not open a pane"
    );

    let spawned = h.run(&["spawn", "pi"]);
    let (stdout, stderr) = (out(&spawned), err(&spawned));
    assert!(spawned.status.success(), "{stdout}{stderr}");
    assert!(!stdout.to_ascii_lowercase().contains("unknown"), "{stdout}");
    assert!(!stderr.to_ascii_lowercase().contains("unknown"), "{stderr}");
    let worker_term = stdout.lines().last().unwrap().trim().to_string();
    assert_ne!(worker_term, root_term);
    assert_eq!(
        h.hc_state()["terminals"].as_array().unwrap().len(),
        terms_before + 1
    );

    let records = ExecutionStore::in_db(&h.state, &h.state.join(STATE_DB), &cwd(&h))
        .read()
        .unwrap();
    let worker = records
        .iter()
        .find(|r| r.role == "pi-1")
        .expect("pi-1 record");
    assert_eq!(worker.backend, Backend::Hc);
    assert_eq!(worker.model, "localbox/test-local-1");
    assert_eq!(worker.pane_id.as_deref(), Some(worker_term.as_str()));

    let mut wcmd = h.spawned_worker("pi-1");
    wcmd.env("HC_TERMINAL_ID", &worker_term)
        .env("HORCH_BACKEND", "hc")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HORCH_WORKSPACE_ID");
    let wo = wcmd.output().unwrap();
    assert!(wo.status.success(), "{}{}", out(&wo), err(&wo));

    let launched: Vec<String> = std::fs::read_to_string(&argv_log)
        .expect("fake pi recorded argv")
        .lines()
        .map(String::from)
        .collect();
    assert!(
        launched
            .windows(2)
            .any(|w| w == ["--model", "localbox/test-local-1"]),
        "pi did not launch with the configured local model: {launched:?}"
    );
}

#[cfg(unix)]
#[test]
fn hc_spawn_pi_with_remote_default_says_remote_and_not_unknown() {
    let mut h = harness("hc-spawn-pi-rem");
    let _argv_log = setup_fake_pi(
        &h,
        "cloudbox",
        "https://api.example.invalid/v1",
        "test-remote-1",
    );
    let (_sp_id, _root_term) = register_hc_orchestrator(&mut h);

    let spawned = h.run(&["spawn", "pi"]);
    let (stdout, stderr) = (out(&spawned), err(&spawned));
    assert!(spawned.status.success(), "{stdout}{stderr}");
    assert!(!stdout.to_ascii_lowercase().contains("unknown"), "{stdout}");
    assert!(!stderr.to_ascii_lowercase().contains("unknown"), "{stderr}");
    assert!(stderr.contains("remote"), "{stderr}");
    assert!(
        stderr.contains("can cost money outside your subscription"),
        "{stderr}"
    );
}
