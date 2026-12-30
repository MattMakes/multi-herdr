use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

pub(crate) fn assert_decoy_untouched(git: &Path, child: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let decoy = tmp.path().join("decoy");
    std::fs::create_dir(&decoy).unwrap();
    let mut init = Command::new(git);
    init.args(["init", "--quiet", "-b", "trunk"])
        .current_dir(&decoy)
        .env("GIT_CONFIG_GLOBAL", tmp.path().join("gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1");
    horch_marketplace::git::scrub_repo_env(&mut init);
    assert!(init.status().unwrap().success());
    let git_dir = decoy.join(".git");
    let before = repo_state(&git_dir);
    assert_child_passes(
        child,
        &[
            ("GIT_DIR", git_dir.as_os_str()),
            ("GIT_WORK_TREE", decoy.as_os_str()),
        ],
    );
    assert_eq!(repo_state(&git_dir), before, "the decoy changed");
}

pub(crate) fn assert_child_passes(child: &str, env: &[(&str, &OsStr)]) {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", child, "--include-ignored", "--test-threads=1"])
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{child}: {stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo_state(git_dir: &Path) -> String {
    let mut files = Vec::new();
    let mut open = vec![
        git_dir.join("config"),
        git_dir.join("HEAD"),
        git_dir.join("packed-refs"),
        git_dir.join("refs"),
    ];
    while let Some(path) = open.pop() {
        if path.is_dir() {
            open.extend(
                std::fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
        } else {
            files.push(format!(
                "{}: {:?}",
                path.display(),
                std::fs::read_to_string(&path).ok()
            ));
        }
    }
    files.sort();
    files.join("\n")
}
