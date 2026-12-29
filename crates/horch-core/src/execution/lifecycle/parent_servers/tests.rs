use super::*;
#[cfg(unix)]
use crate::execution::lifecycle::tests::broker_pane;
use crate::execution::lifecycle::tests::report_brief;
use crate::execution::ReportTarget;
#[cfg(unix)]
use crate::harness::HarnessKind;
#[cfg(unix)]
use crate::runtime::MapEnv;
#[cfg(unix)]
use crate::vcs::outside_root;

#[test]
fn a_report_request_maps_to_1_horch_command() {
    let text = || "x".to_string();
    assert_eq!(
        report_args(&report::Request::Progress { text: text() }),
        ["ledger", "progress", "x"]
    );
    assert_eq!(
        report_args(&report::Request::Tell {
            to: "orchestrator".into(),
            text: text()
        }),
        ["tell", "orchestrator", "x"]
    );
    assert_eq!(
        report_args(&report::Request::Done { text: text() }),
        ["done", "x"]
    );
    assert_eq!(
        report_target(&report_brief(ReportTarget::Orchestrator)).as_deref(),
        Some("orchestrator")
    );
    assert_eq!(report_target(&report_brief(ReportTarget::None)), None);
}

#[cfg(unix)]
#[test]
fn the_parent_serves_the_report_socket_only_for_report() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
    ctx.paths.state_root = tmp.path().to_path_buf();
    let brief = report_brief(ReportTarget::Orchestrator);
    let env = vec![(
        "PATH".to_string(),
        tmp.path().to_string_lossy().into_owned(),
    )];
    let mut t = Teammate::default();
    assert!(start_report_server(&ctx, &brief, &t, "w9", &env)
        .unwrap()
        .is_none());

    t.horch_access = HorchAccess::Report;
    let server = start_report_server(&ctx, &brief, &t, "w9", &env)
        .unwrap()
        .unwrap();
    let path = report::socket_path(tmp.path(), "r1");
    assert_eq!(server.path(), path);
    let err = report::send(
        &path,
        &report::Request::Tell {
            to: "sonnet-1".into(),
            text: "x".into(),
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("only to orchestrator"), "{err}");
    let err = report::send(&path, &report::Request::Progress { text: "x".into() }).unwrap_err();
    assert!(err.to_string().contains("running horch"), "{err}");
    drop(server);
    assert!(!path.exists());
}

