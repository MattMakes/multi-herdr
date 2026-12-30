use super::*;
use crate::execution::legacy::Record;
use crate::execution::model::{ExecutionStatus, FailureKind};
use crate::execution::store::{ExecutionStore, STATE_DB};
use crate::workspace::testing::FakeWorkspace;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

struct World {
    tmp: tempfile::TempDir,
    herdr: FakeWorkspace,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("state")).unwrap();
        std::fs::create_dir_all(tmp.path().join("temp")).unwrap();
        let herdr = FakeWorkspace::new();
        let ws = herdr.workspace_create("fleet", None, false).unwrap();
        assert_eq!(
            (ws.workspace_id.as_str(), ws.root_pane_id.as_str()),
            ("w1", "p1")
        );
        World { tmp, herdr }
    }

    fn state(&self) -> PathBuf {
        self.tmp.path().join("state")
    }

    fn temp(&self) -> PathBuf {
        self.tmp.path().join("temp")
    }

    fn ledger(&self) -> ExecutionStore {
        ExecutionStore::in_db(&self.state(), &self.state().join(STATE_DB), "/proj")
    }

    fn record(&self, id: &str, role: &str, ws: &str, pane: &str) {
        self.ledger()
            .start(Record {
                record_id: id.to_string(),
                role: role.to_string(),
                agent: "codex".to_string(),
                workspace_id: Some(ws.to_string()),
                pane_id: Some(pane.to_string()),
                ..Record::default()
            })
            .unwrap();
    }

    fn finish(&self, id: &str) {
        self.ledger().end_live(id, ExecutionStatus::Done).unwrap();
    }

    fn status(&self, id: &str) -> ExecutionStatus {
        self.ledger().get(id).unwrap().execution_status()
    }

    fn sweep(&self, ahead: Duration) -> Applied {
        let listed = self.herdr.server_reachable().then(|| self.listed());
        self.sweep_with(listed, ahead)
    }

    fn sweep_with(&self, listed: Option<BTreeSet<String>>, ahead: Duration) -> Applied {
        let hosts = herdr_only(listed, &self.herdr);
        let state = self.state();
        let temp = self.temp();
        let scope = Scope {
            state_root: &state,
            temp_root: Some(&temp),
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        scan_hosts(scope, &hosts, SystemTime::now() + ahead, deadline)
            .apply_hosts(&[(Backend::Herdr, &self.herdr)])
    }

    fn listed(&self) -> BTreeSet<String> {
        let mut listed = BTreeSet::new();
        for ws in ["w1", "w2", "w3"] {
            if !self.herdr.pane_list(ws).unwrap().is_empty() {
                listed.insert(ws.to_string());
            }
        }
        listed
    }
}

fn herdr_only<'a>(
    listed: Option<BTreeSet<String>>,
    client: &'a dyn WorkspaceClient,
) -> SweepHosts<'a> {
    SweepHosts {
        all_installed_answer: listed.is_some(),
        hosts: vec![HostView {
            backend: Backend::Herdr,
            listed,
            client,
        }],
    }
}

fn touch(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
    path.to_path_buf()
}

fn set_age(path: &Path, age: Duration) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
}

fn dead_pid() -> u32 {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    assert!(!crate::procid::alive(pid, None), "pid {pid} was reused");
    pid
}

#[test]
fn a_spool_file_goes_after_7_days_unless_pending_mail_names_it() {
    let w = World::new();
    let dir = crate::messaging::message::spool_dir(&w.state(), "w1");
    let old = touch(&dir.join("old.md"));
    let new = touch(&dir.join("new.md"));
    let named = touch(&dir.join("named.md"));
    set_age(&old, 8 * DAY);
    set_age(&new, 6 * DAY);
    set_age(&named, 8 * DAY);
    Mail::under(&w.state(), "w1")
        .enqueue("opus-1", &format!("[opus-1] DONE: see {}", named.display()))
        .unwrap();

    let applied = w.sweep(Duration::ZERO);

    assert!(!old.exists(), "a spool file older than 7 days goes");
    assert!(new.exists(), "a spool file of 6 days stays");
    assert!(named.exists(), "a spool file that pending mail names stays");
    assert_eq!(applied.removed.get(&Kind::Spool), Some(&1));
}

#[test]
fn a_plain_file_in_the_mail_folder_holds_no_message_and_stays() {
    let w = World::new();
    let old = touch(&crate::messaging::message::spool_dir(&w.state(), "w1").join("old.md"));
    set_age(&old, 8 * DAY);
    let plain = touch(&w.state().join("mail/notes"));

    let applied = w.sweep(2 * SETTLE);

    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    assert!(!old.exists(), "a spool file older than 7 days goes");
    assert!(plain.exists(), "a file that is not mail stays");
}

