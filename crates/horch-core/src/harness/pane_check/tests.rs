use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::json;

use super::{ends_well, CheckCommand, PaneCheck};
use crate::harness::pane_sandbox::{record, PaneSandbox};
use crate::messaging::broker;
use crate::test_support::write_warmed;

const CODEX: &str = "#!/bin/sh
echo \"$1\" >> \"$0.calls\"
[ \"$1\" = sandbox ] || exit 0
echo \"home=$CODEX_HOME holds=$(ls \"$CODEX_HOME\")\"
while [ \"$1\" != -- ]; do shift; done
shift
exec \"$@\"
";

const SHOW: &str = "echo \"tmp=$TMPDIR git=$GIT_CONFIG_GLOBAL set=$SET at=$(pwd)\"
echo \"closed=$SECRET$HORCH_BROKER_SOCKET$HORCH_BROKER_PARENT\"";

struct Pane {
    _tmp: tempfile::TempDir,
    top: PathBuf,
    codex: PathBuf,
    socket: PathBuf,
}

fn pane() -> Pane {
    let tmp = tempfile::tempdir().unwrap();
    let top = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(top.join("work/src")).unwrap();
    let codex = top.join("codex");
    let warm = write_warmed(&codex, CODEX, &["warm"]);
    assert!(warm.status.success());
    Pane {
        socket: top.join("horch-broker/r1.sock"),
        _tmp: tmp,
        codex,
        top,
    }
}

impl Pane {
    fn records(&self, sandbox: serde_json::Value) {
        let settings = json!({ "sandbox": sandbox });
        let made = PaneSandbox::of(&settings, &self.top.join("work"), None);
        record(&self.socket, made).unwrap();
    }

    fn command(&self, codex: &Path) -> anyhow::Result<Command> {
        let check = PaneCheck::of(codex, &self.socket);
        check.sandboxed(&self.top.join("work"), &Command::new("true"))
    }

    fn refusal(&self, codex: &Path) -> String {
        format!("{:#}", self.command(codex).unwrap_err())
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.top.join("codex.calls")).unwrap()
    }
}

#[test]
fn the_check_runs_in_codex_with_its_own_empty_folders() {
    let pane = pane();
    pane.records(json!({"credentials": {"envVars": [{"name": "SECRET", "mode": "deny"}]}}));
    let check = PaneCheck::of(&pane.codex, &pane.socket);
    let own = pane
        .socket
        .with_extension(format!("check-{}", std::process::id()));
    let mut inner = Command::new("/bin/sh");
    inner.args(["-c", SHOW]).env("SET", "a b");
    inner.current_dir(pane.top.join("work/src"));

    let mut command = check.sandboxed(&pane.top.join("work"), &inner).unwrap();
    let removed = |key: &str| command.get_envs().any(|(k, v)| k == key && v.is_none());
    for key in ["SECRET", broker::ENV, broker::PARENT_ENV, "TMPDIR"] {
        assert!(removed(key), "{key}");
    }
    let out = command.output().unwrap();

    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "home={own}/codex holds=\ntmp={own}/tmp git=/dev/null set=a b at={src}\nclosed=\n",
            own = own.display(),
            src = pane.top.join("work/src").display()
        )
    );
    drop(check);
    assert!(!own.exists());
}

