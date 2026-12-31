use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use horch_core::runtime::{Backend, MapEnv, RuntimeContext};
use horch_core::workspace::model::Direction;
use horch_core::workspace::{arrange, PaneHost};
use horch_e2e::harness::{Harness, DEADLINE};
#[cfg(unix)]
use horch_e2e::hc_fake::{save_in, CoreDocuments};
#[cfg(unix)]
use serde_json::{json, Value};

#[cfg(unix)]
fn install_sealed_wrapper(h: &Harness, name: &str, scenario: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let target = std::fs::read_link(h.bin.join(name))
        .unwrap_or_else(|_| h.bin.join(name))
        .canonicalize()
        .expect("canonicalizing fake binary");
    let wrapper_dir = h.root.join("wrapped-bin");
    std::fs::create_dir_all(&wrapper_dir).unwrap();
    let wrapper = wrapper_dir.join(name);
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = \"__warm__\" ]; then exit 0; fi\n\
         export HOME='{home}'\n\
         export PATH='{bin}:/usr/bin:/bin'\n\
         export HORCH_STATE_DIR='{state}'\n\
         export HORCH_FAKE_LOG='{log}'\n\
         export HORCH_FAKE_SCENARIO='{scenario}'\n\
         export HERDR_APP_HOME='{app_home}'\n\
         export HC_TERMINAL_SOCKET='{hc_sock}'\n\
         exec '{target}' \"$@\"\n",
        home = h.home.display(),
        bin = h.bin.display(),
        state = h.state.display(),
        log = h.log.display(),
        scenario = scenario,
        app_home = h.home.join(".config/herdr-app").display(),
        hc_sock = h.hc_socket().display(),
        target = target.display(),
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let warmed = horch_e2e::harness::warm(Command::new(&wrapper).arg("__warm__"))
        .expect("warming sealed wrapper");
    assert!(warmed.status.success());
    wrapper
}

