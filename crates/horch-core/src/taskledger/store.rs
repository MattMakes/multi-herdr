use std::cell::Cell;
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};

use super::{schema, step_back};

pub const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

const LOCK_RETRY: Duration = Duration::from_millis(20);

pub(crate) const LOG_LIMIT: u64 = 16 * 1024 * 1024;

const OPEN_LOCK_STALE_AFTER: Duration = Duration::from_secs(5 * 60);

const CLOSED_READS: usize = 3;

const OPEN_LOCK_NAME: &str = "task-ledger-open";

pub fn default_path(home: &Path) -> PathBuf {
    home.join(".horch").join("ledger.sqlite3")
}

pub const ALLOW_MIGRATE_ENV: &str = "HORCH_ALLOW_LEDGER_MIGRATE";

const INSTALLED_LAUNCHER: &str = "herdr-fleet";

#[cfg(unix)]
fn passwd_home() -> Option<PathBuf> {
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
fn passwd_home() -> Option<PathBuf> {
    None
}

fn guard(conn: &Connection, ledger: &Path, from: i64) -> Result<()> {
    use crate::runtime::{EnvSource, ProcessEnv};
    if ProcessEnv.var(ALLOW_MIGRATE_ENV).as_deref() == Some("1") {
        return Ok(());
    }
    refuse_a_copied_build(ledger, from)?;
    step_back::refuse_a_lockout(conn, ledger, from)
}

fn refuse_a_copied_build(ledger: &Path, from: i64) -> Result<()> {
    use crate::runtime::{EnvSource, ProcessEnv};
    let Some(home) = home_that_shares(ledger) else {
        return Ok(());
    };
    let running = ProcessEnv
        .current_exe()
        .context("locating the running horch binary")?;
    let path = ProcessEnv.var_os("PATH").unwrap_or_default();
    anyhow::ensure!(
        installed_horches(&home, &path).any(|installed| has_same_content(&running, &installed)),
        "{running} is not the installed horch, so it refuses to migrate the shared task ledger \
         {ledger} from schema version {from} to {to}: the installed horch would then refuse it.\n\
         Set HORCH_LEDGER_DB=<scratch file> to use a scratch ledger, \
         or set {ALLOW_MIGRATE_ENV}=1 to migrate the shared ledger.",
        running = running.display(),
        ledger = ledger.display(),
        to = schema::VERSION,
    );
    Ok(())
}

fn home_that_shares(ledger: &Path) -> Option<PathBuf> {
    use crate::runtime::{EnvSource, ProcessEnv};
    if !cfg!(unix) {
        return None;
    }
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let ledger = real(ledger);
    passwd_home()
        .into_iter()
        .chain(ProcessEnv.var_os("HOME").map(PathBuf::from))
        .find(|home| real(&default_path(home)) == ledger)
}

fn installed_horches<'p>(home: &Path, path: &'p OsStr) -> impl Iterator<Item = PathBuf> + 'p {
    let default_folder = home.join(".local").join("bin");
    let has_launcher = |folder: &PathBuf| folder.join(INSTALLED_LAUNCHER).is_file();
    let other_folders = std::env::split_paths(path).filter(has_launcher);
    std::iter::once(default_folder)
        .chain(other_folders)
        .map(|folder| folder.join("horch"))
}