#[test]
fn a_30_day_old_message_in_the_evidence_folder_stays() {
    let w = World::new();
    let root = crate::taskledger::evidence::evidence_root(&w.state().join("ledger.sqlite3"));
    let kept = crate::messaging::message::spool_evidence(
        &root,
        "t1",
        "w1",
        "opus-1",
        "orchestrator",
        "long",
    )
    .unwrap()
    .path;
    let expired = touch(&crate::messaging::message::spool_dir(&w.state(), "w1").join("old.md"));
    set_age(&kept, 30 * DAY);
    set_age(&expired, 30 * DAY);

    w.sweep(Duration::ZERO);

    assert!(!expired.exists(), "the sweep ran");
    assert!(kept.exists());
}

#[cfg(unix)]
#[test]
fn a_socket_without_a_relay_goes_and_a_live_relay_keeps_its_socket() {
    use std::io::{BufRead, Write};
    use std::os::unix::net::UnixListener;
    let w = World::new();
    let dead = crate::messaging::channel::socket_path(&w.state(), "w9");
    let live = crate::messaging::channel::socket_path(&w.state(), "w1");
    std::fs::create_dir_all(dead.parent().unwrap()).unwrap();
    drop(UnixListener::bind(&dead).unwrap());
    let listener = UnixListener::bind(&live).unwrap();
    let relay = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(&stream)
            .read_line(&mut line)
            .unwrap();
        (&stream).write_all(b"ok\n").unwrap();
        line
    });

    let applied = w.sweep(Duration::ZERO);

    assert!(!dead.exists(), "a socket that no relay answers goes");
    assert!(live.exists(), "the socket of a live relay stays");
    assert!(relay.join().unwrap().contains("ping"));
    assert_eq!(applied.removed.get(&Kind::Socket), Some(&1));
}

#[test]
fn a_gone_workspace_loses_its_registry_and_mail_unless_mail_is_pending() {
    let w = World::new();
    let registry = |root: &Path, ws: &str| root.join(format!("herdr-orchestration-{ws}"));
    for ws in ["w1", "w8", "w9"] {
        touch(&registry(&w.state(), ws).join(".seq-opus"));
        Mail::under(&w.state(), ws).ensure_dir().unwrap();
    }
    touch(&registry(&w.temp(), "w9").join("opus-1.id"));
    touch(&registry(&w.temp(), "w1").join("opus-1.id"));
    Mail::to_role(&w.state(), "w8", "opus-1")
        .enqueue("horch", "reviews are in")
        .unwrap();

    let applied = w.sweep(2 * SETTLE);

    assert!(
        !registry(&w.state(), "w9").exists(),
        "a gone workspace's registry goes"
    );
    assert!(
        !registry(&w.temp(), "w9").exists(),
        "and its old temp registry"
    );
    assert!(
        !Mail::under(&w.state(), "w9").dir().exists(),
        "and its mail"
    );
    assert!(
        registry(&w.state(), "w8").exists(),
        "pending mail keeps the registry"
    );
    assert!(Mail::under(&w.state(), "w8").dir().exists(), "and the mail");
    assert!(
        registry(&w.state(), "w1").exists(),
        "a listed workspace keeps its registry"
    );
    assert!(
        registry(&w.temp(), "w1").exists(),
        "and its old temp registry"
    );
    assert!(Mail::under(&w.state(), "w1").dir().exists(), "and its mail");
    assert_eq!(applied.removed.get(&Kind::Registry), Some(&2));
    assert_eq!(applied.removed.get(&Kind::Mail), Some(&1));
}

#[test]
fn a_new_dir_of_a_gone_workspace_stays_for_an_hour() {
    let w = World::new();
    let registry = touch(&w.state().join("herdr-orchestration-w9").join("x"));
    w.sweep(Duration::ZERO);
    assert!(
        registry.exists(),
        "a workspace may start while the sweep reads"
    );
}

#[test]
fn the_bundle_of_a_done_record_goes_and_a_live_or_unknown_one_stays() {
    let w = World::new();
    w.record("done-1", "opus-1", "w1", "p1");
    w.finish("done-1");
    w.record("live-1", "opus-2", "w1", "p1");
    let bundles = w.state().join("skill-bundles");
    for id in ["done-1", "live-1", "unknown-1"] {
        touch(&bundles.join(id).join("skills").join("SKILL.md"));
    }

    let applied = w.sweep(Duration::ZERO);

    assert!(
        !bundles.join("done-1").exists(),
        "a done record's bundle goes"
    );
    assert!(
        bundles.join("live-1").exists(),
        "a live record's bundle stays"
    );
    assert!(
        bundles.join("unknown-1").exists(),
        "a bundle of no record stays"
    );
    assert_eq!(applied.removed.get(&Kind::Bundle), Some(&1));
}