fn wait_for_screen(host: &PaneHost, pane: &str, what: &str, seen: impl Fn(&str) -> bool) {
    let deadline = Instant::now() + DEADLINE;
    loop {
        let text = host.pane_read(pane, "visible").unwrap_or_default();
        if seen(&text) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "did not observe {what:?} in pane {pane}; last visible screen:\n{text}"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn wait_for_visible(host: &PaneHost, pane: &str, needle: &str) {
    wait_for_screen(host, pane, needle, |text| text.contains(needle));
}

fn run_scenarios_in_workspace(host: &PaneHost, workspace_id: &str, root_pane: &str) {
    assert!(host.server_reachable(), "host should be reachable");

    let root_info = host.pane_get(root_pane).expect("pane_get root");
    assert_eq!(root_info.pane_id, root_pane);
    assert_eq!(root_info.workspace_id.as_deref(), Some(workspace_id));

    let right_pane = host
        .pane_split(root_pane, Direction::Right)
        .expect("pane_split right");
    let down_pane = host
        .pane_split(&right_pane, Direction::Down)
        .expect("pane_split down");
    let listed = host.pane_list(workspace_id).expect("pane_list");
    assert_eq!(listed.len(), 3, "expected 3 panes, got: {listed:#?}");
    for expected in [root_pane, right_pane.as_str(), down_pane.as_str()] {
        let found = listed
            .iter()
            .find(|p| p.pane_id == expected)
            .unwrap_or_else(|| panic!("missing pane {expected} in {listed:#?}"));
        assert_eq!(found.workspace_id.as_deref(), Some(workspace_id));
    }

    host.pane_run(&right_pane, "echo CONTRACT_RUN_$((40+2))")
        .expect("pane_run");
    wait_for_visible(host, &right_pane, "CONTRACT_RUN_42");

    let timing = horch_core::messaging::delivery::Timing {
        tail_timeout: Duration::from_millis(250),
        poll_start: Duration::from_millis(20),
        poll_max: Duration::from_millis(50),
        settle_short: Duration::from_millis(50),
        settle_long: Duration::from_millis(50),
        second_enter: Duration::from_millis(50),
    };
    horch_core::messaging::delivery::send_line_with(
        host,
        &down_pane,
        "echo CONTRACT_PROMPT_$((90+9))",
        &timing,
    )
    .expect("send_line_with prompt");
    wait_for_visible(host, &down_pane, "CONTRACT_PROMPT_99");
    host.pane_send_keys(&down_pane, "enter")
        .expect("pane_send_keys enter");

    host.pane_close(&down_pane).expect("pane_close");
    assert!(
        host.pane_get(&down_pane).is_err(),
        "pane_get on closed pane {down_pane} must fail"
    );
    assert!(
        host.server_reachable(),
        "server_reachable must stay true after closing one pane"
    );

    host.workspace_close(workspace_id).expect("workspace_close");
    let workspaces = host.workspace_list().expect("workspace_list");
    assert!(
        !workspaces.iter().any(|w| w.workspace_id == workspace_id),
        "closed workspace {workspace_id} still in {workspaces:#?}"
    );
}

fn run_full_contract(host: &PaneHost, cwd: &Path) {
    let cwd_str = cwd.to_string_lossy();
    let ws = host
        .workspace_create("contract-ws", Some(&cwd_str), false)
        .expect("workspace_create");
    run_scenarios_in_workspace(host, &ws.workspace_id, &ws.root_pane_id);
}

fn viewed_tab(host: &PaneHost, workspace_id: &str) -> Option<String> {
    let listed = host.workspace_list().expect("workspace_list");
    let workspace = listed.into_iter().find(|w| w.workspace_id == workspace_id);
    workspace.expect("the workspace is listed").active_tab_id
}

fn tab_labels(host: &PaneHost, workspace_id: &str) -> Vec<String> {
    let tabs = host.tab_list(workspace_id).expect("tab_list");
    tabs.into_iter().filter_map(|t| t.label).collect()
}

fn run_worker_tab_scenario(ctx: &RuntimeContext, host: &PaneHost, cwd: &Path) {
    let ws = host
        .workspace_create("contract-tabs", Some(&cwd.to_string_lossy()), false)
        .expect("workspace_create");
    let id = ws.workspace_id.as_str();
    let viewed = viewed_tab(host, id);
    assert!(viewed.is_some());

    let workers: Vec<String> = (0..7)
        .map(|_| arrange::open_worker_pane(ctx, host, id, cwd).expect("open_worker_pane"))
        .collect();

    assert_eq!(tab_labels(host, id), ["1", "workers 1", "workers 2"]);
    let tab_of = |pane: &str| host.pane_get(pane).expect("pane_get").tab_id;
    let first = tab_of(&workers[0]);
    assert!(workers[..6].iter().all(|w| tab_of(w) == first));
    let root = tab_of(&ws.root_pane_id);
    assert!(workers.iter().all(|w| tab_of(w) != root));
    assert_eq!(viewed_tab(host, id), viewed, "a new worker moved the view");

    host.pane_close(&workers[6]).expect("pane_close");
    assert_eq!(
        tab_labels(host, id),
        ["1", "workers 1"],
        "an emptied worker tab stays"
    );
    assert_eq!(
        viewed_tab(host, id),
        viewed,
        "a closed worker moved the view"
    );
    host.workspace_close(id).expect("workspace_close");
}

fn run_focus_scenario(host: &PaneHost, cwd: &Path) {
    let cwd_str = cwd.to_string_lossy();
    let ws = host
        .workspace_create("contract-focus", Some(&cwd_str), false)
        .expect("workspace_create");
    let pane = host
        .pane_split(&ws.root_pane_id, Direction::Right)
        .expect("pane_split right");
    host.agent_focus(&pane).expect("agent_focus");
    host.pane_close(&pane).expect("pane_close");
    assert!(
        host.agent_focus(&pane).is_err(),
        "agent_focus on closed pane {pane} must fail"
    );
    host.workspace_close(&ws.workspace_id)
        .expect("workspace_close");
}

#[cfg(unix)]
#[test]
fn hcb_14_contract_on_herdr() {
    let h = Harness::new("hcb14-herdr");
    let herdr_bin = install_sealed_wrapper(&h, "herdr", "exec,shell");
    let env = MapEnv::new(&h.project)
        .with("HOME", &h.home.to_string_lossy())
        .with("HORCH_STATE_DIR", &h.state.to_string_lossy())
        .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy());
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let host = PaneHost::for_backend(&ctx, Backend::Herdr).with_timeout(DEADLINE);
    run_full_contract(&host, &h.project);
    run_focus_scenario(&host, &h.project);
    run_worker_tab_scenario(&ctx, &host, &h.project);
}

#[cfg(unix)]
#[test]
fn hcb_14_contract_on_hc() {
    let h = Harness::new("hcb14-hc");
    let hc_bin = install_sealed_wrapper(&h, "hc", "exec,shell");
    let app_bin = install_sealed_wrapper(&h, "herdr-app", "exec,shell");
    let env = MapEnv::new(&h.project)
        .with("HOME", &h.home.to_string_lossy())
        .with("HORCH_STATE_DIR", &h.state.to_string_lossy())
        .with("HORCH_BACKEND", "hc")
        .with("HORCH_HC_BIN", &hc_bin.to_string_lossy())
        .with("HORCH_HERDR_APP_BIN", &app_bin.to_string_lossy())
        .with("HC_TERMINAL_SOCKET", &h.hc_socket().to_string_lossy())
        .with(
            "HERDR_APP_HOME",
            &h.home.join(".config/herdr-app").to_string_lossy(),
        );
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let host = PaneHost::for_backend(&ctx, Backend::Hc).with_timeout(DEADLINE);
    run_full_contract(&host, &h.project);
    run_focus_scenario(&host, &h.project);
    run_worker_tab_scenario(&ctx, &host, &h.project);
}

#[cfg(unix)]
struct AppFleet {
    h: Harness,
    ctx: RuntimeContext,
    host: PaneHost,
    space: String,
    root: String,
}

#[cfg(unix)]
impl AppFleet {
    fn start(name: &str, documents: Option<CoreDocuments>) -> Self {
        let h = Harness::new(name);
        if let Some(documents) = documents {
            documents.serve(&h.hc_socket(), &h.state);
        }
        let hc_bin = install_sealed_wrapper(&h, "hc", "");
        let app_bin = install_sealed_wrapper(&h, "herdr-app", "");
        let env = MapEnv::new(&h.project)
            .with("HOME", &h.home.to_string_lossy())
            .with("HORCH_STATE_DIR", &h.state.to_string_lossy())
            .with("HORCH_BACKEND", "hc")
            .with("HORCH_HC_BIN", &hc_bin.to_string_lossy())
            .with("HORCH_HERDR_APP_BIN", &app_bin.to_string_lossy())
            .with("HC_TERMINAL_SOCKET", &h.hc_socket().to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let host = PaneHost::for_backend(&ctx, Backend::Hc).with_timeout(DEADLINE);
        let ws = host
            .workspace_create("grid", Some(&h.project.to_string_lossy()), true)
            .expect("workspace_create");
        Self {
            h,
            ctx,
            host,
            space: ws.workspace_id,
            root: ws.root_pane_id,
        }
    }

    fn spawn(&self) -> String {
        arrange::open_worker_pane(&self.ctx, &self.host, &self.space, &self.h.project)
            .expect("open_worker_pane")
    }

    fn close(&self, worker: &str) -> String {
        self.host.pane_close(worker).expect("pane_close");
        self.tile()
    }

    fn tile(&self) -> String {
        arrange::run(&self.ctx, &self.host, &self.space, None, false).expect("tile")
    }

    fn worker_tabs(&self) -> Vec<Value> {
        let state = self.h.hc_state();
        let tabs = state["spaces"][0]["tabs"].as_array().unwrap().iter();
        tabs.filter(|t| t["name"].as_str().unwrap().starts_with("workers "))
            .cloned()
            .collect()
    }

    fn columns(&self, tab: usize) -> Vec<Vec<String>> {
        let terminal = |b: &Value| b["content"]["terminal"].as_str().unwrap().to_string();
        let root = self.worker_tabs()[tab]["root"].clone();
        let columns = root["children"].as_array().unwrap().iter();
        columns
            .map(|c| match c["children"].as_array() {
                Some(stacked) => stacked.iter().map(terminal).collect(),
                None => vec![terminal(c)],
            })
            .collect()
    }

    fn panes_per_column(&self, tab: usize) -> Vec<usize> {
        self.columns(tab).iter().map(Vec::len).collect()
    }

    fn widths(&self, tab: usize) -> Vec<f64> {
        let root = self.worker_tabs()[tab]["root"].clone();
        let columns = root["children"].as_array().unwrap().iter();
        let weights: Vec<f64> = columns
            .map(|c| c["size"]["weight"].as_f64().unwrap_or(1.0))
            .collect();
        let total: f64 = weights.iter().sum();
        weights.iter().map(|w| w / total).collect()
    }

    fn assert_even(&self, tab: usize, per_column: &[usize], when: &str) {
        assert_eq!(self.panes_per_column(tab), per_column, "{when}");
        let even = 1.0 / per_column.len() as f64;
        let widths = self.widths(tab);
        assert!(
            widths.iter().all(|w| (w - even).abs() < 1e-9),
            "{when}: {widths:?}"
        );
    }

    fn document_writes(&self) -> Vec<Value> {
        let state = self.h.hc_state();
        state["doc_sets"].as_array().cloned().unwrap_or_default()
    }

    fn assert_the_app_was_left_alone(&self) {
        let state = self.h.hc_state();
        assert!(state["violations"].is_null(), "{}", state["violations"]);
        let home = &state["spaces"][0]["tabs"][0];
        assert_eq!(home["active"], true, "the operator's tab is not shown");
        assert_eq!(home["terminals"][0]["terminal"], self.root.as_str());
    }

    fn edit_state(&self, edit: impl FnOnce(&mut Value)) {
        let mut state = self.h.hc_state();
        edit(&mut state);
        save_in(&self.h.state, &state);
    }
}

#[cfg(unix)]
#[test]
fn hcb_15_a_worker_tab_grows_to_3_even_columns_of_2() {
    let fleet = AppFleet::start("grid-grow", Some(CoreDocuments::Work));
    let shapes: [&[usize]; 6] = [
        &[1],
        &[1, 1],
        &[1, 1, 1],
        &[2, 1, 1],
        &[2, 2, 1],
        &[2, 2, 2],
    ];
    for per_column in shapes {
        fleet.spawn();
        fleet.assert_even(0, per_column, "growth");
    }
    assert_eq!(fleet.document_writes().len(), 1, "only column 3 is uneven");
    fleet.spawn();
    fleet.assert_even(0, &[2, 2, 2], "the seventh worker");
    fleet.assert_even(1, &[1], "the seventh worker");
    fleet.assert_the_app_was_left_alone();
}

#[cfg(unix)]
#[test]
fn hcb_15_each_closed_position_is_filled_again_in_its_own_column() {
    let fleet = AppFleet::start("grid-close", Some(CoreDocuments::Work));
    for _ in 0..6 {
        fleet.spawn();
    }
    let writes = fleet.document_writes().len();
    for (column, row) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)] {
        let when = format!("column {column} row {row}");
        let closed = fleet.columns(0)[column][row].clone();
        fleet.close(&closed);
        let mut left = [2, 2, 2];
        left[column] = 1;
        fleet.assert_even(0, &left, &when);
        let added = fleet.spawn();
        fleet.assert_even(0, &[2, 2, 2], &when);
        assert!(fleet.columns(0)[column].contains(&added), "{when}");
    }
    assert_eq!(
        fleet.document_writes().len(),
        writes,
        "even columns need no write"
    );
    fleet.assert_the_app_was_left_alone();
}