fn has_same_content(a: &Path, b: &Path) -> bool {
    let len = |file: &Path| std::fs::metadata(file).map(|meta| meta.len()).ok();
    len(a).is_some()
        && len(a) == len(b)
        && matches!((std::fs::read(a), std::fs::read(b)), (Ok(a), Ok(b)) if a == b)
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
        Store::open_guarded(path, &|conn, from| guard(conn, path, from))
    }

    pub fn open_without_upgrade(path: &Path) -> Result<Store> {
        Store::open_guarded(path, &|_, from| {
            anyhow::bail!(
                "{} is schema version {from}, and this command does not upgrade it to {}",
                path.display(),
                schema::VERSION
            )
        })
    }

    fn open_guarded(path: &Path, guard: schema::Guard) -> Result<Store> {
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
        schema::migrate_guarded(&mut conn, guard).context("migrating the task ledger schema")?;
        Ok(Store {
            conn,
            path: path.to_path_buf(),
        })
    }

    pub fn read_closed<T>(path: &Path, read: impl Fn(&Store) -> Result<T>) -> Result<T> {
        for _ in 0..CLOSED_READS {
            let Some(before) = settled(path)? else {
                let store = Store::open_read_only(path);
                if store.is_err() && settled(path)?.is_some() {
                    continue;
                }
                return read(&store?);
            };
            let answer = Store::open_current(path, Store::connect_settled).and_then(|s| read(&s));
            if settled(path)? == Some(before) {
                return answer;
            }
        }
        anyhow::bail!(
            "the task ledger {} changed during each of {CLOSED_READS} reads; run the command again",
            path.display()
        )
    }

    pub fn open_read_only(path: &Path) -> Result<Store> {
        Store::open_current(path, Store::connect_read_only)
    }

    pub(crate) fn open_current_until(path: &Path, deadline: Instant) -> Result<Store> {
        let store = Store::connect_read_only(path)?;
        let version = store.schema_version_until(deadline)?;
        store.wait_for_lock(deadline.saturating_duration_since(Instant::now()))?;
        if store.is_usable(version)? {
            return Ok(store);
        }
        refuse_newer(path, version)?;
        anyhow::bail!(
            "the task ledger {} is schema version {version} and this horch needs schema version \
             {}: run `horch ledger status`, which upgrades the ledger",
            path.display(),
            schema::VERSION
        )
    }

    fn is_usable(&self, version: i64) -> Result<bool> {
        Ok(version == schema::VERSION || schema::is_usable_newer(&self.conn, version)?)
    }

    fn schema_version_until(&self, deadline: Instant) -> Result<i64> {
        self.wait_for_lock(Duration::ZERO)?;
        loop {
            let version = self.schema_version();
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !version.as_ref().is_err_and(is_locked) {
                return version;
            }
            std::thread::sleep(LOCK_RETRY.min(left));
        }
    }

    fn schema_version(&self) -> Result<i64> {
        self.conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .with_context(|| format!("reading the schema version of {}", self.path.display()))
    }

    fn open_current(path: &Path, connect: fn(&Path) -> Result<Store>) -> Result<Store> {
        let store = connect(path)?;
        let version = store.schema_version()?;
        if store.is_usable(version)? {
            return Ok(store);
        }
        upgrade_for_readers(store, path, version)?;
        connect(path)
    }

    fn connect_read_only(path: &Path) -> Result<Store> {
        Store::connect(path, path.as_os_str(), OpenFlags::SQLITE_OPEN_READ_ONLY)
    }

    fn connect_settled(path: &Path) -> Result<Store> {
        let name = path.to_str().context("the ledger path is not UTF-8")?;
        let name = name
            .replace('%', "%25")
            .replace('?', "%3f")
            .replace('#', "%23");
        let uri = OsString::from(format!("file:{name}?immutable=1"));
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
        Store::connect(path, &uri, flags)
    }

    fn connect(path: &Path, name: &OsStr, flags: OpenFlags) -> Result<Store> {
        let conn = Connection::open_with_flags(name, flags)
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

    pub fn wait_for_lock(&self, wait: Duration) -> Result<()> {
        Ok(self.conn.busy_timeout(wait)?)
    }

    pub(crate) fn trim_log(&self) -> Result<()> {
        let log = write_log_of(Path::new(self.conn.path().unwrap_or_default()));
        if !std::fs::metadata(&log).is_ok_and(|log| log.len() > LOG_LIMIT) {
            return Ok(());
        }
        self.checkpoint("PASSIVE")?;
        self.conn.busy_timeout(Duration::ZERO)?;
        let truncated = self.checkpoint("TRUNCATE");
        self.conn.busy_timeout(BUSY_TIMEOUT)?;
        truncated
    }

    fn checkpoint(&self, mode: &str) -> Result<()> {
        self.conn
            .query_row(&format!("PRAGMA wal_checkpoint({mode})"), [], |_| Ok(()))
            .with_context(|| format!("running a {mode} checkpoint of the task ledger"))
    }

    pub fn immediate<T>(&mut self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let write = begin_write(&self.conn)?;
        let out = f(&write)?;
        write.commit()?;
        Ok(out)
    }
}

pub fn begin_write(conn: &Connection) -> Result<Write<'_>> {
    let transaction = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)
        .context("taking the task ledger's write lock")?;
    Ok(Write {
        transaction,
        _counted: CountedWrite::new(),
    })
}

pub struct Write<'c> {
    transaction: Transaction<'c>,
    _counted: CountedWrite,
}

