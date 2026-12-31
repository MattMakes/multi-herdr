use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use sha2::{Digest as _, Sha256};

use super::claude_project::{instructions_to_read, unsafe_file};
use super::launch::model_for;
use super::pane_sandbox::PaneSandbox;
use serde_json::{json, Value};

use super::{
    CommandSpec, Harness, HarnessKind, LaunchEnv, PrepareRequest, Prepared, Session, WindowInputs,
};
use crate::compaction::window::OperatorWindow;
use crate::hooks::adapter::claude::{session_start_hook_entry, settings_hooks};
use crate::messaging::broker;
use crate::messaging::mailbox::Mailbox;
use crate::roster::{expand_home, operator_enabled_plugins, operator_status_line};
use crate::roster::{HarnessDefault, HorchAccess, Teammate};
use crate::runtime::RuntimeContext;
use crate::skills::Bundle;
use crate::taskledger::git::Git;
use crate::vcs::outside_root::{self, PaneRoots};

pub(crate) const SKILLS_PLUGIN: &str = "horch";

pub(crate) struct Claude;

impl Harness for Claude {
    fn kind(&self) -> HarnessKind {
        HarnessKind::Claude
    }

    fn validate(&self, _t: &Teammate) -> Vec<&'static str> {
        Vec::new()
    }

    fn prepare(&self, ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<Prepared> {
        let mut prepared = Prepared::default();
        if req.teammate.sandbox.is_some() && req.teammate.horch_access == HorchAccess::Full {
            super::codex::make_read_only_state_dirs(&ctx.paths.state_root)?;
        }
        if let Some(path) = install_system_prompt(&ctx.paths.state_root, req.teammate)? {
            prepared.extra_args.extend([
                "--append-system-prompt-file".to_owned(),
                path.to_string_lossy().into_owned(),
            ]);
        }
        let unvetted = loads_project_settings(req.teammate)
            .then(|| unsafe_file(&ctx.bins.harness.git, req.workdir, req.teammate))
            .flatten();
        if let Some(why) = unvetted {
            eprintln!(
                "claude: the project settings and the project skills are off in this pane: {why}"
            );
            prepared
                .extra_args
                .extend(["--setting-sources".to_owned(), "user".to_owned()]);
            prepared.extra_args.extend(
                instructions_to_read(&ctx.bins.harness.git, req.workdir)
                    .into_iter()
                    .flat_map(|text| ["--append-system-prompt".to_owned(), text]),
            );
        }
        Ok(prepared)
    }

    fn model_takes_effort(&self, model: &str) -> bool {
        !is_haiku_4(model)
    }

    fn skill_namespace(&self) -> Option<&'static str> {
        Some(SKILLS_PLUGIN)
    }

    fn expose_skills(
        &self,
        teammate: &Teammate,
        skills: &Bundle,
        home: Option<&Path>,
    ) -> Result<Teammate> {
        let manifest = skills.root().join(".claude-plugin");
        std::fs::create_dir_all(&manifest)?;
        std::fs::write(
            manifest.join("plugin.json"),
            json!({"name": SKILLS_PLUGIN, "description": "Phase-selected fleet skills", "version": "0.1.0"})
                .to_string(),
        )?;
        let mut adjusted = teammate.clone();
        adjusted.plugin_dirs = super::claude_plugins::materialize_filtered(teammate, skills, home)?;
        adjusted
            .plugin_dirs
            .push(skills.root().to_string_lossy().into_owned());
        adjusted.settings = Some(skills_settings(teammate, home)?.to_string());
        Ok(adjusted)
    }

    fn operator_window(&self, inputs: &WindowInputs<'_>) -> Option<OperatorWindow> {
        let texts = read_claude_settings(
            Some(inputs.claude_managed_settings),
            Some(inputs.home),
            inputs.claude_config_dir,
            Some(inputs.workdir),
        );
        claude_operator_window(
            &texts,
            inputs.teammate.setting_sources.as_deref(),
            inputs.process_window,
        )
    }

    fn window_in_command(&self, cmd: &Command) -> Option<u64> {
        let args: Vec<_> = cmd.get_args().collect();
        let i = args.iter().position(|a| *a == "--settings")?;
        let doc: Value = serde_json::from_str(args.get(i + 1)?.to_str()?).ok()?;
        window_tokens(doc.get("env")?.get(WINDOW_ENV)?)
    }

    fn command(&self, env: &LaunchEnv, spec: &CommandSpec<'_>) -> Result<Command> {
        claude_command(
            env,
            spec.teammate,
            spec.session,
            spec.prompt,
            spec.model_override,
        )
    }
}

fn loads_project_settings(teammate: &Teammate) -> bool {
    teammate
        .setting_sources
        .as_ref()
        .is_none_or(|sources| sources.iter().any(|s| s != "user"))
}

pub(crate) fn install_system_prompt(state_root: &Path, t: &Teammate) -> Result<Option<PathBuf>> {
    let Some(name) = &t.system_prompt else {
        return Ok(None);
    };
    let Some(text) = &t.system_prompt_text else {
        bail!(
            "{}: system_prompt '{name}' is not a file in system_prompt/",
            t.name
        );
    };
    let digest = Sha256::digest(text.as_bytes());
    let hex: String = digest[..6].iter().map(|b| format!("{b:02x}")).collect();
    let dir = state_root.join("claude").join("system-prompts");
    crate::fsx::ensure_private_dir(&state_root.join("claude"))?;
    crate::fsx::ensure_private_dir(&dir)?;
    let path = dir.join(format!("{name}-{hex}.md"));
    if std::fs::read(&path).ok().as_deref() != Some(text.as_bytes()) {
        crate::fsx::write_atomic(&path, text.as_bytes(), 0o600)
            .with_context(|| format!("write {}", path.display()))?;
    }
    Ok(Some(path))
}

pub(super) fn claude_command(
    env: &LaunchEnv,
    teammate: &Teammate,
    session: Session<'_>,
    prompt: &str,
    model_override: Option<&str>,
) -> Result<Command> {
    let mut cmd = Command::new(&env.bins.claude);

    push_mcp_args(&mut cmd, env, teammate);
    push_tool_args(&mut cmd, env, teammate);

    let model = model_for(teammate, model_override)?;
    cmd.arg("--model").arg(model);

    push_model_args(&mut cmd, teammate, model);
    push_plugin_args(&mut cmd, env, teammate)?;
    check_sandbox_host(env, teammate)?;
    push_settings_arg(&mut cmd, env, teammate)?;
    if let Some(socket) = report_socket(env, teammate) {
        cmd.env(crate::messaging::report::ENV, socket);
    }
    push_session_args(&mut cmd, session);
    cmd.args(&teammate.args);
    if !prompt.is_empty() {
        cmd.arg(prompt);
    }
    Ok(cmd)
}

fn push_mcp_args(cmd: &mut Command, env: &LaunchEnv, teammate: &Teammate) {
    if teammate.mcp_servers.is_some() || teammate.worker_channel {
        cmd.arg("--mcp-config")
            .arg(mcp_servers_config(env, teammate));
        for file in &teammate.mcp_config_files {
            cmd.arg("--mcp-config").arg(env.expand_home(file));
        }
        if teammate.mcp_servers.is_some() {
            cmd.arg("--strict-mcp-config");
        }
    } else if !teammate.mcp_config_files.is_empty() {
        cmd.arg("--mcp-config");
        for file in &teammate.mcp_config_files {
            cmd.arg(env.expand_home(file));
        }
    }
}

fn mcp_servers_config(env: &LaunchEnv, teammate: &Teammate) -> String {
    let mut servers = teammate.mcp_servers.clone().unwrap_or_default();
    for server in servers.values_mut() {
        if server.get("command").and_then(|c| c.as_str()) == Some("horch") {
            server["command"] = json!(env.horch_exe);
        }
    }
    if teammate.worker_channel {
        servers.insert(
            "horch".into(),
            json!({
                "command": env.horch_exe,
                "args": ["channel", "serve", "--agent", "claude"]
            }),
        );
    }
    json!({ "mcpServers": servers }).to_string()
}

fn push_tool_args(cmd: &mut Command, env: &LaunchEnv, teammate: &Teammate) {
    if let Some(tools) = &teammate.tools {
        cmd.arg("--tools").arg(tools.join(","));
    }
    if !teammate.allowed_tools.is_empty() {
        cmd.arg("--allowedTools")
            .arg(teammate.allowed_tools.join(","));
    }
    if !teammate.disallowed_tools.is_empty() {
        let mut disallowed = teammate.disallowed_tools.clone();
        if env.backend == crate::runtime::Backend::Hc
            && disallowed.iter().any(|t| t == "Bash(herdr pane zoom)")
        {
            for extra in [
                "Bash(herdr-app do pane.zoom)",
                "Bash(herdr-app do pane.zoom *)",
            ] {
                if !disallowed.iter().any(|t| t == extra) {
                    disallowed.push(extra.to_string());
                }
            }
        }
        cmd.arg("--disallowedTools").arg(disallowed.join(","));
    }
    if teammate.worker_channel {
        cmd.args(["--dangerously-load-development-channels", "server:horch"]);
    }
}

pub(crate) fn is_haiku_4(model: &str) -> bool {
    let segments: Vec<&str> = model.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    segments
        .windows(2)
        .any(|pair| pair[0].eq_ignore_ascii_case("haiku") && pair[1] == "4")
}

fn push_model_args(cmd: &mut Command, teammate: &Teammate, model: &str) {
    if let Some(effort) = &teammate.effort {
        if Claude.model_takes_effort(model) {
            cmd.arg("--effort").arg(effort);
        }
    }
    if let Some(mode) = teammate.permission_mode {
        cmd.arg("--permission-mode").arg(mode.as_str());
    }
    if let Some(sources) = &teammate.setting_sources {
        cmd.arg("--setting-sources").arg(sources.join(","));
    }
}

fn push_plugin_args(cmd: &mut Command, env: &LaunchEnv, teammate: &Teammate) -> Result<()> {
    if teammate.disable_skills {
        cmd.arg("--disable-slash-commands");
    } else {
        super::claude_plugins::check_filtered(teammate, env.home())?;
    }
    for dir in &teammate.plugin_dirs {
        cmd.arg("--plugin-dir").arg(env.expand_home(dir));
    }
    Ok(())
}

fn check_sandbox_host(env: &LaunchEnv, teammate: &Teammate) -> Result<()> {
    let Some(problem) = teammate.sandbox.as_ref().and_then(|_| {
        sandbox_host_problem(
            std::env::consts::OS,
            env.path.as_deref(),
            Path::new(SANDBOX_EXEC).exists(),
        )
    }) else {
        return Ok(());
    };
    anyhow::bail!(
        "{}: refusing to launch without a sandbox: {problem}",
        teammate.name
    )
}

pub(crate) fn hook_identity(role: &str, pane_env: &[(String, String)]) -> Vec<String> {
    let value = |key: &str| {
        pane_env
            .iter()
            .rfind(|(k, v)| k == key && !v.is_empty())
            .map(|(_, v)| v.clone())
    };
    [
        ("--record-id", value("HORCH_RECORD_ID")),
        ("--worker-id", value("HORCH_WORKER_ID")),
        ("--role", (!role.is_empty()).then(|| role.to_owned())),
    ]
    .into_iter()
    .filter_map(|(flag, v)| Some([flag.to_owned(), v?]))
    .flatten()
    .collect()
}

pub(crate) fn hook_args(identity: &[String], state_root: Option<&Path>) -> Vec<String> {
    let mut args = identity.to_vec();
    if let Some(root) = state_root {
        args.extend([
            "--state-dir".to_owned(),
            root.to_string_lossy().into_owned(),
        ]);
    }
    args
}

fn push_settings_arg(cmd: &mut Command, env: &LaunchEnv, teammate: &Teammate) -> Result<()> {
    let arg = match &teammate.settings {
        Some(settings) => inline_settings_arg(env, teammate, settings).map(Some),
        None => default_overlay(env, teammate),
    }?;
    if let Some(arg) = arg {
        cmd.arg("--settings").arg(arg);
    }
    Ok(())
}

pub(super) fn pane_sandbox(
    env: &LaunchEnv,
    teammate: &Teammate,
    cmd: &Command,
) -> Result<PaneSandbox> {
    let mut args = cmd.get_args().skip_while(|arg| *arg != "--settings");
    let settings = args.nth(1).and_then(|text| text.to_str());
    let settings = settings.context("the pane has no settings")?;
    let settings: Value = serde_json::from_str(settings).context("reading the pane settings")?;
    let operator = operator_settings(env);
    for (doc, source) in operator_docs(&operator, teammate.setting_sources.as_deref()) {
        PaneSandbox::require_no_operator_deny(&doc, &source)?;
    }
    let workdir = env.workdir.as_deref().context("the pane has no folder")?;
    PaneSandbox::of(&settings, workdir, env.home())
}

fn inline_settings_arg(env: &LaunchEnv, teammate: &Teammate, settings: &str) -> Result<OsString> {
    let inline = settings.trim_start().starts_with('{');
    if teammate.sandbox.is_some() && !inline {
        anyhow::bail!(
            "{}: sandbox cannot be combined with a settings file",
            teammate.name
        );
    }
    let has_defaults = HarnessDefault::for_harness(&teammate.harness_defaults, HarnessKind::Claude)
        .any(|d| d.settings.is_some());
    let window = applied_window(env);
    let overlays = has_defaults
        || window.is_some()
        || teammate.sandbox.is_some()
        || env.hook_spec.is_some()
        || session_start_ids(env).is_some()
        || !env.hook_args.is_empty();
    if inline && overlays {
        return merged_inline_settings(env, teammate, settings, window);
    }
    if !pane_hooks(env).is_empty() || !env.hook_args.is_empty() {
        eprintln!(
            "claude: NOTE: the native hooks of horch are off in this pane: horch does not change \
             the settings file {settings}"
        );
    }
    Ok(env.expand_home(settings).into_os_string())
}

fn merged_inline_settings(
    env: &LaunchEnv,
    teammate: &Teammate,
    settings: &str,
    window: Option<u64>,
) -> Result<OsString> {
    let mut value: Value =
        serde_json::from_str(settings).context("invalid teammate settings JSON")?;
    let obj = value
        .as_object_mut()
        .context("teammate settings must be a JSON object")?;
    overlay_sandbox(teammate, obj)?;
    let changed = merge_settings_defaults(teammate, obj, || operator_settings(env))?
        | overlay_window(window, obj)
        | overlay_horch_paths(env, teammate, obj)?
        | append_hooks(env, obj)?
        | teammate.sandbox.is_some();
    Ok(if changed {
        value.to_string().into()
    } else {
        settings.into()
    })
}

fn default_overlay(env: &LaunchEnv, teammate: &Teammate) -> Result<Option<OsString>> {
    let mut overlay = serde_json::Map::new();
    disable_operator_plugins(&mut overlay, teammate, env.home())?;
    overlay_skill_switches(teammate, &mut overlay, env.home())?;
    copy_operator_status_line(&mut overlay, teammate, env.home());
    overlay_sandbox(teammate, &mut overlay)?;
    overlay_horch_paths(env, teammate, &mut overlay)?;
    merge_settings_defaults(teammate, &mut overlay, || operator_settings(env))?;
    overlay_window(applied_window(env), &mut overlay);
    append_hooks(env, &mut overlay)?;
    Ok((!overlay.is_empty()).then(|| Value::Object(overlay).to_string().into()))
}

