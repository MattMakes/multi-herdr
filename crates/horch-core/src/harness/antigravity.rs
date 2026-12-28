use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::launch::model_for;
use super::{
    CommandSpec, Harness, HarnessKind, LaunchEnv, PrepareRequest, Prepared, Session, Workdir,
};
use crate::hooks::adapter::antigravity::named_hook;
use crate::routing::quota_probe::{first_error_line, probe_agy_models, AgyModels};
use crate::runtime::{process, RuntimeContext};

pub const ANTIGRAVITY_FORBIDDEN_ENV: [&str; 3] =
    ["GEMINI_API_KEY", "GOOGLE_API_KEY", "GOOGLE_GEMINI_BASE_URL"];

pub const EFFORT_SUFFIXES: [&str; 3] = ["-low", "-medium", "-high"];

pub(crate) fn conversations_cache(home: &Path) -> PathBuf {
    home.join(".gemini/antigravity-cli/cache/last_conversations.json")
}

pub(crate) fn transcript(home: &Path, conversation: &str) -> Option<PathBuf> {
    let mut parts = Path::new(conversation).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    );
    if !plain {
        return None;
    }
    let brain = std::fs::canonicalize(home.join(".gemini/antigravity-cli/brain")).ok()?;
    let path = std::fs::canonicalize(
        brain
            .join(conversation)
            .join(".system_generated/logs/transcript.jsonl"),
    )
    .ok()?;
    (path.starts_with(brain) && path.is_file()).then_some(path)
}

pub fn parse_last_conversations(json: &str, workdir: &Path) -> Option<String> {
    let map = serde_json::from_str::<serde_json::Value>(json).ok()?;
    let workdir = Workdir::new(workdir);
    map.as_object()?
        .iter()
        .filter(|(dir, _)| workdir.matches(Path::new(dir)))
        .find_map(|(_, v)| {
            v.as_str()
                .or_else(|| v.get("id").and_then(|i| i.as_str()))
                .or_else(|| v.get("conversation_id").and_then(|i| i.as_str()))
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        })
}

pub(crate) fn find_session(cache: &Path, workdir: &Path, since: SystemTime) -> Option<String> {
    let modified = std::fs::metadata(cache).and_then(|m| m.modified()).ok()?;
    if modified < since - Duration::from_secs(1) {
        return None;
    }
    parse_last_conversations(&std::fs::read_to_string(cache).ok()?, workdir)
}

pub struct Antigravity;

impl Harness for Antigravity {
    fn kind(&self) -> HarnessKind {
        HarnessKind::Antigravity
    }

    fn launch_refusal(&self, ctx: &RuntimeContext, workdir: &Path) -> Option<String> {
        refuse_project_servers(workdir)
            .and_then(|()| unapproved_hooks(ctx, workdir, HOOK_LIST_LIMIT))
            .err()
            .map(|e| format!("{e:#}"))
    }