#[cfg(unix)]
#[test]
fn a_report_pane_reads_only_the_spooled_messages_of_its_role() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
    ctx.paths.state_root = tmp.path().to_path_buf();
    let brief = report_brief(ReportTarget::Orchestrator);
    let t = Teammate {
        horch_access: HorchAccess::Report,
        ..Teammate::default()
    };
    let add = |workspace: &str, to: &str| {
        let dir = message::spool_dir(tmp.path(), workspace);
        let path = message::spool(&dir, workspace, "orchestrator", to, "long text").unwrap();
        path.file_name().unwrap().to_str().unwrap().to_string()
    };
    let mine = add("w9", &brief.role);
    let other = add("w9", "sonnet-9");
    let elsewhere = add("w8", &brief.role);
    let _server = start_report_server(&ctx, &brief, &t, "w9", &[])
        .unwrap()
        .unwrap();
    let socket = report::socket_path(tmp.path(), "r1");
    let read = |name: &str| {
        let name = name.to_string();
        report::send(&socket, &report::Request::Message { name })
    };

    assert_eq!(read(&mine).unwrap().as_deref(), Some("long text"));
    for name in [other, elsewhere, "../w8/x.md".into()] {
        assert!(read(&name).is_err(), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn the_parent_serves_the_broker_only_for_a_sandboxed_full_worker() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let mut ctx = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
    ctx.paths.state_root = tmp.path().join("state");
    ctx.paths.ledger_db = tmp.path().join("ledger.sqlite3");
    let socket = tmp.path().join("state-broker/r1.sock");
    let mut brief = report_brief(ReportTarget::Orchestrator);
    let mut t = Teammate {
        agent: HarnessKind::Claude,
        sandbox: Some(serde_json::Map::new()),
        ..Teammate::default()
    };
    let root = broker::worktree_root(&socket).unwrap();
    let pane = start_broker(&ctx, &brief, &t, None, &[]).unwrap().unwrap();
    let commit = r#"{"verb": "commit", "message": "m", "paths": ["a"]}"#;
    let reply = ask_broker(&socket, commit);
    assert!(reply.error.unwrap().contains("has no task in the ledger"));
    assert!(!ctx.paths.ledger_db.exists(), "no ledger is made");
    drop(pane);

    brief.worker_id = Some("w1".into());
    let pane = start_broker(&ctx, &brief, &t, None, &[]).unwrap().unwrap();
    assert_eq!(pane.0.path(), socket);
    assert!(root.is_dir());
    let reply = ask_broker(&socket, r#"{"verb": "land_rebase"}"#);
    assert!(reply.error.unwrap().contains("no worker w1"));
    let reply = ask_broker(&socket, r#"{"verb": "spawn"}"#);
    assert!(reply.error.unwrap().contains("not a broker request"));
    drop(pane);
    assert!(!socket.exists());
    assert!(!root.exists(), "an empty root is removed");

    t.sandbox = None;
    assert!(start_broker(&ctx, &brief, &t, None, &[]).unwrap().is_none());
    assert!(!root.exists());
}

#[cfg(unix)]
#[test]
fn the_group_root_is_open_during_the_pane_and_stays_while_it_has_a_worktree() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let (ctx, brief, teammate, _) = broker_pane(tmp.path());
    let root = outside_root::of_group(&ctx.paths.state_root, "run", "pair").unwrap();

    let pane = start_broker(&ctx, &brief, &teammate, Some(&root), &[]).unwrap();
    assert!(root.is_dir());
    drop(pane);
    assert!(!root.exists());

    let pane = start_broker(&ctx, &brief, &teammate, Some(&root), &[]).unwrap();
    std::fs::create_dir(root.join("G-pair")).unwrap();
    drop(pane);
    assert!(root.join("G-pair").is_dir());
}

#[cfg(unix)]
#[test]
fn a_worktree_that_is_left_in_the_root_of_the_pane_is_kept() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let (ctx, brief, teammate, root) = broker_pane(tmp.path());
    let pane = start_broker(&ctx, &brief, &teammate, None, &[]).unwrap();
    std::fs::create_dir(root.join("T1-left")).unwrap();

    drop(pane);

    assert!(root.join("T1-left").is_dir());
    assert!(start_broker(&ctx, &brief, &teammate, None, &[])
        .unwrap()
        .is_some());
}

#[cfg(unix)]
#[test]
fn a_broker_does_not_start_with_a_worktree_root_that_is_a_symlink() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let (ctx, brief, teammate, root) = broker_pane(tmp.path());
    std::fs::create_dir_all(root.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(tmp.path(), &root).unwrap();

    let error = start_broker(&ctx, &brief, &teammate, None, &[])
        .err()
        .unwrap();

    assert!(error.to_string().contains("not a plain folder"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_command_of_the_pane_runs_in_the_parent_with_the_environment_of_the_brief() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let (mut ctx, brief, teammate, _) = broker_pane(tmp.path());
    let script = "#!/bin/sh\necho \"$HORCH_ROLE|$HORCH_BROKER_SOCKET|$HORCH_BROKER_PARENT|$*\"\n\
                  echo why >&2\nexit 3\n";
    ctx.bins.horch_exe = tmp.path().join("horch");
    std::fs::write(&ctx.bins.horch_exe, script).unwrap();
    crate::runtime::process::make_executable(&ctx.bins.horch_exe).unwrap();
    let env = [("HORCH_ROLE".to_string(), brief.role.clone())];
    let _pane = start_broker(&ctx, &brief, &teammate, None, &env).unwrap();
    let socket = broker_socket(&ctx, &brief, &teammate).unwrap();

    let line = r#"{"verb": "horch", "args": ["ledger", "progress", "step 1"]}"#;
    let reply = serde_json::to_value(ask_broker(&socket, line)).unwrap();

    let parent = socket.display();
    let stdout = format!("{}||{parent}|ledger progress step 1\n", brief.role);
    assert_eq!(
        reply,
        serde_json::json!({"ok": true, "code": 3, "stdout": stdout, "stderr": "why\n"})
    );
}

#[cfg(unix)]
#[test]
fn a_new_pane_removes_the_old_files_of_a_pane_that_ended() {
    let tmp = tempfile::Builder::new()
        .tempdir_in("/tmp")
        .or_else(|_| tempfile::tempdir())
        .unwrap();
    let (ctx, brief, teammate, _) = broker_pane(tmp.path());
    let socket = broker_socket(&ctx, &brief, &teammate).unwrap();
    let folder = socket.parent().unwrap();
    crate::fsx::ensure_private_dir(folder).unwrap();
    let old = std::time::SystemTime::now() - 2 * LEFT_FILES_AGE;
    for name in ["ended", "live", "new"] {
        let files = folder.join(format!("{name}.files"));
        std::fs::create_dir(&files).unwrap();
        std::fs::write(files.join("file-1.md"), "text").unwrap();
        if name != "new" {
            let opened = std::fs::File::open(&files).unwrap();
            opened.set_modified(old).unwrap();
        }
    }
    let _live = std::os::unix::net::UnixListener::bind(folder.join("live.sock")).unwrap();

    let _pane = start_broker(&ctx, &brief, &teammate, None, &[]).unwrap();

    let is_there = |name: &str| folder.join(format!("{name}.files")).exists();
    assert_eq!(["ended", "live", "new"].map(is_there), [false, true, true]);
}

#[cfg(unix)]
fn shell(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]);
    command
}

#[cfg(unix)]
fn wait_for_the_end_of_the_group_named_in(message: &str) {
    let named = message.split_once("(PID ").unwrap().1;
    let pid: libc::pid_t = named.split_once(')').unwrap().0.parse().unwrap();
    // SAFETY: signal 0 sends nothing and touches no memory; `-pid` names a process group.
    while unsafe { libc::kill(-pid, 0) } == 0 {
        std::thread::sleep(POLL);
    }
}

#[cfg(unix)]
#[test]
fn a_command_past_its_limit_ends_with_its_children_and_says_what_to_do() {
    let tmp = tempfile::tempdir().unwrap();
    let late = tmp.path().join("late");
    let script = format!("(sleep 600; echo x > '{}') & wait", late.display());
    let limit = Duration::from_millis(300);

    let why = output_within(
        shell(&script),
        tmp.path(),
        "tell x",
        limit,
        &Stop::default(),
        STOP_WAIT,
    );

    let why = why.unwrap_err().to_string();
    assert!(why.contains("horch tell x ran past its limit"), "{why}");
    assert!(why.contains("horch ledger status"), "{why}");
    wait_for_the_end_of_the_group_named_in(&why);
    assert!(!late.exists());
}

#[cfg(unix)]
#[test]
fn the_end_of_the_pane_waits_for_a_command_and_never_cuts_it() {
    let tmp = tempfile::tempdir().unwrap();
    let stop = Stop::new(true.into());
    let (soon, later) = (tmp.path().join("soon"), tmp.path().join("later"));
    let go = tmp.path().join("go");
    let write_soon = shell(&format!("sleep 0.3; echo x > '{}'", soon.display()));
    let write_after_go = shell(&format!(
        "while [ -d '{}' ] && [ ! -e '{}' ]; do sleep 0.05; done; echo x > '{}'",
        tmp.path().display(),
        go.display(),
        later.display()
    ));

    let ended = output_within(write_soon, tmp.path(), "a", COMMAND_LIMIT, &stop, STOP_WAIT);
    assert!(ended.unwrap().status.success());
    assert!(soon.exists());

    let wait = Duration::from_millis(100);
    let left = output_within(write_after_go, tmp.path(), "b", COMMAND_LIMIT, &stop, wait);
    let why = left.unwrap_err().to_string();
    assert!(why.contains("goes on without its parent"), "{why}");
    assert!(!later.exists());
    std::fs::write(&go, "").unwrap();
    wait_for_the_end_of_the_group_named_in(&why);
    assert!(later.exists());
}

#[cfg(unix)]
#[test]
fn a_command_still_prints_and_goes_on_after_its_parent_ended() {
    let tmp = tempfile::tempdir().unwrap();
    let parent = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "execution::lifecycle::parent_servers::tests::parent_that_leaves_its_command",
            "--ignored",
            "--test-threads=1",
        ])
        .env("HORCH_TEST_LEFT_COMMAND", tmp.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&parent.stdout);
    assert!(
        parent.status.success() && said.contains("1 passed"),
        "{said}"
    );

    let ended = tmp.path().join("ended");
    let until = Instant::now() + Duration::from_secs(120);
    while !ended.exists() && Instant::now() < until {
        std::thread::sleep(POLL);
    }

    assert!(ended.exists(), "the command did not reach its end");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("printed")).unwrap(),
        "0 0\n"
    );
}