fn append_hooks(env: &LaunchEnv, settings: &mut serde_json::Map<String, Value>) -> Result<bool> {
    let hooks = pane_hooks(env);
    let changed = !hooks.is_empty();
    for (event, entry) in hooks {
        object_entry(settings, "hooks")?
            .entry(&event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("hooks.{event} must be a list"))?
            .push(entry);
    }
    Ok(changed | append_journal_hooks(env, settings)?)
}

fn append_journal_hooks(
    env: &LaunchEnv,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    if env.hook_args.is_empty() {
        return Ok(false);
    }
    let extra = hook_args(&env.hook_args, env.state_root.as_deref());
    let call = super::hooks::HookCall {
        horch: &env.horch_exe,
        extra: &extra,
    };
    super::hooks::merge_into(HarnessKind::Claude, settings, &call)?;
    Ok(true)
}

fn pane_hooks(env: &LaunchEnv) -> serde_json::Map<String, Value> {
    let mut hooks = policy_hooks(env);
    if let Some((worker_id, record_id)) = session_start_ids(env) {
        hooks.insert(
            "SessionStart".into(),
            session_start_hook_entry(&env.horch_exe, worker_id, record_id),
        );
    }
    hooks
}

fn session_start_ids(env: &LaunchEnv) -> Option<(Option<&str>, Option<&str>)> {
    let worker_id = env.child_worker_id.as_deref().filter(|id| !id.is_empty());
    let record_id = env.child_record_id.as_deref().filter(|id| !id.is_empty());
    (cfg!(unix) && (worker_id.is_some() || record_id.is_some())).then_some((worker_id, record_id))
}

fn policy_hooks(env: &LaunchEnv) -> serde_json::Map<String, Value> {
    let Some(spec) = env.hook_spec.as_deref().filter(|_| cfg!(unix)) else {
        return serde_json::Map::new();
    };
    settings_hooks(&env.horch_exe, spec).unwrap_or_else(|e| {
        eprintln!("claude: NOTE: the native hooks of horch are off in this pane: {e:#}");
        serde_json::Map::new()
    })
}

fn push_session_args(cmd: &mut Command, session: Session<'_>) {
    if let Session::Fresh(id) = session {
        cmd.arg("--session-id").arg(id);
    } else if let Session::Resume(id) = session {
        cmd.arg("--resume").arg(id);
    }
}

pub(crate) fn disable_operator_plugins(
    obj: &mut serde_json::Map<String, Value>,
    teammate: &Teammate,
    home: Option<&Path>,
) -> Result<()> {
    if teammate.inherit_plugins {
        return Ok(());
    }
    for name in operator_enabled_plugins(home) {
        object_entry(obj, "enabledPlugins")?.insert(name, json!(false));
    }
    Ok(())
}

fn copy_operator_status_line(
    obj: &mut serde_json::Map<String, Value>,
    teammate: &Teammate,
    home: Option<&Path>,
) {
    let wanted = teammate.setting_sources.is_some() && !obj.contains_key("statusLine");
    if let Some(status) = wanted.then(|| operator_status_line(home)).flatten() {
        obj.insert("statusLine".into(), status);
    }
}

fn object_entry<'a>(
    map: &'a mut serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a mut serde_json::Map<String, Value>> {
    map.entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .with_context(|| format!("{key} must be an object"))
}

fn skills_settings(teammate: &Teammate, home: Option<&Path>) -> Result<Value> {
    let mut settings = read_settings_value(teammate.settings.as_deref(), home)?;
    let obj = settings
        .as_object_mut()
        .context("teammate settings must be a JSON object")?;
    obj.entry("disableBundledSkills").or_insert(json!(true));
    obj.entry("disableWorkflows").or_insert(json!(true));
    disable_operator_plugins(obj, teammate, home)?;
    overlay_skill_switches(teammate, obj, home)?;
    copy_operator_status_line(obj, teammate, home);
    overlay_sandbox(teammate, obj)?;
    Ok(settings)
}

fn read_settings_value(source: Option<&str>, home: Option<&Path>) -> Result<Value> {
    let Some(source) = source else {
        return Ok(json!({}));
    };
    let text = if source.trim_start().starts_with('{') {
        source.to_string()
    } else {
        std::fs::read_to_string(expand_home(source, home)).context("reading teammate settings")?
    };
    serde_json::from_str(&text).context("invalid teammate settings JSON")
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ClaudeSettingsTexts {
    pub managed: Option<String>,
    pub local: Option<String>,
    pub project: Option<String>,
    pub user: Option<String>,
    pub user_path: String,
}

fn operator_settings(env: &LaunchEnv) -> ClaudeSettingsTexts {
    read_claude_settings(
        env.claude_managed_settings.as_deref(),
        env.home(),
        env.claude_config_dir.as_deref(),
        env.workdir.as_deref(),
    )
}

pub(crate) fn read_claude_settings(
    managed: Option<&Path>,
    home: Option<&Path>,
    config_dir: Option<&Path>,
    workdir: Option<&Path>,
) -> ClaudeSettingsTexts {
    let read = |p: &Path| crate::fsx::read_regular_bounded(p).ok().flatten();
    let user_path = config_dir
        .map(Path::to_path_buf)
        .or_else(|| home.map(|h| h.join(".claude")))
        .map(|d| d.join("settings.json"));
    ClaudeSettingsTexts {
        managed: managed.and_then(read),
        local: workdir.and_then(|w| read(&w.join(".claude/settings.local.json"))),
        project: workdir.and_then(|w| read(&w.join(".claude/settings.json"))),
        user: user_path.as_deref().and_then(read),
        user_path: user_path
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

pub(crate) fn claude_operator_value(
    t: &ClaudeSettingsTexts,
    sources: Option<&[String]>,
    path: &str,
) -> Option<(Value, String)> {
    operator_docs(t, sources).find_map(|(doc, detail)| Some((json_at(&doc, path)?.clone(), detail)))
}

fn operator_docs<'a>(
    t: &'a ClaudeSettingsTexts,
    sources: Option<&'a [String]>,
) -> impl Iterator<Item = (Value, String)> + 'a {
    let named = |name: &str| sources.is_none_or(|s| s.iter().any(|x| x == name));
    let chain = [
        (t.managed.as_deref(), true, "managed settings".to_string()),
        (
            t.local.as_deref(),
            named("local"),
            ".claude/settings.local.json".into(),
        ),
        (
            t.project.as_deref(),
            named("project"),
            ".claude/settings.json".into(),
        ),
        (t.user.as_deref(), named("user"), t.user_path.clone()),
    ];
    chain.into_iter().filter_map(|(text, on, detail)| {
        let doc: Value = serde_json::from_str(text.filter(|_| on)?).ok()?;
        Some((doc, detail))
    })
}

const WINDOW_ENV: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
const PCT_OVERRIDE_ENV: &str = "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE";

fn applied_window(env: &LaunchEnv) -> Option<u64> {
    env.compact_window
        .as_ref()
        .filter(|d| d.applied)
        .and_then(|d| d.tokens)
}

fn overlay_window(window: Option<u64>, overlay: &mut serde_json::Map<String, Value>) -> bool {
    let Some(n) = window else {
        return false;
    };
    let Some(env) = overlay
        .entry("env")
        .or_insert_with(|| json!({}))
        .as_object_mut()
    else {
        return false;
    };
    if env.contains_key(WINDOW_ENV) {
        return false;
    }
    env.insert(WINDOW_ENV.into(), Value::String(n.to_string()));
    true
}

fn window_tokens(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub(crate) fn claude_operator_window(
    t: &ClaudeSettingsTexts,
    sources: Option<&[String]>,
    process_window: Option<&str>,
) -> Option<OperatorWindow> {
    operator_docs(t, sources)
        .find_map(|(doc, detail)| {
            let env = doc.get("env")?;
            let value = env.get(WINDOW_ENV)?;
            Some(if env.get(PCT_OVERRIDE_ENV).is_some() {
                OperatorWindow {
                    tokens: None,
                    detail: format!("{detail} ({PCT_OVERRIDE_ENV} set; trigger unknown)"),
                }
            } else {
                parse_window(value, detail)
            })
        })
        .or_else(|| {
            let process = Value::String(process_window?.to_string());
            Some(parse_window(&process, format!("process env {WINDOW_ENV}")))
        })
}

fn parse_window(v: &Value, detail: String) -> OperatorWindow {
    match window_tokens(v) {
        Some(n) => OperatorWindow {
            tokens: Some(n),
            detail,
        },
        None => OperatorWindow {
            tokens: None,
            detail: format!("{detail} (not a number)"),
        },
    }
}

fn json_at<'a>(doc: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(doc, |node, key| node.get(key))
}

fn leaf_paths(obj: &serde_json::Map<String, Value>, prefix: &str, out: &mut Vec<(String, Value)>) {
    for (key, value) in obj {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            Value::Object(inner) if !inner.is_empty() => leaf_paths(inner, &path, out),
            _ => out.push((path, value.clone())),
        }
    }
}

fn overlay_blocks(overlay: &serde_json::Map<String, Value>, parents: &[&str], key: &str) -> bool {
    let mut node = overlay;
    for parent in parents {
        let Some(child) = node.get(*parent) else {
            return false;
        };
        let Value::Object(inner) = child else {
            return true;
        };
        node = inner;
    }
    node.contains_key(key)
}

struct OperatorChain<'a, F> {
    texts: Option<F>,
    read: Option<ClaudeSettingsTexts>,
    sources: Option<&'a [String]>,
}

impl<F: FnOnce() -> ClaudeSettingsTexts> OperatorChain<'_, F> {
    fn sets(&mut self, path: &str) -> bool {
        let chain = self
            .read
            .get_or_insert_with(|| (self.texts.take().expect("read once"))());
        claude_operator_value(chain, self.sources, path).is_some()
    }
}

pub(super) fn default_leaves<'a>(
    entries: impl Iterator<Item = (&'a serde_json::Map<String, Value>, bool)>,
) -> Vec<(String, Value, bool)> {
    let mut leaves: Vec<(String, Value, bool)> = Vec::new();
    for (settings, forced) in entries {
        let mut paths = Vec::new();
        leaf_paths(settings, "", &mut paths);
        for (path, value) in paths {
            leaves.retain(|(p, _, _)| *p != path);
            leaves.push((path, value, forced));
        }
    }
    leaves
}

pub(crate) fn merge_settings_defaults(
    teammate: &Teammate,
    overlay: &mut serde_json::Map<String, Value>,
    texts: impl FnOnce() -> ClaudeSettingsTexts,
) -> Result<bool> {
    let mut chain = OperatorChain {
        texts: Some(texts),
        read: None,
        sources: teammate.setting_sources.as_deref(),
    };
    let mut changed = false;
    let entries = HarnessDefault::for_harness(&teammate.harness_defaults, HarnessKind::Claude)
        .filter_map(|entry| Some((entry.settings.as_ref()?, entry.force.is_some())));
    for (path, value, forced) in default_leaves(entries) {
        let mut parents: Vec<&str> = path.split('.').collect();
        let key = parents.pop().expect("a non-empty key path");
        let skipped = overlay_blocks(overlay, &parents, key) || (!forced && chain.sets(&path));
        if !skipped {
            anyhow::ensure!(
                insert_at_path(overlay, &parents, key, value),
                "checked above: an object"
            );
            changed = true;
        }
    }
    Ok(changed)
}

pub(super) fn insert_at_path(
    overlay: &mut serde_json::Map<String, Value>,
    parents: &[&str],
    key: &str,
    value: Value,
) -> bool {
    let node = parents.iter().try_fold(overlay, |node, parent| {
        node.entry(*parent)
            .or_insert_with(|| json!({}))
            .as_object_mut()
    });
    node.map(|node| node.insert(key.to_string(), value))
        .is_some()
}

const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

pub(crate) const SANDBOX_FORCED: [(&[&str], bool); 4] = [
    (&["enabled"], true),
    (&["failIfUnavailable"], true),
    (&["allowUnsandboxedCommands"], false),
    (&["network", "strictAllowlist"], true),
];

pub(crate) fn overlay_sandbox(
    teammate: &Teammate,
    overlay: &mut serde_json::Map<String, Value>,
) -> Result<()> {
    let Some(block) = &teammate.sandbox else {
        return Ok(());
    };
    let mut sandbox = Value::Object(block.clone());
    for (path, value) in SANDBOX_FORCED {
        let (key, parents) = path.split_last().expect("a non-empty key path");
        let mut node = &mut sandbox;
        for parent in parents {
            node = node
                .as_object_mut()
                .context("sandbox must be an object")?
                .entry(*parent)
                .or_insert_with(|| json!({}));
        }
        node.as_object_mut()
            .with_context(|| format!("sandbox.{} must be an object", parents.join(".")))?
            .insert((*key).to_string(), Value::Bool(value));
    }
    overlay.insert("sandbox".into(), sandbox);
    overlay
        .entry("permissions")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("permissions must be an object")?
        .insert(
            "blockReadsOutsideWorkingDirectories".into(),
            Value::Bool(true),
        );
    Ok(())
}

fn report_socket<'a>(env: &'a LaunchEnv, teammate: &Teammate) -> Option<&'a PathBuf> {
    (teammate.sandbox.is_some() && teammate.horch_access == HorchAccess::Report)
        .then_some(env.report_socket.as_ref())
        .flatten()
}

fn overlay_horch_paths(
    env: &LaunchEnv,
    teammate: &Teammate,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let Some(sandbox) = settings
        .get_mut("sandbox")
        .filter(|_| teammate.sandbox.is_some())
    else {
        return Ok(false);
    };
    let sandbox = sandbox
        .as_object_mut()
        .context("sandbox must be an object")?;
    let (reads, socket): (Vec<&PathBuf>, Option<&PathBuf>) = match teammate.horch_access {
        HorchAccess::Full => (
            env.state_root.iter().chain(&env.ledger_dir).collect(),
            env.broker_socket.as_ref(),
        ),
        HorchAccess::Report => (Vec::new(), env.report_socket.as_ref()),
    };
    let sockets: Vec<&PathBuf> = socket.into_iter().collect();
    let mut changed = false;
    for (section, key, paths) in [
        ("filesystem", "allowRead", reads.as_slice()),
        ("network", "allowUnixSockets", sockets.as_slice()),
    ] {
        let list = object_entry(sandbox, section)?
            .entry(key)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("sandbox.{section}.{key} must be a list"))?;
        for path in paths {
            let path = Value::String(path.to_string_lossy().into_owned());
            if !list.contains(&path) {
                list.push(path);
                changed = true;
            }
        }
    }
    if teammate.horch_access == HorchAccess::Full {
        if let Some(project) = env
            .workdir
            .as_deref()
            .filter(|project| project.join(".git").is_dir())
        {
            for dir in [".git", ".worktrees"] {
                changed |= deny_writes(&project.join(dir), settings)?;
            }
        }
        changed |= close_horch_dirs(env, settings)?;
    }
    changed |= overlay_sandbox_dirs(env, teammate, settings)?;
    if let Some(bundle) = &env.skill_bundle {
        changed |= overlay_bundle_paths(bundle, settings)?;
    }
    if teammate.horch_access == HorchAccess::Full {
        for path in repository_write_paths(env.workdir.as_deref())? {
            changed |= deny_writes(&path, settings)?;
        }
        changed |= overlay_broker_root(env, settings)?;
        changed |= overlay_roster_dirs(env, settings)?;
        changed |= overlay_handoff_dir(env, settings)?;
    }
    Ok(changed)
}