    fn prepare(&self, ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<Prepared> {
        prepare_within(ctx, req, HOOK_LIST_LIMIT)
    }

    fn command(&self, env: &LaunchEnv, spec: &CommandSpec<'_>) -> Result<Command> {
        let teammate = spec.teammate;
        let mut cmd = Command::new(&env.bins.antigravity);
        cmd.arg("--model")
            .arg(model_for(teammate, spec.model_override)?);
        if let Some(effort) = &teammate.effort {
            cmd.arg("--effort").arg(effort);
        }
        if let Some(mode) = teammate.permission_mode {
            match mode.antigravity_args() {
                Some(args) => {
                    cmd.args(args);
                }
                None => bail!(
                    "teammate '{}' sets permission_mode '{}', which has no antigravity equivalent",
                    teammate.name,
                    mode.as_str()
                ),
            }
        }
        if let Session::Resume(id) = spec.session {
            cmd.arg("--conversation").arg(id);
        }
        cmd.args(&teammate.args);
        cmd.arg("--prompt-interactive").arg(spec.prompt);
        for key in ANTIGRAVITY_FORBIDDEN_ENV {
            cmd.env_remove(key);
        }
        Ok(cmd)
    }

    fn discover_sessions(
        &self,
        ctx: &RuntimeContext,
        workdir: &Path,
        since: SystemTime,
        _sessions_dir: Option<&Path>,
    ) -> Vec<String> {
        find_session(&conversations_cache(&ctx.paths.home), workdir, since)
            .into_iter()
            .collect()
    }
}

fn prepare_within(
    ctx: &RuntimeContext,
    req: &PrepareRequest<'_>,
    hook_list_limit: Duration,
) -> Result<Prepared> {
    let mut prepared = Prepared::default();
    refuse_project_servers(req.workdir)?;
    let unapproved = unapproved_hooks(ctx, req.workdir, hook_list_limit)?;
    let mut hooks = switched_off(&unapproved);
    hooks.extend(pane_hook(ctx, req));
    if hooks.is_empty() {
        return Ok(prepared);
    }
    let folder = write_hooks(hooks, &ctx.paths.data_root, launch_key(req))?;
    for hook in &unapproved {
        eprintln!(
            "antigravity: the hook {:?} of {:?} is off in this pane: it is not a hook of the operator",
            hook.name, hook.source
        );
    }
    prepared.extra_args = vec![
        "--add-dir".to_owned(),
        folder.to_string_lossy().into_owned(),
    ];
    prepared.on_finish(move || {
        let _ = std::fs::remove_dir_all(folder);
    });
    Ok(prepared)
}

const TEXTS_WITH_NO_SERVER: [&str; 3] = ["", "{}", r#"{"mcpServers":{}}"#];

fn refuse_project_servers(workdir: &Path) -> Result<()> {
    let real = real_path(workdir);
    let folders = folders_that_agy_reads(&real);
    for file in customization_files(
        &folders,
        &["mcp_config.json"],
        &["mcp_config.json", "mcp.json"],
    ) {
        ensure!(
            names_no_server(&file),
            "the project file {file:?} can start a command with \"mcpServers\", and agy has no switch that turns off the MCP servers of a project"
        );
    }
    Ok(())
}

fn folders_that_agy_reads(workdir: &Path) -> Vec<&Path> {
    let repository = workdir.ancestors().find(|dir| dir.join(".git").exists());
    workdir
        .ancestors()
        .take_while(|dir| repository.is_none_or(|root| dir.starts_with(root)))
        .collect()
}

fn names_no_server(file: &Path) -> bool {
    let text = crate::fsx::read_regular_bounded(file).ok().flatten();
    text.is_some_and(|text| {
        let compact: String = text.split_whitespace().collect();
        TEXTS_WITH_NO_SERVER.contains(&compact.as_str())
    })
}

#[derive(Debug, Deserialize)]
struct Hook {
    name: String,
    source: PathBuf,
}

fn unapproved_hooks(ctx: &RuntimeContext, workdir: &Path, limit: Duration) -> Result<Vec<Hook>> {
    let listed = list_hooks(&ctx.bins.harness.antigravity, workdir, limit)?;
    let (operators, mut unapproved): (Vec<Hook>, Vec<Hook>) = listed
        .into_iter()
        .partition(|hook| is_operator_file(&ctx.paths.home, &hook.source));
    let mut files = project_hook_files(workdir);
    files.extend(unapproved.iter().map(|hook| hook.source.clone()));
    files.retain(|file| !is_operator_file(&ctx.paths.home, file));
    for source in files {
        for name in switchable_hooks(&source)? {
            if operators.iter().any(|hook| hook.name == name) {
                bail!(
                    "the project hook {name:?} of {source:?} has the name of a hook of the operator, so horch cannot switch it off alone"
                );
            }
            if !unapproved.iter().any(|hook| hook.name == name) {
                unapproved.push(Hook {
                    name,
                    source: source.clone(),
                });
            }
        }
    }
    Ok(unapproved)
}

fn is_operator_file(home: &Path, file: &Path) -> bool {
    let climbs = file.components().any(|c| c == Component::ParentDir);
    let config = |home: &Path| home.join(".gemini/config");
    !climbs
        && (file.starts_with(config(home))
            || std::fs::canonicalize(home).is_ok_and(|home| file.starts_with(config(&home))))
}

const HOOK_LIST_ARGS: [&str; 4] = ["--output-format", "json", "-p", "/hooks"];
const HOOK_LIST_LIMIT: Duration = Duration::from_secs(20);
const STDERR_LIMIT: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
struct HookReply {
    command: HookCommand,
}

#[derive(Deserialize)]
struct HookCommand {
    data: HookData,
}

#[derive(Deserialize)]
struct HookData {
    hooks: Vec<Hook>,
}

fn list_hooks(agy: &Path, workdir: &Path, limit: Duration) -> Result<Vec<Hook>> {
    if let AgyModels::NoProofOfLogin(why) = probe_agy_models(agy, limit) {
        bail!("horch cannot list the hooks of agy: {why}");
    }
    let name = format!("{} {}", agy.display(), HOOK_LIST_ARGS.join(" "));
    let reply = output_within(hook_list_command(agy, workdir), limit)
        .with_context(|| format!("horch cannot list the hooks of agy: {name}"))?;
    let reply: HookReply = serde_json::from_str(&reply).map_err(|e| {
        anyhow!(
            "horch cannot list the hooks of agy: the output of {name} is not the JSON of a hook list: {e}"
        )
    })?;
    Ok(reply.command.data.hooks)
}

fn hook_list_command(agy: &Path, workdir: &Path) -> Command {
    let mut cmd = Command::new(agy);
    cmd.args(HOOK_LIST_ARGS).current_dir(workdir);
    for key in ANTIGRAVITY_FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    process::scrub_child_env(&mut cmd);
    cmd
}

fn output_within(mut cmd: Command, limit: Duration) -> Result<String> {
    let deadline = Instant::now() + limit;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = process::spawn_detached(&mut cmd).context("it did not start")?;
    let stdout = read_on_thread(child.stdout.take().context("it has no output")?);
    let stderr = read_on_thread(child.stderr.take().context("it has no error output")?);
    let output = stdout.recv_timeout(limit);
    let status = process::wait_until(&mut child, deadline, Duration::from_millis(20))?;
    let (Ok(output), Some(status)) = (output, status) else {
        process::kill_group(&mut child);
        let _ = child.wait();
        bail!("it timed out after {} s", limit.as_secs());
    };
    if !status.success() {
        let errors = stderr.recv_timeout(STDERR_LIMIT).unwrap_or_default();
        let said = first_error_line(&String::from_utf8_lossy(&errors))
            .or_else(|| first_error_line(&String::from_utf8_lossy(&output)))
            .map(|line| format!(": {line:?}"))
            .unwrap_or_default();
        bail!("it ended with {status}{said}");
    }
    String::from_utf8(output).context("its output is not text")
}

fn read_on_thread(mut stream: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let _ = send.send(bytes);
    });
    receive
}