#[cfg(unix)]
#[test]
#[ignore = "run by a_command_still_prints_and_goes_on_after_its_parent_ended, as the parent"]
fn parent_that_leaves_its_command() {
    let folder = PathBuf::from(std::env::var_os("HORCH_TEST_LEFT_COMMAND").unwrap());
    let mut command = shell(
        "trap '' PIPE
         while kill -0 \"$PPID\" 2>/dev/null; do sleep 0.05; done
         /bin/echo out; out=$?
         /bin/echo err >&2; err=$?
         echo \"$out $err\" > printed
         echo x > ended",
    );
    command.current_dir(&folder);
    let wait = Duration::from_millis(100);

    let left = output_within(
        command,
        &folder,
        "a",
        COMMAND_LIMIT,
        &Stop::new(true.into()),
        wait,
    );

    let why = left.unwrap_err().to_string();
    assert!(why.contains("goes on without its parent"), "{why}");
}

#[test]
#[cfg(unix)]
fn a_finish_gets_the_time_of_the_longest_check_of_a_task() {
    let words = |args: &[&str]| -> Vec<String> { args.iter().map(|a| a.to_string()).collect() };
    let finish = limit_of(&words(&["ledger", "finish", "--rereview"]));
    assert!(finish > 3 * MAX_CHECK_TIMEOUT);
    assert_eq!(limit_of(&words(&["ledger", "done", "x"])), COMMAND_LIMIT);
    assert_eq!(limit_of(&words(&["inbox"])), COMMAND_LIMIT);
}

#[cfg(unix)]
fn ask_broker(socket: &Path, line: &str) -> broker::Reply {
    use std::io::{BufRead, BufReader, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
    stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).unwrap();
    serde_json::from_str(&reply).unwrap()
}

#[test]
fn mut_02_the_report_target_follows_the_controller_and_report_to() {
    let mut brief = report_brief(ReportTarget::Orchestrator);
    assert_eq!(report_target(&brief).as_deref(), Some("orchestrator"));
    brief.report_to = ReportTarget::None;
    assert_eq!(report_target(&brief), None, "report_to none");
    brief.controller = Some("skill-importer-1".into());
    assert_eq!(
        report_target(&brief).as_deref(),
        Some("skill-importer-1"),
        "a controller"
    );
}