#[cfg(unix)]
fn codex_home(state: &Path, role: &str, target: &Path) -> PathBuf {
    let dir = state
        .join("codex-home")
        .join(format!("{role}-{}", crate::mint_uuid()));
    touch(&dir.join("rules").join("horch.rules"));
    std::os::unix::fs::symlink(target, dir.join("config.toml")).unwrap();
    touch(&dir.join("cloud-config-bundle-cache.json"));
    dir
}

#[cfg(unix)]
#[test]
fn a_codex_home_of_a_finished_role_goes_with_its_cache_but_never_its_target() {
    let w = World::new();
    let target = touch(&w.tmp.path().join("real-codex").join("config.toml"));
    w.record("done-1", "codex-1", "w1", "p1");
    w.finish("done-1");
    w.record("live-1", "codex-2", "w1", "p1");
    let done = codex_home(&w.state(), "codex-1", &target);
    let live = codex_home(&w.state(), "codex-2", &target);
    let unknown = codex_home(&w.state(), "codex-3", &target);
    let stranded = codex_home(&w.state(), "codex-1", &target);
    touch(&stranded.join("brand_new.sqlite"));

    let applied = w.sweep(2 * SETTLE);

    assert!(!done.exists(), "a finished role's home goes, cache and all");
    assert!(target.exists(), "the link target is never followed");
    assert!(live.exists(), "a live role's home stays");
    assert!(stranded.exists(), "a home with stranded state stays");
    assert!(unknown.exists(), "a home of a role no record names stays");
    assert_eq!(applied.removed.get(&Kind::CodexHome), Some(&1));
}

#[cfg(unix)]
#[test]
fn a_new_codex_home_stays_for_an_hour() {
    let w = World::new();
    let target = touch(&w.tmp.path().join("real-codex").join("config.toml"));
    w.record("done-1", "codex-1", "w1", "p1");
    w.finish("done-1");
    let home = codex_home(&w.state(), "codex-1", &target);
    w.sweep(Duration::ZERO);
    assert!(home.exists(), "its launch may not have a record yet");
}

#[test]
fn a_working_record_whose_pane_is_gone_ends_and_loses_its_bundle() {
    let w = World::new();
    let p2 = w
        .herdr
        .pane_split("p1", crate::workspace::model::Direction::Right);
    let p2 = p2.unwrap();
    w.record("open-1", "opus-1", "w1", "p1");
    w.record("closed-1", "opus-2", "w1", &p2);
    w.record("gone-ws-1", "opus-3", "w7", "p9");
    w.herdr.pane_close(&p2).unwrap();
    let bundles = w.state().join("skill-bundles");
    touch(&bundles.join("closed-1").join("x"));
    touch(&bundles.join("open-1").join("x"));

    let applied = w.sweep(Duration::ZERO);

    let vanished = ExecutionStatus::Failed {
        failure: FailureKind::PaneVanished,
    };
    assert_eq!(w.status("closed-1"), vanished);
    assert_eq!(w.status("gone-ws-1"), vanished);
    assert!(
        w.status("open-1").is_live(),
        "an open pane keeps its record"
    );
    assert!(
        !bundles.join("closed-1").exists(),
        "the ended record's bundle goes"
    );
    assert!(bundles.join("open-1").exists());
    assert_eq!(applied.removed.get(&Kind::Record), Some(&2));
}

#[cfg(unix)]
#[test]
fn herdr_unreachable_removes_nothing_and_ends_nothing() {
    let w = World::new();
    w.record("gone-ws-1", "codex-1", "w7", "p9");
    w.record("done-1", "codex-2", "w1", "p1");
    w.finish("done-1");
    let target = touch(&w.tmp.path().join("real-codex").join("config.toml"));
    let mut kept = vec![
        codex_home(&w.state(), "codex-2", &target),
        touch(&w.state().join("skill-bundles").join("done-1").join("x")),
        touch(&w.state().join("herdr-orchestration-w9").join(".seq-opus")),
        touch(&w.temp().join("herdr-orchestration-w9").join(".seq-opus")),
        touch(&w.state().join(format!(".a.json.tmp.{}", dead_pid()))),
    ];
    let spool = touch(&w.state().join("messages").join("w9").join("old.md"));
    set_age(&spool, 8 * DAY);
    kept.push(spool);
    let socket = crate::messaging::channel::socket_path(&w.state(), "w9");
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
    kept.push(socket);
    w.herdr.set_reachable(false);

    let applied = w.sweep(2 * SETTLE);

    for path in &kept {
        assert!(path.exists(), "{} stays", path.display());
    }
    assert!(w.status("gone-ws-1").is_live(), "the record stays working");
    assert_eq!(applied.total(), 0);
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
}

