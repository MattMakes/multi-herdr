use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use horch_core::taskledger::schema;
use horch_core::taskledger::store::{self, Store};
use rusqlite::Connection;

const DOWNGRADE_TO_V6: &str = "
DROP INDEX workers_by_project;
ALTER TABLE workers DROP COLUMN project_root;
DROP TABLE schema_moves;
DROP INDEX workers_by_run;
DROP INDEX workers_by_task;
DROP INDEX workers_by_target;
DROP INDEX workers_by_role;
DROP INDEX workers_by_status;
DROP INDEX checks_by_worker;
DROP INDEX tasks_by_parent;
DROP INDEX worktrees_by_task;
DROP INDEX outbox_by_run;
DROP TABLE task_loops;
DROP TABLE task_gates;
DROP TABLE task_commits;
DROP TABLE worktree_group_tasks;
DROP INDEX worktrees_one_open_group;
ALTER TABLE worktrees DROP COLUMN group_name;
ALTER TABLE tasks DROP COLUMN worktree_group;
DROP TABLE search_hits;
DROP TABLE searches;
DROP TABLE run_merges;
DROP TABLE compactions;
DROP TABLE task_changed_files;
DROP TABLE task_conflicts;
DROP TABLE run_states;
DROP TABLE task_waits;
DROP TABLE run_files;
DROP INDEX events_by_mail;
ALTER TABLE events DROP COLUMN mail_id;
ALTER TABLE events DROP COLUMN from_role;
ALTER TABLE events DROP COLUMN to_role;
ALTER TABLE events DROP COLUMN ref_path;
ALTER TABLE workers DROP COLUMN controller_worker_id;
ALTER TABLE workers DROP COLUMN brief_path;
ALTER TABLE workers DROP COLUMN requested_persona;
ALTER TABLE workers DROP COLUMN substituted_from;
ALTER TABLE workers DROP COLUMN substitution_reason;
ALTER TABLE tasks DROP COLUMN supersedes_task_id;
ALTER TABLE runs DROP COLUMN auto_spawn_paused;
ALTER TABLE runs DROP COLUMN auto_spawn_paused_reason;
ALTER TABLE runs DROP COLUMN auto_merge;
ALTER TABLE runs DROP COLUMN merge_method;
ALTER TABLE runs DROP COLUMN pr_merged_at;
ALTER TABLE runs DROP COLUMN pr_merge_commit;
ALTER TABLE outbox DROP COLUMN dropped_at;
ALTER TABLE task_steps DROP COLUMN answers_path;
ALTER TABLE tasks DROP COLUMN category;
DROP TABLE skill_steps;
ALTER TABLE runs DROP COLUMN title;
ALTER TABLE tasks DROP COLUMN skills;
ALTER TABLE workers DROP COLUMN backend;
DROP INDEX session_records_by_slug;
DROP TABLE session_records;
DROP INDEX outbox_undelivered;
DROP TABLE outbox;
DROP INDEX run_gates_by_tip;
DROP TABLE run_gates;
ALTER TABLE tasks DROP COLUMN work_kind;
ALTER TABLE tasks DROP COLUMN review_mode;
ALTER TABLE tasks DROP COLUMN ticket_snapshot;
ALTER TABLE tasks DROP COLUMN ticket_sha;
ALTER TABLE tasks DROP COLUMN check_none;
ALTER TABLE runs DROP COLUMN default_check;
ALTER TABLE runs DROP COLUMN pr_declined_reason;
ALTER TABLE runs DROP COLUMN orchestrator_stopped_at;
ALTER TABLE runs DROP COLUMN orchestrator_respawns;
ALTER TABLE runs DROP COLUMN last_respawn_at;
ALTER TABLE workers DROP COLUMN handoff_path;
ALTER TABLE workers DROP COLUMN target_task_id;
PRAGMA user_version = 6;";

fn version_6_file(path: &Path) {
    assert_eq!(
        schema::VERSION,
        17,
        "update DOWNGRADE_TO_V6 for the new version (version 8 needs no undo: it builds task_steps again from its rows)"
    );
    drop(Store::open(path).unwrap());
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(DOWNGRADE_TO_V6).unwrap();
    conn.execute("INSERT INTO projects VALUES ('p', '/r', 'now')", [])
        .unwrap();
}

fn user_version(path: &Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

fn backups(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("ledger.v") && n.contains("-backup-"))
        .collect();
    names.sort();
    names
}

