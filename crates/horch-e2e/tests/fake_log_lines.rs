use std::process::{Command, Stdio};

use horch_e2e::bin_dir;
use horch_e2e::hc_fake::log_file_in;

const CALLS: usize = 48;

#[test]
fn concurrent_fake_hc_calls_each_log_one_whole_line() {
    let state = tempfile::tempdir().unwrap();
    let fake = bin_dir().join(format!("fake-hc{}", std::env::consts::EXE_SUFFIX));
    let extra: Vec<String> = (0..200).map(|n| format!("arg-{n}")).collect();
    let children: Vec<_> = (0..CALLS)
        .map(|_| {
            Command::new(&fake)
                .arg("--version")
                .args(&extra)
                .env("HORCH_STATE_DIR", state.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        child.wait().unwrap();
    }
    let text = std::fs::read_to_string(log_file_in(state.path())).unwrap();
    let broken: Vec<&str> = text
        .lines()
        .filter(|line| serde_json::from_str::<serde_json::Value>(line).is_err())
        .collect();
    assert!(broken.is_empty(), "{} corrupt log line(s)", broken.len());
    assert_eq!(text.lines().count(), CALLS);
}