#[test]
fn a_temp_file_of_a_dead_pid_goes_and_one_of_a_live_pid_stays() {
    let w = World::new();
    let me = std::process::id();
    let dead = dead_pid();
    let mail = w.state().join("mail").join("w1");
    let files = [
        touch(&w.state().join(format!(".a.json.tmp-{dead}-0123456789ab"))),
        touch(&mail.join(format!("b.json.tmp.{dead}"))),
        touch(&w.state().join(format!(".c.json.tmp-{me}-0123456789ab"))),
        touch(&w.state().join(format!("d.json.tmp.{me}"))),
        touch(&w.state().join(format!(".e.json.tmp-{dead}-not-a-nonce"))),
    ];

    let applied = w.sweep(2 * SETTLE);

    let exists: Vec<bool> = files.iter().map(|f| f.exists()).collect();
    assert_eq!(exists, [false, false, true, true, true]);
    assert_eq!(applied.removed.get(&Kind::TempFile), Some(&2));
}

#[test]
fn a_new_temp_file_of_a_dead_pid_stays_for_an_hour() {
    let w = World::new();
    let file = touch(
        &w.state()
            .join(format!(".a.json.tmp-{}-0123456789ab", dead_pid())),
    );
    w.sweep(Duration::ZERO);
    assert!(file.exists());
}

#[test]
fn scan_counts_without_removing() {
    let w = World::new();
    w.record("done-1", "opus-1", "w1", "p1");
    w.finish("done-1");
    let bundle = touch(&w.state().join("skill-bundles").join("done-1").join("x"));
    let registry = touch(&w.state().join("herdr-orchestration-w9").join("x"));
    let state = w.state();
    let hosts = herdr_only(Some(w.listed()), &w.herdr);
    let scope = Scope {
        state_root: &state,
        temp_root: None,
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    let plan = scan_hosts(scope, &hosts, SystemTime::now() + 2 * SETTLE, deadline);

    let counts = plan.counts();
    assert_eq!(counts.get(&Kind::Bundle), Some(&1));
    assert_eq!(counts.get(&Kind::Registry), Some(&1));
    assert!(
        bundle.exists() && registry.exists(),
        "a scan removes nothing"
    );
}

#[test]
fn a_spent_deadline_reads_nothing_more() {
    let w = World::new();
    w.record("gone-ws-1", "opus-1", "w7", "p9");
    let state = w.state();
    let hosts = herdr_only(Some(w.listed()), &w.herdr);
    let scope = Scope {
        state_root: &state,
        temp_root: None,
    };
    let plan = scan_hosts(scope, &hosts, SystemTime::now(), Instant::now());
    assert!(!plan.counts().contains_key(&Kind::Record));
}

#[test]
fn the_sweep_is_due_when_the_stamp_is_missing_or_an_hour_old() {
    let tmp = tempfile::tempdir().unwrap();
    let stamp = tmp.path().join(STAMP);
    let now = SystemTime::now();
    assert!(due(&stamp, now), "no stamp yet");
    touch(&stamp);
    assert!(!due(&stamp, now + INTERVAL / 2), "swept half an hour ago");
    assert!(due(&stamp, now + INTERVAL * 2), "swept 2 hours ago");
}

#[test]
fn temp_names_give_their_pid() {
    assert_eq!(temp_pid(".ledger.json.tmp-123-0123456789ab"), Some(123));
    assert_eq!(temp_pid("ledger.json.tmp.456"), Some(456));
    assert_eq!(temp_pid(".ledger.json.tmp-123-xyz"), None);
    assert_eq!(temp_pid("ledger.json"), None);
    assert_eq!(
        temp_pid(".1.json.tmp"),
        None,
        "mail's own temp name is not ours"
    );
}

#[cfg(unix)]
fn script_ctx(dir: &Path) -> RuntimeContext {
    let herdr = dir.join("herdr");
    let warm = crate::test_support::write_warmed(
        &herdr,
        "#!/bin/sh\ncase \"$1 $2\" in\n\
         'workspace list') echo '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\"}]}}' ;;\n\
         'pane list') echo '{\"result\":{\"panes\":[{\"pane_id\":\"p1\"}]}}' ;;\n\
         warm*) ;;\n\
         *) exit 1 ;;\nesac\n",
        &["warm"],
    );
    assert!(warm.status.success());
    let env = crate::runtime::MapEnv::new(dir)
        .with("HOME", &dir.to_string_lossy())
        .with("HORCH_STATE_DIR", &dir.join("state").to_string_lossy())
        .with("HORCH_HERDR_BIN", &herdr.to_string_lossy());
    RuntimeContext::from_env(&env).unwrap()
}

#[cfg(unix)]
#[test]
fn run_due_leaves_bundles_only_for_live_records_once_an_hour() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = script_ctx(tmp.path());
    let state = tmp.path().join("state");
    let ledger = ExecutionStore::in_db(&state, &state.join(STATE_DB), "/proj");
    for (id, pane) in [("live-1", "p1"), ("closed-1", "p7"), ("done-1", "p1")] {
        ledger
            .start(Record {
                record_id: id.into(),
                role: format!("opus-{id}"),
                workspace_id: Some("w1".into()),
                pane_id: Some(pane.into()),
                ..Record::default()
            })
            .unwrap();
        touch(&state.join("skill-bundles").join(id).join("x"));
    }
    ledger.finish("done-1", "finished").unwrap();

    run_due(&ctx);

    let left: Vec<String> = entries(&state.join("skill-bundles"))
        .iter()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["live-1"]);

    touch(&state.join("skill-bundles").join("done-1").join("x"));
    run_due(&ctx);
    assert!(
        state.join("skill-bundles").join("done-1").exists(),
        "the stamp holds the next sweep for an hour"
    );
}

