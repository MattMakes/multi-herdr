use std::collections::BTreeSet;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::telemetry::cursor::file_identity;

pub const PRIVATE_FILE: u32 = 0o600;
pub(crate) const PRIVATE_DIR: u32 = 0o700;

#[derive(Debug)]
pub enum FsxError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Conflict {
        path: PathBuf,
    },
    BadPath {
        path: PathBuf,
    },
    LockTimeout {
        path: PathBuf,
        waited: Duration,
    },
}

impl fmt::Display for FsxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FsxError::Io { path, source } => write!(f, "{}: {source}", path.display()),
            FsxError::Conflict { path } => write!(
                f,
                "{} already exists with different content",
                path.display()
            ),
            FsxError::BadPath { path } => {
                write!(f, "{} has no parent directory or file name", path.display())
            }
            FsxError::LockTimeout { path, waited } => write!(
                f,
                "timed out after {:.1}s waiting for lock {}",
                waited.as_secs_f64(),
                path.display()
            ),
        }
    }
}

impl std::error::Error for FsxError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FsxError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub type Result<T> = std::result::Result<T, FsxError>;

fn io<T>(path: &Path, r: std::io::Result<T>) -> Result<T> {
    r.map_err(|source| FsxError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn parent_and_name(path: &Path) -> Result<(&Path, String)> {
    let bad = || FsxError::BadPath {
        path: path.to_path_buf(),
    };
    let name = path
        .file_name()
        .ok_or_else(bad)?
        .to_string_lossy()
        .into_owned();
    let parent = match path.parent() {
        Some(p) if p.as_os_str().is_empty() => Path::new("."),
        Some(p) => p,
        None => return Err(bad()),
    };
    Ok((parent, name))
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        io(
            path,
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)),
        )
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

fn create_new_file(path: &Path, mode: u32) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    o.open(path)
}

pub(crate) fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let f = io(dir, std::fs::File::open(dir))?;
        io(dir, f.sync_all())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

pub(crate) const READ_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    NotRegular,
    TooLarge,
}

impl Refused {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Refused::NotRegular => "not a regular file",
            Refused::TooLarge => "over 1 MiB",
        }
    }
}

pub(crate) fn read_regular_bounded(path: &Path) -> std::result::Result<Option<String>, Refused> {
    match open_regular(path)?.and_then(read_bounded) {
        None => Ok(None),
        Some(bytes) if bytes.len() as u64 > READ_LIMIT => Err(Refused::TooLarge),
        Some(bytes) => Ok(String::from_utf8(bytes).ok()),
    }
}

pub(crate) fn read_text_if_present(path: &Path) -> Result<Option<String>> {
    match read_text(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        read => io(path, read.map(Some)),
    }
}

fn read_text(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let refuse = |why: Refused| std::io::Error::other(why.reason());
    let (file, is_regular) = open_without_waiting(path)?;
    if !is_regular {
        return Err(refuse(Refused::NotRegular));
    }
    let mut text = String::new();
    let read = file.take(READ_LIMIT + 1).read_to_string(&mut text)?;
    if read as u64 > READ_LIMIT {
        return Err(refuse(Refused::TooLarge));
    }
    Ok(text)
}

pub(crate) fn warn_once_per_file(path: &Path, warning: &str) {
    if is_first_warning(path) {
        eprintln!("{warning}");
    }
}

fn is_first_warning(path: &Path) -> bool {
    static WARNED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let mut warned = WARNED.lock().unwrap_or_else(PoisonError::into_inner);
    warned.insert(path.to_path_buf())
}

fn open_regular(path: &Path) -> std::result::Result<Option<std::fs::File>, Refused> {
    match open_without_waiting(path) {
        Ok((file, true)) => Ok(Some(file)),
        Ok((_, false)) => Err(Refused::NotRegular),
        Err(_) => Ok(None),
    }
}

fn open_without_waiting(path: &Path) -> std::io::Result<(std::fs::File, bool)> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NONBLOCK);
    }
    let file = o.open(path)?;
    let is_regular = file.metadata()?.is_file();
    Ok((file, is_regular))
}

fn read_bounded(file: std::fs::File) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(READ_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()
        .map(|_| bytes)
}

pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let (parent, name) = parent_and_name(path)?;
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let tmp = parent.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        &nonce[..12]
    ));
    let written =
        write_temp(&tmp, bytes, mode).and_then(|()| io(path, std::fs::rename(&tmp, path)));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written?;
    sync_dir(parent)
}