const DOWNGRADE_TO_V15: &str = "
    DROP INDEX workers_by_project; ALTER TABLE workers DROP COLUMN project_root;
    DROP TABLE task_loops; DROP TABLE task_gates;
    DROP TABLE schema_moves; PRAGMA user_version = 15;";

const TEST_THAT_OPENS_THE_LEDGER: &str =
    "trf_48_ledger_guard::opens_the_ledger_of_its_home_when_another_test_runs_it";

#[test]
#[ignore = "the other tests of this file run it in a copy of this test binary"]
fn opens_the_ledger_of_its_home_when_another_test_runs_it() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    Store::open(&store::default_path(&home)).unwrap();
}

struct Computer {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Computer {
    fn with_a_shared_ledger_of_the_previous_schema() -> Computer {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let computer = Computer { _tmp: tmp, root };
        let ledger = computer.ledger();
        drop(Store::open(&ledger).unwrap());
        let conn = Connection::open(&ledger).unwrap();
        conn.execute_batch(DOWNGRADE_TO_V15).unwrap();
        computer
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn ledger(&self) -> PathBuf {
        store::default_path(&self.home())
    }

    fn copy_of_this_build(&self, place: &str) -> PathBuf {
        let copy = self.root.join(place);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        copy
    }

    fn install_another_build(&self) {
        let installed = self.copy_of_this_build("home/.local/bin/horch");
        let mut content = std::fs::OpenOptions::new()
            .append(true)
            .open(installed)
            .unwrap();
        content.write_all(b"another build").unwrap();
    }

    fn open_the_ledger_with(&self, horch: &Path, envs: &[(&str, &OsStr)]) -> Output {
        Command::new(horch)
            .args(["--exact", TEST_THAT_OPENS_THE_LEDGER, "--ignored"])
            .current_dir(&self.root)
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", "/usr/bin:/bin")
            .env("HORCH_LEDGER_DB", self.ledger())
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_DATA_DIR", self.root.join("data"))
            .envs(envs.iter().copied())
            .output()
            .unwrap()
    }

    fn assert_refuses(&self, horch: &Path) {
        let out = self.open_the_ledger_with(horch, &[]);
        let said = said(&out);
        assert_eq!(user_version(&self.ledger()), 15, "{said}");
        assert!(!out.status.success(), "{said}");
        for part in [
            horch.to_str().unwrap(),
            self.ledger().to_str().unwrap(),
            "HORCH_LEDGER_DB=<scratch file>",
            "HORCH_ALLOW_LEDGER_MIGRATE=1",
        ] {
            assert!(said.contains(part), "missing {part:?} in {said}");
        }
    }

    fn assert_upgrades(&self, horch: &Path, envs: &[(&str, &OsStr)]) {
        let out = self.open_the_ledger_with(horch, envs);
        assert!(out.status.success(), "{}", said(&out));
        assert_eq!(user_version(&self.ledger()), schema::VERSION);
    }
}

fn said(out: &Output) -> String {
    let text = [out.stdout.as_slice(), &out.stderr].concat();
    String::from_utf8_lossy(&text).into_owned()
}

#[cfg(unix)]
#[test]
fn trf_48_a_copied_build_refuses_to_upgrade_the_shared_ledger() {
    let computer = Computer::with_a_shared_ledger_of_the_previous_schema();
    let copy = computer.copy_of_this_build("scratchpad/horch-before");
    computer.assert_refuses(&copy);
    computer.install_another_build();
    computer.assert_refuses(&copy);
    let allow = [("HORCH_ALLOW_LEDGER_MIGRATE", OsStr::new("0"))];
    computer.open_the_ledger_with(&copy, &allow);
    assert_eq!(user_version(&computer.ledger()), 15);
    let allow = [("HORCH_ALLOW_LEDGER_MIGRATE", OsStr::new("1"))];
    computer.assert_upgrades(&copy, &allow);
}

#[cfg(unix)]
#[test]
fn trf_48_a_copy_on_its_own_path_is_not_the_installed_horch() {
    let computer = Computer::with_a_shared_ledger_of_the_previous_schema();
    let copy = computer.copy_of_this_build("scratchpad/horch");
    let path = [("PATH", copy.parent().unwrap().as_os_str())];
    let out = computer.open_the_ledger_with(&copy, &path);
    assert_eq!(user_version(&computer.ledger()), 15, "{}", said(&out));
}

#[cfg(unix)]
#[test]
fn trf_48_the_installed_horch_upgrades_the_shared_ledger() {
    let computer = Computer::with_a_shared_ledger_of_the_previous_schema();
    let installed = computer.copy_of_this_build("home/.local/bin/horch");
    computer.assert_upgrades(&installed, &[]);
}

#[cfg(unix)]
#[test]
fn trf_48_the_build_that_was_just_installed_upgrades_the_shared_ledger() {
    let computer = Computer::with_a_shared_ledger_of_the_previous_schema();
    let source = computer.copy_of_this_build("unpacked-release/horch");
    computer.copy_of_this_build("home/.local/bin/horch");
    computer.assert_upgrades(&source, &[]);
}

#[cfg(unix)]
#[test]
fn trf_48_a_horch_installed_in_another_folder_upgrades_the_shared_ledger() {
    let computer = Computer::with_a_shared_ledger_of_the_previous_schema();
    let installed = computer.copy_of_this_build("tools/horch");
    let folder = installed.parent().unwrap();
    std::fs::write(folder.join("herdr-fleet"), "").unwrap();
    computer.assert_upgrades(&installed, &[("PATH", folder.as_os_str())]);
}

#[test]
fn trf_48_every_build_upgrades_a_scratch_ledger() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".horch").join("ledger.sqlite3");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    version_6_file(&path);
    Store::open(&path).unwrap();
    assert_eq!(user_version(&path), schema::VERSION);
}

