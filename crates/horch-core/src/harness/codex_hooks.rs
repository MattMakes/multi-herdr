use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use super::codex::{codex_config_value, read_config, toml_string};
use crate::runtime::process;

pub(crate) const BYPASS_HOOK_TRUST: &str = "--dangerously-bypass-hook-trust";

const LIST_LIMIT: Duration = Duration::from_secs(5);
const STDERR_LIMIT: Duration = Duration::from_secs(1);
const MAX_ANSWER_BYTES: u64 = 16 * 1024 * 1024;
const LIST_REQUEST_ID: u64 = 2;

pub(super) struct HookLaunch<'a> {
    pub codex_bin: &'a Path,
    pub pane_home: &'a Path,
    pub operator_home: &'a Path,
    pub workdir: &'a Path,
    pub launch_args: &'a [String],
    pub horch_commands: &'a [String],
}

pub(super) fn vet_hooks(launch: &HookLaunch<'_>) -> Vec<String> {
    let workdir = canonical(launch.workdir);
    let hooks = match list_hooks(launch, &workdir, LIST_LIMIT) {
        Ok(hooks) => hooks,
        Err(e) => {
            let cause = printable(&format!("{e:#}"));
            eprintln!("codex: all hooks are off in this pane: {cause}");
            return vec!["-c".into(), "features.hooks=false".into()];
        }
    };
    let operator = OperatorTrust::read(launch);
    let decisions: Vec<Decision> = hooks
        .iter()
        .filter_map(|hook| decide(hook, &operator, launch.horch_commands))
        .collect();
    for line in skip_lines(&decisions, &workdir) {
        eprintln!("{line}");
    }
    state_args(&decisions)
}

pub(crate) fn config_options(args: &[String]) -> Vec<(&'static str, &str)> {
    const OPTIONS: [(&str, &str); 4] = [
        ("-c", "--config"),
        ("-p", "--profile"),
        ("--enable", "--enable"),
        ("--disable", "--disable"),
    ];
    let mut out = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        for (name, long) in OPTIONS {
            let attached = arg
                .strip_prefix(long)
                .and_then(|rest| rest.strip_prefix('='))
                .or_else(|| arg.strip_prefix(name).filter(|_| !name.starts_with("--")));
            let value = if arg == name || arg == long {
                args.next().map(String::as_str)
            } else {
                attached
            };
            if let Some(value) = value {
                out.push((name, value));
                break;
            }
        }
    }
    out
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hook {
    key: String,
    source: String,
    source_path: String,
    current_hash: String,
    trust_status: String,
    enabled: bool,
    command: Option<String>,
}

#[derive(Deserialize)]
struct HookList {
    data: Vec<HookListEntry>,
}

#[derive(Deserialize)]
struct HookListEntry {
    hooks: Vec<Hook>,
}

