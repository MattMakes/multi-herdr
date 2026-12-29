use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};

use super::schema;

pub const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

const OPEN_LOCK_STALE_AFTER: Duration = Duration::from_secs(5 * 60);

const OPEN_LOCK_NAME: &str = "task-ledger-open";

pub fn default_path(home: &Path) -> PathBuf {
    home.join(".horch").join("ledger.sqlite3")
}

pub const ALLOW_MIGRATE_ENV: &str = "HORCH_ALLOW_LEDGER_MIGRATE";

pub fn is_dev_build(exe: &Path) -> bool {
    let parts: Vec<&std::ffi::OsStr> = exe
        .parent()
        .map(|dir| dir.iter().collect())
        .unwrap_or_default();
    let is = |i: usize, words: &[&str]| {
        parts
            .get(i)
            .is_some_and(|p| words.iter().any(|w| p == &std::ffi::OsStr::new(w)))
    };
    (0..parts.len()).any(|i| {
        parts[i] == "target"
            && (is(i + 1, &["debug", "release"]) || is(i + 2, &["debug", "release", "deps"]))
    })
}

pub fn is_shared_ledger(ledger: &Path, passwd_home: &Path) -> bool {
    ledger == default_path(passwd_home)
}

pub fn migrate_refusal(
    exe: &Path,
    ledger: &Path,
    passwd_home: Option<&Path>,
    allow: Option<&str>,
    from: i64,
) -> Option<String> {
    let shared = passwd_home.is_some_and(|home| is_shared_ledger(ledger, home));
    if !shared || !is_dev_build(exe) || allow == Some("1") {
        return None;
    }
    Some(format!(
        "the development build {exe} refuses to migrate the shared task ledger {ledger} \
         from schema version {from} to {to}, because the installed horch would then refuse it.\n\
         Set HORCH_LEDGER_DB=<scratch file> to use a scratch ledger, \
         or set {ALLOW_MIGRATE_ENV}=1 to migrate the shared ledger.",
        exe = exe.display(),
        ledger = ledger.display(),
        to = schema::VERSION,
    ))
}

#[cfg(unix)]
pub fn passwd_home() -> Option<PathBuf> {
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    // SAFETY: `passwd` is plain data; all-zero bytes are a valid value.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call, and `buf.len()` is the
    // size of `buf`. The strings in `pw` point into `buf`, which outlives them.
    let rc = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &mut pw,
            buf.as_mut_ptr(),
            buf.len(),
            &mut out,
        )
    };
    if rc != 0 || out.is_null() || pw.pw_dir.is_null() {
        return None;
    }
    // SAFETY: getpwuid_r succeeded, so `pw_dir` is a NUL-terminated string in `buf`.
    let dir = unsafe { CStr::from_ptr(pw.pw_dir) };
    Some(PathBuf::from(OsStr::from_bytes(dir.to_bytes())))
}

#[cfg(not(unix))]
pub fn passwd_home() -> Option<PathBuf> {
    None
}

pub fn lockout_refusal(ledger: &Path, from: i64, live: &[String]) -> Option<String> {
    if live.is_empty() {
        return None;
    }
    Some(format!(
        "this horch does not migrate the task ledger {ledger} from schema version {from} to {to} \
         now: a horch process of a running fleet could not use the ledger after that.\n{live}\n\
         Run the command again when they have ended, \
         or set {ALLOW_MIGRATE_ENV}=1 to migrate the ledger now.",
        ledger = ledger.display(),
        to = schema::VERSION,
        live = live
            .iter()
            .map(|name| format!("  - {name}"))
            .collect::<Vec<_>>()
            .join("\n"),
    ))
}

pub fn pending_lockout(ledger: &Path) -> Result<Vec<String>> {
    if !ledger.exists() {
        return Ok(Vec::new());
    }
    let store = Store::connect_read_only(ledger)?;
    let from: i64 = store
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))?;
    schema::locked_out(&store.conn, from)
}

pub fn running(ledger: &Path) -> Result<Vec<String>> {
    if !ledger.exists() {
        return Ok(Vec::new());
    }
    schema::running(&Store::connect_read_only(ledger)?.conn)
}