fn write_temp(tmp: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let mut f = io(tmp, create_new_file(tmp, mode))?;
    set_mode(tmp, mode)?;
    io(tmp, f.write_all(bytes))?;
    io(tmp, f.sync_all())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Created {
    Written,
    AlreadyIdentical,
}

pub fn create_immutable(path: &Path, bytes: &[u8], mode: u32) -> Result<Created> {
    create_immutable_with(path, bytes, mode, || {})
}

fn create_immutable_with(
    path: &Path,
    bytes: &[u8],
    mode: u32,
    written: impl FnOnce(),
) -> Result<Created> {
    let (parent, name) = parent_and_name(path)?;
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let tmp = parent.join(format!(
        ".{name}.new-{}-{}",
        std::process::id(),
        &nonce[..12]
    ));
    let linked = write_and_link(&tmp, path, bytes, mode, written);
    let _ = std::fs::remove_file(&tmp);
    match linked? {
        Ok(()) => sync_dir(parent).map(|()| Created::Written),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => compare_existing(path, bytes),
        Err(e) => io(path, Err(e)),
    }
}

fn write_and_link(
    tmp: &Path,
    path: &Path,
    bytes: &[u8],
    mode: u32,
    written: impl FnOnce(),
) -> Result<std::io::Result<()>> {
    write_temp(tmp, bytes, mode)?;
    written();
    Ok(std::fs::hard_link(tmp, path))
}

fn compare_existing(path: &Path, bytes: &[u8]) -> Result<Created> {
    if io(path, std::fs::read(path))? == bytes {
        Ok(Created::AlreadyIdentical)
    } else {
        Err(FsxError::Conflict {
            path: path.to_path_buf(),
        })
    }
}

pub fn ensure_private_dir(path: &Path) -> Result<()> {
    let mut missing: Vec<&Path> = path
        .ancestors()
        .take_while(|dir| !dir.as_os_str().is_empty() && !dir.exists())
        .collect();
    io(path, std::fs::create_dir_all(path))?;
    missing.reverse();
    missing
        .into_iter()
        .try_for_each(|dir| set_mode(dir, PRIVATE_DIR))?;
    set_mode(path, PRIVATE_DIR)
}

pub fn pid_alive(pid: u32) -> bool {
    let Some(os) = crate::procid::os_pid(pid) else {
        return false;
    };
    #[cfg(unix)]
    {
        // SAFETY: `kill` with signal 0 sends nothing and touches no memory; `os` is a pid value.
        let r = unsafe { libc::kill(os, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        crate::procid::windows_running(os)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = os;
        true
    }
}

fn host_name() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: `buf` is a live 256-byte buffer and the length passed is `buf.len()`;
        // `gethostname` writes at most that many bytes.
        let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
        if r != 0 {
            return String::new();
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).into_owned()
    }
    #[cfg(not(unix))]
    {
        String::new()
    }
}

pub(crate) fn is_another_host(host: &str) -> bool {
    let here = host_name();
    !host.is_empty() && !here.is_empty() && host != here
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LockOwner {
    pub pid: u32,
    pub host: String,
    pub acquired_at: String,
    #[serde(default)]
    pub nonce: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_after_s: Option<u64>,
}

pub(crate) struct DirLock;

#[derive(Debug)]
pub struct DirLockGuard {
    path: PathBuf,
    nonce: Option<String>,
}

impl DirLockGuard {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn refresh(&self) -> Result<()> {
        let nonce = self
            .nonce
            .as_deref()
            .ok_or_else(|| self.lock_error("lock owner is not initialized"))?;
        self.ensure_owned(nonce, "lock is no longer owned by this guard")?;
        let heartbeat = self.path.join(format!("heartbeat-{nonce}"));
        write_atomic(&heartbeat, b"live\n", PRIVATE_FILE)?;
        self.ensure_owned(nonce, "lock changed while it was refreshed")
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&heartbeat);
            })
    }

    fn ensure_owned(&self, nonce: &str, why: &'static str) -> Result<()> {
        if read_owner(&self.path).is_some_and(|owner| owner.nonce == nonce) {
            Ok(())
        } else {
            Err(self.lock_error(why))
        }
    }

    fn lock_error(&self, why: &'static str) -> FsxError {
        FsxError::Io {
            path: self.path.clone(),
            source: std::io::Error::other(why),
        }
    }
}

impl Drop for DirLockGuard {
    fn drop(&mut self) {
        if let Some(nonce) = &self.nonce {
            if read_owner(&self.path).is_none_or(|o| &o.nonce != nonce) {
                return;
            }
        }
        remove_lock(&self.path);
    }
}