impl Write<'_> {
    pub fn commit(self) -> Result<()> {
        self.transaction
            .commit()
            .context("committing to the task ledger")
    }
}

impl<'c> Deref for Write<'c> {
    type Target = Transaction<'c>;

    fn deref(&self) -> &Transaction<'c> {
        &self.transaction
    }
}

thread_local! {
    static OPEN_WRITES: Cell<usize> = const { Cell::new(0) };
}

struct CountedWrite;

impl CountedWrite {
    fn new() -> CountedWrite {
        OPEN_WRITES.set(OPEN_WRITES.get() + 1);
        CountedWrite
    }
}

impl Drop for CountedWrite {
    fn drop(&mut self) {
        OPEN_WRITES.set(OPEN_WRITES.get() - 1);
    }
}

pub(crate) fn assert_no_open_write(slow_work: &str) {
    debug_assert!(
        OPEN_WRITES.get() == 0,
        "{slow_work} runs inside a write transaction of the task ledger, and every other horch \
         process waits for it: read the ledger, do the slow work with no transaction, then write"
    );
}

fn write_log_of(ledger: &Path) -> PathBuf {
    let mut log = ledger.as_os_str().to_os_string();
    log.push("-wal");
    log.into()
}

fn settled(ledger: &Path) -> Result<Option<(SystemTime, u64)>> {
    let file = std::fs::metadata(ledger)
        .with_context(|| format!("reading the task ledger {}", ledger.display()))?;
    let settled = !write_log_of(ledger).exists();
    Ok(settled.then_some((file.modified()?, file.len())))
}

pub fn refused_write(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode::{CannotOpen, PermissionDenied, ReadOnly};
    sqlite_codes(e).any(|code| matches!(code, CannotOpen | PermissionDenied | ReadOnly))
}

fn is_locked(e: &anyhow::Error) -> bool {
    sqlite_codes(e).any(|code| code == rusqlite::ErrorCode::DatabaseBusy)
}

fn sqlite_codes(e: &anyhow::Error) -> impl Iterator<Item = rusqlite::ErrorCode> + '_ {
    e.chain()
        .filter_map(|cause| cause.downcast_ref::<rusqlite::Error>()?.sqlite_error_code())
}

static REFUSED_UPGRADES: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn refuse_newer(path: &Path, version: i64) -> Result<()> {
    anyhow::ensure!(
        version <= schema::VERSION,
        "the task ledger {} is schema version {version} and this horch reads only up to \
         schema version {}: run `horch self-update`, then try again",
        path.display(),
        schema::VERSION
    );
    Ok(())
}

