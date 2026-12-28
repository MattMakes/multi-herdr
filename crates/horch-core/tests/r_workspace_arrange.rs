use horch_core::messaging::mailbox::Mailbox;
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::workspace::{arrange, PaneHost};

use crate::warm;

fn layout(tab: &str, zoomed: bool, panes: &[(&str, i64, i64, i64, i64)]) -> String {
    let focused = panes[0].0;
    let panes_json: Vec<String> = panes
        .iter()
        .map(|(id, x, y, w, h)| {
            format!(r#"{{"pane_id":"{id}","rect":{{"x":{x},"y":{y},"width":{w},"height":{h}}}}}"#)
        })
        .collect();
    format!(
        r#"{{"workspace_id":"w1","tab_id":"{tab}","area":{{"x":0,"y":0,"width":120,"height":40}},"panes":[{}],"focused_pane_id":"{focused}","zoomed":{zoomed}}}"#,
        panes_json.join(",")
    )
}

struct World {
    dir: tempfile::TempDir,
    ctx: RuntimeContext,
    herdr: PaneHost,
}

impl World {
    fn calls(&self, verb: &str) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with(verb))
            .map(str::to_string)
            .collect()
    }

    fn register(&self, role: &str, pane: &str) {
        let mailbox = Mailbox::in_context(&self.ctx, "w1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let private = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(mailbox.dir(), private).unwrap();
        }
        mailbox.register_role(role, pane).unwrap();
    }
}