const MOVES_THE_WORKTREE: &str = "#!/bin/sh
top=${0%/*}
[ \"$1\" = --version ] || exit 0
mv \"$top/own/T1\" \"$top/own/moved\"
ln -s \"$top/work\" \"$top/own/T1\"
";

fn write_rules(command: &Command) -> Vec<String> {
    let args = command.get_args().map(|arg| arg.to_string_lossy());
    let table = args
        .filter_map(|arg| {
            let table = arg.strip_prefix("permissions.pane-check.filesystem=")?;
            Some(table.trim_matches(['{', '}']).to_string())
        })
        .next()
        .unwrap();
    let writes = table
        .split(',')
        .filter_map(|rule| rule.strip_suffix("=\"write\""));
    writes
        .map(|path| path.trim_matches('"').to_string())
        .collect()
}

fn pane_with_a_worktree(codex: &str) -> (Pane, PathBuf) {
    let pane = pane();
    let worktree = pane.top.join("own/T1");
    std::fs::create_dir_all(&worktree).unwrap();
    std::fs::write(&pane.codex, codex).unwrap();
    pane.records(json!({"filesystem": {"allowWrite": [pane.top.join("own")]}}));
    (pane, worktree)
}

#[test]
fn a_check_folder_that_is_no_longer_the_recorded_worktree_is_refused() {
    let (pane, worktree) = pane_with_a_worktree(MOVES_THE_WORKTREE);
    let check = PaneCheck::of(&pane.codex, &pane.socket);

    let why = check.sandboxed(&worktree, &Command::new("true"));

    let why = format!("{:#}", why.unwrap_err());
    assert!(why.contains("own/T1 is a link"), "{why}");
}

#[test]
fn no_write_rule_names_a_folder_that_the_pane_can_replace() {
    let (pane, worktree) = pane_with_a_worktree(CODEX);
    let check = PaneCheck::of(&pane.codex, &pane.socket);

    let command = check.sandboxed(&worktree, &Command::new("true")).unwrap();

    let scratch = format!("horch-broker/r1.check-{}/tmp", std::process::id());
    let expected = [scratch.as_str(), "own"].map(|path| pane.top.join(path));
    assert_eq!(
        write_rules(&command),
        expected.map(|p| p.display().to_string())
    );
}

#[test]
fn a_check_folder_that_the_pane_closes_is_refused() {
    let pane = pane();
    let closed = pane.top.join("work/kept");
    std::fs::create_dir(&closed).unwrap();
    pane.records(json!({"filesystem": {"denyWrite": [closed]}}));
    let check = PaneCheck::of(&pane.codex, &pane.socket);

    let why = check.sandboxed(&closed, &Command::new("true"));

    let why = format!("{:#}", why.unwrap_err());
    assert!(why.contains("work/kept is closed to the pane"), "{why}");
}

#[test]
fn a_check_without_codex_does_not_run_and_names_the_program() {
    let pane = pane();
    pane.records(json!({}));

    let why = pane.refusal(&pane.top.join("absent"));

    assert!(why.contains("absent does not start"), "{why}");
}

#[test]
fn a_codex_that_does_not_start_is_asked_for_its_version_only_once() {
    let pane = pane();
    pane.records(json!({}));
    let no_version = CODEX.replace("|| exit 0", "|| exit 1");
    std::fs::write(&pane.codex, no_version).unwrap();
    let check = PaneCheck::of(&pane.codex, &pane.socket);

    for check in [&check, &check.clone()] {
        let why = check.sandboxed(&pane.top.join("work"), &Command::new("true"));
        let why = format!("{:#}", why.unwrap_err());
        assert!(why.contains("codex does not start"), "{why}");
    }

    assert_eq!(pane.calls(), "warm\n--version\n");
}

#[test]
fn a_check_without_a_recorded_sandbox_does_not_run_and_gives_the_reason() {
    let pane = pane();
    let why = pane.refusal(&pane.codex);
    assert!(why.contains("r1.sandbox.json"), "{why}");

    pane.records(json!({"other": true}));
    let why = pane.refusal(&pane.codex);
    assert!(why.contains("sandbox.other"), "{why}");

    assert_eq!(pane.calls(), "warm\n", "codex did not start");
}

#[test]
fn two_checks_at_the_same_time_do_not_share_a_codex_home() {
    let pane = pane();
    let start = || {
        let state = pane.top.join("horch");
        let command = CheckCommand::in_codex(&pane.codex, &state, &pane.top.join("work")).unwrap();
        let mut set = command.get_envs().filter(|(key, _)| *key == "CODEX_HOME");
        let home = PathBuf::from(set.next().unwrap().1.unwrap());
        drop(set);
        (command, home)
    };
    let ((first, first_home), (_second, second_home)) = (start(), start());

    drop(first);

    assert_ne!(first_home, second_home);
    assert!(!first_home.exists() && second_home.is_dir());
}

#[test]
fn both_kinds_of_check_get_only_the_core_variables_of_horch() {
    let pane = pane();
    pane.records(json!({}));
    let state = pane.top.join("horch");
    let of_codex = CheckCommand::in_codex(&pane.codex, &state, &pane.top.join("work")).unwrap();
    let of_claude = pane.command(&pane.codex).unwrap();

    for command in [&*of_codex, &of_claude] {
        let core = "shell_environment_policy.inherit=\"core\"";
        assert!(command.get_args().any(|arg| arg == core), "{command:?}");
    }
}

#[test]
fn a_program_that_gives_no_version_ends_at_its_limit() {
    let started = Instant::now();
    let mut slow = Command::new("/bin/sh");
    slow.args(["-c", "sleep 600 & wait"]);
    assert!(!ends_well(slow, Duration::from_millis(200)));
    assert!(started.elapsed() < Duration::from_secs(120));
    assert!(ends_well(Command::new("true"), Duration::from_secs(60)));
    assert!(!ends_well(Command::new("false"), Duration::from_secs(60)));
}

#[cfg(unix)]
#[test]
fn a_codex_check_gets_its_folder_as_it_is_recorded() {
    let pane = pane();
    let recorded = pane.top.join("recorded");
    std::os::unix::fs::symlink(pane.top.join("work"), &recorded).unwrap();
    let command = CheckCommand::in_codex(&pane.codex, &pane.top.join("horch"), &recorded).unwrap();
    let args: Vec<_> = command.get_args().collect();
    let at = args.iter().position(|arg| *arg == "-C").unwrap();
    assert_eq!(args[at + 1], recorded.as_os_str());
}