fn guard(conn: &Connection, ledger: &Path, from: i64) -> Result<()> {
    use crate::runtime::{EnvSource, ProcessEnv};
    if ProcessEnv.var(ALLOW_MIGRATE_ENV).as_deref() != Some("1") {
        if let Some(text) = lockout_refusal(ledger, from, &schema::locked_out(conn, from)?) {
            anyhow::bail!(text);
        }
    }
    let Some(exe) = ProcessEnv.current_exe() else {
        return Ok(());
    };
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let home = passwd_home();
    let shared = home.as_deref().map(|h| real(&default_path(h)));
    let ledger = real(ledger);
    let allow = ProcessEnv.var(ALLOW_MIGRATE_ENV);
    let home = home.filter(|_| shared.as_deref() == Some(ledger.as_path()));
    let shown = home.as_deref().map(default_path).unwrap_or(ledger);
    match migrate_refusal(&exe, &shown, home.as_deref(), allow.as_deref(), from) {
        Some(text) => anyhow::bail!(text),
        None => Ok(()),
    }
}

fn journal_mode(conn: &Connection) -> Result<String> {
    conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .context("reading the task ledger journal mode")
}

fn open_lock(path: &Path) -> Result<crate::fsx::DirLockGuard> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    crate::fsx::DirLock::acquire(dir, OPEN_LOCK_NAME, OPEN_LOCK_STALE_AFTER, BUSY_TIMEOUT)
        .with_context(|| format!("locking task ledger initialization for {}", path.display()))
}

