use std::process::{Command, Output};

fn help(command: &[&str]) -> Output {
    let home = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_horch"))
        .args(command)
        .arg("--help")
        .current_dir(home.path())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .output()
        .unwrap()
}

fn assert_usage(command: &[&str], usage: &str) {
    let o = help(command);
    let out = String::from_utf8_lossy(&o.stdout);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(out.contains(usage), "{out}");
}

#[test]
fn task_own_add_takes_a_task_a_path_and_a_required_reason() {
    assert_usage(
        &["ledger", "task-own", "add"],
        "add [OPTIONS] --reason <REASON> <TASK> <PATH>",
    );
}

#[test]
fn group_land_takes_a_group() {
    assert_usage(&["ledger", "group", "land"], "land [OPTIONS] <GROUP>");
}