fn upgrade_for_readers(store: Store, path: &Path, from: i64) -> Result<()> {
    refuse_newer(path, from)?;
    let ledger = path.display();
    let known = schema::VERSION;
    guard(&store.conn, path, from)?;
    drop(store);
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
pub(crate) fn lock_out_readers(ledger: &Path) -> Connection {
    let conn = Connection::open(ledger).unwrap();
    conn.execute_batch("PRAGMA locking_mode = EXCLUSIVE; CREATE TABLE held (x);")
        .unwrap();
    conn
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn panics(work: impl FnOnce()) -> bool {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err()
    }

    #[test]
    fn slow_work_panics_only_while_a_write_transaction_is_open() {
        let dir = temp();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let slow_work = || assert_no_open_write("git");
        assert!(!panics(slow_work));
        let write = begin_write(store.conn()).unwrap();
        assert!(panics(slow_work));
        write.commit().unwrap();
        assert!(!panics(slow_work));
        drop(begin_write(store.conn()).unwrap());
        assert!(!panics(slow_work), "a rollback ends the write too");
    }

    #[test]
    fn git_gh_herdr_and_a_folder_walk_refuse_to_start_inside_a_write_transaction() {
        use crate::runtime::{MapEnv, RuntimeContext};
        use crate::taskledger::{gh, git};
        use crate::workspace::PaneHost;
        let dir = temp();
        let missing = dir.path().join("no-such-program");
        let bin = missing.to_string_lossy();
        let git = git::Git::new(&missing);
        let host = |backend: &str| {
            let env = MapEnv::new("/")
                .with("HORCH_BACKEND", backend)
                .with("HORCH_HERDR_BIN", &bin)
                .with("HORCH_HC_BIN", &bin);
            PaneHost::of(&RuntimeContext::from_env(&env).unwrap())
        };
        let (herdr, hc) = (host("herdr"), host("hc"));
        let slow_work: [(&str, &dyn Fn()); 8] = [
            ("git", &|| drop(git.try_run(dir.path(), &["status"]))),
            ("git push", &|| {
                drop(git.push_branch(dir.path(), "origin", "main"))
            }),
            ("gh", &|| {
                drop(gh::run(&git, &missing, dir.path(), &["pr", "list"]))
            }),
            ("a folder walk", &|| {
                git::dir_bytes(dir.path());
            }),
            ("herdr", &|| drop(herdr.workspace_list())),
            ("herdr server", &|| {
                herdr.server_reachable();
            }),
            ("hc", &|| drop(hc.pane_get("p1"))),
            ("hc server", &|| {
                hc.server_reachable();
            }),
        ];
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let quiet: Vec<&str> = {
            let _write = begin_write(store.conn()).unwrap();
            let starts = slow_work.iter().filter(|(_, work)| !panics(work));
            starts.map(|(name, _)| *name).collect()
        };
        assert_eq!(quiet, Vec::<&str>::new());
        for (name, work) in slow_work {
            assert!(!panics(work), "{name} runs with no open write");
        }
    }

    const OPENS_A_TRANSACTION: &[&str] = &[
        "Transaction::new",
        "transaction_with_behavior",
        "unchecked_transaction",
        ".transaction()",
        "BEGIN IMMEDIATE",
        "BEGIN EXCLUSIVE",
    ];

    const READS_IN_A_TRANSACTION: &[&str] = &["horch-core/src/execution/store.rs"];

    fn rust_files(folder: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(folder).unwrap();
        let paths = entries.map(|entry| entry.unwrap().path());
        paths
            .flat_map(|path| match path.is_dir() {
                true => rust_files(&path),
                false => vec![path],
            })
            .filter(|path| path.extension().is_some_and(|e| e == "rs"))
            .collect()
    }

    fn opened_transactions(file: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(file).unwrap();
        let code = text.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
        code.lines()
            .filter(|line| OPENS_A_TRANSACTION.iter().any(|word| line.contains(word)))
            .map(|line| line.trim().to_string())
            .collect()
    }

    #[test]
    fn only_begin_write_opens_a_write_transaction() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let files = ["horch-core/src", "horch/src"].map(|src| rust_files(&crates.join(src)));
        let mut found = Vec::new();
        for file in files.iter().flatten() {
            let name = file.strip_prefix(crates).unwrap();
            let name = name.to_string_lossy().replace('\\', "/");
            let lines = opened_transactions(file);
            if !lines.is_empty() && !name.ends_with("/tests.rs") {
                found.push((name, lines));
            }
        }
        let own = found
            .iter()
            .position(|(name, _)| name.ends_with("taskledger/store.rs"));
        let (_, own) = found.remove(own.expect("the scan reads this file"));
        assert_eq!(own.len(), 1, "{own:?}");
        found.retain(|(name, _)| !READS_IN_A_TRANSACTION.contains(&name.as_str()));
        assert!(
            found.is_empty(),
            "open a write transaction with store::begin_write or Store::immediate, so that slow \
             work inside it fails a test: {found:#?}"
        );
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

    fn add_project(path: &Path, id: &str) {
        Store::open(path)
            .unwrap()
            .conn
            .execute("INSERT INTO projects VALUES (?1, ?1, 'now')", [id])
            .unwrap();
    }

    fn projects(store: &Store) -> Result<i64> {
        let count = "SELECT count(*) FROM projects";
        Ok(store.conn.query_row(count, [], |r| r.get(0))?)
    }

    #[cfg(unix)]
    fn close_folder(folder: &Path, closed: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if closed { 0o500 } else { 0o700 };
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_ledger_in_a_closed_folder_is_read_without_its_write_log() {
        let dir = temp();
        let folder = dir.path().join("50% done? #1");
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("ledger.sqlite3");
        add_project(&path, "p");
        assert!(!write_log_of(&path).exists());
        close_folder(&folder, true);
        let read = Store::read_closed(&path, projects);
        close_folder(&folder, false);
        assert_eq!(read.unwrap(), 1);
    }

    #[test]
    fn a_closed_read_sees_the_rows_that_are_only_in_the_write_log() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        add_project(&path, "p");
        let writer = Store::open(&path).unwrap();
        let insert = "INSERT INTO projects VALUES ('q', 'q', 'now')";
        writer.conn.execute(insert, []).unwrap();
        assert!(log_len(&path) > 0);
        assert_eq!(Store::read_closed(&path, projects).unwrap(), 2);
    }

    #[test]
    fn a_closed_read_drops_the_answer_that_a_later_writer_made_old() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        add_project(&path, "p");
        let reads = std::cell::Cell::new(0);
        let answer = Store::read_closed(&path, |store| {
            let seen = projects(store)?;
            if reads.replace(reads.get() + 1) == 0 {
                add_project(&path, "q");
            }
            Ok(seen)
        });
        assert_eq!((answer.unwrap(), reads.get()), (2, 2));
    }

    #[test]
    fn a_closed_read_of_a_ledger_that_never_rests_is_an_error() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        add_project(&path, "p");
        let writes = std::cell::Cell::new(0);
        let answer = Store::read_closed(&path, |store| {
            writes.set(writes.get() + 1);
            add_project(&path, &format!("q{}", writes.get()));
            projects(store)
        });
        let refused = answer.unwrap_err().to_string();
        assert!(
            refused.contains("changed during each of 3 reads"),
            "{refused}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_write_that_a_closed_ledger_refuses_is_told_apart_from_other_errors() {
        let dir = temp();
        let folder = dir.path().join("ledger");
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("ledger.sqlite3");
        add_project(&path, "p");
        close_folder(&folder, true);
        let not_opened = Store::open(&path).map(drop).unwrap_err();
        close_folder(&folder, false);
        assert!(refused_write(&not_opened), "{not_opened:#}");

        let mut reader = Store::open_read_only(&path).unwrap();
        let insert = "INSERT INTO projects VALUES ('q', 'q', 'now')";
        let not_written = reader
            .immediate(|tx| Ok(tx.execute(insert, [])?))
            .unwrap_err()
            .context("horch note");
        assert!(refused_write(&not_written), "{not_written:#}");

        let mut store = Store::open(&path).unwrap();
        let bad_sql = store
            .immediate(|tx| Ok(tx.execute("INSERT INTO nowhere VALUES (1)", [])?))
            .unwrap_err();
        assert!(!refused_write(&bad_sql), "{bad_sql:#}");
        assert!(!refused_write(&anyhow::anyhow!("no worker")));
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
    fn an_open_with_a_deadline_reads_after_a_lock_that_ends_in_time() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        add_project(&path, "p");
        let lock = lock_out_readers(&path);
        assert!(Store::open_current_until(&path, Instant::now()).is_err());
        std::thread::scope(|s| {
            s.spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                drop(lock);
            });
            let deadline = Instant::now() + Duration::from_secs(60);
            let store = Store::open_current_until(&path, deadline).unwrap();
            assert_eq!(projects(&store).unwrap(), 1);
        });
    }

    #[test]
    fn an_open_with_a_deadline_leaves_an_older_ledger_as_it_is() {
        let dir = temp();
        let path = schema_13_ledger(&dir);
        let deadline = Instant::now() + Duration::from_secs(60);
        let refused = Store::open_current_until(&path, deadline).err().unwrap();
        assert!(
            refused.to_string().contains("horch ledger status"),
            "{refused:#}"
        );
        let unchanged = Store::connect_read_only(&path).unwrap();
        assert_eq!(unchanged.schema_version().unwrap(), 13);
        assert!(schema::backups_in(dir.path()).is_empty());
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
        Store::open_current_until(&path, Instant::now() + BUSY_TIMEOUT).unwrap();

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
        assert!(err.contains(": worker "), "{err}");
        assert!(err.contains(ALLOW_MIGRATE_ENV), "{err}");
        assert_eq!(header(&path), (schema::VERSION - 1, 0));
        assert!(step_back::update_refusal(&path).unwrap().is_some());
    }

    #[test]
    fn a_migration_locks_nobody_out_when_the_floor_stays_or_no_process_runs() {
        let dir = temp();
        let (path, _) = ledger_with_a_running_worker(dir.path());
        set_header(&path, schema::VERSION - 1, schema::FLOOR);
        assert_eq!(step_back::update_refusal(&path).unwrap(), None);

        set_header(&path, schema::VERSION, schema::FLOOR);
        let store = Store::open(&path).unwrap();
        let of_an_earlier_process =
            "UPDATE workers SET supervisor_started = supervisor_started - 1";
        store.conn().execute(of_an_earlier_process, []).unwrap();
        drop(store);
        set_header(&path, schema::VERSION - 1, 0);
        assert_eq!(step_back::update_refusal(&path).unwrap(), None);
        assert_eq!(
            step_back::update_refusal(&dir.path().join("none")).unwrap(),
            None
        );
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

    fn log_len(path: &Path) -> u64 {
        std::fs::metadata(write_log_of(path)).unwrap().len()
    }

    fn ledger_with_a_large_log(path: &Path) -> Store {
        let store = Store::open(path).unwrap();
        store
            .conn
            .execute(
                "INSERT INTO projects VALUES ('p', hex(zeroblob(?1)), 'now')",
                [LOG_LIMIT],
            )
            .unwrap();
        assert!(log_len(path) > LOG_LIMIT);
        store
    }

    #[test]
    fn a_large_log_is_emptied_and_a_small_one_is_left_alone() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        let store = ledger_with_a_large_log(&path);
        store.trim_log().unwrap();
        assert_eq!(log_len(&path), 0);

        store
            .conn
            .execute("INSERT INTO projects VALUES ('q', '/q', 'now')", [])
            .unwrap();
        let small = log_len(&path);
        assert!(small > 0);
        store.trim_log().unwrap();
        assert_eq!(log_len(&path), small);
    }

    #[test]
    fn a_reader_defers_the_trim_and_the_store_keeps_its_busy_timeout() {
        let dir = temp();
        let path = dir.path().join("ledger.sqlite3");
        let reader = Store::open(&path).unwrap();
        let open_read = reader.conn.unchecked_transaction().unwrap();
        let count = || -> i64 {
            open_read
                .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count(), 0);
        let store = ledger_with_a_large_log(&path);

        store.trim_log().unwrap();
        assert!(log_len(&path) > LOG_LIMIT);
        assert_eq!(count(), 0, "the reader keeps its view");
        let timeout: u64 = store
            .conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(u128::from(timeout), BUSY_TIMEOUT.as_millis());

        open_read.finish().unwrap();
        store.trim_log().unwrap();
        assert_eq!(log_len(&path), 0);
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

    thread_local! {
        static STATEMENTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn record_statement(event: rusqlite::trace::TraceEvent<'_>) {
        if let rusqlite::trace::TraceEvent::Stmt(statement, _) = event {
            STATEMENTS.with_borrow_mut(|seen| seen.extend(statement.expanded_sql()));
        }
    }

    fn plans_of(store: &mut Store, work: impl FnOnce(&mut Store)) -> Vec<String> {
        use rusqlite::trace::TraceEventCodes;
        STATEMENTS.take();
        let on = TraceEventCodes::SQLITE_TRACE_STMT;
        store.conn.trace_v2(on, Some(record_statement)).unwrap();
        work(store);
        let statements = STATEMENTS.take();
        let reads = statements.iter().filter(|sql| sql.starts_with("SELECT"));
        reads.flat_map(|sql| plan_of(store, sql)).collect()
    }

    fn plan_of(store: &Store, sql: &str) -> Vec<String> {
        let explain = format!("EXPLAIN QUERY PLAN {sql}");
        let mut statement = store.conn.prepare(&explain).unwrap();
        let steps = statement.query_map([], |r| r.get("detail")).unwrap();
        steps.collect::<rusqlite::Result<_>>().unwrap()
    }

    struct NeverSpawns;

    impl crate::taskledger::auto_spawn::Spawner for NeverSpawns {
        fn spawn(
            &self,
            _: &crate::taskledger::auto_spawn::SpawnRequest<'_>,
        ) -> crate::taskledger::auto_spawn::SpawnOutcome {
            unreachable!("a pass that is on hold starts no worker")
        }
    }

    fn pass_on_hold(store: &mut Store, run_id: &str) {
        use crate::routing::policy::Policy;
        use crate::routing::quota::{QuotaFile, QuotaView};
        use crate::runtime::machine::{GpuClass, Known, MachineSnapshot};
        use crate::taskledger::auto_spawn::{reconcile_spawns, Capacity};
        let policy = Policy::default();
        let machine = MachineSnapshot {
            os: "linux".into(),
            arch: "x86_64".into(),
            cpus: Known::Unknown,
            load_average_1m: None,
            mem_total_bytes: Known::Unknown,
            mem_available_bytes: Known::Unknown,
            disk_free_bytes: Known::Unknown,
            disk_total_bytes: Known::Unknown,
            gpu: GpuClass::Unknown,
            max_open_files: Known::Unknown,
            max_processes: Known::Unknown,
        };
        let now = crate::clock::now();
        let capacity = Capacity {
            foreign_ledger: Some("another ledger"),
            policy: &policy,
            machine: &machine,
            quota: &QuotaView::new(QuotaFile::default(), now, policy.clone(), false),
            roster: &Default::default(),
        };
        reconcile_spawns(store, run_id, &capacity, &NeverSpawns).unwrap();
    }

    struct Polled {
        _dir: tempfile::TempDir,
        store: Store,
        run: crate::taskledger::runs::Run,
        task_id: String,
    }

    fn polled_ledger() -> Polled {
        use crate::taskledger::model::Actor;
        use crate::taskledger::{runs, tasks, workers};
        let dir = temp();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new_run = runs::NewRun {
            slug: "s".into(),
            ..Default::default()
        };
        let (run, task_id) = store
            .immediate(|tx| {
                let run = runs::create(tx, dir.path(), &new_run)?;
                let task = tasks::NewTask::work("a", "a.md", "dev");
                let task = tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                let worker = workers::NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "reviewer".into(),
                    ..Default::default()
                };
                let worker = workers::insert(tx, &worker)?;
                let place = "UPDATE workers SET workspace_id = 'w1', role = 'dev-1'
                             WHERE worker_id = ?1";
                tx.execute(place, [&worker])?;
                Ok((run, task.task_id))
            })
            .unwrap();
        Polled {
            _dir: dir,
            store,
            run,
            task_id,
        }
    }

    const POLLED_TABLES: &[&str] = &["checks", "outbox", "r", "tasks", "w", "workers"];

    fn assert_uses(indexes: &[&str], poll: impl FnOnce(&mut Store, &str, &str)) {
        let mut ledger = polled_ledger();
        let (run_id, task_id) = (ledger.run.run_id, ledger.task_id);
        let plans = plans_of(&mut ledger.store, |s| poll(s, &run_id, &task_id));
        for index in indexes {
            let used = plans
                .iter()
                .any(|step| step.contains(&format!(" INDEX {index} ")));
            assert!(used, "no query uses {index}: {plans:#?}");
        }
        let scans = plans.iter().filter(|step| {
            let table = step.strip_prefix("SCAN ").and_then(|t| t.split(' ').next());
            table.is_some_and(|table| POLLED_TABLES.contains(&table))
        });
        assert_eq!(scans.collect::<Vec<_>>(), Vec::<&String>::new());
    }

    #[test]
    fn a_pass_of_the_automatic_spawn_reads_no_whole_table() {
        let indexes = ["workers_by_run", "workers_by_status", "workers_by_target"];
        assert_uses(&indexes, |store, run, _| pass_on_hold(store, run));
    }

    #[test]
    fn the_attempts_of_each_task_come_from_an_index() {
        assert_uses(&["workers_by_task"], |store, _, task| {
            crate::taskledger::workers::attempts_at(store.conn(), task).unwrap();
        });
    }

    #[test]
    fn the_worker_of_a_role_and_its_last_check_come_from_an_index() {
        assert_uses(&["workers_by_role", "checks_by_worker"], |store, _, _| {
            crate::taskledger::workers::role_state(store.conn(), "w1", "dev-1").unwrap();
        });
    }

    #[test]
    fn the_reviews_of_a_task_come_from_an_index() {
        assert_uses(&["tasks_by_parent"], |store, run, _| {
            let run = crate::taskledger::runs::get(store.conn(), run).unwrap();
            let now = crate::taskledger::util::now();
            crate::taskledger::watchdog::reviews_waiting(store.conn(), &run, &now).unwrap();
        });
    }

    #[test]
    fn the_board_of_a_run_comes_from_indexes() {
        assert_uses(&["workers_by_run", "worktrees_by_task"], |store, run, _| {
            crate::taskledger::outbox::board(store.conn(), run, true).unwrap();
        });
    }

    #[test]
    fn the_messages_of_a_run_come_from_an_index() {
        assert_uses(&["outbox_by_run"], |store, run, _| {
            crate::taskledger::outbox::last_text(store.conn(), run, "heartbeat:").unwrap();
        });
    }
}