fn close_horch_dirs(
    env: &LaunchEnv,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let mut changed = false;
    if let Some(root) = &env.state_root {
        for dir in super::codex::read_only_state_dirs(root) {
            changed |= deny_writes(&dir, settings)?;
        }
        changed |= deny_file_tools(&root.join("mail"), settings)?;
        let workspace = env.handoff_dir.as_deref().and_then(Path::file_name);
        if let Some(workspace) = workspace {
            let records = Mailbox::dir_in(root, &workspace.to_string_lossy());
            changed |= deny_file_tools(&records, settings)?;
        }
        changed |= overlay_message_dir(&root.join("messages"), settings)?;
    }
    if let Some(ledger) = &env.ledger_dir {
        changed |= deny_writes(ledger, settings)?;
    }
    Ok(changed)
}

fn overlay_handoff_dir(
    env: &LaunchEnv,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let Some(dir) = &env.handoff_dir else {
        return Ok(false);
    };
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let dir = dir.to_string_lossy();
    add_entries(
        settings,
        [
            (PERMS, "additionalDirectories", dir.to_string()),
            (FS, "allowWrite", dir.to_string()),
        ],
    )
}

fn overlay_broker_root(
    env: &LaunchEnv,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let Some(socket) = env.broker_socket.as_deref() else {
        return Ok(false);
    };
    let own = broker::worktree_root(socket)
        .with_context(|| format!("{} has no worktree root", socket.display()))?;
    let mut changed = false;
    if let Some(root) = socket.parent() {
        changed |= deny_writes(root, settings)?;
    }
    let roots = PaneRoots {
        own,
        group: env.group_worktrees.clone(),
    };
    changed |= deny_other_roots(&roots, settings)?;
    for root in roots.folders() {
        let root = root.to_string_lossy().into_owned();
        changed |= add_entries(
            settings,
            [
                (FS, "allowWrite", root.clone()),
                (PERMS, "additionalDirectories", root),
            ],
        )?;
    }
    Ok(changed)
}

fn deny_other_roots(
    roots: &PaneRoots,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let folders = roots.folders();
    let keys: Option<Vec<&str>> = folders.iter().map(|f| f.file_name()?.to_str()).collect();
    let (Some(top), Some(keys)) = (roots.own.parent(), keys) else {
        bail!("{} is not a worktree root", roots.own.display());
    };
    let mut changed = false;
    for other in outside_root::other_keys(&keys) {
        let rule = format!("Edit(/{}/{other}/**)", top.display());
        changed |= add_entries(settings, [(PERMS, "deny", rule)])?;
    }
    Ok(changed)
}

const GIT_ENTRIES: [&str; 11] = [
    "HEAD",
    "config",
    "config.worktree",
    "hooks",
    "info",
    "logs",
    "modules",
    "objects",
    "packed-refs",
    "refs",
    "worktrees",
];

fn repository_write_paths(workdir: Option<&Path>) -> Result<Vec<PathBuf>> {
    let Some(workdir) = workdir else {
        return Ok(Vec::new());
    };
    let Some(common) = common_git_folder(workdir)? else {
        return Ok(Vec::new());
    };
    let root = Git::new("git").main_root(workdir);
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if real(workdir).starts_with(real(&common)) {
        return Ok(GIT_ENTRIES.map(|name| common.join(name)).to_vec());
    }
    let worktrees = root
        .filter(|root| *root != real(&common))
        .map(|root| root.join(".worktrees"));
    Ok([common].into_iter().chain(worktrees).collect())
}

fn common_git_folder(workdir: &Path) -> Result<Option<PathBuf>> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let why = match horch_marketplace::git::GitRunner::new("git").output(workdir, &args) {
        Ok(found) if found.status == 0 => return Ok(Some(PathBuf::from(found.stdout_text()))),
        Ok(failed) => String::from_utf8_lossy(&failed.stderr).into_owned(),
        Err(e) => e.to_string(),
    };
    let is_closed_already = workdir.join(".git").is_dir();
    let holds_git = |dir: &Path| dir.join(".git").symlink_metadata().is_ok();
    if is_closed_already || !workdir.ancestors().any(holds_git) {
        return Ok(None);
    }
    bail!(
        "git does not name the git folder of {}, so horch cannot close it to a sandboxed pane, \
         and the pane does not start. Repair the repository, then start the pane again: {}",
        workdir.display(),
        why.trim()
    )
}

fn overlay_roster_dirs(
    env: &LaunchEnv,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let mut changed = false;
    for dir in crate::roster::repository::overlay_dirs(env.home(), env.roster_dir.as_deref()) {
        if !dir.is_dir() {
            continue;
        }
        let dir = dir.to_string_lossy();
        changed |= add_entries(
            settings,
            [
                (FS, "allowRead", dir.to_string()),
                (FS, "denyWrite", dir.to_string()),
                (PERMS, "additionalDirectories", dir.to_string()),
                (PERMS, "deny", format!("Edit(/{dir}/**)")),
            ],
        )?;
    }
    Ok(changed)
}

fn overlay_message_dir(dir: &Path, settings: &mut serde_json::Map<String, Value>) -> Result<bool> {
    if !dir.is_dir() {
        return Ok(false);
    }
    let dir = dir.to_string_lossy();
    add_entries(
        settings,
        [
            (PERMS, "additionalDirectories", dir.to_string()),
            (PERMS, "deny", format!("Edit(/{dir}/**)")),
            (PERMS, "deny", format!("Write(/{dir}/**)")),
        ],
    )
}

fn overlay_bundle_paths(
    bundle: &Path,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let dir = bundle.to_string_lossy();
    let changed = add_entries(
        settings,
        [
            (FS, "allowRead", dir.to_string()),
            (PERMS, "additionalDirectories", dir.to_string()),
        ],
    )?;
    Ok(deny_writes(bundle, settings)? | changed)
}

fn overlay_sandbox_dirs(
    env: &LaunchEnv,
    teammate: &Teammate,
    settings: &mut serde_json::Map<String, Value>,
) -> Result<bool> {
    let paths = |key: &str| -> Vec<PathBuf> {
        let list = teammate
            .sandbox
            .as_ref()
            .and_then(|s| s.get("filesystem"))
            .and_then(|f| f.get(key))
            .and_then(Value::as_array);
        list.into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|p| env.expand_home(p))
            .collect()
    };
    let (reads, writes) = (paths("allowRead"), paths("allowWrite"));
    let mut changed = false;
    for dir in reads.iter().chain(&writes) {
        let dir = dir.to_string_lossy().into_owned();
        changed |= add_entries(settings, [(PERMS, "additionalDirectories", dir)])?;
    }
    for dir in reads.iter().filter(|d| !writes.contains(d)) {
        let rule = format!("Edit(/{}/**)", dir.to_string_lossy());
        changed |= add_entries(settings, [(PERMS, "deny", rule)])?;
    }
    Ok(changed)
}

const FS: &[&str] = &["sandbox", "filesystem"];
const PERMS: &[&str] = &["permissions"];

fn deny_writes(dir: &Path, settings: &mut serde_json::Map<String, Value>) -> Result<bool> {
    let closed = dir.to_string_lossy().into_owned();
    let changed = add_entries(settings, [(FS, "denyWrite", closed)])?;
    Ok(deny_file_tools(dir, settings)? | changed)
}

fn deny_file_tools(dir: &Path, settings: &mut serde_json::Map<String, Value>) -> Result<bool> {
    let dir = dir.to_string_lossy();
    let rule = |tool: &str| (PERMS, "deny", format!("{tool}(/{dir}/**)"));
    add_entries(settings, [rule("Edit"), rule("Write")])
}

fn add_entries<const N: usize>(
    settings: &mut serde_json::Map<String, Value>,
    entries: [(&[&str], &str, String); N],
) -> Result<bool> {
    let mut changed = false;
    for (parents, key, entry) in entries {
        let mut node = &mut *settings;
        for parent in parents {
            node = object_entry(node, parent)?;
        }
        let list = node
            .entry(key)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("{}.{key} must be a list", parents.join(".")))?;
        let entry = Value::String(entry);
        if !list.contains(&entry) {
            list.push(entry);
            changed = true;
        }
    }
    Ok(changed)
}

pub(crate) fn sandbox_problems(block: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut problems: Vec<String> = SANDBOX_FORCED
        .iter()
        .filter_map(|&(path, forced)| forced_value_problem(block, path, forced))
        .collect();
    let excluded = block.get("excludedCommands");
    if excluded.is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty())) {
        problems.push(
            "sandbox.excludedCommands runs commands outside the sandbox; leave it out".into(),
        );
    }
    let disabled = block.get("filesystem").and_then(|f| f.get("disabled"));
    if disabled.is_some_and(|v| v != &Value::Bool(false)) {
        problems.push("sandbox.filesystem.disabled turns the filesystem layer off".into());
    }
    problems
}

fn forced_value_problem(
    block: &serde_json::Map<String, Value>,
    path: &[&str],
    forced: bool,
) -> Option<String> {
    let mut node = Some(block);
    let (key, parents) = path.split_last().expect("a non-empty key path");
    for parent in parents {
        node = node.and_then(|n| n.get(*parent)).and_then(Value::as_object);
    }
    let value = node.and_then(|n| n.get(*key))?;
    (value != &Value::Bool(forced)).then(|| {
        format!(
            "sandbox.{} must be {forced} or left out (horch sets it)",
            path.join(".")
        )
    })
}

pub(crate) fn sandbox_host_problem(
    os: &str,
    path: Option<&std::ffi::OsStr>,
    sandbox_exec: bool,
) -> Option<String> {
    match os {
        "macos" if sandbox_exec => None,
        "macos" => Some(format!("{SANDBOX_EXEC} is missing")),
        "linux" => {
            let missing: Vec<&str> = ["bwrap", "socat"]
                .into_iter()
                .filter(|bin| crate::runtime::process::which(path, None, bin).is_none())
                .collect();
            (!missing.is_empty()).then(|| {
                format!(
                    "{} not on PATH; install bubblewrap and socat",
                    missing.join(" and ")
                )
            })
        }
        other => Some(format!("Claude Code has no sandbox on {other}")),
    }
}

#[cfg(test)]
pub(crate) fn sandbox_tools_path(dir: &Path, tools: bool) -> std::ffi::OsString {
    std::fs::create_dir_all(dir).unwrap();
    if tools {
        for bin in ["bwrap", "socat"] {
            let path = dir.join(bin);
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            crate::runtime::process::make_executable(&path).unwrap();
        }
    }
    std::env::join_paths([dir]).unwrap()
}

pub(crate) fn overlay_skill_switches(
    teammate: &Teammate,
    overlay: &mut serde_json::Map<String, serde_json::Value>,
    home: Option<&Path>,
) -> Result<()> {
    if !teammate.inherit_claudeai_skills {
        overlay
            .entry("syncClaudeAiSkills")
            .or_insert(serde_json::Value::Bool(false));
    }
    if !teammate.inherit_plugins {
        overlay
            .entry("syncClaudeAiPlugins")
            .or_insert(serde_json::Value::Bool(false));
    }
    overlay
        .entry("remoteControlAtStartup")
        .or_insert(serde_json::Value::Bool(teammate.remote_control));
    let overrides = object_entry(overlay, "skillOverrides")?;
    for name in &teammate.disabled_skills {
        overrides.insert(name.clone(), "off".into());
    }
    for name in AMBIENT_SKILL_CREATOR {
        overrides.insert(name.to_string(), "off".into());
    }
    super::claude_plugins::overlay_plugin_skills(teammate, overlay, home)?;
    disable_skill_plugins(teammate, overlay, home)
}

fn disable_skill_plugins(
    teammate: &Teammate,
    overlay: &mut serde_json::Map<String, Value>,
    home: Option<&Path>,
) -> Result<()> {
    let plugins = object_entry(overlay, "enabledPlugins")?;
    let installed = super::claude_plugins::installed_plugins_in(home);
    let skill_creator = super::claude_plugins::installed_keys(
        installed.as_ref(),
        "skill-creator",
        "skill-creator@claude-plugins-official",
    );
    let enabled = operator_enabled_plugins(home);
    let disabled = teammate
        .disabled_skills
        .iter()
        .filter_map(|name| name.split_once(':'))
        .flat_map(|(plugin, _)| plugin_keys(plugin, &enabled, installed.as_ref()));
    for key in skill_creator.into_iter().chain(disabled) {
        plugins.entry(key).or_insert(Value::Bool(false));
    }
    Ok(())
}