type TabSpec<'a> = (&'a str, &'a str, String, &'a [&'a str]);

fn world(label: &str, tabs: &[TabSpec]) -> World {
    let dir = tempfile::tempdir().unwrap();
    let tab_list: Vec<String> = tabs
        .iter()
        .enumerate()
        .map(|(i, (t, name, _, _))| {
            format!(
                r#"{{"tab_id":"{t}","workspace_id":"w1","label":"{name}","number":{}}}"#,
                i + 1
            )
        })
        .collect();
    let pane_list: Vec<String> = tabs
        .iter()
        .flat_map(|(t, _, _, panes)| {
            panes
                .iter()
                .map(move |p| format!(r#"{{"pane_id":"{p}","workspace_id":"w1","tab_id":"{t}"}}"#))
        })
        .collect();
    let mut body = format!(
        "case \"$1 $2\" in\n\
         \"workspace list\") echo '{{\"result\":{{\"workspaces\":[{{\"workspace_id\":\"w1\",\"label\":\"{label}\",\"active_tab_id\":\"t1\"}}]}}}}';;\n\
         \"tab list\") echo '{{\"result\":{{\"tabs\":[{}]}}}}';;\n\
         \"pane list\") echo '{{\"result\":{{\"panes\":[{}]}}}}';;\n\
         \"tab focus\") echo '{{\"result\":{{}}}}';;\n",
        tab_list.join(","),
        pane_list.join(",")
    );
    body.push_str("\"pane layout\")\ncase \"$4\" in\n");
    for (_, _, json, panes) in tabs {
        for p in *panes {
            body.push_str(&format!(
                "{p}) echo '{{\"result\":{{\"layout\":{json}}}}}';;\n"
            ));
        }
    }
    body.push_str("esac;;\n");
    if let Some((_, _, json, _)) = tabs.last() {
        body.push_str(&format!(
            "\"pane resize\") echo '{{\"result\":{{\"resize\":{{\"changed\":false,\"layout\":{json}}}}}}}';;\n"
        ));
    }
    body.push_str(
        "\"pane move\")\n\
         case \"$*\" in\n\
         *--new-tab*) echo '{\"result\":{\"move_result\":{\"changed\":true,\"pane\":{\"pane_id\":\"x\"},\"created_tab\":{\"tab_id\":\"tnew\",\"workspace_id\":\"w1\",\"number\":9}}}}';;\n\
         *) echo '{\"result\":{\"move_result\":{\"changed\":true,\"pane\":{\"pane_id\":\"x\"}}}}';;\n\
         esac;;\n\
         \"tab create\") echo '{\"result\":{\"root_pane\":{\"pane_id\":\"fresh\"}}}';;\n\
         \"pane split\") echo '{\"result\":{\"pane\":{\"pane_id\":\"fresh\"}}}';;\n\
         \"pane get\") echo '{\"result\":{\"pane\":{\"pane_id\":\"p1\",\"workspace_id\":\"wget\"}}}';;\n\
         *) echo \"unscripted: $*\" >&2; exit 1;;\nesac\n",
    );
    let script = dir.path().join("herdr");
    let log = "[ \"$1\" = warm ] && exit 0\nd=$(dirname \"$0\")\n\
               echo \"$*\" >> \"$d/calls\"\n\
               [ -d \"$d/state/herdr-orchestration-w1/tile.lock\" ] || echo \"unlocked $*\" >> \"$d/calls\"";
    let _ = warm::write_warmed(&script, &format!("#!/bin/sh\n{log}\n{body}"), &["warm"]);
    let state = dir.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let env = MapEnv::new(dir.path())
        .with("HORCH_STATE_DIR", state.to_str().unwrap())
        .with("HORCH_HERDR_BIN", script.to_str().unwrap())
        .with("TMPDIR", dir.path().to_str().unwrap());
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let herdr = PaneHost::of(&ctx);
    World { dir, ctx, herdr }
}

fn alone(tab: &str) -> String {
    layout(tab, false, &[("p1", 0, 0, 120, 40)])
}

fn stacked(tab: &str) -> String {
    layout(tab, false, &[("p2", 0, 0, 120, 20), ("p3", 0, 20, 120, 20)])
}

fn side_by_side(tab: &str, zoomed: bool) -> String {
    layout(tab, zoomed, &[("p2", 0, 0, 60, 40), ("p3", 60, 0, 60, 40)])
}

fn beside_the_orchestrator(tab: &str) -> String {
    layout(
        tab,
        false,
        &[
            ("p1", 0, 0, 60, 40),
            ("p2", 60, 0, 60, 20),
            ("p3", 60, 20, 60, 20),
        ],
    )
}

fn run(w: &World, plan_only: bool) -> anyhow::Result<String> {
    arrange::run(&w.ctx, &w.herdr, "w1", None, plan_only)
}

fn fleet(worker_tab: String) -> World {
    world(
        "fleet",
        &[
            ("t1", "1", alone("t1"), &["p1"]),
            ("t2", "workers 1", worker_tab, &["p2", "p3"]),
        ],
    )
}

fn old_fleet() -> World {
    let panes: &[&str] = &["p1", "p2", "p3"];
    world(
        "fleet",
        &[("t1", "1", beside_the_orchestrator("t1"), panes)],
    )
}

fn six_by_grid(tab: &str) -> String {
    layout(
        tab,
        false,
        &[
            ("a1", 0, 0, 40, 20),
            ("a3", 40, 0, 40, 20),
            ("a5", 80, 0, 40, 20),
            ("a2", 0, 20, 40, 20),
            ("a4", 40, 20, 40, 20),
            ("a6", 80, 20, 40, 20),
        ],
    )
}

fn open(w: &World) -> String {
    let cwd = std::path::Path::new("/work");
    arrange::open_worker_pane(&w.ctx, &w.herdr, "w1", cwd).unwrap()
}

#[test]
fn the_first_worker_opens_a_tab_named_workers_1() {
    let w = world("fleet", &[("t1", "1", alone("t1"), &["p1"])]);
    assert_eq!(open(&w), "fresh");
    assert_eq!(
        w.calls("tab create"),
        ["tab create --workspace w1 --label workers 1 --cwd /work --no-focus"]
    );
    assert!(w.calls("pane split").is_empty());
}

#[test]
fn the_seventh_worker_opens_a_tab_named_workers_2() {
    let six = ["a1", "a2", "a3", "a4", "a5", "a6"];
    let w = world(
        "fleet",
        &[
            ("t1", "1", alone("t1"), &["p1"]),
            ("t2", "workers 1", six_by_grid("t2"), &six),
        ],
    );
    open(&w);
    let created = w.calls("tab create");
    assert_eq!(created.len(), 1, "{created:?}");
    assert!(created[0].contains("--label workers 2 "), "{created:?}");
}

#[test]
fn a_worker_joins_a_worker_tab_with_room_and_not_the_operators_tab() {
    let own = layout("t2", false, &[("mine", 0, 0, 120, 40)]);
    let w = world(
        "fleet",
        &[
            ("t1", "1", alone("t1"), &["p1"]),
            ("t2", "notes", own, &["mine"]),
            ("t3", "workers 1", stacked("t3"), &["p2", "p3"]),
        ],
    );
    open(&w);
    assert_eq!(
        w.calls("pane split"),
        ["pane split p2 --direction right --no-focus"]
    );
    assert!(w.calls("tab create").is_empty());
}

#[test]
fn a_fleet_with_workers_beside_the_orchestrator_moves_them_out() {
    let w = old_fleet();
    run(&w, false).unwrap();
    assert_eq!(
        w.calls("pane move"),
        [
            "pane move p2 --new-tab --label workers 1 --no-focus",
            "pane move p3 --tab tnew --split down --target-pane p2 --ratio 0.5000 --no-focus",
        ]
    );
}

#[test]
fn a_pane_in_the_operators_tab_is_not_moved_unless_it_is_a_registered_worker() {
    let mixed = layout(
        "t2",
        false,
        &[("mine", 0, 0, 60, 40), ("p2", 60, 0, 60, 40)],
    );
    let w = world(
        "fleet",
        &[
            ("t1", "1", alone("t1"), &["p1"]),
            ("t2", "notes", mixed, &["mine", "p2"]),
        ],
    );
    w.register("orchestrator", "p1");
    run(&w, false).unwrap();
    assert!(w.calls("pane move").is_empty());
    w.register("sonnet-1", "p2");
    run(&w, false).unwrap();
    assert_eq!(
        w.calls("pane move"),
        ["pane move p2 --new-tab --label workers 1 --no-focus"]
    );
}

#[test]
fn a_view_that_did_not_move_gets_no_focus_call() {
    let w = fleet(side_by_side("t2", false));
    let out = run(&w, false).unwrap();
    assert_eq!(w.calls("pane move").len(), 2);
    assert!(out.contains("focus: kept t1 p1\n"), "{out}");
    assert!(w.calls("tab focus").is_empty());
    assert!(w.calls("pane focus").is_empty());
}

#[test]
fn a_live_run_reads_the_grid_only_under_the_tile_lock() {
    let w = fleet(side_by_side("t2", false));
    run(&w, false).unwrap();
    assert!(!w.calls("pane layout").is_empty());
    let unlocked = w.calls("unlocked pane layout");
    assert!(unlocked.is_empty(), "{unlocked:?}");
}

#[test]
fn the_plan_of_a_canonical_grid_moves_nothing() {
    let out = run(&fleet(stacked("t2")), true).unwrap();
    assert!(
        out.starts_with(
            "2 worker(s) over 1 worker tab(s); 2 move(s) to get there\n\n\
             the grid is already laid out; `horch tile` would only even out the \
             columns and change nothing else\n\n"
        ),
        "{out}"
    );
    assert!(!out.contains("herdr pane move"), "{out}");
    assert!(
        out.contains("after: the orchestrator p1 is alone in its tab\n"),
        "{out}"
    );
}

#[test]
fn the_plan_of_another_shape_lists_every_move() {
    let out = run(&fleet(side_by_side("t2", false)), true).unwrap();
    for line in [
        "2 worker(s) over 1 worker tab(s); 2 move(s) to get there\n\n",
        "  herdr pane move p2 --new-tab --label \"workers 1\" --no-focus\n",
        "  herdr pane move p3 --tab <workers 1> --split down --target-pane p2 --ratio 0.5000 --no-focus\n",
        "emptied tabs close themselves, so no tab is ever closed by hand.\n",
        "then: even out every column, and put focus back where it was.\n\n",
        "       workers 1  2 worker(s), 1 column(s)\n",
    ] {
        assert!(out.contains(line), "missing {line:?} in\n{out}");
    }
}

#[test]
fn a_canonical_grid_is_not_rebuilt() {
    let out = run(&fleet(stacked("t2")), false).unwrap();
    assert!(
        out.starts_with(
            "2 worker(s) over 1 worker tab(s): 0 pane move(s), 0 resize(s)\n\
             the grid was already laid out; only the columns needed evening\n\n=== tab 1 of 2"
        ),
        "{out}"
    );
    assert!(out.contains("the orchestrator alone in its tab"), "{out}");
    assert!(
        out.contains("matches the fleet grid, 2/6 slots filled"),
        "{out}"
    );
}

#[test]
fn a_zoomed_worker_tab_refuses_the_live_run_but_not_the_plan() {
    let w = fleet(side_by_side("t2", true));
    assert_eq!(
        format!("{:#}", run(&w, false).unwrap_err()),
        "tab t2 is zoomed, and herdr refuses to move panes into or out of a zoomed tab. \
         Unzoom it, then tile again"
    );
    assert!(run(&w, true).is_ok());
}

#[test]
fn the_telemetry_space_is_left_alone() {
    let w = world("horch telemetry", &[("t1", "1", alone("t1"), &["p1"])]);
    assert_eq!(
        format!("{:#}", run(&w, false).unwrap_err()),
        "workspace w1 is the telemetry space; horch tile leaves it alone"
    );
}

#[test]
fn a_workspace_without_panes_is_refused() {
    let w = world("fleet", &[]);
    assert_eq!(
        format!("{:#}", run(&w, false).unwrap_err()),
        "workspace w1 has no panes"
    );
}

#[test]
fn workspace_of_prefers_the_named_workspace_then_the_pane() {
    let w = fleet(stacked("t2"));
    let of = |pane, ws| arrange::workspace_of(&w.ctx, &w.herdr, pane, ws);
    assert_eq!(of(Some("p1"), Some("wx")).unwrap(), "wx");
    assert_eq!(of(Some("p1"), Some("")).unwrap(), "wget");
    assert_eq!(of(Some("p1"), None).unwrap(), "wget");
    let err = format!("{:#}", of(None, None).unwrap_err());
    assert!(
        err.starts_with("horch needs --workspace, or to run inside a herdr pane"),
        "{err}"
    );
    assert!(err.contains("HORCH_WORKSPACE_ID is not set"), "{err}");
}