#[cfg(unix)]
#[test]
fn hcb_15_a_closed_column_is_built_again_from_a_full_one() {
    let fleet = AppFleet::start("grid-column", Some(CoreDocuments::Work));
    for _ in 0..6 {
        fleet.spawn();
    }
    let first = fleet.columns(0)[0].clone();
    fleet.close(&first[0]);
    fleet.close(&first[1]);
    fleet.assert_even(0, &[2, 1, 1], "an emptied column");
    let left = fleet.columns(0).concat();
    fleet.close(&left[0]);
    fleet.close(&left[1]);
    fleet.assert_even(0, &[1, 1], "2 workers left");
    fleet.assert_the_app_was_left_alone();
}

#[cfg(unix)]
#[test]
fn hcb_16_a_repair_leaves_every_other_tab_byte_identical() {
    let fleet = AppFleet::start("grid-others", Some(CoreDocuments::Work));
    fleet
        .host
        .pane_split(&fleet.root, Direction::Right)
        .unwrap();
    fleet.edit_state(|state| {
        let columns = &mut state["spaces"][0]["tabs"][0]["root"]["children"];
        columns[0]["size"] = json!({"weight": 122.416_294_033_786_58, "note": "kept"});
        columns[1]["size"] = json!({"weight": 31.245_270_191_439_438});
    });
    for _ in 0..3 {
        fleet.spawn();
    }
    let writes = fleet.document_writes();
    assert_eq!(writes.len(), 1);
    let others = |document: &Value| {
        let mut document = document.clone();
        let tabs = document["spaces"][0]["tabs"].as_array_mut().unwrap();
        tabs.retain(|t| t["name"] != "workers 1");
        document.to_string()
    };
    assert_eq!(others(&writes[0]["after"]), others(&writes[0]["before"]));
}