fn plugin_keys(plugin: &str, enabled: &[String], installed: Option<&Value>) -> Vec<String> {
    let registered = installed
        .and_then(|v| v.get("plugins"))
        .and_then(|p| p.as_object())
        .map(|p| p.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    let mut keys: Vec<String> = enabled
        .iter()
        .cloned()
        .chain(registered)
        .filter(|k| k.split('@').next() == Some(plugin))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

pub(crate) const AMBIENT_SKILL_CREATOR: [&str; 2] =
    ["skill-creator", "anthropic-skills:skill-creator"];

#[cfg(test)]
mod tests {
    use super::*;

    fn command_args(cmd: &Command) -> Vec<String> {
        cmd.get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn arc_30_claude_orchestrator_loads_the_horch_channel() {
        let mut env = LaunchEnv::for_test();
        env.horch_exe = "/opt/horch test".into();
        let teammate = Teammate {
            model: Some("sonnet".into()),
            worker_channel: true,
            mcp_servers: Some(Default::default()),
            ..Default::default()
        };
        let args = command_args(
            &claude_command(&env, &teammate, Session::Unmanaged, "the prompt", None).unwrap(),
        );
        let config_at = args.iter().position(|arg| arg == "--mcp-config").unwrap();
        let config: Value = serde_json::from_str(&args[config_at + 1]).unwrap();
        assert_eq!(config["mcpServers"]["horch"]["command"], "/opt/horch test");
        assert_eq!(
            config["mcpServers"]["horch"]["args"],
            json!(["channel", "serve", "--agent", "claude"])
        );
        assert!(args.iter().any(|arg| arg == "--strict-mcp-config"));
        let channel_at = args
            .iter()
            .position(|arg| arg == "--dangerously-load-development-channels")
            .unwrap();
        assert_eq!(args[channel_at + 1], "server:horch");
        let model_at = args.iter().position(|arg| arg == "--model").unwrap();
        assert!(channel_at < model_at, "{args:?}");
        assert_eq!(args.last().map(String::as_str), Some("the prompt"));
    }

    #[test]
    fn an_empty_prompt_is_left_off_the_command_line() {
        let teammate = Teammate {
            model: Some("opus".into()),
            ..Default::default()
        };
        let args = command_args(
            &claude_command(
                &LaunchEnv::for_test(),
                &teammate,
                Session::Resume("s-1"),
                "",
                None,
            )
            .unwrap(),
        );
        assert_eq!(&args[args.len() - 2..], ["--resume", "s-1"], "{args:?}");
    }

    #[test]
    fn arc_30_claude_channel_without_mcp_servers_is_not_strict() {
        let teammate = Teammate {
            model: Some("sonnet".into()),
            worker_channel: true,
            ..Default::default()
        };
        let args = command_args(
            &claude_command(
                &LaunchEnv::for_test(),
                &teammate,
                Session::Unmanaged,
                "p",
                None,
            )
            .unwrap(),
        );
        assert!(args.iter().any(|arg| arg == "--mcp-config"));
        assert!(!args.iter().any(|arg| arg == "--strict-mcp-config"));
    }

    #[test]
    fn arc_30_claude_without_worker_channel_adds_nothing() {
        let teammate = Teammate {
            model: Some("sonnet".into()),
            ..Default::default()
        };
        let args = command_args(
            &claude_command(
                &LaunchEnv::for_test(),
                &teammate,
                Session::Unmanaged,
                "p",
                None,
            )
            .unwrap(),
        );
        assert!(!args.iter().any(|arg| arg == "--mcp-config"));
        assert!(!args
            .iter()
            .any(|arg| arg == "--dangerously-load-development-channels"));
    }

    #[cfg(unix)]
    fn unblocked<T: Send + 'static>(fifo: &Path, read: impl FnOnce() -> T + Send + 'static) -> T {
        use std::os::unix::fs::OpenOptionsExt;
        use std::sync::mpsc::RecvTimeoutError;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(read());
        });
        let mut writer = std::fs::OpenOptions::new();
        writer.write(true).custom_flags(libc::O_NONBLOCK);
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(10)) {
                Ok(got) => return got,
                Err(RecvTimeoutError::Timeout) => drop(writer.open(fifo)),
                Err(RecvTimeoutError::Disconnected) => panic!("the read panicked"),
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn claude_project_settings_fifo_does_not_block() {
        let tmp = tempfile::tempdir().unwrap();
        let workdir = tmp.path().join("project");
        let fifo = workdir.join(".claude/settings.json");
        crate::test_support::mkfifo(&fifo);
        std::fs::write(workdir.join(".claude/settings.local.json"), "{}").unwrap();
        let texts = unblocked(&fifo, move || {
            read_claude_settings(None, None, None, Some(&workdir))
        });
        assert_eq!(texts.project, None);
        assert_eq!(texts.local.as_deref(), Some("{}"));
    }

    #[test]
    fn hdf_02_claude_operator_value_follows_the_chain_order() {
        let texts = ClaudeSettingsTexts {
            managed: Some(r#"{"a": "managed"}"#.into()),
            local: Some(r#"{"a": "local", "b": "local"}"#.into()),
            project: Some(r#"{"a": "project", "b": "project", "c": "project"}"#.into()),
            user: Some(r#"{"a": "user", "b": "user", "c": "user", "d": {"e": "user"}}"#.into()),
            user_path: "/u/settings.json".into(),
        };
        let value =
            |sources: Option<&[String]>, path: &str| claude_operator_value(&texts, sources, path);
        assert_eq!(value(None, "a").unwrap().0, json!("managed"));
        assert_eq!(value(None, "b").unwrap().0, json!("local"));
        assert_eq!(value(None, "c").unwrap().0, json!("project"));
        let (v, detail) = value(None, "d.e").unwrap();
        assert_eq!((v, detail.as_str()), (json!("user"), "/u/settings.json"));
        assert_eq!(value(None, "z"), None);

        let project = ["project".to_string()];
        assert_eq!(value(Some(&project), "a").unwrap().0, json!("managed"));
        assert_eq!(value(Some(&project), "b").unwrap().0, json!("project"));
        assert_eq!(value(Some(&project), "d.e"), None, "user is not named");
        assert_eq!(value(Some(&[]), "c"), None);
    }

    #[test]
    fn a_disabled_plugin_skill_switches_its_plugin_off() {
        let home = tempfile::tempdir().unwrap();
        let claude = home.path().join(".claude");
        std::fs::create_dir_all(claude.join("plugins")).unwrap();
        std::fs::write(
            claude.join("settings.json"),
            r#"{"enabledPlugins": {"herdr@m": true, "ddd@m": true}}"#,
        )
        .unwrap();
        std::fs::write(
            claude.join("plugins/installed_plugins.json"),
            r#"{"version": 2, "plugins": {"herdr@fork": [{"installPath": "/x"}]}}"#,
        )
        .unwrap();
        let teammate = Teammate {
            disabled_skills: vec![
                "herdr-worker".into(),
                "herdr:herdr-worker".into(),
                "herdr:herdr-orchestrator".into(),
                "missing:skill".into(),
            ],
            ..Teammate::default()
        };
        let mut overlay = serde_json::Map::new();
        overlay_skill_switches(&teammate, &mut overlay, Some(home.path())).unwrap();
        assert_eq!(
            overlay["enabledPlugins"],
            json!({
                "herdr@fork": false,
                "herdr@m": false,
                "skill-creator@claude-plugins-official": false
            })
        );
        assert_eq!(overlay["skillOverrides"]["herdr-worker"], "off");
    }

    #[test]
    fn plugin_skills_wins_over_a_disabled_plugin_skill() {
        let mut overlay = serde_json::Map::new();
        overlay.insert(
            "enabledPlugins".into(),
            json!({"herdr@m": false, "herdr@inline": true}),
        );
        let plugins = overlay["enabledPlugins"].as_object_mut().unwrap();
        for key in plugin_keys("herdr", &["herdr@m".into()], None) {
            plugins.entry(key).or_insert(json!(false));
        }
        assert_eq!(
            overlay["enabledPlugins"],
            json!({"herdr@m": false, "herdr@inline": true})
        );
        assert!(plugin_keys("herdr", &["herdrx@m".into()], None).is_empty());
    }

    fn sandboxed(block: Value) -> Teammate {
        Teammate {
            name: "boxed".into(),
            model: Some("sonnet".into()),
            sandbox: Some(block.as_object().unwrap().clone()),
            ..Teammate::default()
        }
    }

    fn host_can_sandbox(env: &LaunchEnv) -> bool {
        sandbox_host_problem(
            std::env::consts::OS,
            env.path.as_deref(),
            Path::new(SANDBOX_EXEC).exists(),
        )
        .is_none()
    }

    const CLOSED_DIRS: [&str; 13] = [
        "/state/horch/skill-bundles",
        "/state/horch/pi",
        "/state/horch/prime",
        "/state/horch/claude",
        "/state/horch/codex",
        "/state/horch/broker-hooks",
        "/state/horch/browser-bin",
        "/state/horch/channels",
        "/state/horch/report",
        "/state/horch/mail",
        "/state/horch/messages",
        "/state/horch/telemetry",
        "/home/op/.horch",
    ];

    fn sandbox_envs(tmp: &Path) -> [LaunchEnv; 2] {
        [true, false].map(|tools| LaunchEnv {
            path: Some(sandbox_tools_path(&tmp.join(tools.to_string()), tools)),
            state_root: Some(PathBuf::from("/state/horch")),
            ledger_dir: Some(PathBuf::from("/home/op/.horch")),
            ..LaunchEnv::for_test()
        })
    }

    fn settings_arg(cmd: &Command) -> Value {
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let i = args.iter().position(|a| a == "--settings").unwrap();
        serde_json::from_str(&args[i + 1]).unwrap()
    }

    #[test]
    fn a_sandboxed_launch_writes_the_sandbox_block_or_refuses() {
        let t = sandboxed(json!({
            "network": {"allowedDomains": ["api.appstoreconnect.apple.com"]},
            "filesystem": {"allowRead": ["~/.config/horch/asc"]}
        }));
        let tmp = tempfile::tempdir().unwrap();
        for env in sandbox_envs(tmp.path()) {
            let built =
                super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None);
            if !host_can_sandbox(&env) {
                let err = built.unwrap_err().to_string();
                assert!(
                    err.contains("refusing to launch without a sandbox"),
                    "{err}"
                );
                continue;
            }
            let settings = settings_arg(&built.unwrap());
            assert_eq!(
                settings["sandbox"],
                json!({
                    "enabled": true,
                    "failIfUnavailable": true,
                    "allowUnsandboxedCommands": false,
                    "network": {
                        "allowedDomains": ["api.appstoreconnect.apple.com"],
                        "strictAllowlist": true,
                        "allowUnixSockets": []
                    },
                    "filesystem": {
                        "allowRead": ["~/.config/horch/asc", "/state/horch", "/home/op/.horch"],
                        "denyWrite": CLOSED_DIRS
                    }
                })
            );
            assert_eq!(
                settings["permissions"]["blockReadsOutsideWorkingDirectories"],
                true
            );
        }
    }

    #[test]
    fn a_report_launch_opens_only_the_report_socket() {
        let mut t = sandboxed(json!({
            "filesystem": {"allowRead": ["/side"], "allowWrite": ["/side"]}
        }));
        t.horch_access = HorchAccess::Report;
        let mut via_skills = t.clone();
        via_skills.settings = Some(skills_settings(&t, None).unwrap().to_string());
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let env = LaunchEnv {
            report_socket: Some(PathBuf::from("/state/horch/report/r1.sock")),
            ..env
        };
        for t in [&t, &via_skills] {
            let built = super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None)
                .unwrap();
            let settings = settings_arg(&built);
            let s = &settings["sandbox"];
            assert_eq!(s["filesystem"]["allowRead"], json!(["/side"]));
            assert_eq!(s["filesystem"]["allowWrite"], json!(["/side"]));
            assert_eq!(
                s["network"]["allowUnixSockets"],
                json!(["/state/horch/report/r1.sock"])
            );
            let text = settings.to_string();
            for path in ["/home/op/.horch", "herdr.sock", "\"/state/horch\""] {
                assert!(!text.contains(path), "{path}: {text}");
            }
            let socket = built
                .get_envs()
                .find(|(k, _)| *k == "HORCH_REPORT_SOCKET")
                .and_then(|(_, v)| v);
            assert_eq!(
                socket,
                Some(std::ffi::OsStr::new("/state/horch/report/r1.sock"))
            );
        }
    }

    fn listed(list: &Value, entry: &str) -> bool {
        list.as_array()
            .is_some_and(|items| items.contains(&json!(entry)))
    }

    #[test]
    fn an_hc_sandboxed_worker_in_a_repository_writes_no_git_path_and_reaches_no_host_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let [base, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&base) {
            return;
        }
        let root = tmp.path().canonicalize().unwrap();
        let repo = root.join("repo");
        let status = Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap();
        assert!(status.success());
        let home = root.join("home");
        let map = crate::runtime::MapEnv::new(&repo)
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_BACKEND", "hc")
            .with("HORCH_STATE_DIR", "/state/horch");
        let ctx = crate::runtime::RuntimeContext::from_env(&map).unwrap();
        let env = LaunchEnv {
            path: base.path.clone(),
            ..LaunchEnv::from_context(&ctx)
        };

        let built = super::super::launch::command_in(
            &env,
            &sandboxed(json!({})),
            Session::Fresh("id"),
            "go",
            None,
        )
        .unwrap();
        let settings = settings_arg(&built);
        let fs = &settings["sandbox"]["filesystem"];

        for dir in [".git", ".worktrees"] {
            let dir = repo.join(dir).to_string_lossy().into_owned();
            assert!(listed(&fs["denyWrite"], &dir), "{settings}");
        }
        assert_eq!(fs["allowWrite"], Value::Null, "{settings}");
        let sockets = &settings["sandbox"]["network"]["allowUnixSockets"];
        assert_eq!(sockets, &json!([]), "{settings}");
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=test", "-c", "user.email=t@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    }

    fn repo_with_linked_worktree(root: &Path) -> (PathBuf, PathBuf) {
        let (repo, linked) = (root.join("repo"), root.join("linked"));
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
        git(
            &repo,
            &["worktree", "add", "-q", "-b", "w", linked.to_str().unwrap()],
        );
        (repo, linked)
    }

    fn assert_closed_below(top: &Path, workdir: &Path, expected: &[PathBuf]) {
        let [env, _] = sandbox_envs(top);
        if !host_can_sandbox(&env) {
            return;
        }
        let settings = broker_settings(&env, &sandboxed(json!({})), workdir, None);
        let mut closed = sorted(&settings["sandbox"]["filesystem"]["denyWrite"]);
        closed.retain(|path| Path::new(path).starts_with(top));
        let expected: Vec<String> = expected.iter().map(|p| p.display().to_string()).collect();
        assert_eq!(closed, expected);
        assert_eq!(settings["sandbox"]["filesystem"]["allowWrite"], Value::Null);
    }

    #[test]
    fn a_sandboxed_launch_in_a_submodule_closes_its_own_git_folder_and_worktrees() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let (source, _) = repo_with_linked_worktree(&top);
        let outer = top.join("outer");
        std::fs::create_dir(&outer).unwrap();
        git(&outer, &["init", "-q"]);
        let from = source.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        git(
            &outer,
            &["-c", allow, "submodule", "add", "-q", from, "app"],
        );
        let expected = [".git/modules/app", "app/.worktrees"].map(|path| outer.join(path));
        assert_closed_below(&top, &outer.join("app"), &expected);
    }

    #[test]
    fn a_sandboxed_launch_with_a_separate_git_dir_closes_that_folder_and_worktrees() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        repo_with_linked_worktree(&top);
        let store = format!("--separate-git-dir={}", top.join("store.git").display());
        git(&top, &["clone", "-q", &store, "repo", "checkout"]);
        let expected = ["checkout/.worktrees", "store.git"].map(|path| top.join(path));
        assert_closed_below(&top, &top.join("checkout"), &expected);
    }

    fn bare_with_worktree(top: &Path, worktree: &Path) -> PathBuf {
        repo_with_linked_worktree(top);
        git(top, &["clone", "-q", "--bare", "repo", "bare.git"]);
        let bare = top.join("bare.git");
        let place = worktree.to_str().unwrap();
        git(&bare, &["worktree", "add", "-q", "--detach", place]);
        bare
    }

    #[test]
    fn a_sandboxed_launch_in_a_worktree_of_a_bare_repository_closes_the_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let beside = top.join("beside");
        let bare = bare_with_worktree(&top, &beside);
        assert_closed_below(&top, &beside, &[bare]);
    }

    #[test]
    fn a_worktree_inside_a_bare_repository_stays_open_and_the_git_entries_are_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let inside = top.join("bare.git/work");
        let bare = bare_with_worktree(&top, &inside);
        let entries = [
            "HEAD",
            "config",
            "config.worktree",
            "hooks",
            "info",
            "logs",
            "modules",
            "objects",
            "packed-refs",
            "refs",
            "worktrees",
        ];
        assert_closed_below(&top, &inside, &entries.map(|name| bare.join(name)));
    }

    #[test]
    fn a_sandboxed_launch_stops_when_git_cannot_name_the_folder_of_the_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let [env, _] = sandbox_envs(&top);
        if !host_can_sandbox(&env) {
            return;
        }
        let below = top.join("project/src");
        std::fs::create_dir_all(&below).unwrap();
        std::fs::write(top.join("project/.git"), "gitdir: /no/such/folder\n").unwrap();
        let env = LaunchEnv {
            workdir: Some(below),
            ..env
        };
        let t = sandboxed(json!({}));
        let made = super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None);
        let why = format!("{:#}", made.err().unwrap());
        assert!(why.contains("git does not name the git folder"), "{why}");
    }

    const BROKER_ROOT: &str = "/state/horch-broker";

    const BROKER: &str = "/state/horch-broker/r1.sock";

    fn broker_settings(
        env: &LaunchEnv,
        t: &Teammate,
        workdir: &Path,
        broker: Option<&str>,
    ) -> Value {
        let env = LaunchEnv {
            workdir: Some(workdir.to_path_buf()),
            broker_socket: broker.map(PathBuf::from),
            ..env.clone()
        };
        let built =
            super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None).unwrap();
        settings_arg(&built)
    }

    fn sorted(list: &Value) -> Vec<String> {
        let mut items: Vec<String> = list
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| item.as_str().unwrap().to_string())
            .collect();
        items.sort();
        items
    }

    fn assert_list(plain: &Value, with: &Value, removed: &[&str], added: &[&str]) {
        let mut expected = sorted(plain);
        for path in removed {
            assert!(expected.iter().any(|item| item == path), "{path}: {plain}");
        }
        expected.retain(|item| !removed.contains(&item.as_str()));
        expected.extend(added.iter().map(|path| path.to_string()));
        expected.sort();
        assert_eq!(sorted(with), expected);
    }

    fn assert_broker_settings(plain: &Value, with: &Value, repo: &Path) {
        let common = repo.join(".git").to_string_lossy().into_owned();
        let worktrees = repo.join(".worktrees").to_string_lossy().into_owned();
        let root = broker::worktree_root(Path::new(BROKER)).unwrap();
        let own = root.to_str().unwrap();
        let shared = [common.as_str(), worktrees.as_str()];
        let network = |v: &Value| v["sandbox"]["network"]["allowUnixSockets"].clone();
        let files = |v: &Value, key: &str| v["sandbox"]["filesystem"][key].clone();
        let perms = |v: &Value, key: &str| v["permissions"][key].clone();

        assert_list(&network(plain), &network(with), &[], &[BROKER]);
        assert_eq!(files(plain, "allowWrite"), Value::Null);
        assert_eq!(files(with, "allowWrite"), json!([own]));
        let (before, after) = (files(plain, "denyWrite"), files(with, "denyWrite"));
        assert_list(&json!(CLOSED_DIRS), &before, &[], &shared);
        assert_list(&before, &after, &[], &[BROKER_ROOT]);
        let key = "additionalDirectories";
        let (before, after) = (perms(plain, key), perms(with, key));
        assert_list(&before, &after, &[], &[own]);

        let (before, after) = (perms(plain, "deny"), perms(with, "deny"));
        let rules = ["Edit", "Write"].map(|tool| format!("{tool}(/{BROKER_ROOT}/**)"));
        let rules = rules.into_iter();
        let others = outside_root::other_keys(&[root.file_name().unwrap().to_str().unwrap()]);
        let others = others
            .iter()
            .map(|key| format!("Edit(//state/horch-worktrees/{key}/**)"));
        let rules: Vec<String> = rules.chain(others).collect();
        let rules: Vec<&str> = rules.iter().map(String::as_str).collect();
        assert_eq!(rules.len(), 10);
        assert_list(&before, &after, &[], &rules);
    }

    #[test]
    fn a_launch_with_a_broker_and_no_worktree_root_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let env = LaunchEnv {
            broker_socket: Some(PathBuf::from("/state/horch/r1.sock")),
            ..env
        };
        let t = sandboxed(json!({}));
        let error = super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None)
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("no worktree root"),
            "{error:#}"
        );
    }

    #[test]
    fn a_broker_opens_only_its_socket_and_the_worktree_root_of_the_pane() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let root = tmp.path().canonicalize().unwrap();
        let (repo, linked) = repo_with_linked_worktree(&root);
        let t = sandboxed(json!({}));
        let mut via_skills = t.clone();
        via_skills.settings = Some(skills_settings(&t, None).unwrap().to_string());
        for t in [&t, &via_skills] {
            for workdir in [&repo, &linked] {
                let plain = broker_settings(&env, t, workdir, None);
                let with = broker_settings(&env, t, workdir, Some(BROKER));
                assert_broker_settings(&plain, &with, &repo);
            }
        }
    }

    #[test]
    fn a_broker_pane_of_a_group_member_opens_the_root_of_that_group_and_no_other() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let own = broker::worktree_root(Path::new(BROKER)).unwrap();
        let group = outside_root::of_group(Path::new("/state/horch"), "run", "pair").unwrap();
        let mut env = env;
        env.group_worktrees = Some(group.clone());
        let t = sandboxed(json!({}));

        let settings = broker_settings(&env, &t, tmp.path(), Some(BROKER));

        let listed = |section: &Value, root: &Path| {
            let root = json!(root.to_string_lossy());
            section.as_array().unwrap().contains(&root)
        };
        for root in [&own, &group] {
            assert!(listed(
                &settings["sandbox"]["filesystem"]["allowWrite"],
                root
            ));
            assert!(listed(
                &settings["permissions"]["additionalDirectories"],
                root
            ));
        }
        let keys = [&own, &group].map(|root| root.file_name().unwrap().to_str().unwrap());
        let mut expected: Vec<String> = outside_root::other_keys(&keys)
            .iter()
            .map(|key| format!("Edit(//state/horch-worktrees/{key}/**)"))
            .collect();
        expected.sort();
        let mut rules = sorted(&settings["permissions"]["deny"]);
        rules.retain(|rule| rule.contains("horch-worktrees"));
        assert_eq!(rules, expected);
    }

    #[test]
    fn a_report_launch_never_opens_a_broker_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let mut t = sandboxed(json!({}));
        t.horch_access = HorchAccess::Report;
        let with = broker_settings(&env, &t, tmp.path(), Some(BROKER));
        assert_eq!(with, broker_settings(&env, &t, tmp.path(), None));
    }

    #[test]
    fn fu_a18_only_a_full_sandboxed_launch_may_write_its_handoff_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let [base, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&base) {
            return;
        }
        let handoffs = tmp.path().join("state/handoffs/w1");
        let env = LaunchEnv {
            handoff_dir: Some(handoffs.clone()),
            ..base
        };
        let dir = handoffs.to_string_lossy().into_owned();
        let mut report = sandboxed(json!({}));
        report.horch_access = HorchAccess::Report;
        let launch = |t: &Teammate| {
            settings_arg(
                &super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None)
                    .unwrap(),
            )
        };

        let full = launch(&sandboxed(json!({})));
        let reported = launch(&report);

        assert!(handoffs.is_dir());
        assert!(
            listed(&full["permissions"]["additionalDirectories"], &dir),
            "{full}"
        );
        assert!(
            listed(&full["sandbox"]["filesystem"]["allowWrite"], &dir),
            "{full}"
        );
        assert!(!reported.to_string().contains(&dir), "{reported}");
    }

    #[test]
    fn a_full_sandboxed_launch_lets_the_read_tool_open_spooled_messages() {
        let tmp = tempfile::tempdir().unwrap();
        let [base, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&base) {
            return;
        }
        let state = tmp.path().join("state");
        let messages = state.join("messages");
        std::fs::create_dir_all(&messages).unwrap();
        let env = LaunchEnv {
            state_root: Some(state),
            ..base
        };
        let dir = messages.to_string_lossy().into_owned();
        let mut report = sandboxed(json!({}));
        report.horch_access = HorchAccess::Report;

        let full = settings_arg(
            &super::super::launch::command_in(
                &env,
                &sandboxed(json!({})),
                Session::Fresh("id"),
                "go",
                None,
            )
            .unwrap(),
        );
        let reported = settings_arg(
            &super::super::launch::command_in(&env, &report, Session::Fresh("id"), "go", None)
                .unwrap(),
        );

        let perms = &full["permissions"];
        assert!(listed(&perms["additionalDirectories"], &dir), "{full}");
        assert!(
            listed(&perms["deny"], &format!("Edit(/{dir}/**)")),
            "{full}"
        );
        assert!(
            listed(&perms["deny"], &format!("Write(/{dir}/**)")),
            "{full}"
        );
        assert!(
            listed(&full["sandbox"]["filesystem"]["denyWrite"], &dir),
            "{full}"
        );
        assert!(!reported.to_string().contains(&dir), "{reported}");
    }

    #[test]
    fn a_sandboxed_launch_reads_but_does_not_write_its_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let bundle = "/state/horch/skill-bundles/r1";
        let env = LaunchEnv {
            report_socket: Some(PathBuf::from("/state/horch/report/r1.sock")),
            skill_bundle: Some(PathBuf::from(bundle)),
            ..env
        };
        for access in [HorchAccess::Full, HorchAccess::Report] {
            let mut t = sandboxed(json!({"filesystem": {"allowRead": ["/side"]}}));
            t.horch_access = access;
            let mut via_skills = t.clone();
            via_skills.settings = Some(skills_settings(&t, None).unwrap().to_string());
            for t in [&t, &via_skills] {
                let built =
                    super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None)
                        .unwrap();
                let settings = settings_arg(&built);
                let fs = &settings["sandbox"]["filesystem"];
                let reads = fs["allowRead"].as_array().unwrap();
                assert_eq!(reads.first(), Some(&json!("/side")), "{access:?}");
                assert_eq!(reads.last(), Some(&json!(bundle)), "{access:?}");
                let denied = fs["denyWrite"].as_array().unwrap();
                assert_eq!(denied.last(), Some(&json!(bundle)), "{access:?}");
                assert!(!listed(&fs["allowWrite"], bundle), "{access:?}");
                let perms = &settings["permissions"];
                assert_eq!(perms["blockReadsOutsideWorkingDirectories"], true);
                assert_eq!(perms["additionalDirectories"], json!(["/side", bundle]));
                let rules = perms["deny"].as_array().unwrap();
                assert_eq!(
                    rules[rules.len() - 2..],
                    [
                        json!(format!("Edit(/{bundle}/**)")),
                        json!(format!("Write(/{bundle}/**)"))
                    ],
                    "{access:?}"
                );
            }
        }
    }

    #[test]
    fn a_sandboxed_launch_opens_its_own_paths_as_working_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let env = LaunchEnv {
            home: Some(PathBuf::from("/home/op")),
            report_socket: Some(PathBuf::from("/state/horch/report/r1.sock")),
            ..env
        };
        for access in [HorchAccess::Full, HorchAccess::Report] {
            let mut t = sandboxed(json!({"filesystem": {
                "allowRead": ["~/ro", "/both"],
                "allowWrite": ["/both", "~/w"]
            }}));
            t.horch_access = access;
            let mut via_skills = t.clone();
            via_skills.settings = Some(skills_settings(&t, None).unwrap().to_string());
            for t in [&t, &via_skills] {
                let built =
                    super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None)
                        .unwrap();
                let perms = &settings_arg(&built)["permissions"];
                assert_eq!(
                    perms["additionalDirectories"],
                    json!(["/home/op/ro", "/both", "/home/op/w"]),
                    "{access:?}"
                );
                let rules = perms["deny"].as_array().unwrap();
                assert!(
                    rules.contains(&json!("Edit(//home/op/ro/**)")),
                    "{access:?}"
                );
                for open in ["//both/**", "//home/op/w/**"] {
                    assert!(
                        !rules.contains(&json!(format!("Edit({open})"))),
                        "{access:?}: {open}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_sandboxed_launch_closes_a_git_folder_that_git_cannot_read() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let env = LaunchEnv {
            workdir: Some(tmp.path().to_path_buf()),
            ..env
        };
        let built = super::super::launch::command_in(
            &env,
            &sandboxed(json!({})),
            Session::Fresh("id"),
            "go",
            None,
        )
        .unwrap();
        let closed = settings_arg(&built)["sandbox"]["filesystem"]["denyWrite"].clone();
        for dir in [".git", ".worktrees"] {
            let dir = tmp.path().join(dir).to_string_lossy().into_owned();
            assert!(listed(&closed, &dir), "{dir}: {closed}");
        }
    }

    #[test]
    fn a_full_sandboxed_launch_writes_no_skills_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let bundles = "/state/horch/skill-bundles";
        let own = format!("{bundles}/r1");
        for skill_bundle in [None, Some(PathBuf::from(&own))] {
            let env = LaunchEnv {
                report_socket: Some(PathBuf::from("/state/horch/report/r1.sock")),
                skill_bundle: skill_bundle.clone(),
                ..env.clone()
            };
            let t = sandboxed(json!({}));
            let mut via_skills = t.clone();
            via_skills.settings = Some(skills_settings(&t, None).unwrap().to_string());
            for t in [&t, &via_skills] {
                let built =
                    super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None)
                        .unwrap();
                let settings = settings_arg(&built);
                let fs = &settings["sandbox"]["filesystem"];
                assert_eq!(fs["allowWrite"], Value::Null);
                let denied = fs["denyWrite"].as_array().unwrap();
                assert_eq!(denied.first(), Some(&json!(bundles)), "{skill_bundle:?}");
                let rules = &settings["permissions"]["deny"].as_array().unwrap()[..2];
                assert_eq!(
                    rules,
                    [
                        json!(format!("Edit(/{bundles}/**)")),
                        json!(format!("Write(/{bundles}/**)"))
                    ],
                    "{skill_bundle:?}"
                );
            }
            let mut report = sandboxed(json!({}));
            report.horch_access = HorchAccess::Report;
            let built =
                super::super::launch::command_in(&env, &report, Session::Fresh("id"), "go", None)
                    .unwrap();
            let text = settings_arg(&built).to_string();
            assert!(!text.contains(&format!("{bundles}\"")), "{text}");
            assert!(!text.contains(&format!("{bundles}/**")), "{text}");
        }
    }

    fn prepare_in(tmp: &Path, teammate: &Teammate) -> Result<Prepared> {
        let env = crate::runtime::MapEnv::new(tmp)
            .with("HOME", &tmp.join("home").to_string_lossy())
            .with("HORCH_STATE_DIR", &tmp.join("state").to_string_lossy());
        let request = PrepareRequest {
            role: "boxed-1",
            exec_rules: &[],
            skills: None,
            compact_window: None,
            teammate,
            model: "sonnet",
            workdir: tmp,
            shell_env: &[],
            hook_spec: None,
        };
        Claude.prepare(&RuntimeContext::from_env(&env).unwrap(), &request)
    }

    #[test]
    fn the_closed_state_folders_exist_before_a_full_sandboxed_pane_starts() {
        let tmp = tempfile::tempdir().unwrap();
        let names = CLOSED_DIRS
            .iter()
            .filter_map(|dir| dir.strip_prefix("/state/horch/"));
        let folders: Vec<PathBuf> = names.map(|n| tmp.path().join("state").join(n)).collect();
        assert_eq!(folders.len(), 12);
        let full = sandboxed(json!({}));
        let mut report = full.clone();
        report.horch_access = HorchAccess::Report;

        prepare_in(tmp.path(), &report).unwrap();
        assert!(folders.iter().all(|dir| !dir.exists()), "a report pane");
        prepare_in(tmp.path(), &full).unwrap();
        assert!(folders.iter().all(|dir| dir.is_dir()), "missing before");
        std::fs::write(folders[0].join("kept"), "kept").unwrap();
        prepare_in(tmp.path(), &full).unwrap();
        assert!(folders[0].join("kept").is_file(), "there before");
    }

    #[cfg(unix)]
    #[test]
    fn a_state_folder_that_is_a_link_starts_no_sandboxed_pane() {
        let tmp = tempfile::tempdir().unwrap();
        let (state, elsewhere) = (tmp.path().join("state"), tmp.path().join("elsewhere"));
        std::fs::create_dir_all(&state).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let link = state.join("broker-hooks");
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();

        let refused = prepare_in(tmp.path(), &sandboxed(json!({})));

        let text = format!("{:#}", refused.err().expect("the launch is refused"));
        assert!(text.contains(&link.display().to_string()), "{text}");
        assert!(text.contains("is a link"), "{text}");
    }

    #[test]
    fn the_file_tools_of_a_full_sandboxed_launch_write_no_mail_and_no_record_of_its_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let state = tmp.path().join("state");
        let env = LaunchEnv {
            state_root: Some(state.clone()),
            handoff_dir: Some(state.join("handoffs/w1")),
            ..env
        };

        let settings = broker_settings(&env, &sandboxed(json!({})), tmp.path(), Some(BROKER));

        for name in ["mail", "herdr-orchestration-w1"] {
            let dir = state.join(name);
            for tool in ["Edit", "Write"] {
                let rule = format!("{tool}(/{}/**)", dir.display());
                assert!(
                    listed(&settings["permissions"]["deny"], &rule),
                    "{settings}"
                );
            }
        }
    }

    #[test]
    fn a_full_sandboxed_launch_writes_no_closed_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let t = sandboxed(json!({}));
        let built =
            super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None).unwrap();
        let settings = settings_arg(&built);
        let has = |list: &Value, entry: &str| list.as_array().unwrap().contains(&json!(entry));
        for dir in CLOSED_DIRS {
            let denied = &settings["sandbox"]["filesystem"]["denyWrite"];
            assert!(has(denied, dir), "{dir}: {denied}");
            for tool in ["Edit", "Write"] {
                let rules = &settings["permissions"]["deny"];
                assert!(has(rules, &format!("{tool}(/{dir}/**)")), "{dir}: {rules}");
            }
        }
    }

    #[test]
    fn a_full_sandboxed_launch_reads_but_does_not_write_its_roster() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let home = tmp.path().join("home");
        let user = home.join(".config/horch/teammates");
        let roster = tmp.path().join("roster");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&roster).unwrap();
        let env = LaunchEnv {
            home: Some(home),
            roster_dir: Some(roster.clone()),
            ..env
        };
        let t = sandboxed(json!({}));
        let mut via_skills = t.clone();
        via_skills.settings = Some(skills_settings(&t, None).unwrap().to_string());
        for t in [&t, &via_skills] {
            let built = super::super::launch::command_in(&env, t, Session::Fresh("id"), "go", None)
                .unwrap();
            let settings = settings_arg(&built);
            let fs = &settings["sandbox"]["filesystem"];
            let perms = &settings["permissions"];
            let has = |list: &Value, entry: &str| list.as_array().unwrap().contains(&json!(entry));
            for dir in [&user, &roster] {
                let dir = dir.to_string_lossy();
                assert!(has(&fs["allowRead"], &dir), "{settings}");
                assert!(has(&fs["denyWrite"], &dir), "{settings}");
                assert!(!listed(&fs["allowWrite"], &dir), "{settings}");
                assert!(has(&perms["additionalDirectories"], &dir), "{settings}");
                assert!(
                    has(&perms["deny"], &format!("Edit(/{dir}/**)")),
                    "{settings}"
                );
                assert!(
                    !has(&perms["deny"], &format!("Write(/{dir}/**)")),
                    "{settings}"
                );
            }
        }
    }

    #[test]
    fn only_a_full_launch_with_a_roster_opens_one() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let home = tmp.path().join("home");
        let user = home.join(".config/horch/teammates");
        let roster = tmp.path().join("roster");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&roster).unwrap();
        let mut report = sandboxed(json!({}));
        report.horch_access = HorchAccess::Report;
        let with_roster = LaunchEnv {
            home: Some(home),
            roster_dir: Some(roster),
            report_socket: Some(PathBuf::from("/state/horch/report/r1.sock")),
            ..env.clone()
        };
        let no_roster = LaunchEnv {
            home: Some(tmp.path().join("empty-home")),
            ..env
        };
        for (env, t) in [(&with_roster, &report), (&no_roster, &sandboxed(json!({})))] {
            let built =
                super::super::launch::command_in(env, t, Session::Fresh("id"), "go", None).unwrap();
            let settings = settings_arg(&built);
            let text = settings.to_string();
            assert!(!text.contains("teammates"), "{text}");
            assert!(!text.contains("roster"), "{text}");
            assert!(settings["permissions"]
                .get("additionalDirectories")
                .is_none());
        }
    }

    #[test]
    fn only_a_sandboxed_bundle_launch_opens_the_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let built = super::super::launch::command_in(
            &env,
            &sandboxed(json!({})),
            Session::Fresh("id"),
            "go",
            None,
        )
        .unwrap();
        let settings = settings_arg(&built);
        assert_eq!(
            settings["sandbox"]["filesystem"]["denyWrite"],
            json!(CLOSED_DIRS)
        );
        assert!(settings["permissions"]
            .get("additionalDirectories")
            .is_none());
        assert_eq!(
            settings["permissions"]["deny"].as_array().unwrap().len(),
            2 * CLOSED_DIRS.len()
        );

        let plain = Teammate {
            name: "plain".into(),
            model: Some("sonnet".into()),
            ..Teammate::default()
        };
        let env = LaunchEnv {
            skill_bundle: Some(PathBuf::from("/state/horch/skill-bundles/r1")),
            ..env
        };
        let argv: Vec<String> =
            super::super::launch::command_in(&env, &plain, Session::Fresh("id"), "go", None)
                .unwrap()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
        assert!(
            !argv.iter().any(|a| a.contains("skill-bundles")),
            "{argv:?}"
        );
    }

    #[test]
    fn a_report_launch_without_a_socket_opens_nothing() {
        let mut t = sandboxed(json!({}));
        t.horch_access = HorchAccess::Report;
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let built =
            super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None).unwrap();
        let settings = settings_arg(&built);
        assert_eq!(
            settings["sandbox"]["network"]["allowUnixSockets"],
            json!([])
        );
        assert!(!settings.to_string().contains("/state/horch"), "{settings}");
        assert!(!built.get_envs().any(|(k, _)| k == "HORCH_REPORT_SOCKET"));

        t.horch_access = HorchAccess::Full;
        let env = LaunchEnv {
            report_socket: Some(PathBuf::from("/state/horch/report/r1.sock")),
            ..env
        };
        let built =
            super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None).unwrap();
        assert!(!settings_arg(&built).to_string().contains("report/r1.sock"));
        assert!(!built.get_envs().any(|(k, _)| k == "HORCH_REPORT_SOCKET"));
    }

    #[test]
    fn a_launch_without_a_sandbox_is_unchanged_by_the_horch_paths() {
        let t = Teammate {
            name: "plain".into(),
            model: Some("sonnet".into()),
            ..Teammate::default()
        };
        let tmp = tempfile::tempdir().unwrap();
        let [with_roots, _] = sandbox_envs(tmp.path());
        let without_roots = LaunchEnv {
            state_root: None,
            ledger_dir: None,
            ..with_roots.clone()
        };
        let argv = |env: &LaunchEnv| -> Vec<String> {
            super::super::launch::command_in(env, &t, Session::Fresh("id"), "go", None)
                .unwrap()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        let got = argv(&with_roots);
        assert_eq!(got, argv(&without_roots));
        assert!(!got.iter().any(|a| a.contains("/state/horch")), "{got:?}");
    }

    #[test]
    fn a_sandboxed_skills_launch_gets_the_horch_paths() {
        let mut t = sandboxed(json!({
            "filesystem": {"allowWrite": ["/side"]}
        }));
        t.settings = Some(skills_settings(&t, None).unwrap().to_string());
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return;
        }
        let built =
            super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None).unwrap();
        let settings = settings_arg(&built);
        let fs = &settings["sandbox"]["filesystem"];
        assert_eq!(fs["allowRead"], json!(["/state/horch", "/home/op/.horch"]));
        assert_eq!(fs["allowWrite"], json!(["/side"]));
        assert_eq!(fs["denyWrite"], json!(CLOSED_DIRS));
        assert_eq!(
            settings["sandbox"]["network"]["allowUnixSockets"],
            json!([])
        );
        assert_eq!(settings["sandbox"]["network"]["strictAllowlist"], true);
        assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
        assert_eq!(
            settings["permissions"]["blockReadsOutsideWorkingDirectories"],
            true
        );
    }

    fn sandboxed_launch_settings(skills: bool, inline: bool) -> Option<Value> {
        let mut t = sandboxed(json!({
            "network": {"allowedDomains": ["example.com"]}
        }));
        if inline {
            t.settings = Some(json!({"model": "sonnet"}).to_string());
        }
        if skills {
            t.settings = Some(skills_settings(&t, None).unwrap().to_string());
        }
        let tmp = tempfile::tempdir().unwrap();
        let [env, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&env) {
            return None;
        }
        let built =
            super::super::launch::command_in(&env, &t, Session::Fresh("id"), "go", None).unwrap();
        let settings = settings_arg(&built);
        assert_eq!(settings["sandbox"]["enabled"], true, "{settings}");
        assert_eq!(settings["sandbox"]["failIfUnavailable"], true, "{settings}");
        assert_eq!(
            settings["sandbox"]["allowUnsandboxedCommands"], false,
            "{settings}"
        );
        assert_eq!(
            settings["sandbox"]["network"]["strictAllowlist"], true,
            "{settings}"
        );
        assert_eq!(
            settings["sandbox"]["network"]["allowedDomains"],
            json!(["example.com"]),
            "{settings}"
        );
        assert_eq!(
            settings["sandbox"]["filesystem"]["denyWrite"],
            json!(CLOSED_DIRS),
            "{settings}"
        );
        assert_eq!(
            settings["sandbox"]["network"]["allowUnixSockets"],
            json!([]),
            "{settings}"
        );
        assert_eq!(
            settings["permissions"]["blockReadsOutsideWorkingDirectories"], true,
            "{settings}"
        );
        Some(settings)
    }

    #[test]
    fn a_sandboxed_launch_with_inline_settings_and_no_skills_keeps_the_sandbox() {
        if let Some(settings) = sandboxed_launch_settings(false, true) {
            assert_eq!(settings["model"], "sonnet");
        }
    }

    #[test]
    fn a_sandboxed_launch_with_no_skills_and_no_inline_settings_keeps_the_sandbox() {
        sandboxed_launch_settings(false, false);
    }

    #[test]
    fn a_sandboxed_launch_with_skills_and_inline_settings_keeps_the_sandbox() {
        if let Some(settings) = sandboxed_launch_settings(true, true) {
            assert_eq!(settings["model"], "sonnet");
        }
    }

    #[test]
    fn a_sandboxed_launch_with_skills_and_no_inline_settings_keeps_the_sandbox() {
        sandboxed_launch_settings(true, false);
    }

    #[test]
    fn the_release_preparer_launches_sandboxed() {
        let roster = crate::roster::Roster::builtin().unwrap();
        let t = roster.require("app-release-preparer").unwrap();
        let block = t.sandbox.as_ref().expect("a sandbox block");
        assert!(sandbox_problems(block).is_empty());
        for tool in ["WebFetch", "WebSearch", "Bash(asc builds upload *)"] {
            assert!(t.disallowed_tools.iter().any(|d| d == tool), "{tool}");
        }
        let mut overlay = serde_json::Map::new();
        overlay_sandbox(t, &mut overlay).unwrap();
        let sandbox = &overlay["sandbox"];
        assert_eq!(
            sandbox["network"]["allowedDomains"],
            json!(["api.appstoreconnect.apple.com"])
        );
        assert_eq!(sandbox["network"]["strictAllowlist"], true);
        assert_eq!(sandbox["allowUnsandboxedCommands"], false);
        assert_eq!(sandbox["failIfUnavailable"], true);
        let fs = &sandbox["filesystem"];
        for denied in ["~/.asc", "~/Library/Keychains", "~/.config"] {
            assert!(fs["denyRead"].as_array().unwrap().contains(&json!(denied)));
        }
        assert!(fs["allowRead"]
            .as_array()
            .unwrap()
            .contains(&json!("~/.config/horch/asc")));
        let vars = sandbox["credentials"]["envVars"].as_array().unwrap();
        assert!(vars.contains(&json!({"name": "ASC_PRIVATE_KEY_PATH", "mode": "deny"})));
        assert_eq!(
            overlay["permissions"]["blockReadsOutsideWorkingDirectories"],
            true
        );
    }

    #[test]
    fn the_skills_overlay_carries_the_sandbox() {
        let settings = skills_settings(&sandboxed(json!({"enabled": false})), None).unwrap();
        assert_eq!(settings["sandbox"]["enabled"], true);
        assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
        let plain = skills_settings(&Teammate::default(), None).unwrap();
        assert!(plain.get("sandbox").is_none());
        assert!(plain.get("permissions").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_linux_sandbox_check_reads_the_launch_path() {
        let tmp = tempfile::tempdir().unwrap();
        let [with, without] = sandbox_envs(tmp.path());
        assert_eq!(
            sandbox_host_problem("linux", with.path.as_deref(), false),
            None
        );
        let problem = sandbox_host_problem("linux", without.path.as_deref(), false).unwrap();
        assert!(problem.contains("bwrap and socat not on PATH"), "{problem}");
        assert!(sandbox_host_problem("linux", None, false).is_some());
    }

    #[test]
    fn a_sandbox_with_a_settings_file_is_refused() {
        let mut t = sandboxed(json!({}));
        t.settings = Some("~/my-settings.json".into());
        let tmp = tempfile::tempdir().unwrap();
        for env in sandbox_envs(tmp.path()) {
            let err = super::super::launch::command_in(&env, &t, Session::Unmanaged, "go", None)
                .unwrap_err()
                .to_string();
            let expected = if host_can_sandbox(&env) {
                "sandbox cannot be combined with a settings file"
            } else {
                "refusing to launch without a sandbox"
            };
            assert!(err.contains(expected), "{err}");
        }
    }

    #[test]
    fn every_way_out_of_the_sandbox_is_named() {
        let block = json!({
            "enabled": false,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": true,
            "excludedCommands": ["asc *"],
            "filesystem": {"disabled": true},
            "network": {"strictAllowlist": false}
        });
        let problems = sandbox_problems(block.as_object().unwrap());
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems[0].starts_with("sandbox.enabled must be true"));
        assert!(problems[1].starts_with("sandbox.allowUnsandboxedCommands must be false"));
        assert!(problems[2].starts_with("sandbox.network.strictAllowlist must be true"));
        assert!(problems[3].starts_with("sandbox.excludedCommands"));
        assert!(problems[4].starts_with("sandbox.filesystem.disabled"));
        let empty = json!({"excludedCommands": [], "filesystem": {"disabled": false}});
        assert!(sandbox_problems(empty.as_object().unwrap()).is_empty());
    }

    #[test]
    fn the_sandbox_check_gives_each_line_in_full_and_reads_odd_blocks() {
        let problems = |block: Value| sandbox_problems(block.as_object().unwrap());
        assert_eq!(
            problems(json!({
                "enabled": false,
                "allowUnsandboxedCommands": true,
                "network": {"strictAllowlist": false}
            })),
            [
                "sandbox.enabled must be true or left out (horch sets it)",
                "sandbox.allowUnsandboxedCommands must be false or left out (horch sets it)",
                "sandbox.network.strictAllowlist must be true or left out (horch sets it)",
            ]
        );
        assert!(problems(json!({"enabled": true, "failIfUnavailable": true})).is_empty());
        assert_eq!(
            problems(json!({"enabled": "yes"})),
            ["sandbox.enabled must be true or left out (horch sets it)"]
        );
        assert!(problems(json!({"network": true})).is_empty());
        assert_eq!(
            problems(json!({"excludedCommands": "asc *"})),
            ["sandbox.excludedCommands runs commands outside the sandbox; leave it out"]
        );
        assert!(problems(json!({"excludedCommands": []})).is_empty());
        assert_eq!(
            problems(json!({"filesystem": {"disabled": "yes"}})),
            ["sandbox.filesystem.disabled turns the filesystem layer off"]
        );
        assert!(problems(json!({"filesystem": 5})).is_empty());
    }

    #[test]
    fn the_host_check_names_what_is_missing() {
        assert_eq!(sandbox_host_problem("macos", None, true), None);
        assert!(sandbox_host_problem("macos", None, false)
            .unwrap()
            .contains("sandbox-exec"));
        assert!(sandbox_host_problem("windows", None, true)
            .unwrap()
            .contains("no sandbox on windows"));
        let dir = tempfile::tempdir().unwrap();
        let bwrap = dir.path().join("bwrap");
        std::fs::write(&bwrap, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bwrap, std::fs::Permissions::from_mode(0o755)).unwrap();
            let problem = sandbox_host_problem("linux", Some(dir.path().as_os_str()), false);
            assert_eq!(
                problem.as_deref(),
                Some("socat not on PATH; install bubblewrap and socat")
            );
            std::fs::copy(&bwrap, dir.path().join("socat")).unwrap();
            assert_eq!(
                sandbox_host_problem("linux", Some(dir.path().as_os_str()), false),
                None
            );
        }
    }

    fn claude_default(settings: serde_json::Map<String, Value>, force: bool) -> HarnessDefault {
        HarnessDefault {
            harness: HarnessKind::Claude,
            base: None,
            env: Default::default(),
            args: Vec::new(),
            settings: Some(settings),
            config: None,
            agent_settings: None,
            force: force.then(|| "test".to_string()),
        }
    }

    fn obj(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn quiet(model: &str) -> Teammate {
        Teammate {
            model: Some(model.into()),
            inherit_plugins: true,
            inherit_claudeai_skills: true,
            ..Teammate::default()
        }
    }

    fn built(env: &LaunchEnv, t: &Teammate, s: Session<'_>, prompt: &str) -> Vec<String> {
        command_args(&claude_command(env, t, s, prompt, None).unwrap())
    }

    #[test]
    fn every_flag_group_keeps_its_place() {
        let mut t = quiet("opus");
        t.effort = Some("high".into());
        t.permission_mode = Some(crate::roster::PermissionMode::AcceptEdits);
        t.mcp_servers = Some([("srv".to_string(), json!({"command": "x"}))].into());
        t.mcp_config_files = vec!["~/a.json".into()];
        t.worker_channel = true;
        t.tools = Some(vec!["Read".into()]);
        t.allowed_tools = vec!["Read".into(), "Grep".into()];
        t.disallowed_tools = vec!["Bash".into()];
        t.setting_sources = Some(vec!["user".into()]);
        t.disable_skills = true;
        t.plugin_dirs = vec!["/p".into()];
        t.args = vec!["--x".into()];
        let a = built(&LaunchEnv::for_test(), &t, Session::Fresh("S"), "PROMPT");
        let mcp = json!({"mcpServers": {
            "horch": {"command": "horch", "args": ["channel", "serve", "--agent", "claude"]},
            "srv": {"command": "x"}
        }})
        .to_string();
        assert_eq!(a[..2], ["--mcp-config".to_string(), mcp]);
        let settings = a.iter().position(|x| x == "--settings").unwrap();
        let mut rest = a.clone();
        rest.drain(settings..settings + 2);
        assert_eq!(
            rest[2..],
            [
                "--mcp-config",
                "~/a.json",
                "--strict-mcp-config",
                "--tools",
                "Read",
                "--allowedTools",
                "Read,Grep",
                "--disallowedTools",
                "Bash",
                "--dangerously-load-development-channels",
                "server:horch",
                "--model",
                "opus",
                "--effort",
                "high",
                "--permission-mode",
                "acceptEdits",
                "--setting-sources",
                "user",
                "--disable-slash-commands",
                "--plugin-dir",
                "/p",
                "--session-id",
                "S",
                "--x",
                "PROMPT"
            ]
        );
        assert!(settings > rest.iter().position(|x| x == "--plugin-dir").unwrap());
    }

    #[test]
    fn mcp_server_command_horch_resolves_to_horch_exe() {
        let mut env = LaunchEnv::for_test();
        env.horch_exe = PathBuf::from("/opt/fleet/bin/horch");
        let mut t = quiet("m");
        t.mcp_servers = Some(
            [
                (
                    "playwright".to_string(),
                    json!({"command": "horch", "args": ["browser", "mcp", "playwright"]}),
                ),
                (
                    "other".to_string(),
                    json!({"command": "npx", "args": ["-y", "pkg"]}),
                ),
            ]
            .into(),
        );
        let config: serde_json::Value =
            serde_json::from_str(&mcp_servers_config(&env, &t)).unwrap();
        assert_eq!(
            config["mcpServers"]["playwright"],
            json!({"command": "/opt/fleet/bin/horch", "args": ["browser", "mcp", "playwright"]})
        );
        assert_eq!(
            config["mcpServers"]["other"],
            json!({"command": "npx", "args": ["-y", "pkg"]})
        );
    }

    #[test]
    fn mcp_flags_per_shape() {
        let env = LaunchEnv::for_test();
        let mcp_part = |t: &Teammate| {
            let a = built(&env, t, Session::Unmanaged, "");
            a[..a.iter().position(|x| x == "--model").unwrap()].to_vec()
        };
        assert!(mcp_part(&quiet("m")).is_empty());

        let mut t = quiet("m");
        t.mcp_config_files = vec!["a.json".into(), "b.json".into()];
        assert_eq!(mcp_part(&t), ["--mcp-config", "a.json", "b.json"]);

        let mut t = quiet("m");
        t.mcp_servers = Some(Default::default());
        t.mcp_config_files = vec!["a.json".into(), "b.json".into()];
        assert_eq!(
            mcp_part(&t),
            [
                "--mcp-config",
                r#"{"mcpServers":{}}"#,
                "--mcp-config",
                "a.json",
                "--mcp-config",
                "b.json",
                "--strict-mcp-config"
            ]
        );

        let mut t = quiet("m");
        t.worker_channel = true;
        let a = mcp_part(&t);
        assert!(!a.contains(&"--strict-mcp-config".to_string()), "{a:?}");
        assert_eq!(a.len(), 4, "{a:?}");

        let mut t = quiet("m");
        t.tools = Some(vec![]);
        assert_eq!(mcp_part(&t), ["--tools", ""]);
    }

    #[test]
    fn only_haiku_4_takes_no_effort() {
        for model in ["haiku", "claude-haiku-5-5", "opus", "claude-opus-4-8"] {
            assert!(Claude.model_takes_effort(model), "{model}");
        }
        for model in [
            "claude-haiku-4-5",
            "claude-haiku-4-5-20251001",
            "us.anthropic.claude-haiku-4-5-20251001-v1:0",
        ] {
            assert!(!Claude.model_takes_effort(model), "{model}");
        }
    }

    #[test]
    fn a_session_resume_or_none_and_the_effort_drop() {
        let env = LaunchEnv::for_test();
        let t = quiet("claude-haiku-4-5");
        let mut with_effort = t.clone();
        with_effort.effort = Some("high".into());
        let fresh = built(&env, &with_effort, Session::Fresh("S"), "P");
        assert!(!fresh.contains(&"--effort".to_string()), "{fresh:?}");
        assert!(fresh.windows(2).any(|w| w == ["--session-id", "S"]));
        let resumed = built(&env, &t, Session::Resume("S"), "");
        assert!(resumed.windows(2).any(|w| w == ["--resume", "S"]));
        assert_eq!(resumed.last().unwrap(), "S");
        let unmanaged = built(&env, &t, Session::Unmanaged, "P");
        assert!(!unmanaged
            .iter()
            .any(|a| a.starts_with("--session") || a == "--resume"));
    }

    #[test]
    fn inline_settings_gain_defaults_and_window_or_stay_byte_for_byte() {
        let mut env = LaunchEnv::for_test();
        let mut t = quiet("m");
        t.settings = Some(r#" { "a" : 1 } "#.into());
        let value = |a: &[String]| -> String {
            a[a.iter().position(|x| x == "--settings").unwrap() + 1].clone()
        };
        assert_eq!(
            value(&built(&env, &t, Session::Unmanaged, "")),
            r#" { "a" : 1 } "#
        );

        t.harness_defaults = vec![claude_default(obj(json!({"b": {"c": 2}, "a": 9})), false)];
        let merged: Value =
            serde_json::from_str(&value(&built(&env, &t, Session::Unmanaged, ""))).unwrap();
        assert_eq!(merged, json!({"a": 1, "b": {"c": 2}}));

        t.harness_defaults = vec![claude_default(obj(json!({"a": 9})), false)];
        assert_eq!(
            value(&built(&env, &t, Session::Unmanaged, "")),
            r#" { "a" : 1 } "#
        );

        env.compact_window = Some(crate::compaction::window::WindowDecision {
            tokens: Some(1234),
            source: crate::compaction::window::WindowSource::Fleet,
            detail: "d".into(),
            applied: true,
        });
        let merged: Value =
            serde_json::from_str(&value(&built(&env, &t, Session::Unmanaged, ""))).unwrap();
        assert_eq!(
            merged,
            json!({"a": 1, "env": {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "1234"}})
        );

        t.settings = Some("{oops".into());
        assert!(claude_command(&env, &t, Session::Unmanaged, "", None).is_err());
        t.settings = Some("~/s.json".into());
        env.home = Some("/home/x".into());
        assert_eq!(
            value(&built(&env, &t, Session::Unmanaged, "")),
            "/home/x/s.json"
        );
    }

    fn home_with(settings: &str) -> (tempfile::TempDir, LaunchEnv) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".claude")).unwrap();
        std::fs::write(tmp.path().join(".claude/settings.json"), settings).unwrap();
        let mut env = LaunchEnv::for_test();
        env.home = Some(tmp.path().to_path_buf());
        (tmp, env)
    }

    #[test]
    fn the_default_overlay_sheds_plugins_and_keeps_the_status_line() {
        let (_tmp, env) = home_with(
            r#"{"enabledPlugins":{"a@m":true,"b@m":false},"statusLine":{"type":"command","command":"x"}}"#,
        );
        let mut t = quiet("m");
        t.inherit_plugins = false;
        t.setting_sources = Some(vec!["user".into()]);
        let a = built(&env, &t, Session::Unmanaged, "");
        let overlay = settings_overlay_of(&a);
        assert_eq!(overlay["enabledPlugins"]["a@m"], false);
        assert!(overlay["enabledPlugins"].get("b@m").is_none());
        assert_eq!(overlay["statusLine"]["command"], "x");
        assert_eq!(overlay["syncClaudeAiPlugins"], false);

        t.setting_sources = None;
        let overlay = settings_overlay_of(&built(&env, &t, Session::Unmanaged, ""));
        assert!(overlay.get("statusLine").is_none());
    }

    fn settings_overlay_of(a: &[String]) -> Value {
        serde_json::from_str(&a[a.iter().position(|x| x == "--settings").unwrap() + 1]).unwrap()
    }

    #[test]
    fn skills_settings_reads_its_source_and_adds_the_switches() {
        let (tmp, _env) = home_with(
            r#"{"enabledPlugins":{"a@m":true},"statusLine":{"type":"command","command":"op"}}"#,
        );
        let home = Some(tmp.path());
        let mut t = quiet("m");
        let v = skills_settings(&t, home).unwrap();
        assert_eq!(v["disableBundledSkills"], true);
        assert_eq!(v["disableWorkflows"], true);
        assert!(v.get("statusLine").is_none());

        std::fs::write(
            tmp.path().join("mine.json"),
            r#"{"disableWorkflows":false,"statusLine":"mine"}"#,
        )
        .unwrap();
        t.settings = Some(tmp.path().join("mine.json").to_string_lossy().into_owned());
        t.inherit_plugins = false;
        t.setting_sources = Some(vec![]);
        let v = skills_settings(&t, home).unwrap();
        assert_eq!(v["disableWorkflows"], false);
        assert_eq!(v["statusLine"], "mine");
        assert_eq!(v["enabledPlugins"]["a@m"], false);

        t.settings = Some("{}".into());
        let v = skills_settings(&t, home).unwrap();
        assert_eq!(v["statusLine"]["command"], "op");

        std::fs::write(tmp.path().join("list.json"), "[]").unwrap();
        let list = tmp.path().join("list.json").to_string_lossy().into_owned();
        for (source, why) in [
            (list.as_str(), "teammate settings must be a JSON object"),
            ("{oops", "invalid teammate settings JSON"),
            ("/no/such/file.json", "reading teammate settings"),
        ] {
            t.settings = Some(source.into());
            let err = format!("{:#}", skills_settings(&t, home).unwrap_err());
            assert!(err.contains(why), "{source}: {err}");
        }
        t.settings = Some(r#"{"enabledPlugins":3}"#.into());
        let err = format!("{:#}", skills_settings(&t, home).unwrap_err());
        assert!(err.contains("enabledPlugins must be an object"), "{err}");
    }

    #[test]
    fn operator_window_reads_the_first_source_then_the_process() {
        let texts = ClaudeSettingsTexts {
            managed: Some(r#"{"env":{"OTHER":"1"}}"#.into()),
            local: Some("not json".into()),
            project: Some(r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"150000"}}"#.into()),
            user: Some(
                r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"9","CLAUDE_AUTOCOMPACT_PCT_OVERRIDE":"50"}}"#
                    .into(),
            ),
            user_path: "/u".into(),
        };
        let w = claude_operator_window(&texts, None, Some("77")).unwrap();
        assert_eq!(w.tokens, Some(150000));
        assert_eq!(w.detail, ".claude/settings.json");

        let only_user = vec!["user".to_string()];
        let w = claude_operator_window(&texts, Some(&only_user), Some("77")).unwrap();
        assert_eq!(w.tokens, None);
        assert_eq!(
            w.detail,
            "/u (CLAUDE_AUTOCOMPACT_PCT_OVERRIDE set; trigger unknown)"
        );

        let none = ClaudeSettingsTexts::default();
        let w = claude_operator_window(&none, None, Some("88")).unwrap();
        assert_eq!(
            (w.tokens, w.detail.as_str()),
            (Some(88), "process env CLAUDE_CODE_AUTO_COMPACT_WINDOW")
        );
        let w = claude_operator_window(&none, None, Some("lots")).unwrap();
        assert_eq!(w.tokens, None);
        assert!(w.detail.ends_with("(not a number)"), "{}", w.detail);
        assert_eq!(claude_operator_window(&none, None, None), None);

        let bad = ClaudeSettingsTexts {
            managed: Some(r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":true}}"#.into()),
            ..Default::default()
        };
        let w = claude_operator_window(&bad, None, None).unwrap();
        assert_eq!(w.tokens, None);
        assert_eq!(w.detail, "managed settings (not a number)");
    }

    #[test]
    fn overlay_window_respects_what_the_overlay_already_says() {
        let mut o = obj(json!({}));
        assert!(!overlay_window(None, &mut o));
        assert!(o.is_empty());
        assert!(overlay_window(Some(5), &mut o));
        assert_eq!(o["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "5");
        assert!(!overlay_window(Some(6), &mut o));
        assert_eq!(o["env"]["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "5");

        let mut o = obj(json!({"env": {"KEEP": "1"}}));
        assert!(overlay_window(Some(7), &mut o));
        assert_eq!(
            o["env"],
            json!({"KEEP": "1", "CLAUDE_CODE_AUTO_COMPACT_WINDOW": "7"})
        );

        let mut o = obj(json!({"env": 3}));
        assert!(!overlay_window(Some(7), &mut o));
        assert_eq!(o["env"], 3);
    }

    #[test]
    fn overlay_blocks_walks_parents() {
        let o = obj(json!({"a": {"b": {"c": 1}}, "s": 1}));
        assert!(overlay_blocks(&o, &[], "s"));
        assert!(!overlay_blocks(&o, &[], "z"));
        assert!(overlay_blocks(&o, &["a", "b"], "c"));
        assert!(!overlay_blocks(&o, &["a", "b"], "d"));
        assert!(!overlay_blocks(&o, &["a", "x"], "c"));
        assert!(!overlay_blocks(&o, &["x", "y"], "c"));
        assert!(overlay_blocks(&o, &["s"], "anything"));
        assert!(overlay_blocks(&o, &["a", "b", "c"], "d"));
    }

    #[test]
    fn merge_defaults_later_entry_wins_and_operator_yields() {
        let (_tmp, env) = home_with(r#"{"fromOperator": 1, "nest": {"op": 1}}"#);
        let read = || operator_settings(&env);
        let mut t = quiet("m");
        t.harness_defaults = vec![
            claude_default(
                obj(json!({"x": 1, "fromOperator": 2, "nest": {"op": 2, "new": 3}})),
                false,
            ),
            claude_default(
                obj(json!({"x": 5, "forced": 1, "deep": {"er": {"k": true}}})),
                true,
            ),
        ];
        let mut o = obj(json!({"present": 1}));
        assert!(merge_settings_defaults(&t, &mut o, read).unwrap());
        assert_eq!(
            Value::Object(o.clone()),
            json!({
                "present": 1,
                "x": 5,
                "forced": 1,
                "deep": {"er": {"k": true}},
                "nest": {"new": 3}
            })
        );
        assert!(!merge_settings_defaults(&t, &mut o, read).unwrap());

        let mut o = obj(json!({"x": 0, "deep": 3}));
        merge_settings_defaults(&t, &mut o, read).unwrap();
        assert_eq!(o["x"], 0);
        assert_eq!(o["deep"], 3);

        let mut only_forced = quiet("m");
        only_forced.harness_defaults = vec![claude_default(obj(json!({"f": 1})), true)];
        let mut o = obj(json!({}));
        assert!(merge_settings_defaults(&only_forced, &mut o, || panic!("read")).unwrap());
    }

    #[test]
    fn skill_switches_refuse_non_object_sections() {
        let t = quiet("m");
        for key in ["skillOverrides", "enabledPlugins"] {
            let mut o = obj(json!({ key: 3 }));
            let err = overlay_skill_switches(&t, &mut o, None)
                .unwrap_err()
                .to_string();
            assert_eq!(err, format!("{key} must be an object"));
        }
    }

    #[test]
    fn opus_starts_with_the_sr_eng_system_prompt_file() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env = crate::runtime::MapEnv::new(tmp.path())
            .with("HOME", &home.to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            );
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let roster = crate::roster::Roster::builtin().unwrap();
        let opus = roster.require("opus").unwrap().clone();
        let prepare = |t: &Teammate| {
            Claude.prepare(
                &ctx,
                &PrepareRequest {
                    role: "opus-1",
                    exec_rules: &[],
                    skills: None,
                    compact_window: None,
                    teammate: t,
                    model: "opus",
                    workdir: tmp.path(),
                    shell_env: &[],
                    hook_spec: None,
                },
            )
        };

        let args = prepare(&opus).unwrap().extra_args;
        assert_eq!(args[0], "--append-system-prompt-file");
        let path = Path::new(&args[1]);
        assert!(path.starts_with(tmp.path().join("state/claude/system-prompts")));
        let source = include_str!("../../../../teammates/system_prompt/sr_eng_system_prompt.md");
        assert_eq!(std::fs::read_to_string(path).unwrap(), source);
        assert_eq!(prepare(&opus).unwrap().extra_args, args);

        let mut edited = opus.clone();
        edited.system_prompt_text = Some("edited\n".into());
        let other = prepare(&edited).unwrap().extra_args;
        assert_ne!(other[1], args[1]);
        assert_eq!(std::fs::read_to_string(path).unwrap(), source);

        let mut missing = opus.clone();
        missing.system_prompt_text = None;
        assert!(prepare(&missing).is_err());

        let mut none = opus;
        none.system_prompt = None;
        assert!(prepare(&none).unwrap().extra_args.is_empty());
    }

    #[test]
    fn hcb_11_hc_sandbox_opens_neither_the_core_nor_the_app_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let [base, _] = sandbox_envs(tmp.path());
        if !host_can_sandbox(&base) {
            return;
        }
        let home = tmp.path().join("home");
        let map = crate::runtime::MapEnv::new(&home)
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_BACKEND", "hc")
            .with("HC_TERMINAL_SOCKET", "/tmp/hc-core.sock")
            .with("HERDR_APP_HOME", "/tmp/herdr-app-home")
            .with("HORCH_STATE_DIR", "/state/horch");
        let ctx = crate::runtime::RuntimeContext::from_env(&map).unwrap();
        let mut env = LaunchEnv::from_context(&ctx);
        env.path = base.path.clone();

        let built = super::super::launch::command_in(
            &env,
            &sandboxed(json!({})),
            Session::Fresh("id"),
            "go",
            None,
        )
        .unwrap();
        let settings = settings_arg(&built);
        assert_eq!(
            settings["sandbox"]["network"]["allowUnixSockets"],
            json!([])
        );

        let roster = crate::roster::Roster::builtin().unwrap();
        let orch = roster.require("orchestrator").unwrap();
        let orch_cmd =
            super::super::launch::command_in(&env, orch, Session::Fresh("id"), "go", None).unwrap();
        let orch_args: Vec<String> = orch_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let idx = orch_args
            .iter()
            .position(|a| a == "--disallowedTools")
            .unwrap();
        assert_eq!(
            orch_args[idx + 1],
            "Agent,RemoteTrigger,Bash(herdr pane zoom),Bash(herdr pane zoom *),Bash(herdr-app do pane.zoom),Bash(herdr-app do pane.zoom *)"
        );
    }

    fn env_with_hooks(dir: &Path, base: Value, teammate: Value) -> LaunchEnv {
        let spec = json!({
            "version": 1, "harness": "claude", "persona": "opus", "role": "opus-1",
            "record_id": "rec-1", "worker_id": "w-1", "ledger": dir.join("l.sqlite3"),
            "workdir": dir, "run_limit": "unlimited",
            "levels": {"base": base, "teammate": teammate},
        });
        let path = dir.join("spec.json");
        std::fs::write(&path, spec.to_string()).unwrap();
        LaunchEnv {
            hook_spec: Some(path),
            ..LaunchEnv::for_test()
        }
    }

    fn turn_gate() -> Value {
        json!({"turn_end": [{"use": "turn-gate"}]})
    }

    fn settings_on_each_route(env: &LaunchEnv, own: Option<Value>) -> [Value; 3] {
        let mut plain = quiet("m");
        plain.settings = own.map(|settings| settings.to_string());
        let mut inline = plain.clone();
        inline.settings.get_or_insert_with(|| "{}".into());
        let mut skills = plain.clone();
        skills.settings = Some(skills_settings(&plain, None).unwrap().to_string());
        [plain, inline, skills]
            .map(|t| settings_overlay_of(&built(env, &t, Session::Unmanaged, "")))
    }

    #[cfg(unix)]
    #[test]
    fn each_overlay_route_ends_the_stop_list_with_1_horch_hook() {
        let tmp = tempfile::tempdir().unwrap();
        let env = env_with_hooks(tmp.path(), turn_gate(), json!({}));
        let own = json!({"hooks": [{"type": "command", "command": "mine"}]});
        let settings = json!({"hooks": {"Stop": [own], "SessionStart": [own]}});
        for overlay in settings_on_each_route(&env, None) {
            assert_eq!(overlay["hooks"]["Stop"].as_array().unwrap().len(), 1);
        }
        for overlay in settings_on_each_route(&env, Some(settings)) {
            let stop = overlay["hooks"]["Stop"].as_array().unwrap();
            assert_eq!(stop.len(), 2);
            assert_eq!(stop[0], own);
            assert_eq!(stop[1]["hooks"][0]["timeout"], 15);
            let command = stop[1]["hooks"][0]["command"].as_str().unwrap();
            assert!(command.starts_with("'horch' hook run --spec "), "{command}");
            assert_eq!(overlay["hooks"]["SessionStart"], json!([own]));
        }
    }

    #[cfg(unix)]
    #[test]
    fn session_start_keeps_the_operator_hook_and_adds_resume_and_journal_hooks() {
        let env = LaunchEnv {
            child_worker_id: Some("w-9".into()),
            ..hooked_env()
        };
        let own = json!({"hooks": [{"type": "command", "command": "mine"}]});
        let mut teammate = quiet("m");
        teammate.settings = Some(json!({"hooks": {"SessionStart": [own]}}).to_string());
        let overlay = settings_overlay_of(&built(&env, &teammate, Session::Unmanaged, ""));
        let entries = overlay["hooks"]["SessionStart"].as_array().unwrap();

        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], own);
        assert_eq!(
            entries[1]["hooks"][0],
            json!({
                "type": "command",
                "command": "'/opt/bin/horch' hook session-start --worker-id 'w-9' 2>/dev/null || true",
                "timeout": 15,
            })
        );
        assert_eq!(
            entries[2]["hooks"][0]["command"],
            format!("/opt/bin/horch hook record --harness claude --event session_start {IDENTITY}")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_gets_only_the_events_that_its_hooks_declare() {
        let tmp = tempfile::tempdir().unwrap();
        let events = |base: Value, teammate: Value| -> Vec<String> {
            let env = env_with_hooks(tmp.path(), base, teammate);
            let [_, overlay, _] = settings_on_each_route(&env, None);
            let hooks = overlay["hooks"].as_object().cloned().unwrap_or_default();
            hooks.keys().cloned().collect()
        };
        let tool = json!([{"id": "guard", "run": ["/bin/true"]}]);
        let ledger_only = json!({"pre_finish": [{"use": "rust-format"}]});
        let skipped = json!({"turn_end": [{"use": "turn-gate", "skip": "it waits"}]});
        assert_eq!(events(turn_gate(), json!({})), ["Stop"]);
        assert_eq!(
            events(turn_gate(), json!({"pre_tool": tool, "post_tool": tool})),
            ["PostToolUse", "PreToolUse", "Stop"]
        );
        assert!(events(ledger_only, json!({})).is_empty());
        assert!(events(turn_gate(), skipped).is_empty());
    }

    #[test]
    fn a_spec_that_horch_cannot_read_does_not_stop_the_launch() {
        let env = LaunchEnv {
            hook_spec: Some("/no/such/spec.json".into()),
            ..LaunchEnv::for_test()
        };
        let mut t = quiet("m");
        t.settings = Some(r#" { "a" : 1 } "#.into());
        let args = built(&env, &t, Session::Unmanaged, "");
        assert!(args.contains(&r#" { "a" : 1 } "#.to_string()));
    }

    fn hooked_env() -> LaunchEnv {
        LaunchEnv {
            horch_exe: PathBuf::from("/opt/bin/horch"),
            state_root: Some(PathBuf::from("/state/horch")),
            hook_args: hook_identity(
                "opus-5",
                &[
                    ("HORCH_RECORD_ID".into(), "r-7".into()),
                    ("HORCH_WORKER_ID".into(), "w-9".into()),
                ],
            ),
            ..LaunchEnv::for_test()
        }
    }

    fn hook_command(settings: &Value, event: &str) -> String {
        let groups = settings["hooks"][event].as_array().unwrap();
        let horch: Vec<&str> = groups
            .iter()
            .flat_map(|g| g["hooks"].as_array().unwrap())
            .filter_map(|h| h["command"].as_str())
            .filter(|c| c.starts_with("/opt/bin/horch hook"))
            .collect();
        assert_eq!(horch.len(), 1, "{settings}");
        horch[0].to_owned()
    }

    const IDENTITY: &str = "--record-id r-7 --worker-id w-9 --role opus-5 --state-dir /state/horch";

    #[test]
    fn a_worker_without_settings_gets_the_hook_entries_in_its_overlay() {
        let teammate = Teammate {
            model: Some("opus".into()),
            ..Default::default()
        };
        let cmd = claude_command(&hooked_env(), &teammate, Session::Unmanaged, "go", None).unwrap();
        let settings = settings_arg(&cmd);
        for (event, kind) in [
            ("SessionStart", "session_start"),
            ("UserPromptSubmit", "prompt"),
            ("PreToolUse", "tool_start"),
            ("PostToolUse", "tool_end"),
            ("PostToolUseFailure", "tool_end"),
            ("Stop", "turn_end"),
            ("SessionEnd", "session_end"),
        ] {
            assert_eq!(
                hook_command(&settings, event),
                format!("/opt/bin/horch hook record --harness claude --event {kind} {IDENTITY}")
            );
        }
        let args = command_args(&cmd);
        assert_eq!(
            args.iter().filter(|a| *a == "--settings").count(),
            1,
            "{args:?}"
        );
    }

    #[test]
    fn inline_teammate_settings_keep_their_keys_and_their_own_hooks_beside_the_horch_hooks() {
        let mine = json!({"hooks": [{"type": "command", "command": "echo mine"}]});
        let teammate = Teammate {
            model: Some("opus".into()),
            settings: Some(json!({"theme": "dark", "hooks": {"Stop": [mine]}}).to_string()),
            ..Default::default()
        };
        let cmd = claude_command(&hooked_env(), &teammate, Session::Unmanaged, "go", None).unwrap();
        let settings = settings_arg(&cmd);
        assert_eq!(settings["theme"], "dark");
        assert_eq!(settings["hooks"]["Stop"][0], mine);
        assert_eq!(
            hook_command(&settings, "Stop"),
            format!("/opt/bin/horch hook record --harness claude --event turn_end {IDENTITY}")
        );
    }

    #[test]
    fn a_teammate_settings_file_is_passed_as_it_is_without_the_journal_hooks() {
        let mut teammate = quiet("m");
        teammate.settings = Some("/srv/worker.json".into());
        let args = built(&hooked_env(), &teammate, Session::Unmanaged, "go");
        assert!(args
            .windows(2)
            .any(|w| w == ["--settings", "/srv/worker.json"]));
    }

    #[test]
    fn the_hook_identity_names_only_the_ids_the_pane_has() {
        assert_eq!(
            hook_identity("solo", &[("HORCH_WORKER_ID".into(), String::new())]),
            ["--role", "solo"]
        );
    }
}