pub struct Store {
    conn: Connection,
    path: PathBuf,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let mut conn = Connection::open(path)
            .with_context(|| format!("opening the task ledger {}", path.display()))?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        let _open_lock = if journal_mode(&conn)? == "wal" {
            None
        } else {
            Some(open_lock(path)?)
        };
        if journal_mode(&conn)? != "wal" {
            let _: String = conn
                .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
                .context("setting the task ledger journal mode to WAL")?;
        }
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        schema::migrate_guarded(&mut conn, &|tx, from| guard(tx, path, from))
            .context("migrating the task ledger schema")?;
        Ok(Store {
            conn,
            path: path.to_path_buf(),
        })
    }

    pub fn open_read_only(path: &Path) -> Result<Store> {
        let store = Store::connect_read_only(path)?;
        let version: i64 = store
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .with_context(|| format!("reading the schema version of {}", path.display()))?;
        if version == schema::VERSION || schema::is_usable_newer(&store.conn, version)? {
            return Ok(store);
        }
        drop(store);
        upgrade_for_readers(path, version)?;
        Store::connect_read_only(path)
    }

    fn connect_read_only(path: &Path) -> Result<Store> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .with_context(|| format!("opening the task ledger {} read-only", path.display()))?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        Ok(Store {
            conn,
            path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn immediate<T>(&mut self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .context("taking the task ledger's write lock")?;
        let out = f(&tx)?;
        tx.commit().context("committing to the task ledger")?;
        Ok(out)
    }
}

static REFUSED_UPGRADES: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn upgrade_for_readers(path: &Path, from: i64) -> Result<()> {
    let ledger = path.display();
    let known = schema::VERSION;
    anyhow::ensure!(
        from < known,
        "the task ledger {ledger} is schema version {from} and this horch reads only up to \
         schema version {known}: run `horch self-update`, then try again"
    );
    guard(&Store::connect_read_only(path)?.conn, path, from)?;
    let mut refused = REFUSED_UPGRADES
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if !refused.contains(path) && upgrade(path).is_ok() {
        return Ok(());
    }
    refused.insert(path.to_path_buf());
    anyhow::bail!(
        "the task ledger {ledger} is schema version {from} and this horch needs schema version \
         {known}, but horch cannot upgrade the file: make the file and its folder writable, then \
         run `horch ledger status`, which upgrades the ledger or prints the cause"
    )
}

fn upgrade(path: &Path) -> Result<()> {
    let writable = !Connection::open(path)?.is_readonly("main")?;
    anyhow::ensure!(writable, "{} is read-only", path.display());
    Store::open(path).map(drop)
}

pub fn optional<T>(r: rusqlite::Result<T>) -> Result<Option<T>> {
    Ok(r.optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn open_creates_the_file_and_the_tables() {
        let dir = temp();
        let path = dir.path().join("sub").join("ledger.sqlite3");
        let store = Store::open(&path).unwrap();
        assert!(path.exists());
        let n: i64 = store
            .conn()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN \
                 ('projects','runs','tasks','task_deps','task_files','workers','checks',\
                  'stops','worktrees','events','task_steps','import_raw','import_findings')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 13);
        let v: i64 = store
            .conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, schema::VERSION);
        drop(store);
        Store::open(&path).unwrap();
    }

    #[test]
    fn read_only_open_reads_without_accepting_a_write() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        let store = Store::open_read_only(&path).unwrap();
        let version: i64 = store
            .conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, schema::VERSION);
        assert!(store.conn().execute("PRAGMA user_version = 0", []).is_err());
    }

    fn schema_13_ledger(dir: &tempfile::TempDir) -> PathBuf {
        let path = dir.path().join("ledger.sqlite3");
        Connection::open(&path)
            .unwrap()
            .execute_batch(include_str!(
                "../../tests/fixtures/taskledger/version-13.sql"
            ))
            .unwrap();
        path
    }

    #[test]
    fn read_only_opens_at_the_same_time_upgrade_an_older_ledger_once() {
        let dir = temp();
        let path = schema_13_ledger(&dir);
        let failures = open_together(&path, 8, Store::open_read_only);
        assert_eq!(failures, Vec::<String>::new());
        let backups = schema::backups_in(dir.path());
        assert_eq!(backups.len(), 1, "{backups:?}");
        assert_eq!(backups[0].version, 13);
    }

    #[test]
    fn a_refused_upgrade_is_not_tried_again_by_a_reader() {
        let dir = temp();
        let path = schema_13_ledger(&dir);
        let set_read_only = |on: bool| {
            let mut mode = std::fs::metadata(&path).unwrap().permissions();
            mode.set_readonly(on);
            std::fs::set_permissions(&path, mode).unwrap();
        };
        set_read_only(true);
        let first = Store::open_read_only(&path).err().unwrap().to_string();
        set_read_only(false);
        let second = Store::open_read_only(&path).err().unwrap().to_string();
        assert_eq!(first, second);
        assert!(schema::backups_in(dir.path()).is_empty());
        drop(Store::open(&path).unwrap());
        Store::open_read_only(&path).unwrap();
    }

    #[test]
    fn a_newer_schema_that_records_no_floor_is_refused() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", schema::VERSION + 1)
            .unwrap();
        conn.pragma_update(None, "application_id", 0).unwrap();
        drop(conn);
        let err = Store::open(&path).err().unwrap();
        assert!(format!("{err:#}").contains("self-update"), "{err:#}");
    }

    fn set_header(path: &Path, version: i64, floor: i64) {
        let conn = Connection::open(path).unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
        conn.pragma_update(None, "application_id", floor).unwrap();
    }

    fn header(path: &Path) -> (i64, i64) {
        let conn = Connection::open(path).unwrap();
        let read = |name: &str| -> i64 {
            conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))
                .unwrap()
        };
        (read("user_version"), read("application_id"))
    }

    fn ledger_with_a_running_worker(dir: &Path) -> (PathBuf, String) {
        use crate::taskledger::runs::{self, NewRun};
        use crate::taskledger::workers::{self, NewWorker};
        let path = dir.join("ledger.sqlite3");
        let me = std::process::id();
        let mut store = Store::open(&path).unwrap();
        let worker = store
            .immediate(|tx| {
                let slug = "r1".to_string();
                let run = runs::create(
                    tx,
                    dir,
                    &NewRun {
                        slug,
                        ..Default::default()
                    },
                )?
                .run_id;
                let new = NewWorker {
                    run_id: run,
                    persona: "dev".into(),
                    ..Default::default()
                };
                let id = workers::insert(tx, &new)?;
                workers::supervisor_started(tx, &id, me, crate::procid::start_time(me))?;
                Ok(id)
            })
            .unwrap();
        (path, worker)
    }

    #[test]
    fn a_new_ledger_records_the_floor() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        assert_eq!(header(&path), (schema::VERSION, schema::FLOOR));
    }

    #[test]
    fn a_running_worker_checks_in_after_a_newer_horch_migrated_the_ledger_above_the_floor() {
        let dir = temp();
        let (path, worker) = ledger_with_a_running_worker(dir.path());
        set_header(&path, schema::VERSION + 3, schema::VERSION);

        let store = Store::open(&path).unwrap();
        crate::taskledger::workers::checkin(store.conn(), &worker).unwrap();
        drop(store);
        Store::open_read_only(&path).unwrap();

        assert_eq!(header(&path), (schema::VERSION + 3, schema::VERSION));
    }

    #[test]
    fn a_newer_schema_whose_floor_is_above_this_horch_is_refused() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        set_header(&path, schema::VERSION + 1, schema::VERSION + 1);

        let err = Store::open(&path).err().unwrap();
        assert!(format!("{err:#}").contains("knows only up to"), "{err:#}");
        let err = Store::open_read_only(&path).err().unwrap();
        assert!(format!("{err:#}").contains("reads only up to"), "{err:#}");
    }

    #[test]
    fn a_migration_that_locks_out_a_running_worker_is_refused_and_changes_nothing() {
        let dir = temp();
        let (path, _) = ledger_with_a_running_worker(dir.path());
        set_header(&path, schema::VERSION - 1, 0);

        let err = format!("{:#}", Store::open(&path).err().unwrap());

        assert!(err.contains("does not migrate the task ledger"), "{err}");
        assert!(err.contains("the worker dev (PID "), "{err}");
        assert!(err.contains(ALLOW_MIGRATE_ENV), "{err}");
        assert_eq!(header(&path), (schema::VERSION - 1, 0));
        assert_eq!(pending_lockout(&path).unwrap().len(), 1);
    }

    #[test]
    fn a_migration_locks_nobody_out_when_the_floor_stays_or_no_process_runs() {
        let dir = temp();
        let (path, worker) = ledger_with_a_running_worker(dir.path());
        set_header(&path, schema::VERSION - 1, schema::FLOOR);
        assert_eq!(pending_lockout(&path).unwrap(), Vec::<String>::new());

        set_header(&path, schema::VERSION, schema::FLOOR);
        let store = Store::open(&path).unwrap();
        crate::taskledger::workers::end(
            store.conn(),
            &worker,
            crate::taskledger::model::WorkerStatus::Done,
            "done",
            None,
        )
        .unwrap();
        drop(store);
        set_header(&path, schema::VERSION - 1, 0);
        assert_eq!(pending_lockout(&path).unwrap(), Vec::<String>::new());
        assert_eq!(pending_lockout(&dir.path().join("none")).unwrap().len(), 0);
    }

    #[test]
    fn two_immediate_writers_both_commit() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        let handles: Vec<_> = (0..2)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let mut s = Store::open(&path).unwrap();
                    s.immediate(|tx| {
                        tx.execute(
                            "INSERT INTO projects (project_id, root, created_at) VALUES (?1, ?2, 'now')",
                            (format!("p{i}"), format!("/r{i}")),
                        )?;
                        std::thread::sleep(Duration::from_millis(50));
                        Ok(())
                    })
                    .unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let s = Store::open(&path).unwrap();
        let n: i64 = s
            .conn()
            .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }

    fn open_together(path: &Path, openers: usize, open: fn(&Path) -> Result<Store>) -> Vec<String> {
        let start = std::sync::Barrier::new(openers);
        std::thread::scope(|s| {
            let handles: Vec<_> = (0..openers)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        open(path).err().map(|e| format!("{e:#}"))
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().unwrap())
                .collect()
        })
    }

    #[test]
    fn open_of_a_current_ledger_does_not_wait_for_a_held_write_lock() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        drop(Store::open(&path).unwrap());
        let mut writer = Store::open(&path).unwrap();
        let held = writer
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        held.execute(
            "INSERT INTO projects (project_id, root, created_at) VALUES ('p', '/r', 'now')",
            [],
        )
        .unwrap();
        let failures = open_together(&path, 8, Store::open);
        held.commit().unwrap();
        assert_eq!(failures, Vec::<String>::new());
    }

    #[test]
    fn native_rows_need_their_fields_and_imported_rows_do_not() {
        let dir = temp();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        s.immediate(|tx| {
            tx.execute_batch(
                "INSERT INTO projects VALUES ('p', '/r', 'now');
                 INSERT INTO runs (run_id, project_id, slug, status, started_at)
                   VALUES ('r', 'p', 's', 'active', 'now');",
            )?;
            Ok(())
        })
        .unwrap();
        let native = s.immediate(|tx| {
            tx.execute(
                "INSERT INTO tasks (task_id, run_id, seq, title, status, created_at, updated_at,
                   primary_persona, claimable_by)
                 VALUES ('t1', 'r', 1, 'x', 'queued', 'now', 'now', 'opus', 'opus')",
                [],
            )?;
            Ok(())
        });
        assert!(
            native.is_err(),
            "a native task without a ticket file must be refused"
        );
        s.immediate(|tx| {
            tx.execute(
                "INSERT INTO tasks (task_id, run_id, seq, title, status, created_at, updated_at, origin)
                 VALUES ('t1', 'r', 1, 'x', 'queued', 'now', 'now', 'import')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn enum_columns_refuse_unknown_words() {
        let dir = temp();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let bad = s.immediate(|tx| {
            tx.execute_batch(
                "INSERT INTO projects VALUES ('p', '/r', 'now');
                 INSERT INTO runs (run_id, project_id, slug, status, started_at)
                   VALUES ('r', 'p', 's', 'sleeping', 'now');",
            )?;
            Ok(())
        });
        assert!(bad.is_err());
    }
}