fn read_owner(lock: &Path) -> Option<LockOwner> {
    std::fs::read(lock.join("owner"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

fn remove_lock(path: &Path) -> bool {
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let mut tomb = path.as_os_str().to_owned();
    tomb.push(format!(".gone-{}", &nonce[..12]));
    let tomb = PathBuf::from(tomb);
    let moved = std::fs::rename(path, &tomb).is_ok();
    if moved {
        let _ = std::fs::remove_dir_all(&tomb);
    }
    moved
}

const OWNERLESS_GRACE: Duration = Duration::from_secs(5);

impl DirLock {
    pub(crate) fn acquire(
        dir: &Path,
        name: &str,
        stale_after: Duration,
        timeout: Duration,
    ) -> Result<DirLockGuard> {
        Self::acquire_with(dir, name, stale_after, timeout, no_hook)
    }

    fn acquire_with(
        dir: &Path,
        name: &str,
        stale_after: Duration,
        timeout: Duration,
        writing: impl FnOnce(&Path),
    ) -> Result<DirLockGuard> {
        let mut writing = Some(writing);
        io(dir, std::fs::create_dir_all(dir))?;
        let path = dir.join(format!("{name}.lock"));
        let start = Instant::now();
        let mut backoff = Duration::from_millis(5);
        loop {
            if let Some(done) = publish(&path, stale_after, &mut writing).transpose() {
                break done;
            }
            let broke = is_stale(&path, stale_after) && break_lock(&path, stale_after);
            if let Err(e) = wait_or_timeout(broke, &path, start, timeout, &mut backoff) {
                break Err(e);
            }
        }
    }
}

fn wait_or_timeout(
    broke: bool,
    path: &Path,
    start: Instant,
    timeout: Duration,
    backoff: &mut Duration,
) -> Result<()> {
    if broke {
        Ok(())
    } else if start.elapsed() >= timeout {
        let waited = start.elapsed();
        Err(FsxError::LockTimeout {
            path: path.to_path_buf(),
            waited,
        })
    } else {
        std::thread::sleep((*backoff).min(timeout.saturating_sub(start.elapsed())));
        *backoff = (*backoff * 2).min(Duration::from_millis(100));
        Ok(())
    }
}

fn no_hook(_lock: &Path) {}

fn publish(
    path: &Path,
    stale_after: Duration,
    writing: &mut Option<impl FnOnce(&Path)>,
) -> Result<Option<DirLockGuard>> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Ok(None);
    }
    let (parent, name) = parent_and_name(path)?;
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let stage = parent.join(format!(".{name}.new-{}", &nonce[..12]));
    io(&stage, std::fs::create_dir(&stage))?;
    let owner = LockOwner {
        pid: std::process::id(),
        host: host_name(),
        acquired_at: crate::clock::stamp(chrono::Utc::now()),
        nonce,
        started: crate::procid::start_time(std::process::id()),
        stale_after_s: Some(stale_after.as_secs()),
    };
    let json = serde_json::to_vec(&owner).expect("LockOwner serializes");
    if let Some(writing) = writing.take() {
        writing(path);
    }
    let staged = write_owner(&stage.join("owner"), &json).map(|()| rename_noreplace(&stage, path));
    match staged {
        Ok(Ok(())) => Ok(Some(DirLockGuard {
            path: path.to_path_buf(),
            nonce: Some(owner.nonce),
        })),
        Ok(Err(e)) => {
            let _ = std::fs::remove_dir_all(&stage);
            let taken = matches!(
                e.kind(),
                std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::DirectoryNotEmpty
            );
            if taken || std::fs::symlink_metadata(path).is_ok() {
                return Ok(None);
            }
            io(path, Err(e))
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage);
            Err(e)
        }
    }
}

fn write_owner(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = io(path, create_new_file(path, PRIVATE_FILE))?;
    set_mode(path, PRIVATE_FILE)?;
    io(path, f.write_all(bytes))
}

fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let from_c = std::ffi::CString::new(from.as_os_str().as_bytes())?;
        let to_c = std::ffi::CString::new(to.as_os_str().as_bytes())?;
        // SAFETY: both arguments are NUL-terminated paths that outlive the call.
        #[cfg(target_os = "macos")]
        let r = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
        // SAFETY: as above.
        #[cfg(target_os = "linux")]
        let r = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from_c.as_ptr(),
                libc::AT_FDCWD,
                to_c.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if r == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if !matches!(
            e.raw_os_error(),
            Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)
        ) {
            return Err(e);
        }
    }
    std::fs::rename(from, to)
}

fn age(path: &Path) -> Option<Duration> {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
}

fn is_stale(path: &Path, stale_after: Duration) -> bool {
    let age = age(path);
    let owner = read_owner(path);
    let limit = owner
        .as_ref()
        .and_then(|o| o.stale_after_s)
        .map_or(stale_after, |s| stale_after.max(Duration::from_secs(s)));
    if age.is_some_and(|a| a >= limit) {
        return true;
    }
    match owner {
        Some(o) => o.host == host_name() && !crate::procid::alive(o.pid, o.started),
        None => age.is_some_and(|a| a >= OWNERLESS_GRACE),
    }
}

const BREAKER_STALE_AFTER: Duration = Duration::from_secs(5);

struct BreakerGuard {
    _dir: Option<std::fs::File>,
}

impl BreakerGuard {
    #[cfg(unix)]
    fn take(lock: &Path) -> Option<BreakerGuard> {
        use std::os::unix::io::AsRawFd;
        match lock.parent().and_then(|d| std::fs::File::open(d).ok()) {
            // SAFETY: `dir` is an open directory `File` that outlives the call, so its raw fd is valid;
            // `flock` touches no memory.
            Some(dir) => match unsafe {
                libc::flock(dir.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB)
            } {
                0 => Some(BreakerGuard { _dir: Some(dir) }),
                _ if std::io::Error::last_os_error().raw_os_error() == Some(libc::EWOULDBLOCK) => {
                    None
                }
                _ => Some(BreakerGuard { _dir: None }),
            },
            None => Some(BreakerGuard { _dir: None }),
        }
    }

