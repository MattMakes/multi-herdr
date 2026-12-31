pub fn start_time(pid: u32) -> Option<u64> {
    let pid = raw(pid)?;
    imp::start_time(pid)
}

pub fn started_at(pid: u32) -> Option<std::time::SystemTime> {
    let pid = raw(pid)?;
    imp::started_at(pid)
}

pub fn boot_time() -> Option<std::time::SystemTime> {
    imp::boot_time()
}

pub fn started_time(started: u64) -> Option<std::time::SystemTime> {
    imp::started_time(started)
}

pub fn alive(pid: u32, started: Option<u64>) -> bool {
    if !crate::fsx::pid_alive(pid) {
        return false;
    }
    match (started, start_time(pid)) {
        (Some(want), Some(now)) => want == now,
        _ => true,
    }
}

pub fn is_same(pid: u32, started: u64) -> bool {
    start_time(pid) == Some(started)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identity {
    Same,
    Gone,
    Unknown,
}

pub fn identity(pid: u32, started: Option<u64>) -> Identity {
    if !crate::fsx::pid_alive(pid) {
        return Identity::Gone;
    }
    match (started, start_time(pid).or_else(|| foreign_start_time(pid))) {
        (Some(want), Some(now)) if want == now => Identity::Same,
        (Some(_), Some(_)) => Identity::Gone,
        _ => Identity::Unknown,
    }
}

#[cfg(target_os = "macos")]
fn foreign_start_time(pid: u32) -> Option<u64> {
    raw(pid).and_then(imp::sysctl_start_time)
}

#[cfg(not(target_os = "macos"))]
fn foreign_start_time(_pid: u32) -> Option<u64> {
    None
}

#[cfg(target_os = "macos")]
pub fn is_same_sandboxed(pid: u32, started: u64) -> bool {
    raw(pid).and_then(imp::sysctl_start_time) == Some(started)
}

#[cfg(not(target_os = "macos"))]
pub fn is_same_sandboxed(_pid: u32, _started: u64) -> bool {
    false
}

pub fn parent(pid: u32) -> Option<u32> {
    raw(pid).and_then(imp::parent)
}

pub fn working_in(folder: &std::path::Path) -> std::io::Result<Vec<u32>> {
    let folder = folder.canonicalize()?;
    let mut working = working_folders(folder.metadata()?.created().ok())?;
    working.retain(|(_, path)| path.starts_with(&folder));
    Ok(working.into_iter().map(|(pid, _)| pid).collect())
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
const LEAD_OF_AN_OLDER_PROCESS: std::time::Duration = std::time::Duration::from_secs(60);

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
fn working_folders(
    made: Option<std::time::SystemTime>,
) -> std::io::Result<Vec<(u32, std::path::PathBuf)>> {
    let may_be_inside = |pid| Ok(imp::is_own(pid)? && !is_older(imp::started_at(pid), made));
    folders_of(imp::pids()?, imp::working_folder, may_be_inside)
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
fn is_older(
    process_started: Option<std::time::SystemTime>,
    folder_made: Option<std::time::SystemTime>,
) -> bool {
    let (Some(started), Some(made)) = (process_started, folder_made) else {
        return false;
    };
    made.duration_since(started)
        .is_ok_and(|lead| lead >= LEAD_OF_AN_OLDER_PROCESS)
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
fn folders_of(
    pids: Vec<libc::pid_t>,
    working_folder: impl Fn(libc::pid_t) -> std::io::Result<std::path::PathBuf>,
    may_be_inside: impl Fn(libc::pid_t) -> std::io::Result<bool>,
) -> std::io::Result<Vec<(u32, std::path::PathBuf)>> {
    let mut found = Vec::new();
    for pid in pids {
        let Ok(id) = u32::try_from(pid) else { continue };
        match working_folder(pid) {
            Ok(folder) => found.push((id, folder)),
            Err(e) if has_ended(&e) => {}
            Err(e) => {
                if e.kind() == std::io::ErrorKind::PermissionDenied && !may_be_inside(pid)? {
                    continue;
                }
                return Err(std::io::Error::new(
                    e.kind(),
                    format!("the working folder of the process {pid}: {e}"),
                ));
            }
        }
    }
    Ok(found)
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
fn has_ended(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ESRCH)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
fn working_folders(
    _made: Option<std::time::SystemTime>,
) -> std::io::Result<Vec<(u32, std::path::PathBuf)>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(unix)]
pub fn is_same_group(pgid: u32, started: u64) -> bool {
    let Some(group) = raw(pgid) else {
        return false;
    };
    match start_time(pgid) {
        // SAFETY: plain syscall; a pid that has gone answers -1.
        Some(now) => now == started && (unsafe { libc::getpgid(group) }) == group,
        // SAFETY: signal 0 checks that the group has a member; nothing is sent.
        None => (unsafe { libc::kill(-group, 0) }) == 0,
    }
}

pub const START_CLOCK_PAUSE: std::time::Duration = std::time::Duration::from_millis(20);

pub fn started_by(pid: u32, t: std::time::SystemTime) -> bool {
    raw(pid).and_then(|pid| imp::started_by(pid, t)) == Some(true)
}

pub fn os_pid(pid: u32) -> Option<i32> {
    i32::try_from(pid).ok().filter(|p| *p > 0)
}

fn raw(pid: u32) -> Option<i32> {
    os_pid(pid)
}

#[cfg(unix)]
pub fn signal_same(pid: u32, started: u64, signal: i32) -> bool {
    raw(pid).is_some_and(|os| signal_os(pid, os, started, signal))
}

#[cfg(unix)]
fn signal_os(pid: u32, os: i32, started: u64, signal: i32) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(sent) = imp::pidfd_signal(os, signal, || is_same(pid, started)) {
        return sent;
    }
    // SAFETY: plain syscall on a pid checked to be positive.
    is_same(pid, started) && unsafe { libc::kill(os, signal) } == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Term,
    Kill,
}

pub fn stop_same(pid: u32, started: u64, how: Stop) -> bool {
    #[cfg(unix)]
    {
        let signal = match how {
            Stop::Term => libc::SIGTERM,
            Stop::Kill => libc::SIGKILL,
        };
        signal_same(pid, started, signal)
    }
    #[cfg(windows)]
    {
        let _ = how;
        raw(pid).is_some_and(|os| imp::terminate_same(os, started))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (pid, started, how);
        false
    }
}

#[cfg(windows)]
pub(crate) fn windows_running(pid: i32) -> bool {
    imp::running(pid)
}

#[cfg(target_os = "macos")]
mod imp {
    pub(super) fn start_time(pid: i32) -> Option<u64> {
        bsd_info(pid).map(|info| info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
    }

    pub(super) fn parent(pid: i32) -> Option<u32> {
        bsd_info(pid)
            .map(|info| info.pbi_ppid)
            .or_else(|| sysctl_parent(pid))
    }

    fn bsd_info(pid: i32) -> Option<libc::proc_bsdinfo> {
        // SAFETY: `proc_bsdinfo` is plain data, and an all-zero value is valid.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: the buffer is a zeroed `proc_bsdinfo` of `size` bytes.
        let n = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        (n == size).then_some(info)
    }

    const PROC_UID_ONLY: u32 = 4;
    const PID_SIZE: usize = std::mem::size_of::<libc::pid_t>();
    const ROOM_FOR_NEW_PROCESSES: usize = 64;

    pub(super) fn is_own(pid: libc::pid_t) -> std::io::Result<bool> {
        Ok(pids()?.contains(&pid))
    }

    pub(super) fn pids() -> std::io::Result<Vec<libc::pid_t>> {
        // SAFETY: `geteuid` has no preconditions.
        let user = unsafe { libc::geteuid() };
        // SAFETY: a null buffer of size 0 asks only for the needed size.
        let needed = unsafe { libc::proc_listpids(PROC_UID_ONLY, user, std::ptr::null_mut(), 0) };
        let needed = usize::try_from(needed).unwrap_or(0) / PID_SIZE;
        let mut pids = vec![0; needed + ROOM_FOR_NEW_PROCESSES];
        let size = libc::c_int::try_from(pids.len() * PID_SIZE).map_err(std::io::Error::other)?;
        // SAFETY: `pids` has `size` writable bytes.
        let used =
            unsafe { libc::proc_listpids(PROC_UID_ONLY, user, pids.as_mut_ptr().cast(), size) };
        if used <= 0 {
            return Err(std::io::Error::last_os_error());
        }
        if used == size {
            return Err(std::io::Error::other("the list of processes is cut off"));
        }
        pids.retain(|pid| *pid > 0);
        Ok(pids)
    }

    pub(super) fn working_folder(pid: libc::pid_t) -> std::io::Result<std::path::PathBuf> {
        use std::os::unix::ffi::OsStrExt;
        // SAFETY: `proc_vnodepathinfo` is plain data, and an all-zero value is valid.
        let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        // SAFETY: the buffer is a zeroed `proc_vnodepathinfo` of `size` bytes.
        let n = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDVNODEPATHINFO,
                0,
                (&mut info as *mut libc::proc_vnodepathinfo).cast(),
                size,
            )
        };
        if n != size {
            return Err(std::io::Error::last_os_error());
        }
        let path: Vec<u8> = info
            .pvi_cdir
            .vip_path
            .as_flattened()
            .iter()
            .map(|byte| *byte as u8)
            .take_while(|byte| *byte != 0)
            .collect();
        Ok(std::ffi::OsStr::from_bytes(&path).into())
    }

    const KINFO_PROC_SIZE: usize = 648;
    const KINFO_PROC_PPID: usize = 560;

    fn kinfo_proc(pid: i32) -> Option<[u8; KINFO_PROC_SIZE]> {
        let mut mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
        let mut bytes = [0_u8; KINFO_PROC_SIZE];
        let mut len = KINFO_PROC_SIZE;
        // SAFETY: `bytes` has `len` writable bytes, `mib` holds 4 valid
        // integers, and the remaining input pointers are null.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as libc::c_uint,
                bytes.as_mut_ptr().cast(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        (rc == 0 && len == KINFO_PROC_SIZE).then_some(bytes)
    }

    pub(super) fn sysctl_start_time(pid: i32) -> Option<u64> {
        let bytes = kinfo_proc(pid)?;
        // SAFETY: `bytes` holds a whole `kinfo_proc`, which starts with a
        // `timeval`; the buffer need not be aligned, so read it unaligned.
        let started = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<libc::timeval>()) };
        let seconds = u64::try_from(started.tv_sec).ok()?;
        let micros = u64::try_from(started.tv_usec).ok()?;
        (micros < 1_000_000)
            .then_some(())
            .and_then(|()| seconds.checked_mul(1_000_000)?.checked_add(micros))
    }

    pub(super) fn sysctl_parent(pid: i32) -> Option<u32> {
        let bytes = kinfo_proc(pid)?;
        let field = bytes.get(KINFO_PROC_PPID..KINFO_PROC_PPID + 4)?;
        let ppid = i32::from_ne_bytes(field.try_into().ok()?);
        u32::try_from(ppid).ok()
    }

    pub(super) fn boot_time() -> Option<std::time::SystemTime> {
        let mut mib = [libc::CTL_KERN, libc::KERN_BOOTTIME];
        let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::timeval>();
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as libc::c_uint,
                (&mut tv as *mut libc::timeval).cast(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || len != std::mem::size_of::<libc::timeval>() {
            return None;
        }
        let seconds = u64::try_from(tv.tv_sec).ok()?;
        let micros = u64::try_from(tv.tv_usec).ok()?;
        if micros >= 1_000_000 {
            return None;
        }
        Some(
            std::time::UNIX_EPOCH
                + std::time::Duration::new(seconds, (micros * 1_000) as u32),
        )
    }

    pub(super) fn started_time(started: u64) -> Option<std::time::SystemTime> {
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_micros(started))
    }

    pub(super) fn started_at(pid: i32) -> Option<std::time::SystemTime> {
        let micros = start_time(pid)?;
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_micros(micros))
    }

    pub(super) fn started_by(pid: i32, t: std::time::SystemTime) -> Option<bool> {
        Some(started_at(pid)? <= t)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod imp {
    pub(super) fn start_time(pid: i32) -> Option<u64> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        parse_stat(&stat)
    }

    pub(super) fn parent(pid: i32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat_field(&stat, 4)
    }

    pub(super) fn is_own(pid: libc::pid_t) -> std::io::Result<bool> {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: `geteuid` has no preconditions.
        let user = unsafe { libc::geteuid() };
        match std::fs::metadata(format!("/proc/{pid}")) {
            Ok(process) => Ok(process.uid() == user),
            Err(e) if super::has_ended(&e) => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub(super) fn pids() -> std::io::Result<Vec<libc::pid_t>> {
        let mut pids = Vec::new();
        for entry in std::fs::read_dir("/proc")? {
            pids.extend(
                entry?
                    .file_name()
                    .to_str()
                    .and_then(|n| n.parse::<libc::pid_t>().ok()),
            );
        }
        Ok(pids)
    }

    pub(super) fn working_folder(pid: libc::pid_t) -> std::io::Result<std::path::PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/cwd"))
    }

    pub(super) fn parse_stat(stat: &str) -> Option<u64> {
        stat_field(stat, 22)
    }

    pub(super) fn stat_field<T: std::str::FromStr>(stat: &str, n: usize) -> Option<T> {
        let (_, rest) = stat.rsplit_once(')')?;
        rest.split_whitespace().nth(n - 3)?.parse().ok()
    }

    pub(super) fn pidfd_signal(pid: i32, signal: i32, same: impl Fn() -> bool) -> Option<bool> {
        // SAFETY: plain syscalls; the fd is closed below.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if fd < 0 {
            let err = std::io::Error::last_os_error().raw_os_error();
            return (err != Some(libc::ENOSYS)).then_some(false);
        }
        let fd = fd as libc::c_int;
        // SAFETY: `fd` is the pidfd opened above and still open; the siginfo
        // pointer is null, which the syscall allows.
        let sent = same()
            && unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd,
                    signal,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            } == 0;
        // SAFETY: `fd` is the pidfd this function opened and closes only here.
        unsafe { libc::close(fd) };
        Some(sent)
    }

    fn since_boot(ticks: u64) -> Option<std::time::Duration> {
        // SAFETY: sysconf reads a constant.
        let hz = u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) }).ok()?;
        let nanos = ticks.checked_mul(1_000_000_000)?.checked_div(hz)?;
        Some(std::time::Duration::from_nanos(nanos))
    }

    fn start_since_boot(pid: i32) -> Option<std::time::Duration> {
        since_boot(start_time(pid)?)
    }

    fn boot_now() -> Option<std::time::Duration> {
        // SAFETY: timespec is plain integers; all-zero bytes are a valid value.
        let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
        // SAFETY: `ts` is a valid timespec to fill.
        let read = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) } == 0;
        read.then(|| std::time::Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32))
    }

    pub(super) fn started_by(pid: i32, t: std::time::SystemTime) -> Option<bool> {
        let start = start_since_boot(pid)?;
        let boot_now = boot_now()?;
        let now = std::time::SystemTime::now();
        let t_boot = match now.duration_since(t) {
            Ok(ago) => boot_now.checked_sub(ago)?,
            Err(ahead) => boot_now + ahead.duration(),
        };
        Some(start <= t_boot)
    }

    fn booted_at() -> Option<std::time::SystemTime> {
        static BOOTED: std::sync::OnceLock<Option<std::time::SystemTime>> =
            std::sync::OnceLock::new();
        *BOOTED.get_or_init(|| {
            let up = boot_now()?;
            std::time::SystemTime::now().checked_sub(up)
        })
    }

    pub(super) fn boot_time() -> Option<std::time::SystemTime> {
        booted_at()
    }

    pub(super) fn started_time(started: u64) -> Option<std::time::SystemTime> {
        booted_at()?.checked_add(since_boot(started)?)
    }

    pub(super) fn started_at(pid: i32) -> Option<std::time::SystemTime> {
        booted_at()?.checked_add(start_since_boot(pid)?)
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, FILETIME, HANDLE, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_ACCESS_RIGHTS,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };

    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    const TICKS_PER_SEC: u64 = 10_000_000;

    struct Process(HANDLE);

    impl Process {
        fn open(pid: i32, access: PROCESS_ACCESS_RIGHTS) -> Option<Self> {
            // SAFETY: plain call; a failure answers a null handle.
            let h = unsafe { OpenProcess(access, 0, pid as u32) };
            (!h.is_null()).then_some(Self(h))
        }

        fn running(&self) -> bool {
            let mut code = 0u32;
            // SAFETY: the handle is open and `code` is a valid u32 to fill.
            (unsafe { GetExitCodeProcess(self.0, &mut code) }) != 0 && code == STILL_ACTIVE as u32
        }

        fn start_time(&self) -> Option<u64> {
            if !self.running() {
                return None;
            }
            let zero = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
            // SAFETY: the handle is open and every pointer is a FILETIME.
            let ok = unsafe {
                GetProcessTimes(self.0, &mut created, &mut exited, &mut kernel, &mut user)
            };
            (ok != 0).then(|| {
                (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime)
            })
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle is open and closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub(super) fn start_time(pid: i32) -> Option<u64> {
        Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?.start_time()
    }

    pub(super) fn parent(_pid: i32) -> Option<u32> {
        None
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount64() -> u64;
    }

    pub(super) fn boot_time() -> Option<std::time::SystemTime> {
        let uptime = unsafe { GetTickCount64() };
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_millis(uptime))
    }

    pub(super) fn started_time(started: u64) -> Option<std::time::SystemTime> {
        Some(filetime_to_system(started))
    }

    pub(super) fn started_at(pid: i32) -> Option<std::time::SystemTime> {
        Some(filetime_to_system(start_time(pid)?))
    }

    pub(super) fn filetime_to_system(ticks: u64) -> std::time::SystemTime {
        use std::time::{Duration, UNIX_EPOCH};
        let span = |t: u64| Duration::new(t / TICKS_PER_SEC, ((t % TICKS_PER_SEC) * 100) as u32);
        match ticks.checked_sub(UNIX_EPOCH_TICKS) {
            Some(after) => UNIX_EPOCH + span(after),
            None => UNIX_EPOCH - span(UNIX_EPOCH_TICKS - ticks),
        }
    }

    pub(super) fn started_by(pid: i32, t: std::time::SystemTime) -> Option<bool> {
        Some(started_at(pid)? <= t)
    }

    pub(super) fn running(pid: i32) -> bool {
        match Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
            Some(p) => p.running(),
            // SAFETY: plain call reading this thread's last error.
            None => (unsafe { GetLastError() }) == ERROR_ACCESS_DENIED,
        }
    }

    pub(super) fn terminate_same(pid: i32, started: u64) -> bool {
        let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
        let Some(p) = Process::open(pid, access) else {
            return false;
        };
        // SAFETY: the handle is open with PROCESS_TERMINATE.
        p.start_time() == Some(started) && unsafe { TerminateProcess(p.0, 1) } != 0
    }
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "android",
    windows
)))]
mod imp {
    pub(super) fn start_time(_pid: i32) -> Option<u64> {
        None
    }