#[cfg(unix)]
#[test]
fn hcb_16_a_tab_with_a_pane_of_the_operator_is_not_repaired() {
    let fleet = AppFleet::start("grid-foreign", Some(CoreDocuments::Work));
    let first = fleet.spawn();
    fleet.host.pane_split(&first, Direction::Right).unwrap();
    fleet.spawn();
    let said = fleet.tile();
    assert!(
        said.contains("holds a pane that horch did not open"),
        "{said}"
    );
    assert!(fleet.document_writes().is_empty());
}

#[cfg(unix)]
#[test]
fn hcb_16_an_unknown_pane_type_stops_the_repair_and_not_the_spawn() {
    let fleet = AppFleet::start("grid-unknown", Some(CoreDocuments::HoldAnUnknownPaneType));
    for _ in 0..6 {
        fleet.spawn();
    }
    assert_eq!(fleet.panes_per_column(0), [2, 2, 2]);
    assert!(fleet.document_writes().is_empty());
}

#[cfg(unix)]
#[test]
fn hcb_16_a_conflict_is_read_and_planned_again() {
    let fleet = AppFleet::start("grid-race", Some(CoreDocuments::ConflictFirst(9)));
    for _ in 0..3 {
        fleet.spawn();
    }
    fleet.assert_even(0, &[1, 1, 1], "after 9 conflicts");
}