fn list_command(launch: &HookLaunch<'_>, workdir: &Path) -> Command {
    let mut cmd = Command::new(launch.codex_bin);
    for (name, value) in config_options(launch.launch_args) {
        cmd.args([name, value]);
    }
    cmd.arg("app-server")
        .current_dir(workdir)
        .env("CODEX_HOME", launch.pane_home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    process::scrub_child_env(&mut cmd);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd
}

fn list_hooks(launch: &HookLaunch<'_>, workdir: &Path, limit: Duration) -> Result<Vec<Hook>> {
    let mut child = list_command(launch, workdir)
        .spawn()
        .context("starting codex app-server")?;
    let answer = ask_for_hooks(&mut child, workdir, limit);
    process::kill_group(&mut child);
    let _ = child.wait();
    answer
}

fn ask_for_hooks(child: &mut Child, workdir: &Path, limit: Duration) -> Result<Vec<Hook>> {
    let mut stdin = child.stdin.take().context("opening codex stdin")?;
    let stdout = child.stdout.take().context("capturing codex stdout")?;
    let mut stderr = child.stderr.take().context("capturing codex stderr")?;
    let answer = in_thread(move || read_answer(stdout));
    let complaint = in_thread(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let sent = stdin.write_all(list_request(workdir).as_bytes());
    match answer.recv_timeout(limit) {
        Ok(Some(hooks)) => hooks,
        Ok(None) => {
            let complaint = complaint.recv_timeout(STDERR_LIMIT).unwrap_or_default();
            let first = complaint.lines().find(|l| !l.trim().is_empty());
            let reason = match (first, sent) {
                (Some(line), _) => line.trim().to_string(),
                (None, Err(e)) => e.to_string(),
                (None, Ok(())) => "no message".into(),
            };
            bail!("codex app-server ended before it answered hooks/list: {reason}")
        }
        Err(_) => bail!(
            "codex app-server did not answer hooks/list in {} s",
            limit.as_secs_f32()
        ),
    }
}

fn in_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (done, result) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    result
}

fn list_request(workdir: &Path) -> String {
    [
        json!({"id": 1, "method": "initialize", "params": {
            "clientInfo": {"name": "horch", "version": env!("CARGO_PKG_VERSION")}}}),
        json!({"method": "initialized"}),
        json!({"id": LIST_REQUEST_ID, "method": "hooks/list",
               "params": {"cwds": [workdir.to_string_lossy()]}}),
    ]
    .map(|message| format!("{message}\n"))
    .concat()
}

fn read_answer(stdout: impl Read) -> Option<Result<Vec<Hook>>> {
    for line in BufReader::new(stdout.take(MAX_ANSWER_BYTES)).lines() {
        let message = line
            .context("reading codex app-server")
            .and_then(|l| serde_json::from_str::<Value>(&l).context("codex sent invalid JSON"));
        match message {
            Ok(message) if message["id"] == LIST_REQUEST_ID => return Some(hooks_of(message)),
            Ok(_) => {}
            Err(e) => return Some(Err(e)),
        }
    }
    None
}

fn hooks_of(mut answer: Value) -> Result<Vec<Hook>> {
    if let Some(error) = answer.get("error") {
        let message = error["message"].as_str().unwrap_or("no message");
        bail!("codex refused hooks/list: {message}");
    }
    let list: HookList = serde_json::from_value(answer["result"].take())
        .context("codex sent an unknown hooks/list answer")?;
    if list.data.is_empty() {
        bail!("codex listed no folder in its hooks/list answer");
    }
    Ok(list.data.into_iter().flat_map(|e| e.hooks).collect())
}

struct OperatorTrust {
    config: Option<String>,
    pane_homes: Vec<PathBuf>,
    operator_homes: Vec<PathBuf>,
}

impl OperatorTrust {
    fn read(launch: &HookLaunch<'_>) -> Self {
        Self {
            config: read_config(&launch.operator_home.join("config.toml")),
            pane_homes: spellings(launch.pane_home),
            operator_homes: spellings(launch.operator_home),
        }
    }

    fn approves(&self, hook: &Hook) -> bool {
        trust_fields(&hook.current_hash)
            .iter()
            .all(|(field, hash)| self.state(hook, field).as_deref() == Some(hash))
    }

    fn turned_off(&self, hook: &Hook) -> bool {
        self.state(hook, "enabled").as_deref() == Some("false")
    }

    fn state(&self, hook: &Hook, field: &str) -> Option<String> {
        let config = self.config.as_deref()?;
        self.operator_paths(&hook.key)
            .iter()
            .find_map(|key| codex_config_value(config, &format!("hooks.state.{key}.{field}")))
    }

    fn operator_paths(&self, pane_path: &str) -> Vec<String> {
        let inside = self
            .pane_homes
            .iter()
            .find_map(|home| Path::new(pane_path).strip_prefix(home).ok());
        let Some(inside) = inside else {
            return Vec::new();
        };
        self.operator_homes
            .iter()
            .map(|home| home.join(inside).to_string_lossy().into_owned())
            .collect()
    }
}

struct Decision {
    key: String,
    hash: String,
    runs: bool,
    unapproved_file: Option<String>,
}

fn decide(hook: &Hook, operator: &OperatorTrust, horch_commands: &[String]) -> Option<Decision> {
    if matches!(hook.trust_status.as_str(), "trusted" | "managed") {
        return None;
    }
    let approved = match hook.source.as_str() {
        "sessionFlags" => hook
            .command
            .as_ref()
            .is_some_and(|command| horch_commands.contains(command)),
        "user" => operator.approves(hook),
        _ => false,
    };
    let turned_off = !hook.enabled || (hook.source == "user" && operator.turned_off(hook));
    let file = || {
        let own = operator.operator_paths(&hook.source_path);
        own.into_iter()
            .next()
            .unwrap_or_else(|| hook.source_path.clone())
    };
    Some(Decision {
        key: hook.key.clone(),
        hash: hook.current_hash.clone(),
        runs: approved && !turned_off,
        unapproved_file: (!approved && !turned_off).then(file),
    })
}

fn skip_lines(decisions: &[Decision], workdir: &Path) -> Vec<String> {
    let mut skipped: BTreeMap<&str, usize> = BTreeMap::new();
    for file in decisions.iter().filter_map(|d| d.unapproved_file.as_ref()) {
        *skipped.entry(file).or_default() += 1;
    }
    let folder = printable(&workdir.to_string_lossy());
    skipped
        .into_iter()
        .map(|(file, count)| {
            format!(
                "codex: skipped {count} hooks of {}: not approved. To approve them, start codex in {folder} and review them",
                printable(file)
            )
        })
        .collect()
}

fn trust_fields(current_hash: &str) -> Vec<(&'static str, &str)> {
    match current_hash.split_once('/') {
        Some((definition, content)) => vec![
            ("trusted_hash", definition),
            ("trusted_content_hash", content),
        ],
        None => vec![("trusted_hash", current_hash)],
    }
}

fn state_args(decisions: &[Decision]) -> Vec<String> {
    if decisions.is_empty() {
        return Vec::new();
    }
    let states: Vec<String> = decisions
        .iter()
        .map(|d| {
            let trust: String = trust_fields(&d.hash)
                .iter()
                .map(|(field, hash)| format!("{field}={},", toml_string(hash)))
                .collect();
            format!("{}={{{trust}enabled={}}}", toml_string(&d.key), d.runs)
        })
        .collect();
    vec!["-c".into(), format!("hooks.state={{{}}}", states.join(","))]
}

fn spellings(dir: &Path) -> Vec<PathBuf> {
    vec![canonical(dir), dir.to_path_buf()]
}

fn canonical(dir: &Path) -> PathBuf {
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: &str = "/state/codex-home/sol-1";
    const OPERATOR: &str = "/home/me/.codex";

    fn hook(source: &str, key: &str) -> Hook {
        Hook {
            key: key.into(),
            source: source.into(),
            source_path: key.split(":stop").next().unwrap().into(),
            current_hash: "sha256:now".into(),
            trust_status: "untrusted".into(),
            enabled: true,
            command: Some("horch hook run".into()),
        }
    }

    fn operator(config: &str) -> OperatorTrust {
        OperatorTrust {
            config: Some(config.into()),
            pane_homes: vec![PANE.into()],
            operator_homes: vec![OPERATOR.into()],
        }
    }

    fn user_hook() -> Hook {
        hook("user", &format!("{PANE}/hooks.json:stop:0:0"))
    }

    fn approval(hash: &str, extra: &str) -> OperatorTrust {
        operator(&format!(
            "[hooks.state.\"{OPERATOR}/hooks.json:stop:0:0\"]\ntrusted_hash = \"{hash}\"\n{extra}"
        ))
    }

    fn outcome(hook: &Hook, operator: &OperatorTrust) -> (bool, Option<String>) {
        let decision = decide(hook, operator, &["horch hook run".into()]).expect("a decision");
        (decision.runs, decision.unapproved_file)
    }

    #[test]
    fn a_user_hook_runs_only_with_the_hash_that_the_operator_approved() {
        let file = Some(format!("{OPERATOR}/hooks.json"));
        assert_eq!(
            outcome(&user_hook(), &approval("sha256:now", "")),
            (true, None)
        );
        assert_eq!(
            outcome(&user_hook(), &approval("sha256:old", "")),
            (false, file.clone())
        );
        assert_eq!(outcome(&user_hook(), &operator("")), (false, file));
    }

    #[test]
    fn a_user_hook_that_the_operator_turned_off_stays_off_with_no_line() {
        let off = approval("sha256:now", "enabled = false\n");
        assert_eq!(outcome(&user_hook(), &off), (false, None));
    }

    #[test]
    fn a_session_hook_runs_only_with_an_exact_horch_command() {
        let mut hook = hook("sessionFlags", "/<session-flags>/config.toml:stop:0:0");
        assert_eq!(outcome(&hook, &operator("")), (true, None));
        hook.command = Some("horch hook run; touch /tmp/x".into());
        assert!(!outcome(&hook, &operator("")).0);
    }

    #[test]
    fn an_operator_approval_never_covers_a_project_or_plugin_hook() {
        for source in ["project", "plugin", "a-new-source"] {
            let hook = Hook {
                source: source.into(),
                ..user_hook()
            };
            assert!(!outcome(&hook, &approval("sha256:now", "")).0, "{source}");
        }
    }

    #[test]
    fn a_hook_that_codex_trusts_gets_no_state_and_any_other_status_does() {
        for (status, decided) in [
            ("trusted", false),
            ("managed", false),
            ("modified", true),
            ("a-new-status", true),
        ] {
            let hook = Hook {
                trust_status: status.into(),
                ..hook("project", "/p/.codex/hooks.json:stop:0:0")
            };
            let decision = decide(&hook, &operator(""), &[]);
            assert_eq!(decision.is_some(), decided, "{status}");
        }
    }

    #[test]
    fn the_skip_lines_count_the_hooks_of_each_file_and_hold_no_control_character() {
        let hooks = [
            hook("project", "/p/\u{1b}[2J.json:stop:0:0"),
            hook("project", "/p/b.json:stop:0:0"),
            hook("project", "/p/b.json:stop:1:0"),
        ];
        let decisions: Vec<Decision> = hooks
            .iter()
            .filter_map(|h| decide(h, &operator(""), &[]))
            .collect();
        let tail = "not approved. To approve them, start codex in /p and review them";
        assert_eq!(
            skip_lines(&decisions, Path::new("/p")),
            [
                format!("codex: skipped 1 hooks of /p/?[2J.json: {tail}"),
                format!("codex: skipped 2 hooks of /p/b.json: {tail}"),
            ]
        );
    }

    #[test]
    fn config_options_reads_every_spelling_that_codex_accepts() {
        let args = [
            "-a",
            "never",
            "-c",
            "a=1",
            "-cb=2",
            "--config",
            "c=3",
            "--config=d=4",
            "--search",
            "-p",
            "x",
            "--profile=y",
            "--enable",
            "hooks",
            "--disable=apps",
        ]
        .map(String::from);
        assert_eq!(
            config_options(&args),
            [
                ("-c", "a=1"),
                ("-c", "b=2"),
                ("-c", "c=3"),
                ("-c", "d=4"),
                ("-p", "x"),
                ("-p", "y"),
                ("--enable", "hooks"),
                ("--disable", "apps"),
            ]
        );
    }

    #[test]
    fn a_plugin_hash_of_2_parts_becomes_the_2_keys_that_codex_reads() {
        let plugin = Hook {
            current_hash: "sha256:definition/sha256:content".into(),
            ..hook("plugin", "p@m:hooks/hooks.json:stop:0:0")
        };
        let decision = decide(&plugin, &operator(""), &[]).unwrap();
        assert_eq!(
            state_args(&[decision]),
            [
                "-c",
                "hooks.state={\"p@m:hooks/hooks.json:stop:0:0\"={trusted_hash=\"sha256:definition\",trusted_content_hash=\"sha256:content\",enabled=false}}"
            ]
        );
    }

    #[cfg(unix)]
    fn listing_error(body: &str) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("codex");
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}\n");
        let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
        assert!(warm.status.success());
        let launch = HookLaunch {
            codex_bin: &bin,
            pane_home: tmp.path(),
            operator_home: tmp.path(),
            workdir: tmp.path(),
            launch_args: &[],
            horch_commands: &[],
        };
        let listed = list_hooks(&launch, tmp.path(), Duration::from_secs(2));
        format!("{:#}", listed.unwrap_err())
    }

    #[test]
    fn mut_09_the_codex_hook_list_removes_the_anthropic_key() {
        let dir = Path::new(PANE);
        let launch = HookLaunch {
            codex_bin: Path::new("codex"),
            pane_home: dir,
            operator_home: dir,
            workdir: dir,
            launch_args: &[],
            horch_commands: &[],
        };
        let cmd = list_command(&launch, dir);
        for key in crate::harness::launch::FORBIDDEN_ENV {
            assert!(cmd
                .get_envs()
                .any(|(k, v)| k == std::ffi::OsStr::new(key) && v.is_none()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn each_failed_listing_names_its_cause() {
        for (body, cause) in [
            ("echo 'bad flag' >&2; exit 2", "bad flag"),
            ("read a; exec sleep 30", "did not answer hooks/list in 2 s"),
            ("echo oops; cat", "invalid JSON"),
            (
                r#"echo '{"id":2,"error":{"message":"unknown method"}}'; cat"#,
                "refused hooks/list: unknown method",
            ),
            (
                r#"echo '{"id":2,"result":{"data":[{"hooks":[{"key":"k"}]}]}}'; cat"#,
                "unknown hooks/list answer",
            ),
            (
                r#"echo '{"id":2,"result":{"data":[]}}'; cat"#,
                "listed no folder",
            ),
        ] {
            let error = listing_error(body);
            assert!(error.contains(cause), "{body}: {error}");
        }
    }
}