    pub(super) fn parent(_pid: i32) -> Option<u32> {
        None
    }

    pub(super) fn boot_time() -> Option<std::time::SystemTime> {
        None
    }

    pub(super) fn started_time(_started: u64) -> Option<std::time::SystemTime> {
        None
    }

    pub(super) fn started_at(_pid: i32) -> Option<std::time::SystemTime> {
        None
    }

    pub(super) fn started_by(_pid: i32, _t: std::time::SystemTime) -> Option<bool> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_pids_have_no_start_time() {
        assert_eq!(start_time(0), None);
        assert_eq!(start_time(u32::MAX), None, "would be -1: every process");
        assert!(!alive(0, None));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_works_in_its_folder_and_in_the_folders_above_it_only() {
        let top = tempfile::tempdir().unwrap();
        let (here, beside) = (top.path().join("a/b"), top.path().join("a/beside"));
        std::fs::create_dir_all(&here).unwrap();
        std::fs::create_dir_all(&beside).unwrap();
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .current_dir(&here)
            .spawn()
            .unwrap();
        let found = [&here, &top.path().join("a"), &beside].map(|f| working_in(f).unwrap());
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(found, [vec![child.id()], vec![child.id()], vec![]]);
        assert_eq!(working_in(&here).unwrap(), Vec::<u32>::new());
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn folders_when(
        error: i32,
        may_be_inside: bool,
    ) -> Result<Vec<(u32, std::path::PathBuf)>, String> {
        let folder = |pid| match pid {
            7 => Err(std::io::Error::from_raw_os_error(error)),
            _ => Ok("/work".into()),
        };
        folders_of(vec![7, 8], folder, |_| Ok(may_be_inside)).map_err(|e| e.to_string())
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn an_unreadable_process_that_cannot_be_inside_or_that_ended_is_skipped() {
        for (error, may_be_inside) in [
            (libc::EPERM, false),
            (libc::EACCES, false),
            (libc::ESRCH, true),
            (libc::ENOENT, true),
        ] {
            let found = folders_when(error, may_be_inside);
            assert_eq!(found, Ok(vec![(8, "/work".into())]), "error {error}");
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn an_unreadable_process_that_may_be_inside_is_an_error_that_names_it() {
        for (error, may_be_inside) in [
            (libc::EPERM, true),
            (libc::EACCES, true),
            (libc::EIO, false),
        ] {
            let refused = folders_when(error, may_be_inside).unwrap_err();
            assert!(refused.contains("the process 7: "), "{refused}");
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn at(second: u64) -> Option<std::time::SystemTime> {
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(second))
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_that_started_60_s_before_the_folder_is_older() {
        assert!(is_older(at(1_000), at(1_060)));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_that_started_after_the_folder_or_less_than_60_s_before_it_is_not_older() {
        assert!(!is_older(at(1_061), at(1_000)), "after the folder");
        assert!(!is_older(at(1_001), at(1_060)), "59 s before the folder");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_or_a_folder_without_a_known_time_is_not_older() {
        assert!(!is_older(None, at(1_061)));
        assert!(!is_older(at(1_000), None));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn this_process_is_itself() {
        let me = std::process::id();
        let started = start_time(me).expect("this process runs");
        assert_eq!(start_time(me), Some(started), "stable across reads");
        assert!(is_same(me, started));
        assert!(alive(me, Some(started)));
        assert!(alive(me, None), "an old record: the pid exists");
        assert!(!is_same(me, started + 1));
        assert!(!alive(me, Some(started + 1)), "a reused pid is dead");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_sandbox_safe_sysctl_names_the_same_process_start() {
        let me = std::process::id();
        assert_eq!(
            imp::sysctl_start_time(os_pid(me).unwrap()),
            start_time(me),
            "the sandbox fallback keeps the recorded identity"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_sandbox_safe_sysctl_names_the_parent() {
        let me = os_pid(std::process::id()).unwrap();
        // SAFETY: `getppid` has no preconditions.
        let parent = unsafe { libc::getppid() };
        assert_eq!(imp::sysctl_parent(me), u32::try_from(parent).ok());
        assert_eq!(imp::sysctl_parent(i32::MAX), None, "no such process");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_parent_of_this_process_is_the_one_the_os_names() {
        assert_eq!(
            parent(std::process::id()),
            Some(std::os::unix::process::parent_id())
        );
        assert_eq!(parent(i32::MAX as u32), None, "no such process");
        assert_eq!(parent(0), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn trf_43_a_blocked_parent_query_uses_the_sandbox_safe_query() {
        assert_eq!(parent(1), Some(0), "macOS blocks the full query on pid 1");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_new_child_started_after_this_process() {
        use std::time::{Duration, SystemTime};
        let mine = started_at(std::process::id()).expect("this process runs");
        assert!(mine <= SystemTime::now() + Duration::from_secs(1));
        let before = SystemTime::now();
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let theirs = started_at(child.id()).expect("the child runs");
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(
            theirs + Duration::from_millis(100) >= before,
            "{theirs:?} {before:?}"
        );
        assert!(theirs >= mine);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn rb_04_a_pid_that_another_process_reused_is_gone() {
        let me = std::process::id();
        let started = start_time(me).unwrap();
        assert_eq!(identity(me, Some(started)), Identity::Same);
        assert_eq!(identity(me, Some(started - 1)), Identity::Gone);
        assert_eq!(identity(me, None), Identity::Unknown);
        assert_eq!(identity(0, Some(started)), Identity::Gone);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn rb_04_a_pid_that_a_process_of_another_user_reused_is_gone() {
        let started = start_time(std::process::id()).unwrap();
        assert_eq!(identity(1, Some(started)), Identity::Gone);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn an_ended_child_is_not_the_same() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        let started = start_time(pid).expect("the child runs");
        assert!(is_same(pid, started));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!is_same(pid, started));
        assert!(!alive(pid, Some(started)));
    }

    #[test]
    fn os_pid_refuses_what_is_not_one_process() {
        assert_eq!(os_pid(0), None);
        assert_eq!(os_pid(u32::MAX), None, "would be -1: every process");
        assert_eq!(os_pid(i32::MAX as u32 + 1), None, "would be negative");
        assert_eq!(os_pid(42), Some(42));
        assert!(!crate::fsx::pid_alive(u32::MAX));
        assert!(!alive(u32::MAX, None));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn signal_same_signals_only_the_recorded_process() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        let started = start_time(pid).unwrap();
        assert!(
            !signal_same(pid, started + 1, libc::SIGKILL),
            "a reused pid"
        );
        assert_eq!(child.try_wait().unwrap(), None, "the child still runs");
        assert!(!signal_same(0, started, libc::SIGKILL));
        assert!(!signal_same(u32::MAX, started, libc::SIGKILL));
        assert!(signal_same(pid, started, libc::SIGKILL));
        assert!(!child.wait().unwrap().success(), "killed");
        assert!(!signal_same(pid, started, libc::SIGKILL), "gone");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn started_by_orders_a_start_with_a_time() {
        use std::time::{Duration, SystemTime};
        let before = SystemTime::now();
        std::thread::sleep(Duration::from_millis(50));
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(50));
        let after = SystemTime::now();
        assert!(!started_by(pid, before), "started after `before`");
        assert!(started_by(pid, after));
        assert!(started_by(std::process::id(), after));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!started_by(pid, after), "gone");
        assert!(!started_by(0, after));
    }

    #[test]
    fn a_start_after_the_pause_is_later_than_the_time_before_it_on_every_start_clock() {
        use std::time::Duration;
        let linux = Duration::from_millis(10);
        let windows = Duration::from_micros(15_625);
        for step in [linux, windows] {
            for micros in 0..step.as_micros() as u64 {
                let before = step * 1_000 + Duration::from_micros(micros);
                let start = before + START_CLOCK_PAUSE;
                let read = step * (start.as_nanos() / step.as_nanos()) as u32;
                assert!(read > before, "{step:?}: {read:?} {before:?}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn stop_same_stops_only_the_recorded_process() {
        use std::os::unix::process::ExitStatusExt;
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        let started = start_time(pid).unwrap();
        assert!(!stop_same(pid, started + 1, Stop::Term), "a reused pid");
        assert!(!stop_same(pid, started + 1, Stop::Kill), "a reused pid");
        assert_eq!(child.try_wait().unwrap(), None, "the child still runs");
        assert!(!stop_same(0, started, Stop::Kill));
        assert!(!stop_same(u32::MAX, started, Stop::Kill));
        assert!(stop_same(pid, started, Stop::Term));
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGTERM), "{status:?}");
        assert!(!stop_same(pid, started, Stop::Kill), "gone");
    }

    #[cfg(windows)]
    fn long_child() -> std::process::Child {
        std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn windows_child_identity_ends_with_it() {
        use std::time::{Duration, SystemTime};
        let before = SystemTime::now();
        let mut child = long_child();
        let pid = child.id();
        let started = start_time(pid).expect("the child runs");
        assert_eq!(start_time(pid), Some(started), "stable across reads");
        assert!(is_same(pid, started));
        assert!(!is_same(pid, started + 1));
        assert!(alive(pid, Some(started)));
        assert!(!alive(pid, Some(started + 1)), "a reused pid is dead");
        let at = started_at(pid).expect("the child runs");
        assert!(at + Duration::from_secs(1) >= before, "{at:?} {before:?}");
        assert!(at <= SystemTime::now() + Duration::from_secs(1));
        assert!(started_by(pid, SystemTime::now() + Duration::from_secs(1)));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(start_time(pid), None, "ended");
        assert!(!is_same(pid, started));
        assert!(!alive(pid, Some(started)));
        assert!(!crate::fsx::pid_alive(pid));
        assert!(!stop_same(pid, started, Stop::Kill), "gone");
    }

    #[cfg(windows)]
    #[test]
    fn windows_stop_same_stops_only_the_recorded_process() {
        let mut child = long_child();
        let pid = child.id();
        let started = start_time(pid).expect("the child runs");
        assert!(crate::fsx::pid_alive(pid));
        assert!(!stop_same(pid, started + 1, Stop::Term), "a reused pid");
        assert!(!stop_same(pid, started + 1, Stop::Kill), "a reused pid");
        assert_eq!(child.try_wait().unwrap(), None, "the child still runs");
        assert!(!stop_same(0, started, Stop::Kill));
        assert!(!stop_same(u32::MAX, started, Stop::Kill));
        assert!(stop_same(pid, started, Stop::Term));
        assert_eq!(child.wait().unwrap().code(), Some(1), "terminated");
        assert!(!stop_same(pid, started, Stop::Kill), "gone");
    }

    #[cfg(windows)]
    #[test]
    fn filetime_counts_from_1601() {
        use std::time::{Duration, UNIX_EPOCH};
        assert_eq!(imp::filetime_to_system(116_444_736_000_000_000), UNIX_EPOCH);
        assert_eq!(
            imp::filetime_to_system(116_444_736_000_000_000 + 10_000_015),
            UNIX_EPOCH + Duration::new(1, 1_500)
        );
        assert_eq!(
            imp::filetime_to_system(116_444_736_000_000_000 - 10_000_000),
            UNIX_EPOCH - Duration::from_secs(1)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stat_field_22_after_a_command_with_spaces() {
        let stat = "42 (a b) c) S 1 42 42 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 98765 0 0";
        assert_eq!(imp::parse_stat(stat), Some(98765));
        assert_eq!(imp::stat_field::<i32>(stat, 5), Some(42), "the group");
    }

    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    #[test]
    fn boot_time_is_before_now() {
        let boot = boot_time().expect("the boot time is known");
        assert!(boot <= std::time::SystemTime::now() + std::time::Duration::from_secs(1));
    }

    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    #[test]
    fn a_recorded_start_maps_to_the_start_of_this_process() {
        let me = std::process::id();
        let started = start_time(me).expect("this process runs");
        assert_eq!(started_time(started), started_at(me));
    }
}
