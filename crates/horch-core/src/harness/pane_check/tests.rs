use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use super::{CheckCommand, PaneCheck};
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

#[test]
fn a_check_without_codex_does_not_run_and_names_the_program() {
    let pane = pane();
    pane.records(json!({}));

    let why = pane.refusal(&pane.top.join("absent"));

    assert!(why.contains("absent does not start"), "{why}");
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