    #[cfg(not(unix))]
    fn take(lock: &Path) -> Option<BreakerGuard> {
        let _ = lock;
        Some(BreakerGuard { _dir: None })
    }
}

impl Drop for BreakerGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(dir) = &self._dir {
            use std::os::unix::io::AsRawFd;
            // SAFETY: `dir` is the open directory `File` this guard owns, so its raw fd is valid until drop;
            // `flock` touches no memory.
            unsafe { libc::flock(dir.as_raw_fd(), libc::LOCK_UN) };
        }
    }
}

fn break_lock(path: &Path, stale_after: Duration) -> bool {
    let Some(_guard) = BreakerGuard::take(path) else {
        return false;
    };
    let mut breaker = path.as_os_str().to_owned();
    breaker.push(".break");
    let breaker = PathBuf::from(breaker);
    let broke = if std::fs::create_dir(&breaker).is_ok() {
        let broke = is_stale(path, stale_after) && remove_lock(path);
        let _ = std::fs::remove_dir(&breaker);
        broke
    } else {
        clear_stale_breaker(&breaker);
        false
    };
    if broke {
        eprintln!("horch: broke stale lock {}", path.display());
    }
    broke
}

fn clear_stale_breaker(breaker: &Path) {
    if age(breaker).is_some_and(|a| a >= BREAKER_STALE_AFTER) {
        let _ = std::fs::remove_dir(breaker);
    }
}

#[derive(Debug)]
pub struct FileAtPath {
    path: PathBuf,
    identity: (u64, u64),
}

impl FileAtPath {
    pub fn new(path: PathBuf, open_file: &std::fs::Metadata) -> Self {
        Self {
            path,
            identity: file_identity(open_file),
        }
    }