#[cfg(unix)]
#[test]
fn hcb_16_after_10_conflicts_the_uneven_grid_stays() {
    let fleet = AppFleet::start("grid-busy", Some(CoreDocuments::ConflictFirst(usize::MAX)));
    for _ in 0..3 {
        fleet.spawn();
    }
    assert_eq!(fleet.panes_per_column(0), [1, 1, 1]);
    assert!(fleet.document_writes().is_empty());
}

#[cfg(unix)]
#[test]
fn hcb_16_a_core_without_documents_still_gets_worker_tabs() {
    let fleet = AppFleet::start("grid-old", None);
    for _ in 0..7 {
        fleet.spawn();
    }
    assert_eq!(fleet.panes_per_column(0), [2, 2, 2]);
    assert_eq!(fleet.panes_per_column(1), [1]);
    fleet.assert_the_app_was_left_alone();
}

#[cfg(unix)]
fn find_real_hc() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join("hc");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn operator_core_status(real_hc: &Path) -> Option<String> {
    let out = Command::new(real_hc)
        .args(["server", "status"])
        .env_remove("HC_TERMINAL_ID")
        .env_remove("HC_TERMINAL_SOCKET")
        .env_remove("HC_SCOPE")
        .env_remove("HC_SESSION")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(unix)]