#[test]
fn trf_45_the_sweep_ends_session_records_and_writes_no_json() {
    let w = World::new();
    w.record("table-1", "opus-1", "w7", "p9");
    let old = ExecutionStore::in_db(&w.state(), &w.state().join(STATE_DB), "/old");
    let json = crate::execution::store::ExecutionStore::render_json(&[Record {
        record_id: "json-1".to_string(),
        role: "opus-2".to_string(),
        agent: "codex".to_string(),
        status: crate::execution::legacy::STATUS_WORKING.to_string(),
        project: Some("/old".to_string()),
        workspace_id: Some("w7".to_string()),
        pane_id: Some("p9".to_string()),
        ..Record::default()
    }])
    .unwrap();
    std::fs::write(old.path(), &json).unwrap();
    let imported = old.read().unwrap();
    old.update(|records| {
        records.extend(imported);
        Ok(())
    })
    .unwrap();

    let applied = w.sweep(Duration::ZERO);

    assert_eq!(applied.removed.get(&Kind::Record), Some(&2), "{applied:?}");
    let vanished = ExecutionStatus::Failed {
        failure: FailureKind::PaneVanished,
    };
    assert_eq!(w.status("table-1"), vanished);
    assert_eq!(old.get("json-1").unwrap().execution_status(), vanished);
    assert_eq!(std::fs::read_to_string(old.path()).unwrap(), json);
    let files: Vec<String> = std::fs::read_dir(w.state())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    assert_eq!(files, ["-old.json"]);
}

fn record_with_backend(
    state: &Path,
    id: &str,
    role: &str,
    ws: &str,
    pane: &str,
    backend: crate::runtime::Backend,
) {
    ExecutionStore::in_db(state, &state.join(STATE_DB), "/proj")
        .start(Record {
            record_id: id.into(),
            role: role.into(),
            agent: "codex".into(),
            workspace_id: Some(ws.into()),
            pane_id: Some(pane.into()),
            backend,
            ..Record::default()
        })
        .unwrap();
}

#[test]
fn hcb_10_sweep_keeps_an_hc_workspace_when_only_herdr_answers() {
    let w = World::new();
    record_with_backend(
        &w.state(),
        "hc-rec-1",
        "sonnet-1",
        "sp1",
        "t2",
        crate::runtime::Backend::Hc,
    );
    let reg = w.state().join("herdr-orchestration-sp1");
    touch(&reg.join("orchestrator.id"));

    let hc_fake = FakeWorkspace::new();
    let hosts = SweepHosts {
        hosts: vec![
            HostView {
                backend: crate::runtime::Backend::Herdr,
                listed: Some(BTreeSet::from(["w1".to_string()])),
                client: &w.herdr,
            },
            HostView {
                backend: crate::runtime::Backend::Hc,
                listed: None,
                client: &hc_fake,
            },
        ],
        all_installed_answer: false,
    };
    let scope = Scope {
        state_root: &w.state(),
        temp_root: None,
    };
    let plan = scan_hosts(
        scope,
        &hosts,
        SystemTime::now() + 3 * DAY,
        Instant::now() + Duration::from_secs(60),
    );
    assert!(plan.counts().is_empty(), "{:?}", plan.counts());
    assert!(reg.exists());
    assert_eq!(w.status("hc-rec-1"), ExecutionStatus::Running);

    record_with_backend(
        &w.state(),
        "herdr-dead-1",
        "sonnet-2",
        "w9",
        "w9:p2",
        crate::runtime::Backend::Herdr,
    );
    let plan2 = scan_hosts(
        scope,
        &hosts,
        SystemTime::now() + 3 * DAY,
        Instant::now() + Duration::from_secs(60),
    );
    assert_eq!(
        plan2.counts().get(&Kind::Record),
        Some(&1),
        "herdr-owned dead record must be planned while hc-owned stays: {:?}",
        plan2.counts()
    );
}