#[test]
fn trf_48_migration_writes_a_backup_and_keeps_3() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    version_6_file(&path);
    let older = [
        "ledger.v4-backup-20240101T000000Z.sqlite3",
        "ledger.v5-backup-20250101T000000Z.sqlite3",
        "ledger.v6-backup-20260101T000000Z.sqlite3",
    ];
    for name in older {
        std::fs::write(dir.path().join(name), b"old").unwrap();
    }
    std::fs::write(dir.path().join("ledger.v6-notes.txt"), b"x").unwrap();

    Store::open(&path).unwrap();

    let names = backups(dir.path());
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!(&names[..2], &older[1..]);
    let new = &names[2];
    assert!(new.starts_with("ledger.v6-backup-2"), "{new}");
    assert!(new.ends_with("Z.sqlite3"), "{new}");
    let stamp = &new["ledger.v6-backup-".len()..new.len() - ".sqlite3".len()];
    assert_eq!(stamp.len(), 16, "{stamp}");
    assert_eq!(&stamp[8..9], "T", "{stamp}");
    let copy = dir.path().join(new);
    assert_eq!(user_version(&copy), 6);
    let rows: i64 = Connection::open(&copy)
        .unwrap()
        .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    assert!(dir.path().join("ledger.v6-notes.txt").exists());

    let fresh_dir = tempfile::tempdir().unwrap();
    let fresh = fresh_dir.path().join("ledger.sqlite3");
    Store::open(&fresh).unwrap();
    Store::open(&fresh).unwrap();
    assert_eq!(backups(fresh_dir.path()), Vec::<String>::new());
}

#[test]
fn trf_48_newer_schema_error_names_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", schema::VERSION + 1)
        .unwrap();
    drop(conn);

    let text = format!("{:#}", Store::open(&path).err().unwrap());
    assert!(text.contains("newer or development horch"), "{text}");
    assert!(text.contains("horch self-update"), "{text}");
    assert!(!text.contains("backup"), "{text}");
    assert_eq!(text.lines().count(), 2, "{text}");

    for (name, version) in [
        ("ledger.v6-backup-20261106T000200Z.sqlite3", 6),
        ("ledger.v5-backup-20251106T000200Z.sqlite3", 5),
    ] {
        let copy = Connection::open(dir.path().join(name)).unwrap();
        copy.execute_batch("CREATE TABLE t (x)").unwrap();
        copy.pragma_update(None, "user_version", version).unwrap();
    }
    let text = format!("{:#}", Store::open(&path).err().unwrap());
    let newest: PathBuf = dir.path().join("ledger.v6-backup-20261106T000200Z.sqlite3");
    assert!(text.contains(newest.to_str().unwrap()), "{text}");
    assert!(!text.contains("20251106"), "{text}");
    assert!(text.contains("horch self-update"), "{text}");
    assert!(text.contains("newer or development horch"), "{text}");
    assert_eq!(text.lines().count(), 2, "{text}");
}