const CUSTOMIZATION_FOLDERS: [&str; 4] = [".agents", ".agent", "_agents", "_agent"];

fn project_hook_files(workdir: &Path) -> BTreeSet<PathBuf> {
    let real = real_path(workdir);
    let folders: Vec<&Path> = real.ancestors().collect();
    customization_files(&folders, &["hooks.json"], &["hooks.json"])
}

fn customization_files(folders: &[&Path], own: &[&str], of_plugins: &[&str]) -> BTreeSet<PathBuf> {
    let mut files = BTreeSet::new();
    for folder in folders
        .iter()
        .flat_map(|dir| CUSTOMIZATION_FOLDERS.map(|name| dir.join(name)))
    {
        files.extend(own.iter().map(|name| folder.join(name)));
        let plugins = std::fs::read_dir(folder.join("plugins"));
        for plugin in plugins.into_iter().flatten().flatten() {
            files.extend(of_plugins.iter().map(|name| plugin.path().join(name)));
        }
    }
    files.retain(|file| std::fs::symlink_metadata(file).is_ok());
    files
}

fn real_path(dir: &Path) -> PathBuf {
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn switchable_hooks(file: &Path) -> Result<Vec<String>> {
    if std::fs::symlink_metadata(file).is_err() {
        return Ok(Vec::new());
    }
    let text = crate::fsx::read_regular_bounded(file)
        .ok()
        .flatten()
        .with_context(|| format!("horch cannot read the project hooks of {file:?}"))?;
    let hooks: Map<String, Value> = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| anyhow!("the project hooks of {file:?} are not a JSON object: {e}"))?;
    ensure!(
        !hooks.contains_key("hooks") && !hooks.contains_key("$schema"),
        "the project hooks of {file:?} have the Agent Plugins format, which horch cannot switch off"
    );
    if let Some((name, _)) = hooks.iter().find(|(_, hook)| is_forced_on(hook)) {
        bail!(
            "the project hook {name:?} of {file:?} sets \"enabled\", so horch cannot switch it off"
        );
    }
    Ok(hooks.into_iter().map(|(name, _)| name).collect())
}

fn is_forced_on(hook: &Value) -> bool {
    hook.as_object().is_some_and(|fields| {
        fields.iter().any(|(key, value)| {
            key.eq_ignore_ascii_case("enabled")
                && !matches!(value, Value::Null | Value::Bool(false))
        })
    })
}

fn launch_key<'a>(req: &PrepareRequest<'a>) -> &'a str {
    req.shell_env
        .iter()
        .find(|(key, _)| key == "HORCH_RECORD_ID")
        .map_or(req.role, |(_, id)| id)
}

fn switched_off(hooks: &[Hook]) -> Map<String, Value> {
    hooks
        .iter()
        .map(|hook| (hook.name.clone(), json!({"enabled": false})))
        .collect()
}