#[test]
fn hcb_10_sweep_removes_an_hc_workspace_its_own_host_no_longer_lists() {
    let w = World::new();
    record_with_backend(
        &w.state(),
        "hc-gone-1",
        "sonnet-1",
        "sp9",
        "t4",
        crate::runtime::Backend::Hc,
    );
    let reg = w.state().join("herdr-orchestration-sp9");
    touch(&reg.join("orchestrator.id"));
    let mail = w.state().join("mail/sp9");
    std::fs::create_dir_all(&mail).unwrap();

    let hc_fake = FakeWorkspace::new();
    let hosts = SweepHosts {
        hosts: vec![
            HostView {
                backend: crate::runtime::Backend::Herdr,
                listed: None,
                client: &w.herdr,
            },
            HostView {
                backend: crate::runtime::Backend::Hc,
                listed: Some(BTreeSet::from(["sp1".to_string()])),
                client: &hc_fake,
            },
        ],
        all_installed_answer: false,
    };
    let scope = Scope {
        state_root: &w.state(),
        temp_root: None,
    };
    let plan = scan_hosts(
        scope,
        &hosts,
        SystemTime::now() + 3 * DAY,
        Instant::now() + Duration::from_secs(60),
    );
    assert_eq!(plan.counts().get(&Kind::Record), Some(&1));
    assert_eq!(plan.counts().get(&Kind::Registry), Some(&1));
    assert_eq!(plan.counts().get(&Kind::Mail), Some(&1));
}

#[test]
fn hcb_10_sweep_keeps_an_unrecorded_folder_while_a_host_is_down() {
    let w = World::new();
    let reg = w.state().join("herdr-orchestration-sp_unrecorded");
    touch(&reg.join("orchestrator.id"));

    let hosts = SweepHosts {
        hosts: vec![HostView {
            backend: crate::runtime::Backend::Herdr,
            listed: Some(BTreeSet::from(["w1".to_string()])),
            client: &w.herdr,
        }],
        all_installed_answer: false,
    };
    let scope = Scope {
        state_root: &w.state(),
        temp_root: None,
    };
    let plan = scan_hosts(
        scope,
        &hosts,
        SystemTime::now() + 3 * DAY,
        Instant::now() + Duration::from_secs(60),
    );
    assert!(
        plan.counts().is_empty(),
        "unrecorded folder must stay while any installed host is down: {:?}",
        plan.counts()
    );
}

#[test]
fn hcb_10_sweep_removes_an_unrecorded_folder_no_host_lists() {
    let w = World::new();
    let reg = w.state().join("herdr-orchestration-sp_unrecorded");
    touch(&reg.join("orchestrator.id"));

    let hc_fake = FakeWorkspace::new();
    let hosts = SweepHosts {
        hosts: vec![
            HostView {
                backend: crate::runtime::Backend::Herdr,
                listed: Some(BTreeSet::from(["w1".to_string()])),
                client: &w.herdr,
            },
            HostView {
                backend: crate::runtime::Backend::Hc,
                listed: Some(BTreeSet::from(["sp1".to_string()])),
                client: &hc_fake,
            },
        ],
        all_installed_answer: true,
    };
    let scope = Scope {
        state_root: &w.state(),
        temp_root: None,
    };
    let plan = scan_hosts(
        scope,
        &hosts,
        SystemTime::now() + 3 * DAY,
        Instant::now() + Duration::from_secs(60),
    );
    assert_eq!(plan.counts().get(&Kind::Registry), Some(&1));
}

fn incomplete_worker_holds(ledger: &Path, handoff: &Path) {
    use crate::taskledger::{runs, store::Store, workers};
    let mut store = Store::open(ledger).unwrap();
    store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                ledger.parent().unwrap(),
                &runs::NewRun {
                    slug: "r1".into(),
                    ..Default::default()
                },
            )?;
            let id = workers::insert(
                tx,
                &workers::NewWorker {
                    run_id: run.run_id,
                    persona: "dev".into(),
                    ..Default::default()
                },
            )?;
            tx.execute(
                "UPDATE workers SET status = 'working' WHERE worker_id = ?1",
                [&id],
            )?;
            workers::hand_off(tx, &id, &handoff.to_string_lossy())
        })
        .unwrap();
}

fn handoff_plan(w: &World, ledger: Option<PathBuf>) -> Plan {
    let state = w.state();
    let hosts = SweepHosts {
        all_installed_answer: true,
        hosts: vec![HostView {
            backend: Backend::Herdr,
            listed: Some(w.listed()),
            client: &w.herdr,
        }],
    };
    let mut scan = Scanner {
        scope: Scope {
            state_root: &state,
            temp_root: None,
        },
        hosts: &hosts,
        now: SystemTime::now() + 2 * SETTLE,
        deadline: Instant::now() + Duration::from_secs(60),
        plan: Plan::default(),
        task_ledger: ledger,
    };
    let (db, _) = crate::execution::store::session_files(&state);
    let records = Records::read_in(&state, &db, None).unwrap();
    scan.handoffs(&records, &BTreeSet::new());
    scan.plan
}