fn core_pid_from_status(line: &str) -> Option<u32> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
        if let Some(pid) = v["pid"].as_u64().and_then(|n| u32::try_from(n).ok()) {
            return Some(pid);
        }
    }
    let (_, after) = line.split_once("pid ")?;
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

#[cfg(unix)]
fn find_socket_under(root: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_socket_under(&path) {
                return Some(found);
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("sock") {
            return Some(path);
        }
    }
    None
}

#[cfg(unix)]
struct IsolatedCoreGuard {
    wrapper_hc: PathBuf,
    scratch: PathBuf,
    operator_pid: Option<u32>,
}

#[cfg(unix)]
impl Drop for IsolatedCoreGuard {
    fn drop(&mut self) {
        if let Ok(out) = Command::new(&self.wrapper_hc)
            .args(["server", "status"])
            .output()
        {
            let status = String::from_utf8_lossy(&out.stdout);
            let isolated_pid = core_pid_from_status(&status);
            if out.status.success() && isolated_pid.is_some() && isolated_pid != self.operator_pid {
                let _ = Command::new(&self.wrapper_hc)
                    .args(["server", "stop"])
                    .output();
            }
        }
        let _ = std::fs::remove_dir_all(&self.scratch);
    }
}

#[cfg(unix)]
fn write_warm_herdr_app_stub(bin_dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let wrapper_app = bin_dir.join("herdr-app");
    std::fs::write(
        &wrapper_app,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'herdr-app 0.1.16'; exit 0; fi\n\
         echo 'herdr-app: no window in contract test' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&wrapper_app, std::fs::Permissions::from_mode(0o755)).unwrap();
    let warmed_app = horch_e2e::harness::warm(Command::new(&wrapper_app).arg("--version"))
        .expect("warming the herdr-app stub");
    assert!(warmed_app.status.success());
    wrapper_app
}