    pub fn is_deleted_or_replaced(&self) -> bool {
        match std::fs::metadata(&self.path) {
            Ok(now) => file_identity(&now) != self.identity,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_file_in(dir: &Path) -> (PathBuf, std::fs::File, FileAtPath) {
        let path = dir.join("state").join("open");
        std::fs::create_dir(dir.join("state")).unwrap();
        let file = std::fs::File::create(&path).unwrap();
        let at_path = FileAtPath::new(path.clone(), &file.metadata().unwrap());
        (path, file, at_path)
    }

    #[test]
    fn a_written_file_is_still_the_file_at_its_path() {
        let tmp = tempfile::tempdir().unwrap();
        let (path, _file, at_path) = open_file_in(tmp.path());
        std::fs::write(&path, "more bytes").unwrap();
        assert!(!at_path.is_deleted_or_replaced());
    }

    #[test]
    fn a_file_whose_folder_is_deleted_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let (path, _file, at_path) = open_file_in(tmp.path());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(at_path.is_deleted_or_replaced());
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_at_the_path_is_another_file() {
        let tmp = tempfile::tempdir().unwrap();
        let (path, _file, at_path) = open_file_in(tmp.path());
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        assert!(at_path.is_deleted_or_replaced());
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_cannot_be_read_is_not_gone() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (path, _file, at_path) = open_file_in(tmp.path());
        let folder = path.parent().unwrap();
        let set_mode =
            |mode| std::fs::set_permissions(folder, PermissionsExt::from_mode(mode)).unwrap();
        set_mode(0o000);
        let is_gone = at_path.is_deleted_or_replaced();
        set_mode(0o700);
        assert!(!is_gone);
    }

    #[test]
    fn mea_09_create_immutable_refuses_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("blob.json");
        assert_eq!(
            create_immutable(&p, b"one", PRIVATE_FILE).unwrap(),
            Created::Written
        );
        assert_eq!(
            create_immutable(&p, b"one", PRIVATE_FILE).unwrap(),
            Created::AlreadyIdentical
        );
        let err = create_immutable(&p, b"two", PRIVATE_FILE).unwrap_err();
        assert!(matches!(err, FsxError::Conflict { .. }), "{err}");
        assert_eq!(std::fs::read(&p).unwrap(), b"one");
    }

    #[test]
    fn create_immutable_shows_no_partial_file() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("output.json");
        let mut seen = None;
        let made = create_immutable_with(&p, b"answer", PRIVATE_FILE, || {
            seen = Some(p.exists());
        })
        .unwrap();
        assert_eq!(made, Created::Written);
        assert_eq!(seen, Some(false), "the file was visible before its bytes");
        assert_eq!(std::fs::read(&p).unwrap(), b"answer");
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["output.json"], "no temp file is left behind");
        let err = create_immutable(&p, b"other", PRIVATE_FILE).unwrap_err();
        assert!(matches!(err, FsxError::Conflict { .. }), "{err}");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn mea_09_write_atomic_replaces_durably() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("state.json");
        write_atomic(&p, b"first", PRIVATE_FILE).unwrap();
        write_atomic(&p, b"second", PRIVATE_FILE).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"second");
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["state.json"], "no temp file is left behind");
    }

    #[cfg(unix)]
    #[test]
    fn sec_05_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("a").join("dataset");
        ensure_private_dir(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);
        let replaced = dir.join("r.json");
        write_atomic(&replaced, b"x", PRIVATE_FILE).unwrap();
        assert_eq!(mode(&replaced), 0o600);
        let created = dir.join("c.json");
        create_immutable(&created, b"x", PRIVATE_FILE).unwrap();
        assert_eq!(mode(&created), 0o600);
        let lock = DirLock::acquire(
            &dir,
            "events",
            Duration::from_secs(60),
            Duration::from_secs(1),
        )
        .unwrap();
        assert_eq!(mode(&lock.path().join("owner")), 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn ensure_private_dir_makes_each_new_parent_private() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let tmp = tempfile::tempdir().unwrap();
        let existing = tmp.path().join("existing");
        std::fs::create_dir(&existing).unwrap();
        std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o755)).unwrap();
        let leaf = existing.join("one").join("two").join("leaf");
        ensure_private_dir(&leaf).unwrap();
        for dir in [
            &leaf,
            &existing.join("one").join("two"),
            &existing.join("one"),
        ] {
            assert_eq!(mode(dir), 0o700, "{}", dir.display());
        }
        assert_eq!(mode(&existing), 0o755, "an existing parent keeps its mode");
    }

    #[test]
    fn dirlock_excludes_second_holder() {
        let tmp = tempfile::tempdir().unwrap();
        let stale = Duration::from_secs(60);
        let held = DirLock::acquire(tmp.path(), "events", stale, Duration::from_secs(1)).unwrap();
        let owner: LockOwner =
            serde_json::from_slice(&std::fs::read(held.path().join("owner")).unwrap()).unwrap();
        assert_eq!(owner.pid, std::process::id());
        let err =
            DirLock::acquire(tmp.path(), "events", stale, Duration::from_millis(50)).unwrap_err();
        assert!(matches!(err, FsxError::LockTimeout { .. }), "{err}");
        drop(held);
        assert!(!tmp.path().join("events.lock").exists(), "released on drop");
        DirLock::acquire(tmp.path(), "events", stale, Duration::from_secs(1))
            .expect("free again after release");
    }

    #[test]
    fn dirlock_breaks_dead_owner() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        std::fs::create_dir(&lock).unwrap();
        let dead = LockOwner {
            pid: 999_999_999,
            host: host_name(),
            acquired_at: "2026-09-28T17:00:00Z".into(),
            nonce: "dead".into(),
            started: None,
            stale_after_s: None,
        };
        std::fs::write(lock.join("owner"), serde_json::to_vec(&dead).unwrap()).unwrap();
        let held = DirLock::acquire(
            tmp.path(),
            "events",
            Duration::from_secs(3600),
            Duration::from_secs(1),
        )
        .expect("the dead owner's lock is broken");
        let owner: LockOwner =
            serde_json::from_slice(&std::fs::read(held.path().join("owner")).unwrap()).unwrap();
        assert_eq!(owner.pid, std::process::id());
    }

    #[cfg(unix)]
    #[test]
    fn trf_06_a_live_holders_lock_is_stale_only_after_its_own_age() {
        let tmp = tempfile::tempdir().unwrap();
        let hour = Duration::from_secs(3600);
        let held = DirLock::acquire(tmp.path(), "land-x", hour, Duration::from_secs(1)).unwrap();
        let lock = held.path().to_path_buf();
        assert_eq!(read_owner(&lock).unwrap().stale_after_s, Some(3600));
        let aged = |by: Duration| {
            std::fs::File::open(&lock)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - by)
                .unwrap();
        };
        let second = Duration::from_secs(1);
        aged(Duration::from_secs(60));
        assert!(!is_stale(&lock, second), "the holder's hour is not over");
        let err =
            DirLock::acquire(tmp.path(), "land-x", second, Duration::from_millis(50)).unwrap_err();
        assert!(matches!(err, FsxError::LockTimeout { .. }), "{err}");
        assert!(
            lock.join("owner").exists(),
            "the live holder keeps its lock"
        );
        aged(2 * hour);
        assert!(is_stale(&lock, second), "the holder's hour is over");
        let mut old = read_owner(&lock).unwrap();
        old.stale_after_s = None;
        std::fs::write(lock.join("owner"), serde_json::to_vec(&old).unwrap()).unwrap();
        aged(Duration::from_secs(60));
        assert!(is_stale(&lock, second));
        assert!(!is_stale(&lock, hour));
    }

    #[test]
    fn dirlock_breaks_an_owner_whose_pid_was_reused() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        let me = std::process::id();
        let owner = |started| LockOwner {
            pid: me,
            host: host_name(),
            acquired_at: "2026-09-28T17:00:00Z".into(),
            nonce: "old".into(),
            started,
            stale_after_s: None,
        };
        std::fs::create_dir(&lock).unwrap();
        std::fs::write(
            lock.join("owner"),
            serde_json::to_vec(&owner(None)).unwrap(),
        )
        .unwrap();
        let hour = Duration::from_secs(3600);
        assert!(!is_stale(&lock, hour), "an old owner file: the pid decides");
        let Some(mine) = crate::procid::start_time(me) else {
            return;
        };
        std::fs::write(
            lock.join("owner"),
            serde_json::to_vec(&owner(Some(mine))).unwrap(),
        )
        .unwrap();
        assert!(!is_stale(&lock, hour), "the same process holds it");
        std::fs::write(
            lock.join("owner"),
            serde_json::to_vec(&owner(Some(mine + 1))).unwrap(),
        )
        .unwrap();
        assert!(is_stale(&lock, hour), "the pid now names another process");
        let held = DirLock::acquire(tmp.path(), "events", hour, Duration::from_secs(1))
            .expect("the reused pid's lock is broken");
        let new: LockOwner =
            serde_json::from_slice(&std::fs::read(held.path().join("owner")).unwrap()).unwrap();
        assert_eq!(new.started, Some(mine));
    }

    #[test]
    fn dirlock_stale_holder_does_not_release_the_next_holder() {
        let tmp = tempfile::tempdir().unwrap();
        let first =
            DirLock::acquire(tmp.path(), "events", Duration::ZERO, Duration::from_secs(1)).unwrap();
        let second =
            DirLock::acquire(tmp.path(), "events", Duration::ZERO, Duration::from_secs(1)).unwrap();
        drop(first);
        assert!(
            second.path().join("owner").is_file(),
            "the second holder keeps its lock"
        );
        drop(second);
        assert!(!tmp.path().join("events.lock").exists());
    }

    #[test]
    fn dirlock_concurrent_breakers_keep_one_holder() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        for round in 0..10 {
            let tmp = tempfile::tempdir().unwrap();
            let lock = tmp.path().join("events.lock");
            std::fs::create_dir(&lock).unwrap();
            let dead = LockOwner {
                pid: 999_999_999,
                host: host_name(),
                acquired_at: "2026-09-28T17:00:00Z".into(),
                nonce: "dead".into(),
                started: None,
                stale_after_s: None,
            };
            std::fs::write(lock.join("owner"), serde_json::to_vec(&dead).unwrap()).unwrap();
            #[cfg(unix)]
            if round % 2 == 1 {
                let breaker = tmp.path().join("events.lock.break");
                std::fs::create_dir(&breaker).unwrap();
                let old = std::time::SystemTime::now() - BREAKER_STALE_AFTER * 2;
                std::fs::File::open(&breaker)
                    .unwrap()
                    .set_modified(old)
                    .unwrap();
            }
            let inside = Arc::new(AtomicUsize::new(0));
            let most = Arc::new(AtomicUsize::new(0));
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    let dir = tmp.path().to_path_buf();
                    let (inside, most) = (inside.clone(), most.clone());
                    std::thread::spawn(move || {
                        let held = DirLock::acquire(
                            &dir,
                            "events",
                            Duration::from_secs(3600),
                            Duration::from_secs(120),
                        )?;
                        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(1));
                        inside.fetch_sub(1, Ordering::SeqCst);
                        drop(held);
                        Ok::<(), FsxError>(())
                    })
                })
                .collect();
            for t in threads {
                t.join().unwrap().expect("every thread gets the lock");
            }
            assert_eq!(most.load(Ordering::SeqCst), 1, "one holder at a time");
            assert!(stages(tmp.path()).is_empty(), "{:?}", stages(tmp.path()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn dirlock_left_breaker_does_not_block() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        std::fs::create_dir(&lock).unwrap();
        let dead = LockOwner {
            pid: 999_999_999,
            host: host_name(),
            acquired_at: "2026-09-28T17:00:00Z".into(),
            nonce: "dead".into(),
            started: None,
            stale_after_s: None,
        };
        std::fs::write(lock.join("owner"), serde_json::to_vec(&dead).unwrap()).unwrap();
        let breaker = tmp.path().join("events.lock.break");
        std::fs::create_dir(&breaker).unwrap();
        let old = std::time::SystemTime::now() - BREAKER_STALE_AFTER * 2;
        std::fs::File::open(&breaker)
            .unwrap()
            .set_modified(old)
            .unwrap();
        DirLock::acquire(
            tmp.path(),
            "events",
            Duration::from_secs(3600),
            Duration::from_secs(60),
        )
        .expect("the left breaker is removed and the dead lock broken");
        assert!(!breaker.exists());
    }

    #[cfg(unix)]
    #[test]
    fn dirlock_paused_breaker_blocks_other_breakers() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        std::fs::create_dir(&lock).unwrap();
        let dead = LockOwner {
            pid: 999_999_999,
            host: host_name(),
            acquired_at: "2026-09-28T17:00:00Z".into(),
            nonce: "dead".into(),
            started: None,
            stale_after_s: None,
        };
        std::fs::write(lock.join("owner"), serde_json::to_vec(&dead).unwrap()).unwrap();
        let breaker = tmp.path().join("events.lock.break");
        std::fs::create_dir(&breaker).unwrap();
        let old = std::time::SystemTime::now() - BREAKER_STALE_AFTER * 2;
        std::fs::File::open(&breaker)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let stale = Duration::from_secs(3600);

        let paused = BreakerGuard::take(&lock).expect("the guard is free");
        for _ in 0..3 {
            assert!(!break_lock(&lock, stale));
        }
        assert!(breaker.exists(), "the paused breaker keeps its directory");
        assert!(lock.join("owner").is_file(), "the lock is not broken twice");

        drop(paused);
        assert!(
            !break_lock(&lock, stale),
            "the left breaker is removed first"
        );
        assert!(!breaker.exists());
        assert!(break_lock(&lock, stale), "then the dead lock is broken");
        assert!(!lock.exists());
    }

    #[cfg(unix)]
    #[test]
    fn dirlock_guard_is_free_while_a_forked_child_shares_it() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        let held = BreakerGuard::take(&lock).expect("the guard is free");
        // SAFETY: the child only calls `pause` and `_exit`, which are
        // async-signal-safe; it stands for a child between fork and exec.
        let child = unsafe { libc::fork() };
        assert!(child >= 0, "fork failed");
        if child == 0 {
            // SAFETY: the forked child runs only `pause` and `_exit`, both async-signal-safe.
            unsafe {
                libc::pause();
                libc::_exit(0);
            }
        }
        drop(held);
        let free = BreakerGuard::take(&lock).is_some();
        // SAFETY: `child` is the pid of the child forked above, which this test has not yet reaped;
        // SIGKILL and `waitpid` with a null status pointer touch no memory.
        unsafe {
            libc::kill(child, libc::SIGKILL);
            libc::waitpid(child, std::ptr::null_mut(), 0);
        }
        assert!(free, "the dropped guard is free while the child lives");
    }

    fn stages(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".events.lock.new-"))
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn dirlock_slow_owner_write_keeps_the_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let hour = Duration::from_secs(3600);
        let mut hook_ran = false;
        let first = DirLock::acquire_with(tmp.path(), "events", hour, hour, |lock| {
            hook_ran = true;
            assert!(
                std::fs::symlink_metadata(lock).is_err(),
                "no lock is visible before its owner is written"
            );
            DirLock::acquire(tmp.path(), "events", hour, Duration::from_millis(50))
                .expect("the lock is free until it is published");
        })
        .expect("the writer gets the lock after the second holder released it");
        assert!(hook_ran, "the checks above run while the owner is written");
        let owner = read_owner(first.path()).expect("the owner file is written");
        assert_eq!(owner.pid, std::process::id());
        assert_eq!(Some(&owner.nonce), first.nonce.as_ref());
        assert!(stages(tmp.path()).is_empty(), "{:?}", stages(tmp.path()));
    }

    #[cfg(unix)]
    #[test]
    fn dirlock_writer_that_loses_the_rename_waits() {
        let tmp = tempfile::tempdir().unwrap();
        let hour = Duration::from_secs(3600);
        let mut held = None;
        let lost = DirLock::acquire_with(
            tmp.path(),
            "events",
            hour,
            Duration::from_millis(100),
            |_| {
                held = Some(
                    DirLock::acquire(tmp.path(), "events", hour, Duration::from_millis(50))
                        .unwrap(),
                );
            },
        )
        .unwrap_err();
        assert!(matches!(lost, FsxError::LockTimeout { .. }), "{lost}");
        let held = held.unwrap();
        let owner = read_owner(held.path()).expect("the holder keeps its owner file");
        assert_eq!(Some(&owner.nonce), held.nonce.as_ref());
        assert!(stages(tmp.path()).is_empty(), "{:?}", stages(tmp.path()));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn rename_noreplace_keeps_an_empty_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        std::fs::create_dir(&lock).unwrap();
        let stage = tmp.path().join(".events.lock.new-test");
        std::fs::create_dir(&stage).unwrap();
        std::fs::write(stage.join("owner"), b"{}").unwrap();
        let err = rename_noreplace(&stage, &lock).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists, "{err}");
        assert_eq!(std::fs::read_dir(&lock).unwrap().count(), 0);
        assert!(stage.join("owner").is_file());
    }

    #[test]
    fn dirlock_fresh_ownerless_lock_is_held() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        std::fs::create_dir(&lock).unwrap();
        let err = DirLock::acquire(
            tmp.path(),
            "events",
            Duration::from_secs(3600),
            Duration::from_millis(50),
        )
        .unwrap_err();
        assert!(matches!(err, FsxError::LockTimeout { .. }), "{err}");
        assert!(lock.is_dir());
        assert_eq!(std::fs::read_dir(&lock).unwrap().count(), 0);
    }

    #[test]
    fn dirlock_breaks_old_lock() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("events.lock")).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        DirLock::acquire(
            tmp.path(),
            "events",
            Duration::from_millis(10),
            Duration::from_secs(60),
        )
        .expect("a lock older than stale_after is broken");
    }

    #[test]
    fn only_a_missing_file_is_read_as_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        assert_eq!(read_text_if_present(&path).unwrap(), None);
        std::fs::write(&path, vec![b'x'; READ_LIMIT as usize]).unwrap();
        let full = read_text_if_present(&path).unwrap().unwrap();
        assert_eq!(full.len() as u64, READ_LIMIT);

        std::fs::write(&path, vec![b'x'; READ_LIMIT as usize + 1]).unwrap();
        let too_large = read_text_if_present(&path).unwrap_err();
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        let not_text = read_text_if_present(&path).unwrap_err();
        let folder = read_text_if_present(tmp.path()).unwrap_err();

        assert!(too_large.to_string().ends_with("over 1 MiB"));
        assert!(not_text.to_string().starts_with(path.to_str().unwrap()));
        assert!(folder.to_string().starts_with(tmp.path().to_str().unwrap()));
    }

    #[test]
    fn each_file_gets_1_warning() {
        let tmp = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|name| tmp.path().join(name));
        assert!(is_first_warning(&first));
        assert!(!is_first_warning(&first));
        assert!(is_first_warning(&second));
    }

    #[test]
    fn read_regular_bounded_reads_text_up_to_the_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("settings.json");
        assert_eq!(
            read_regular_bounded(&p),
            Ok(None),
            "no file: nothing to read"
        );
        std::fs::write(&p, "{\"a\":1}").unwrap();
        assert_eq!(read_regular_bounded(&p), Ok(Some("{\"a\":1}".to_string())));
        std::fs::write(&p, vec![b'x'; READ_LIMIT as usize]).unwrap();
        let full = read_regular_bounded(&p)
            .unwrap()
            .expect("exactly the limit is read");
        assert_eq!(full.len() as u64, READ_LIMIT);
        std::fs::write(&p, vec![b'x'; READ_LIMIT as usize + 1]).unwrap();
        assert_eq!(read_regular_bounded(&p), Err(Refused::TooLarge));
        std::fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(
            read_regular_bounded(&p),
            Ok(None),
            "not UTF-8: nothing to read"
        );
    }

    #[cfg(unix)]
    #[test]
    fn read_regular_bounded_refuses_a_directory_and_a_fifo() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_regular_bounded(tmp.path()), Err(Refused::NotRegular));
        let fifo = tmp.path().join("pipe");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a NUL-terminated path that outlives the call.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert_eq!(read_regular_bounded(&fifo), Err(Refused::NotRegular));
    }

    #[test]
    fn refresh_writes_a_heartbeat_only_while_owned() {
        let tmp = tempfile::tempdir().unwrap();
        let stale = Duration::from_secs(60);
        let held = DirLock::acquire(tmp.path(), "events", stale, Duration::from_secs(1)).unwrap();
        held.refresh().expect("the holder refreshes its own lock");
        let nonce = held.nonce.clone().unwrap();
        assert!(held.path().join(format!("heartbeat-{nonce}")).is_file());

        let mut other = read_owner(held.path()).unwrap();
        other.nonce = "someone-else".into();
        std::fs::write(
            held.path().join("owner"),
            serde_json::to_vec(&other).unwrap(),
        )
        .unwrap();
        let err = held.refresh().unwrap_err();
        assert!(
            err.to_string()
                .ends_with("lock is no longer owned by this guard"),
            "{err}"
        );
        drop(held);
        assert!(
            tmp.path().join("events.lock").exists(),
            "a guard does not remove a lock it no longer owns"
        );

        let unowned = DirLockGuard {
            path: tmp.path().join("other.lock"),
            nonce: None,
        };
        let err = unowned.refresh().unwrap_err();
        assert!(
            err.to_string().ends_with("lock owner is not initialized"),
            "{err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn breaker_guard_without_a_parent_dir_holds_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("missing").join("events.lock");
        let guard = BreakerGuard::take(&lock).expect("no directory to lock: free");
        assert!(guard._dir.is_none());
    }

    #[test]
    fn break_lock_keeps_a_fresh_breaker_and_the_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("events.lock");
        std::fs::create_dir(&lock).unwrap();
        let breaker = tmp.path().join("events.lock.break");
        std::fs::create_dir(&breaker).unwrap();
        assert!(!break_lock(&lock, Duration::ZERO));
        assert!(
            breaker.is_dir(),
            "a fresh breaker belongs to a live process"
        );
        assert!(lock.is_dir());
    }
}