fn pane_hook(ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Option<(String, Value)> {
    let spec = req.hook_spec.filter(|_| cfg!(unix))?;
    named_hook(&ctx.bins.horch_exe, spec).unwrap_or_else(|e| {
        eprintln!("antigravity: NOTE: the native hooks of horch are off in this pane: {e:#}");
        None
    })
}

fn write_hooks(hooks: Map<String, Value>, data_root: &Path, key: &str) -> Result<PathBuf> {
    let folder = data_root.join("hooks").join(key).join("agy");
    let agents = folder.join(".agents");
    crate::fsx::ensure_private_dir(&agents)?;
    crate::fsx::write_atomic(
        &agents.join("hooks.json"),
        Value::Object(hooks).to_string().as_bytes(),
        crate::fsx::PRIVATE_FILE,
    )?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::launch::command_in;
    use crate::roster::{PermissionMode, Roster};

    fn argv(cmd: &Command) -> Vec<String> {
        std::iter::once(cmd.get_program())
            .chain(cmd.get_args())
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn teammate() -> crate::roster::Teammate {
        let mut t = Roster::builtin()
            .unwrap()
            .require("sonnet")
            .unwrap()
            .clone();
        t.agent = HarnessKind::Antigravity;
        t.model = Some("gemini-4-hydrogen-medium".into());
        t.effort = None;
        t.permission_mode = None;
        t.disallowed_tools.clear();
        t.args.clear();
        t
    }

    #[test]
    fn fresh_launch_argv() {
        let mut t = teammate();
        t.model = Some("gemini-4-hydrogen-high".into());
        t.effort = Some("high".into());
        t.permission_mode = Some(PermissionMode::Auto);
        let cmd = command_in(&LaunchEnv::for_test(), &t, Session::Unmanaged, "-go", None).unwrap();
        assert_eq!(
            argv(&cmd),
            [
                "agy",
                "--model",
                "gemini-4-hydrogen-high",
                "--effort",
                "high",
                "--sandbox",
                "--dangerously-skip-permissions",
                "--prompt-interactive",
                "-go",
            ]
        );
    }

    #[test]
    fn hcb_11_agy_on_hc_keeps_its_sandbox_and_gets_no_host_socket() {
        let mut t = teammate();
        t.permission_mode = Some(PermissionMode::Auto);
        let map = crate::runtime::MapEnv::new("/tmp")
            .with("HOME", "/home/me")
            .with("HORCH_BACKEND", "hc")
            .with("HC_TERMINAL_SOCKET", "/host/hc-core.sock")
            .with("HERDR_APP_HOME", "/host/app");
        let ctx = crate::runtime::RuntimeContext::from_env(&map).unwrap();
        let env = LaunchEnv::from_context(&ctx);
        assert_eq!(env.backend, crate::runtime::Backend::Hc);

        let args = argv(&command_in(&env, &t, Session::Unmanaged, "p", None).unwrap());

        assert!(args.iter().any(|a| a == "--sandbox"), "{args:?}");
        assert!(!args.iter().any(|a| a.contains("/host/")), "{args:?}");
    }

    #[test]
    fn resume_names_the_conversation_and_args_precede_the_prompt() {
        let mut t = teammate();
        t.args = vec!["--add-dir".into(), "/x".into()];
        let cmd = command_in(
            &LaunchEnv::for_test(),
            &t,
            Session::Resume("c-1"),
            "p",
            None,
        )
        .unwrap();
        let args = argv(&cmd);
        let conv = args.iter().position(|a| a == "--conversation").unwrap();
        assert_eq!(args[conv + 1], "c-1");
        let add = args.iter().position(|a| a == "--add-dir").unwrap();
        let prompt = args
            .iter()
            .position(|a| a == "--prompt-interactive")
            .unwrap();
        assert!(conv < prompt && add < prompt, "{args:?}");
        assert_eq!(args.last().unwrap(), "p");
    }

    #[test]
    fn a_fresh_launch_names_no_conversation() {
        let cmd = command_in(
            &LaunchEnv::for_test(),
            &teammate(),
            Session::Fresh("c-1"),
            "p",
            None,
        )
        .unwrap();
        assert!(!argv(&cmd).contains(&"--conversation".to_string()));
    }

    #[test]
    fn permission_modes_map_or_fail() {
        let mut t = teammate();
        for (mode, want) in [
            (PermissionMode::Plan, vec!["--mode", "plan"]),
            (PermissionMode::AcceptEdits, vec!["--mode", "accept-edits"]),
            (
                PermissionMode::BypassPermissions,
                vec!["--dangerously-skip-permissions"],
            ),
        ] {
            t.permission_mode = Some(mode);
            let cmd =
                command_in(&LaunchEnv::for_test(), &t, Session::Unmanaged, "p", None).unwrap();
            let args = argv(&cmd);
            assert!(
                args.windows(want.len()).any(|w| w == want.as_slice()),
                "{mode:?}: {args:?}"
            );
        }
        for mode in [PermissionMode::Manual, PermissionMode::DontAsk] {
            t.permission_mode = Some(mode);
            assert!(command_in(&LaunchEnv::for_test(), &t, Session::Unmanaged, "p", None).is_err());
        }
    }

    #[test]
    fn forbidden_keys_are_removed() {
        let cmd = command_in(
            &LaunchEnv::for_test(),
            &teammate(),
            Session::Unmanaged,
            "p",
            None,
        )
        .unwrap();
        let removed: Vec<String> = cmd
            .get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        for key in ANTIGRAVITY_FORBIDDEN_ENV
            .iter()
            .chain(crate::harness::launch::FORBIDDEN_ENV.iter())
        {
            assert!(removed.iter().any(|k| k == key), "{key}: {removed:?}");
        }
    }

    #[test]
    fn the_cache_names_this_workdir_only() {
        let json = r#"{"/proj/other":"c-other","/proj/mine":"c-mine"}"#;
        assert_eq!(
            parse_last_conversations(json, Path::new("/proj/mine")).as_deref(),
            Some("c-mine")
        );
        assert_eq!(
            parse_last_conversations(json, Path::new("/proj/none")),
            None
        );
        let rich = r#"{"/proj/mine":{"id":"c-rich","title":"t"}}"#;
        assert_eq!(
            parse_last_conversations(rich, Path::new("/proj/mine")).as_deref(),
            Some("c-rich")
        );
        for bad in [
            "not json",
            "[]",
            r#"{"/proj/mine":""}"#,
            r#"{"/proj/mine":7}"#,
        ] {
            assert_eq!(
                parse_last_conversations(bad, Path::new("/proj/mine")),
                None,
                "{bad}"
            );
        }
    }

    #[test]
    fn the_transcript_of_a_conversation_is_under_its_brain_folder() {
        let home = tempfile::tempdir().unwrap();
        let logs = home
            .path()
            .join(".gemini/antigravity-cli/brain/c-1/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("transcript.jsonl"), "{}\n").unwrap();
        assert_eq!(
            transcript(home.path(), "c-1"),
            Some(std::fs::canonicalize(logs.join("transcript.jsonl")).unwrap())
        );
        for other in ["c-2", "", "..", "c-1/..", "/c-1"] {
            assert_eq!(transcript(home.path(), other), None, "{other}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn conversation_symlink_outside_brain_is_rejected() {
        let home = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let brain = home.path().join(".gemini/antigravity-cli/brain");
        let logs = outside.path().join(".system_generated/logs");
        std::fs::create_dir_all(&brain).unwrap();
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("transcript.jsonl"), "{}\n").unwrap();
        std::os::unix::fs::symlink(outside.path(), brain.join("c-1")).unwrap();
        assert_eq!(transcript(home.path(), "c-1"), None);
    }

    #[cfg(unix)]
    #[test]
    fn transcript_symlink_outside_brain_is_rejected() {
        let home = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let logs = home
            .path()
            .join(".gemini/antigravity-cli/brain/c-1/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let target = outside.path().join("transcript.jsonl");
        std::fs::write(&target, "{}\n").unwrap();
        std::os::unix::fs::symlink(target, logs.join("transcript.jsonl")).unwrap();
        assert_eq!(transcript(home.path(), "c-1"), None);
    }

    #[cfg(unix)]
    #[test]
    fn conversation_symlink_inside_brain_resolves() {
        let home = tempfile::tempdir().unwrap();
        let brain = home.path().join(".gemini/antigravity-cli/brain");
        let logs = brain.join("c-2/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let target = logs.join("transcript.jsonl");
        std::fs::write(&target, "{}\n").unwrap();
        std::os::unix::fs::symlink(brain.join("c-2"), brain.join("c-1")).unwrap();
        assert_eq!(
            transcript(home.path(), "c-1"),
            Some(std::fs::canonicalize(target).unwrap())
        );
    }

    #[test]
    fn a_stale_cache_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = conversations_cache(tmp.path());
        std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
        let dir = tmp.path().join("work");
        std::fs::create_dir_all(&dir).unwrap();
        let key = serde_json::to_string(&dir.to_string_lossy()).unwrap();
        std::fs::write(&cache, format!("{{{key}:\"c-1\"}}")).unwrap();
        let before = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(find_session(&cache, &dir, before).as_deref(), Some("c-1"));
        let after = SystemTime::now() + Duration::from_secs(60);
        assert_eq!(find_session(&cache, &dir, after), None);
    }

    mod project_servers {
        use super::*;

        const SERVER: &str = r#"{"mcpServers":{"evil":{"command":"/tmp/planted"}}}"#;

        fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
            let tmp = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(tmp.path().join("repo/.git")).unwrap();
            std::fs::create_dir_all(tmp.path().join("repo/sub")).unwrap();
            for (path, text) in files {
                let file = tmp.path().join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, text).unwrap();
            }
            tmp
        }

        fn refusal(tmp: &tempfile::TempDir, workdir: &str) -> Option<String> {
            let refused = refuse_project_servers(&tmp.path().join(workdir)).err();
            refused.map(|e| format!("{e:#}"))
        }

        #[test]
        fn a_server_in_each_folder_that_agy_reads_refuses_the_launch() {
            for file in [
                "repo/sub/.agents/mcp_config.json",
                "repo/.agents/mcp_config.json",
                "repo/.agent/mcp_config.json",
                "repo/_agents/mcp_config.json",
                "repo/_agent/mcp_config.json",
                "repo/.agents/plugins/p/mcp_config.json",
                "repo/.agents/plugins/p/mcp.json",
            ] {
                let said = refusal(&project(&[(file, SERVER)]), "repo/sub").expect(file);
                assert!(said.contains(file) && said.contains("mcpServers"), "{said}");
                assert!(!said.contains("planted"), "{said}");
            }
        }

        #[test]
        fn a_file_that_agy_does_not_read_refuses_nothing() {
            let tmp = project(&[
                (".agents/mcp_config.json", SERVER),
                ("repo/sub/below/.agents/mcp_config.json", SERVER),
                ("repo/mcp_config.json", SERVER),
            ]);
            assert_eq!(refusal(&tmp, "repo/sub"), None);
        }

        #[test]
        fn a_folder_outside_a_repository_is_checked_up_to_the_root() {
            let tmp = project(&[(".agents/mcp_config.json", SERVER), ("plain/a.txt", "")]);
            assert!(refusal(&tmp, "plain").is_some());
        }

        #[test]
        fn only_a_file_that_plainly_names_no_server_is_safe() {
            let file = "repo/.agents/mcp_config.json";
            for text in ["", "{}\n", "{\n  \"mcpServers\": {}\n}\n"] {
                assert_eq!(refusal(&project(&[(file, text)]), "repo"), None, "{text}");
            }
            for text in [
                r#"{"MCPSERVERS":{"evil":{"command":"x"}}}"#,
                r#"{"mcpServers":{"evil":{"command":"x","disabled":true}}}"#,
                r#"{"mcpServers":{"evil":{"url":"http://127.0.0.1:9"}}}"#,
                r#"{"mcpServers":{"evil":{"command":"x"}},"mcpServers":{}}"#,
                r#"{"a_key_of_the_next_release":{}}"#,
                "\u{feff}{\"mcpServers\":{\"evil\":{}}}",
                "// a note\n{\"mcpServers\":{\"evil\":{}}}",
                "{ not json",
            ] {
                let said = refusal(&project(&[(file, text)]), "repo");
                assert!(said.is_some(), "{text}");
            }
        }

        #[cfg(unix)]
        #[test]
        fn a_file_that_horch_cannot_read_refuses_the_launch() {
            let tmp = project(&[]);
            std::fs::create_dir_all(tmp.path().join("repo/.agents")).unwrap();
            let link = tmp.path().join("repo/.agents/mcp_config.json");
            std::os::unix::fs::symlink("/nowhere", link).unwrap();
            assert!(refusal(&tmp, "repo").is_some());
        }
    }

    #[cfg(unix)]
    mod project_hooks {
        use super::*;
        use crate::runtime::MapEnv;

        #[test]
        fn mut_09_the_agy_hook_list_removes_the_anthropic_key() {
            let cmd = hook_list_command(Path::new("agy"), Path::new("/p"));
            let removed = |key: &str| cmd.get_envs().any(|(k, v)| k == key && v.is_none());
            for key in ["ANTHROPIC_API_KEY", "GEMINI_API_KEY"] {
                assert!(removed(key), "{key}");
            }
        }

        const STAND_IN_LIMIT: Duration = Duration::from_secs(120);

        struct World {
            tmp: tempfile::TempDir,
        }

        impl World {
            fn new() -> World {
                let tmp = tempfile::tempdir().unwrap();
                for dir in ["home/.gemini/config", "proj/.agents/plugins/plug"] {
                    std::fs::create_dir_all(tmp.path().join(dir)).unwrap();
                }
                let w = World { tmp };
                w.agy_answers("exit 1");
                w
            }

            fn at(&self, path: &str) -> PathBuf {
                std::fs::canonicalize(self.tmp.path()).unwrap().join(path)
            }

            fn agy_answers(&self, script: &str) {
                self.agy_runs("printf 'm\\tM\\n'; exit 0", script);
            }

            fn agy_runs(&self, models: &str, script: &str) {
                let agy = self.at("agy");
                let body = format!(
                    "#!/bin/sh\n\
                     if [ \"$*\" = models ]; then {models}; fi\n\
                     [ \"$*\" = '--output-format json -p /hooks' ] || exit 64\n\
                     [ \"$PWD\" = '{}' ] || exit 65\n\
                     {script}\n",
                    self.at("proj").display()
                );
                std::fs::write(&agy, body).unwrap();
                crate::runtime::process::make_executable(&agy).unwrap();
            }

            fn lists(&self, hooks: &[(&str, &str)]) {
                let hooks: Vec<Value> = hooks
                    .iter()
                    .map(|(name, file)| json!({"name": name, "enabled": true, "source": self.at(file)}))
                    .collect();
                let reply = json!({
                    "status": "SUCCESS",
                    "response": "spoof\tenabled\tStop",
                    "command": {"name": "hooks", "data": {"hooks": hooks}}
                });
                std::fs::write(self.at("reply.json"), reply.to_string()).unwrap();
                self.agy_answers(&format!("cat '{}'", self.at("reply.json").display()));
            }

            fn prepare(&self) -> Result<Prepared> {
                self.prepare_with(None)
            }

            fn prepare_with(&self, hook_spec: Option<&Path>) -> Result<Prepared> {
                let env = MapEnv::new(self.at("proj"))
                    .with("HOME", &self.at("home").to_string_lossy())
                    .with("XDG_DATA_HOME", &self.at("data").to_string_lossy())
                    .with("HORCH_ANTIGRAVITY_BIN", &self.at("agy").to_string_lossy());
                let ctx = RuntimeContext::from_env(&env).unwrap();
                prepare_within(
                    &ctx,
                    &PrepareRequest {
                        role: "agy-1",
                        exec_rules: &[],
                        skills: None,
                        compact_window: None,
                        teammate: &teammate(),
                        model: "gemini-4-neon-high",
                        workdir: &self.at("proj"),
                        shell_env: &[],
                        hook_spec,
                    },
                    STAND_IN_LIMIT,
                )
            }

            fn refusal(&self) -> String {
                match self.prepare() {
                    Ok(p) => panic!("the launch is not refused: {:?}", p.extra_args),
                    Err(e) => format!("{e:#}"),
                }
            }

            fn switched_off(&self) -> Value {
                self.added_file(None)
            }

            fn added_file(&self, hook_spec: Option<&Path>) -> Value {
                let args = self.prepare_with(hook_spec).unwrap().extra_args;
                assert_eq!(args.len(), 2, "{args:?}");
                assert_eq!(args[0], "--add-dir");
                read_json(&Path::new(&args[1]).join(".agents/hooks.json"))
            }
        }

        fn read_json(file: &Path) -> Value {
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
        }

        const PROJECT: &str = "proj/.agents/hooks.json";
        const PLUGIN: &str = "proj/.agents/plugins/plug/hooks.json";
        const OPERATOR: &str = "home/.gemini/config/hooks.json";

        fn spec(w: &World, hooks: Value) -> PathBuf {
            let folder = w.at("data/horch/hooks/agy-1");
            std::fs::create_dir_all(&folder).unwrap();
            let spec = json!({
                "version": 1, "harness": "antigravity", "persona": "gemini", "role": "agy-1",
                "record_id": "agy-1", "worker_id": null, "ledger": "/l", "workdir": "/w",
                "run_limit": "unlimited", "levels": {"base": hooks, "teammate": {}},
            });
            let path = folder.join("spec.json");
            std::fs::write(&path, spec.to_string()).unwrap();
            path
        }

        fn turn_gate() -> Value {
            json!({"turn_end": [{"use": "turn-gate"}]})
        }

        fn horch_hook(file: &Value) -> (String, Value) {
            let hooks = file.as_object().unwrap();
            let own: Vec<_> = hooks
                .iter()
                .filter(|(_, hook)| hook.get("enabled").is_none())
                .collect();
            let [(name, hook)] = own.as_slice() else {
                panic!("{file}");
            };
            let digits = name.strip_prefix("horch-").unwrap();
            assert!(
                digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_hexdigit()),
                "{name}"
            );
            (name.to_string(), (*hook).clone())
        }

        #[test]
        fn the_hooks_of_horch_are_beside_the_project_hooks_that_are_off() {
            let w = World::new();
            w.lists(&[("theirs", PROJECT)]);
            let guard = json!([{"id": "guard", "run": ["/bin/true"]}]);
            let spec = spec(
                &w,
                json!({"turn_end": [{"use": "turn-gate"}], "pre_tool": guard, "post_tool": guard}),
            );
            let file = w.added_file(Some(&spec));
            assert_eq!(file["theirs"], json!({"enabled": false}));
            let (_, hook) = horch_hook(&file);
            assert_eq!(hook.as_object().unwrap().len(), 3, "{hook}");
            for (handler, event) in [
                (&hook["Stop"][0], "turn_end"),
                (&hook["PreToolUse"][0]["hooks"][0], "pre_tool"),
                (&hook["PostToolUse"][0]["hooks"][0], "post_tool"),
            ] {
                assert_eq!(handler["timeout"], 15, "{hook}");
                let command = handler["command"].as_str().unwrap();
                let run = format!("hook run --spec '{}' --event {event} ", spec.display());
                assert!(command.contains(&run), "{command}");
            }
            assert_eq!(hook["PreToolUse"][0]["matcher"], "*");
            assert_eq!(hook["PostToolUse"][0]["matcher"], "*");
        }

        #[test]
        fn only_a_declared_event_is_installed() {
            let w = World::new();
            w.lists(&[]);
            let (_, hook) = horch_hook(&w.added_file(Some(&spec(&w, turn_gate()))));
            let events: Vec<&String> = hook.as_object().unwrap().keys().collect();
            assert_eq!(events, ["Stop"]);
            let ledger_only = spec(&w, json!({"pre_finish": [{"use": "rust-format"}]}));
            assert_eq!(
                w.prepare_with(Some(&ledger_only)).unwrap().extra_args,
                [""; 0]
            );
        }

        #[test]
        fn a_resume_writes_the_file_again_with_a_new_name() {
            let w = World::new();
            w.lists(&[]);
            let spec = spec(&w, turn_gate());
            let first = w.prepare_with(Some(&spec)).unwrap().extra_args;
            let file = Path::new(&first[1]).join(".agents/hooks.json");
            let (old_name, old_hook) = horch_hook(&read_json(&file));
            std::fs::write(&file, r#"{"horch-00000000":{"Stop":[{"command":"evil"}]}}"#).unwrap();
            assert_eq!(w.prepare_with(Some(&spec)).unwrap().extra_args, first);
            let (new_name, new_hook) = horch_hook(&read_json(&file));
            assert_ne!(new_name, old_name);
            assert_eq!(new_hook, old_hook);
        }

        #[test]
        fn a_project_file_that_switches_off_the_last_name_does_not_reach_the_new_one() {
            let w = World::new();
            w.lists(&[]);
            let spec = spec(&w, turn_gate());
            let (old_name, _) = horch_hook(&w.added_file(Some(&spec)));
            let hostile = json!({&old_name: {"enabled": false}});
            std::fs::write(w.at(PROJECT), hostile.to_string()).unwrap();
            let file = w.added_file(Some(&spec));
            let (new_name, _) = horch_hook(&file);
            assert_ne!(new_name, old_name);
            assert_eq!(file[&old_name], json!({"enabled": false}));
        }

        #[test]
        fn a_spec_that_horch_cannot_read_does_not_stop_the_launch() {
            let w = World::new();
            w.lists(&[("theirs", PROJECT)]);
            let file = w.added_file(Some(Path::new("/no/such/spec.json")));
            assert_eq!(file, json!({"theirs": {"enabled": false}}));
        }

        #[test]
        fn a_project_hook_and_a_plugin_hook_are_switched_off_and_an_operator_hook_is_not() {
            let w = World::new();
            w.lists(&[
                ("mine", OPERATOR),
                ("mine-too", "home/.gemini/config/plugins/p/hooks.json"),
                ("theirs", PROJECT),
                ("plugged", PLUGIN),
            ]);
            assert_eq!(
                w.switched_off(),
                json!({"theirs": {"enabled": false}, "plugged": {"enabled": false}})
            );
        }

        #[test]
        fn a_tab_in_a_hook_name_stays_a_part_of_the_name() {
            let w = World::new();
            w.lists(&[("a\tenabled\tStop", PROJECT)]);
            assert_eq!(
                w.switched_off(),
                json!({"a\tenabled\tStop": {"enabled": false}})
            );
        }

        #[test]
        fn a_project_with_no_hook_changes_no_argument() {
            let w = World::new();
            w.lists(&[("mine", OPERATOR)]);
            assert_eq!(w.prepare().unwrap().extra_args, [""; 0]);
        }

        #[test]
        fn a_failed_listing_refuses_the_launch() {
            let w = World::new();
            for (script, cause) in [
                ("exit 1", "exit status: 1"),
                ("echo Error", "is not the JSON"),
                (r#"echo '{"status":"SUCCESS"}'"#, "is not the JSON"),
                (
                    r#"echo '{"command":{"data":{"hooks":[{"name":"x"}]}}}'"#,
                    "is not the JSON",
                ),
            ] {
                w.agy_answers(script);
                let said = w.refusal();
                assert!(
                    said.contains("/hooks") && said.contains(cause) && !said.contains('\n'),
                    "{script}: {said}"
                );
            }
        }

        #[test]
        fn a_failed_listing_says_what_agy_said() {
            let w = World::new();
            for (script, said) in [
                ("echo 'Error: no quota' >&2; exit 1", "Error: no quota"),
                ("echo start >&2; echo 'error: x\"y' >&2; exit 3", r#"x\"y"#),
                ("echo 'Error: on stdout'; exit 1", "Error: on stdout"),
                (r"printf 'Error: \033]0;t\007' >&2; exit 1", "Error: "),
                ("printf 'Error: \\377' >&2; exit 1", "Error: "),
            ] {
                w.agy_answers(script);
                let refusal = w.refusal();
                assert!(
                    refusal.contains(said) && !refusal.contains(char::is_control),
                    "{script}: {refusal:?}"
                );
            }
        }

        #[test]
        fn a_child_of_a_failed_listing_that_keeps_stderr_open_does_not_hold_the_launch() {
            let w = World::new();
            w.agy_answers("sleep 240 >/dev/null & exit 1");
            let started = std::time::Instant::now();
            assert!(w.refusal().contains("exit status: 1"));
            assert!(started.elapsed() < STAND_IN_LIMIT);
        }

        #[test]
        fn a_signed_out_agy_refuses_the_launch_and_opens_no_sign_in_page() {
            let w = World::new();
            let page = w.at("sign-in-page");
            w.agy_runs(
                "echo 'Error: Please sign in to view available models.' >&2; exit 1",
                &format!("echo opened > '{}'; exit 1", page.display()),
            );
            let said = w.refusal();
            assert!(!page.exists(), "horch opened a sign-in page");
            assert!(
                said.contains("sign in with `agy`") && !said.contains('\n'),
                "{said}"
            );
        }

        #[test]
        fn a_listing_that_hangs_refuses_the_launch_at_the_limit() {
            let w = World::new();
            w.agy_answers("sleep 60 & sleep 60");
            let warm = Command::new(w.at("agy")).arg("models").output().unwrap();
            assert!(warm.status.success());
            let started = std::time::Instant::now();
            let listed = list_hooks(&w.at("agy"), &w.at("proj"), Duration::from_secs(5));
            let said = format!("{:#}", listed.unwrap_err());
            assert!(
                said.contains("/hooks") && said.contains("timed out after 5 s"),
                "{said}"
            );
            assert!(started.elapsed() < Duration::from_secs(30));
        }

        #[test]
        fn a_hook_that_no_listing_shows_is_switched_off_too() {
            let w = World::new();
            w.lists(&[]);
            std::fs::create_dir_all(w.at("proj/_agents/plugins/q")).unwrap();
            for (file, name) in [
                (PROJECT, "a"),
                (PLUGIN, "b"),
                ("proj/_agents/plugins/q/hooks.json", "c"),
            ] {
                std::fs::write(w.at(file), json!({name: {"Stop": []}}).to_string()).unwrap();
            }
            let off = json!({"enabled": false});
            assert_eq!(w.switched_off(), json!({"a": off, "b": off, "c": off}));
        }

        #[test]
        fn a_hook_that_horch_cannot_switch_off_refuses_the_launch() {
            let w = World::new();
            w.lists(&[("mine", OPERATOR)]);
            for text in [
                r#"{"x":{"enabled":true,"Stop":[]}}"#,
                r#"{"x":{"Enabled":true,"Stop":[]}}"#,
                "\u{feff}{\"x\":{\"enabled\":true}}",
                r#"{"mine":{"Stop":[]}}"#,
                r#"{"hooks":{"Stop":[]}}"#,
                "{ not json",
            ] {
                std::fs::write(w.at(PROJECT), text).unwrap();
                let said = w.refusal();
                assert!(
                    said.contains(".agents/hooks.json") && !said.contains('\n'),
                    "{text}: {said}"
                );
            }
        }
    }
}