#[cfg(unix)]
fn seed_root_terminal(wrapper_hc: &Path, work_dir: &Path, ws_id: &str, tb_id: &str) -> String {
    let seeded = Command::new(wrapper_hc)
        .args([
            "run",
            "--bg",
            "--json",
            "--keep",
            "--no-parent",
            "--cwd",
            &work_dir.to_string_lossy(),
            "--label",
            &format!("herdr.space={ws_id}"),
            "--label",
            &format!("herdr.tab={tb_id}"),
        ])
        .output()
        .expect("seeding root terminal on isolated core");
    assert!(
        seeded.status.success(),
        "{}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    let seeded_json: serde_json::Value = serde_json::from_slice(&seeded.stdout).unwrap();
    seeded_json["address"].as_str().unwrap().to_string()
}

#[cfg(unix)]
#[test]
#[ignore = "opt-in real herdr-core check; run with HORCH_LIVE_HC=1"]
fn hcb_14_contract_on_a_real_hc_core() {
    use std::os::unix::fs::PermissionsExt;

    if std::env::var_os("HORCH_LIVE_HC").is_none_or(|v| v != "1") {
        eprintln!("skipped: set HORCH_LIVE_HC=1 to run against a real isolated hc core");
        return;
    }
    let real_hc = find_real_hc().expect("HORCH_LIVE_HC=1 set, but `hc` was not found on PATH");
    let before_operator = operator_core_status(&real_hc);
    let operator_pid = before_operator.as_deref().and_then(core_pid_from_status);

    let pid = std::process::id();
    let scratch = PathBuf::from(format!("/tmp/hc-c-{pid}"));
    let _ = std::fs::remove_dir_all(&scratch);
    let state_home = scratch.join("s");
    let config_home = scratch.join("c");
    let data_home = scratch.join("d");
    let bin_dir = scratch.join("b");
    let work_dir = scratch.join("w");
    for d in [&state_home, &config_home, &data_home, &bin_dir, &work_dir] {
        std::fs::create_dir_all(d).unwrap();
    }
    let session = format!("horch-contract-{pid}");
    let wrapper_hc = bin_dir.join("hc");
    let hc_script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = \"__warm__\" ]; then exit 0; fi\n\
         unset HC_TERMINAL_ID HC_TERMINAL_SOCKET HC_SCOPE\n\
         export HC_SESSION='{session}'\n\
         export XDG_STATE_HOME='{state}'\n\
         export XDG_CONFIG_HOME='{config}'\n\
         export XDG_DATA_HOME='{data}'\n\
         exec '{real_hc}' \"$@\"\n",
        session = session,
        state = state_home.display(),
        config = config_home.display(),
        data = data_home.display(),
        real_hc = real_hc.display(),
    );
    std::fs::write(&wrapper_hc, hc_script).unwrap();
    std::fs::set_permissions(&wrapper_hc, std::fs::Permissions::from_mode(0o755)).unwrap();
    let warmed = horch_e2e::harness::warm(Command::new(&wrapper_hc).arg("__warm__"))
        .expect("warming the hc wrapper");
    assert!(warmed.status.success());

    let wrapper_app = write_warm_herdr_app_stub(&bin_dir);

    let _guard = IsolatedCoreGuard {
        wrapper_hc: wrapper_hc.clone(),
        scratch: scratch.clone(),
        operator_pid,
    };

    let started = Command::new(&wrapper_hc)
        .args(["server", "status"])
        .output()
        .expect("starting isolated hc core");
    assert!(
        started.status.success(),
        "isolated hc server status failed: {}{}",
        String::from_utf8_lossy(&started.stdout),
        String::from_utf8_lossy(&started.stderr)
    );
    let isolated_status = String::from_utf8_lossy(&started.stdout).trim().to_string();
    let isolated_pid = core_pid_from_status(&isolated_status)
        .unwrap_or_else(|| panic!("could not parse pid from {isolated_status:?}"));
    if let Some(op_pid) = operator_pid {
        assert_ne!(
            isolated_pid, op_pid,
            "isolated core must never reuse operator core pid"
        );
    }

    let sock = find_socket_under(&scratch)
        .unwrap_or_else(|| panic!("no .sock file created under {}", scratch.display()));

    let ws_id = "spcontract0000000000000000000001";
    let tb_id = "tbcontract0000000000000000000001";
    let root_term = seed_root_terminal(&wrapper_hc, &work_dir, ws_id, tb_id);

    let env = MapEnv::new(&work_dir)
        .with("HOME", &scratch.to_string_lossy())
        .with(
            "HORCH_STATE_DIR",
            &scratch.join("horch-state").to_string_lossy(),
        )
        .with("HORCH_BACKEND", "hc")
        .with("HORCH_HC_BIN", &wrapper_hc.to_string_lossy())
        .with("HORCH_HERDR_APP_BIN", &wrapper_app.to_string_lossy())
        .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy())
        .with("HERDR_APP_HOME", &scratch.join("no-app").to_string_lossy());
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let host = PaneHost::for_backend(&ctx, Backend::Hc).with_timeout(DEADLINE);
    wait_for_screen(&host, &root_term, "a shell prompt", |text| {
        !text.trim().is_empty()
    });

    run_scenarios_in_workspace(&host, ws_id, &root_term);

    drop(_guard);

    if let Some(op_pid) = operator_pid {
        let after = operator_core_status(&real_hc).expect("operator core still running");
        assert_eq!(
            core_pid_from_status(&after),
            Some(op_pid),
            "operator core pid changed! before={before_operator:?}, after={after:?}"
        );
    }
}
