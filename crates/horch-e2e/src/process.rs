#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub pgid: u32,
    pub command: String,
}

#[cfg(unix)]
pub fn processes() -> Vec<Process> {
    processes_using("/bin/ps")
}

#[cfg(unix)]
fn processes_using(ps: &str) -> Vec<Process> {
    list_processes(ps).expect("ps lists the processes")
}

#[cfg(unix)]
pub fn try_processes() -> std::io::Result<Vec<Process>> {
    list_processes("/bin/ps")
}

#[cfg(unix)]
fn list_processes(ps: &str) -> std::io::Result<Vec<Process>> {
    let out = std::process::Command::new(ps)
        .args(["-axww", "-o", "pid=,pgid=,command="])
        .output()?;
    if !out.status.success() {
        return Err(std::io::Error::other(format!("ps failed: {}", out.status)));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let pid = parts.next()?.parse().ok()?;
            let pgid = parts.next()?.parse().ok()?;
            Some(Process {
                pid,
                pgid,
                command: parts.collect::<Vec<_>>().join(" "),
            })
        })
        .collect())
}

#[cfg(target_os = "macos")]
pub fn commands_with_environment() -> std::collections::HashMap<u32, String> {
    let Ok(out) = std::process::Command::new("/bin/ps")
        .args(["-xwwE", "-o", "pid=,command="])
        .output()
    else {
        return Default::default();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let (pid, rest) = line.split_once(' ')?;
            Some((pid.parse().ok()?, rest.to_string()))
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub fn commands_with_environment() -> std::collections::HashMap<u32, String> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Default::default();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let mut text = Vec::new();
            for part in ["cmdline", "environ"] {
                text.extend(std::fs::read(entry.path().join(part)).ok()?);
                text.push(0);
            }
            let text = String::from_utf8_lossy(&text).replace('\0', " ");
            Some((pid, text))
        })
        .collect()
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
pub fn commands_with_environment() -> std::collections::HashMap<u32, String> {
    Default::default()
}

#[cfg(unix)]
pub fn signal_groups(groups: &[u32], signal: &str) {
    send(
        groups.iter().filter_map(|g| above_init(*g)).map(|g| -g),
        signal,
    );
}

#[cfg(unix)]
pub fn signal_processes(pids: &[u32], signal: &str) {
    send(pids.iter().filter_map(|p| above_init(*p)), signal);
}

#[cfg(unix)]
fn above_init(id: u32) -> Option<libc::pid_t> {
    libc::pid_t::try_from(id).ok().filter(|id| *id > 1)
}

#[cfg(unix)]
fn send(targets: impl Iterator<Item = libc::pid_t>, signal: &str) {
    let signal = match signal {
        "KILL" => libc::SIGKILL,
        _ => libc::SIGTERM,
    };
    for target in targets {
        // SAFETY: plain syscall; a target that has ended answers ESRCH.
        unsafe { libc::kill(target, signal) };
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "ps lists the processes")]
    fn processes_panics_when_ps_exits_non_zero() {
        processes_using("/usr/bin/false");
    }

    #[test]
    #[should_panic(expected = "ps lists the processes")]
    fn processes_panics_when_ps_does_not_start() {
        processes_using("/nonexistent/ps");
    }

    #[test]
    fn try_processes_lists_this_process() {
        let me = std::process::id();
        assert!(try_processes().unwrap().iter().any(|p| p.pid == me));
    }
}