fn handoff_paths(plan: &Plan) -> Vec<PathBuf> {
    plan.items
        .iter()
        .filter(|i| i.kind == Kind::Handoff)
        .map(|i| i.path.clone())
        .collect()
}

#[test]
fn fu_a19_a_handoff_folder_goes_only_when_its_workspace_is_terminal() {
    let w = World::new();
    w.record("done-1", "opus-1", "w1", "p1");
    w.finish("done-1");
    w.record("live-2", "opus-2", "w2", "p2");
    let done = touch(&w.state().join("handoffs/w1/opus-1-whats-next.md"));
    touch(&w.state().join("handoffs/w2/opus-2-whats-next.md"));
    touch(&w.state().join("handoffs/w9/x-whats-next.md"));
    let ledger = w.tmp.path().join("ledger.sqlite3");

    let plan = handoff_plan(&w, Some(ledger));

    assert_eq!(handoff_paths(&plan), [done.parent().unwrap()]);
    assert_eq!(Kind::Handoff.label(), "handoff dirs");
}

#[test]
fn fu_a19_an_incomplete_worker_keeps_its_handoff_folder() {
    let w = World::new();
    w.record("done-1", "opus-1", "w1", "p1");
    w.finish("done-1");
    let file = touch(&w.state().join("handoffs/w1/opus-1-whats-next.md"));
    let ledger = w.tmp.path().join("ledger.sqlite3");
    incomplete_worker_holds(&ledger, &file);

    assert!(handoff_paths(&handoff_plan(&w, Some(ledger))).is_empty());
    assert!(handoff_paths(&handoff_plan(&w, None)).is_empty());
}

fn ledger_of_a_newer_schema(ledger: &Path) {
    let conn = rusqlite::Connection::open(ledger).unwrap();
    let newer = crate::taskledger::schema::VERSION + 1;
    for header in ["user_version", "application_id"] {
        conn.pragma_update(None, header, newer).unwrap();
    }
}

fn damaged_ledger(ledger: &Path) {
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", ledger.display()));
    }
    std::fs::write(ledger, "this is not a database\n".repeat(400)).unwrap();
}

