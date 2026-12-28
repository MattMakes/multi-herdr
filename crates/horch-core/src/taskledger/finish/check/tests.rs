use std::path::Path;
use std::process::Command;

use super::refused_socket_note;
use crate::taskledger::finish::land::tests::{git, land_note, World, RUN_BRANCH};
use crate::taskledger::finish::{self, CodexSandbox};
#[cfg(unix)]
use crate::test_support::write_warmed;

fn ignore(w: &World, file: &str) {
    let info = w.root.join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("exclude"), format!("{file}\n")).unwrap();
}

#[test]
fn a_codex_workers_check_gets_the_pane_tmpdir_and_codex_does_not() {
    let mut w = World::new("echo \"$TMPDIR\" > check-tmpdir");
    ignore(&w, "check-tmpdir");
    let top = w.root.parent().unwrap().to_path_buf();
    let state = top.join("state");
    let pane_tmp = crate::harness::codex::pane_tmpdir(&state, "opus-1");
    let fake = top.join("codex");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\necho \"${{TMPDIR-unset}}\" > '{}'\n\
             while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
            top.join("codex-tmpdir").display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(Command::new(&fake)
        .args(["--", "true"])
        .status()
        .unwrap()
        .success());
    w.tools.codex = CodexSandbox {
        bin: fake,
        state_root: state,
        personas: vec!["opus".into()],
        pane: None,
    };
    let seen = w.wt.join("check-tmpdir");
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    let read = |p: &Path| std::fs::read_to_string(p).unwrap().trim().to_string();
    assert_eq!(
        read(&seen),
        pane_tmp.to_string_lossy(),
        "the check's TMPDIR"
    );
    assert_ne!(
        read(&top.join("codex-tmpdir")),
        pane_tmp.to_string_lossy(),
        "codex itself must not get the pane TMPDIR"
    );
}

#[cfg(unix)]
#[test]
fn the_check_of_a_codex_worker_gives_codex_an_empty_home_and_removes_it_after() {
    let mut w = World::new("true");
    let top = w.root.parent().unwrap().to_path_buf();
    let seen = top.join("codex-home-seen");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n\
         echo \"$CODEX_HOME holds=$(ls -A \"$CODEX_HOME\")\" > '{}'\n\
         while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
        seen.display()
    );
    let bin = top.join("codex");
    assert!(write_warmed(&bin, &script, &["warm"]).status.success());
    w.tools.codex = CodexSandbox {
        bin,
        state_root: top.join("state"),
        personas: vec!["opus".into()],
        pane: None,
    };

    let r = w.finish();

    assert!(r.complete, "{r:?}");
    let seen = std::fs::read_to_string(seen).unwrap();
    let home = Path::new(seen.strip_suffix(" holds=\n").expect("an empty home"));
    assert_eq!(home.parent(), Some(top.join("state-broker").as_path()));
    assert!(!home.exists(), "{}", home.display());
}

#[test]
fn a_check_that_linux_codex_stops_at_a_unix_socket_names_that_cause() {
    let refused = b"\xff listen: Operation not permitted (os error 1)\n";
    let note = refused_socket_note(true, refused);
    assert!(note.contains("refuses every Unix socket"), "{note}");
    assert!(refused_socket_note(true, b"Error: listen EPERM\n").contains("Unix socket"));
    assert_eq!(refused_socket_note(true, b"assertion failed\n"), "");
    assert_eq!(refused_socket_note(false, refused), "");
}

#[test]
fn trf_16_a_task_with_no_check_runs_the_run_default_check() {
    let mut w = World::shaped(|_| {});
    ignore(&w, "ran-default");
    finish::set_default_check(w.store.conn(), &w.run.run_id, "false").unwrap();
    w.move_run_branch();
    let r = w.finish();
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed", "{note}");
    assert!(note.contains("`false` failed"), "{note}");

    finish::set_default_check(w.store.conn(), &w.run.run_id, "touch ran-default").unwrap();
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert!(w.wt.join("ran-default").exists(), "the default check ran");
    assert_eq!(w.row().status, "landed");
}

#[test]
fn trf_16_the_task_check_wins_over_the_run_default() {
    let mut w = World::new("true");
    finish::set_default_check(w.store.conn(), &w.run.run_id, "false").unwrap();
    w.move_run_branch();
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert_eq!(w.row().status, "landed");
}

#[test]
fn trf_17_land_refuses_a_task_with_no_check() {
    let mut w = World::shaped(|_| {});
    let tip = w.head();
    let r = w.finish();
    assert!(!r.complete, "{r:?}");
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "no check");
    assert!(note.contains("`**Check:** none`"), "{note}");
    assert!(note.contains("run new --check"), "{note}");
    assert_eq!(w.row().status, "open", "nothing landed");
    assert_eq!(w.head(), tip);
    assert_ne!(git(&w.root, &["rev-parse", RUN_BRANCH]), tip);
}

#[test]
fn fu_a14_check_none_beats_the_run_default_check() {
    let mut w = World::shaped(|t| t.check_none = true);
    finish::set_default_check(w.store.conn(), &w.run.run_id, "touch ran-default").unwrap();
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert!(!w.wt.join("ran-default").exists(), "the run default ran");
    assert_eq!(w.row().status, "landed");
}

#[test]
fn fu_a14_a_task_check_beats_check_none() {
    let mut w = World::shaped(|t| {
        t.check_none = true;
        t.land_check = Some("touch ran-task".into());
    });
    ignore(&w, "ran-task");
    finish::set_default_check(w.store.conn(), &w.run.run_id, "touch ran-default").unwrap();
    assert!(w.finish().complete);
    assert!(w.wt.join("ran-task").exists(), "the task check ran");
    assert!(!w.wt.join("ran-default").exists(), "the run default ran");
}

#[test]
fn trf_17_a_ticket_with_check_none_lands_without_a_check() {
    let mut w = World::shaped(|t| t.check_none = true);
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert_eq!(w.row().status, "landed");
}