fn ledger_with_an_unreadable_record(ledger: &Path) {
    let conn = rusqlite::Connection::open(ledger).unwrap();
    let changed = conn
        .execute(
            "UPDATE session_records SET record_json = '{\"record_id\":7}' WHERE record_id = 'live-1'",
            [],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

fn old_session_file(w: &World, project: &str, records: &[Record]) -> PathBuf {
    let path = ExecutionStore::in_db(&w.state(), &w.state().join(STATE_DB), project)
        .path()
        .to_path_buf();
    std::fs::write(&path, ExecutionStore::render_json(records).unwrap()).unwrap();
    path
}

fn old_record(id: &str, role: &str, ws: &str, pane: &str) -> Record {
    Record {
        record_id: id.to_string(),
        role: role.to_string(),
        agent: "codex".to_string(),
        status: STATUS_WORKING.to_string(),
        workspace_id: Some(ws.to_string()),
        pane_id: Some(pane.to_string()),
        ..Record::default()
    }
}

#[cfg(unix)]
struct OwnedState {
    live_home: PathBuf,
    old_bundle: PathBuf,
    registry: PathBuf,
    mail: PathBuf,
    empty_spool: PathBuf,
    old_spool_file: PathBuf,
}

#[cfg(unix)]
impl OwnedState {
    fn of_a_live_pane_with_an_older_ended_record(w: &World) -> OwnedState {
        w.record("live-1", "codex-1", "w1", "p1");
        let ended = Record {
            status: crate::execution::legacy::STATUS_DONE.to_string(),
            ..old_record("ended-1", "codex-1", "w1", "p0")
        };
        old_session_file(w, "/old", &[ended]);
        let target = touch(&w.tmp.path().join("real-codex").join("config.toml"));
        let registry = w.state().join("herdr-orchestration-w9");
        touch(&registry.join("opus-1.id"));
        let mail = Mail::under(&w.state(), "w9");
        mail.ensure_dir().unwrap();
        let empty_spool = crate::messaging::message::spool_dir(&w.state(), "w9");
        std::fs::create_dir_all(&empty_spool).unwrap();
        let spool = crate::messaging::message::spool_dir(&w.state(), "w1");
        let old_spool_file = touch(&spool.join("old.md"));
        set_age(&old_spool_file, 8 * DAY);
        OwnedState {
            live_home: codex_home(&w.state(), "codex-1", &target),
            old_bundle: touch(&w.state().join("skill-bundles/ended-1/x")),
            registry,
            mail: mail.dir().to_path_buf(),
            empty_spool,
            old_spool_file,
        }
    }

    fn assert_only_the_spool_file_went(&self, cause: &str) {
        assert!(self.live_home.exists(), "{cause}: the home of a live pane");
        assert!(self.old_bundle.exists(), "{cause}: a skill bundle");
        assert!(self.registry.exists(), "{cause}: a registry");
        assert!(self.mail.exists(), "{cause}: a mail dir");
        assert!(self.empty_spool.exists(), "{cause}: an empty spool dir");
        assert!(!self.old_spool_file.exists(), "{cause}: an old spool file");
    }
}

#[cfg(unix)]
#[test]
fn a_sweep_that_cannot_read_the_records_removes_nothing_that_depends_on_them() {
    type Break = fn(&Path);
    let causes: [(&str, Break); 3] = [
        ("newer schema", ledger_of_a_newer_schema),
        ("damaged ledger", damaged_ledger),
        ("unreadable record", ledger_with_an_unreadable_record),
    ];
    for (cause, break_ledger) in causes {
        let w = World::new();
        let state = OwnedState::of_a_live_pane_with_an_older_ended_record(&w);
        break_ledger(w.ledger().db());

        let applied = w.sweep(2 * SETTLE);

        state.assert_only_the_spool_file_went(cause);
        let [error] = applied.errors.as_slice() else {
            panic!("{cause}: {applied:?}");
        };
        assert!(error.contains("cannot read the session records"), "{error}");
        assert!(error.contains("removes nothing"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn a_damaged_old_session_file_counts_as_records_that_cannot_be_read() {
    let w = World::new();
    let state = OwnedState::of_a_live_pane_with_an_older_ended_record(&w);
    w.finish("live-1");
    let live = old_record("live-2", "codex-1", "w1", "p1");
    let file = old_session_file(&w, "/other", &[live]);
    let half = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, &half[..half.len() / 2]).unwrap();
    std::fs::write(w.state().join("self-check.json"), "{}").unwrap();

    let applied = w.sweep(2 * SETTLE);

    state.assert_only_the_spool_file_went("damaged old file");
    let said = applied.errors.join("\n");
    assert!(said.contains(&*file.to_string_lossy()), "{said}");
    assert!(!said.contains("self-check"), "{said}");
}

#[cfg(unix)]
#[test]
fn an_ended_old_record_does_not_hold_the_state_of_its_role_and_workspace() {
    let w = World::new();
    w.record("open-1", "codex-2", "w1", "p1");
    let planned = |id: &str, role: &str, spawned: &str| Record {
        state: Some(ExecutionStatus::Planned),
        updated_at: spawned.to_string(),
        pane_id: None,
        ..old_record(id, role, "w1", "")
    };
    old_session_file(
        &w,
        "/old",
        &[
            old_record("closed-1", "codex-1", "w7", "p9"),
            old_record("live-1", "codex-3", "w1", "p1"),
            planned("abandoned-1", "codex-4", "2026-01-01T00:00:00Z"),
            planned(
                "starting-1",
                "codex-5",
                &crate::clock::stamp((SystemTime::now() + 2 * SETTLE).into()),
            ),
        ],
    );
    let target = touch(&w.tmp.path().join("real-codex").join("config.toml"));
    let home = |role: &str| codex_home(&w.state(), role, &target);
    let gone = [home("codex-1"), home("codex-4")];
    let kept = [home("codex-2"), home("codex-3"), home("codex-5")];
    let bundle = touch(&w.state().join("skill-bundles/closed-1/x"));

    assert_eq!(w.sweep(2 * SETTLE).removed.get(&Kind::Record), None);

    assert!(gone.iter().all(|home| !home.exists()), "{gone:?}");
    assert!(kept.iter().all(|home| home.exists()), "{kept:?}");
    assert!(!bundle.exists());
}

#[cfg(unix)]
#[test]
fn mail_that_cannot_be_listed_counts_as_pending() {
    use std::os::unix::fs::PermissionsExt;
    let set_mode = |dir: &Path, mode| {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    for closed in ["mail/w9/roles", "mail"] {
        let w = World::new();
        let named = touch(&crate::messaging::message::spool_dir(&w.state(), "w9").join("old.md"));
        set_age(&named, 8 * DAY);
        let registry = touch(&w.state().join("herdr-orchestration-w9/x"));
        Mail::to_role(&w.state(), "w9", "opus-1")
            .enqueue("horch", &format!("see {}", named.display()))
            .unwrap();
        let closed = w.state().join(closed);
        set_mode(&closed, 0o000);

        let applied = w.sweep(2 * SETTLE);

        set_mode(&closed, 0o700);
        assert!(registry.exists(), "{}", closed.display());
        assert!(named.exists(), "{}", closed.display());
        assert!(!applied.errors.is_empty(), "{}", closed.display());
    }
}
