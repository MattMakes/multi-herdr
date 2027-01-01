use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{bail, Context, Result};
use horch_marketplace::git::GitRunner;

use super::codex_hooks::{
    all_hooks_off, check_project, horch_hooks, trust_that_a_launch_gives, vet_hooks, HookLaunch,
    BYPASS_HOOK_TRUST,
};
use super::launch::model_for;
use super::pane_sandbox::{Access, CheckRules, PaneSandbox};
use super::{
    generic_validate, CommandSpec, Harness, HarnessKind, LaunchEnv, PrepareRequest, Prepared,
    Session, WindowInputs, Workdir,
};
use crate::compaction::window::OperatorWindow;
use crate::execution::store::STATE_DB;
use crate::fsx;
use crate::prompts;
use crate::roster::{ExecDecision, ExecRule, HarnessDefault, PermissionMode, Teammate};
use crate::runtime::{process, Paths, RuntimeContext};
use crate::taskledger::evidence::evidence_root;
use crate::taskledger::git::read_pointer;

pub(crate) fn rules_path(home: &Path) -> PathBuf {
    home.join(".codex").join("rules").join("default.rules")
}

pub fn sessions_dir(home: &Path) -> PathBuf {
    home.join(".codex").join("sessions")
}

pub fn codex_home(home: &Path, codex_home_var: Option<&Path>) -> PathBuf {
    codex_home_var
        .filter(|v| !v.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".codex"))
}

pub(crate) fn write_v1_catalog(codex_bin: &Path, state_root: &Path) -> Result<PathBuf> {
    let mut catalog = model_catalog(codex_bin)?;
    let models = match &mut catalog {
        serde_json::Value::Object(root) => root
            .get_mut("models")
            .and_then(serde_json::Value::as_array_mut)
            .context("model catalog object has no models array")?,
        serde_json::Value::Array(models) => models,
        _ => bail!("model catalog is neither an object nor an array"),
    };
    pin_multi_agent_v1(models);

    write_catalog(&catalog, state_root)
}

pub(crate) fn model_catalog(codex_bin: &Path) -> Result<serde_json::Value> {
    static CATALOGS: OnceLock<
        Mutex<std::collections::BTreeMap<PathBuf, Result<serde_json::Value, String>>>,
    > = OnceLock::new();
    let catalogs = CATALOGS.get_or_init(|| Mutex::new(std::collections::BTreeMap::new()));
    let mut catalogs = catalogs
        .lock()
        .map_err(|_| anyhow::anyhow!("codex model catalog cache is poisoned"))?;
    let result = catalogs
        .entry(codex_bin.to_path_buf())
        .or_insert_with(|| read_model_catalog(codex_bin).map_err(|e| format!("{e:#}")));
    result.clone().map_err(anyhow::Error::msg)
}

fn read_model_catalog(codex_bin: &Path) -> Result<serde_json::Value> {
    let mut cmd = Command::new(codex_bin);
    cmd.args(["debug", "models"]);
    let output = run_with_deadline(cmd, Duration::from_secs(5))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "{} debug models exited with {}: {}",
            codex_bin.display(),
            output.status,
            stderr.trim()
        );
    }

    serde_json::from_slice(&output.stdout)
        .with_context(|| format!("parsing {} debug models output", codex_bin.display()))
}

pub(crate) fn listed_models(codex_bin: &Path) -> Result<Vec<String>> {
    model_catalog(codex_bin).map(|catalog| crate::roster::models::listed_slugs(&catalog))
}

fn pin_multi_agent_v1(models: &mut [serde_json::Value]) {
    for model in models
        .iter_mut()
        .filter_map(serde_json::Value::as_object_mut)
    {
        if model.contains_key("multi_agent_version") {
            model.insert("multi_agent_version".into(), serde_json::json!("v1"));
        }
    }
}

fn write_catalog(catalog: &serde_json::Value, state_root: &Path) -> Result<PathBuf> {
    let dir = state_root.join("codex");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("model-catalog-v1.json");
    let bytes = serde_json::to_vec_pretty(catalog).context("encoding v1 model catalog")?;
    fsx::write_atomic(&path, &bytes, fsx::PRIVATE_FILE)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

fn run_with_deadline(mut cmd: Command, timeout: Duration) -> Result<std::process::Output> {
    crate::runtime::process::scrub_child_env(&mut cmd);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("starting codex catalog command")?;
    let stdout = child.stdout.take().context("capturing codex stdout")?;
    let stderr = child.stderr.take().context("capturing codex stderr")?;
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    };
    let out = read(Box::new(stdout));
    let err = read(Box::new(stderr));
    let status = wait_until(&mut child, Instant::now() + timeout, timeout)?;
    Ok(std::process::Output {
        status,
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

fn wait_until(child: &mut Child, deadline: Instant, timeout: Duration) -> Result<ExitStatus> {
    match process::wait_until(child, deadline, Duration::from_millis(20)) {
        Ok(Some(status)) => Ok(status),
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            bail!("codex debug models timed out after {}s", timeout.as_secs());
        }
        Err(e) => Err(e).context("waiting for codex catalog command"),
    }
}

#[cfg(not(windows))]
fn clear_skills_link(target: &Path) -> Result<()> {
    match std::fs::symlink_metadata(target) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_file(target)?,
        Ok(_) => anyhow::bail!("refusing to replace non-symlink {}", target.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

#[derive(Debug)]
pub enum Rules {
    Private { dir: PathBuf },
    Shared,
}

impl Rules {
    pub fn install(
        home: &Path,
        codex_home: &Path,
        root: &Path,
        role: &str,
        rules: &[ExecRule],
    ) -> Result<Rules> {
        install_rules(home, codex_home, root, role, rules)
    }

    #[cfg(not(windows))]
    pub(crate) fn attach_skills(&self, skills_dir: &Path) -> Result<()> {
        let Rules::Private { dir } = self else {
            anyhow::bail!("Codex phase skills require a private CODEX_HOME; use WSL on Windows");
        };
        let target = dir.join("skills");
        clear_skills_link(&target)?;
        std::os::unix::fs::symlink(skills_dir, &target)?;
        Ok(())
    }

    #[cfg(windows)]
    pub(crate) fn attach_skills(&self, _skills_dir: &Path) -> Result<()> {
        anyhow::bail!("Codex phase skills require a private CODEX_HOME; use WSL on Windows")
    }

    fn pane_home<'a>(&'a self, codex_home: &'a Path) -> &'a Path {
        match self {
            Rules::Private { dir } => dir,
            Rules::Shared => codex_home,
        }
    }

    pub fn finish(self) {}

    fn cleanup(&self) {
        let Rules::Private { dir } = self else {
            return;
        };
        let stranded = stranded_entries(dir);
        if !stranded.is_empty() {
            eprintln!(
                "horch: codex wrote {} into its private CODEX_HOME, which was not linked \
                 there at launch; keeping {} rather than deleting it. If the real \
                 ~/.codex was empty or missing, that is codex's first-run state and \
                 belongs there.",
                stranded.join(", "),
                dir.display()
            );
            return;
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

impl Drop for Rules {
    fn drop(&mut self) {
        self.cleanup();
    }
}

const CODEX_CACHE_FILES: [&str; 2] = ["cloud-config-bundle-cache.json", ".hook-trust"];

pub(crate) fn stranded_entries(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_name() != "rules")
        .filter(|e| !CODEX_CACHE_FILES.iter().any(|f| e.file_name() == *f))
        .filter(|e| {
            !e.path()
                .symlink_metadata()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

fn render(rules: &[ExecRule]) -> String {
    rules.iter().map(prompts::codex_rule_block).collect()
}

#[cfg(not(windows))]
fn install_rules(
    _home: &Path,
    codex_home: &Path,
    root: &Path,
    role: &str,
    rules: &[ExecRule],
) -> Result<Rules> {
    let dir = build_private_home(codex_home, root, role)?;
    std::fs::write(dir.join("rules").join("horch.rules"), render(rules))
        .with_context(|| format!("writing this launch's rules under {}", dir.display()))?;
    Ok(Rules::Private { dir })
}

pub(crate) fn home_slug(role: &str) -> String {
    role.replace(|c: char| !(c.is_ascii_alphanumeric() || c == '-'), "-")
}

#[cfg(not(windows))]
fn build_private_home(source: &Path, root: &Path, role: &str) -> Result<PathBuf> {
    let dir = root
        .join("codex-home")
        .join(format!("{}-{}", home_slug(role), crate::mint_uuid()));
    std::fs::create_dir_all(dir.join("rules"))
        .with_context(|| format!("creating {}", dir.join("rules").display()))?;

    if let Ok(entries) = std::fs::read_dir(source) {
        for entry in entries.flatten() {
            if entry.file_name() == "rules" {
                continue;
            }
            let link = dir.join(entry.file_name());
            std::os::unix::fs::symlink(entry.path(), &link).with_context(|| {
                format!(
                    "linking {} into the private codex home",
                    entry.path().display()
                )
            })?;
        }
    }
    Ok(dir)
}

#[cfg(windows)]
fn install_rules(
    home: &Path,
    _codex_home: &Path,
    _root: &Path,
    _role: &str,
    rules: &[ExecRule],
) -> Result<Rules> {
    ensure_rules(home, rules)?;
    eprintln!(
        "horch: codex execpolicy rules were added to the shared {} - on Windows they \
         apply to every codex session, not just this pane.",
        rules_path(home).display()
    );
    Ok(Rules::Shared)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn ensure_rules(home: &Path, rules: &[ExecRule]) -> Result<()> {
    let path = rules_path(home);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let read = read_rules_text(&path)?;
    let existing = read.replace(&prompts::codex_rule_block(&broad_ledger_rule()), "");

    let appended: String = rules
        .iter()
        .filter(|r| r.decision == ExecDecision::Allow)
        .filter(|r| !existing.contains(&format!("[{}]", r.pattern)))
        .map(prompts::codex_rule_block)
        .collect();
    if appended.is_empty() && existing == read {
        Ok(())
    } else {
        write_rules(&path, existing, &appended)
    }
}

fn read_rules_text(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

fn write_rules(path: &Path, existing: String, appended: &str) -> Result<()> {
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(appended);
    std::fs::write(path, next).with_context(|| format!("writing {}", path.display()))
}

fn broad_ledger_rule() -> ExecRule {
    ExecRule {
        pattern: r#""horch", "ledger""#.into(),
        justification: "claim, report and finish tasks through the task ledger".into(),
        decision: ExecDecision::Allow,
    }
}

pub(crate) fn session_id_from_rollout(file_name: &str) -> Option<&str> {
    let stem = file_name.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let candidate = stem.get(stem.len().checked_sub(36)?..)?;
    if stem.len() > 36 && !stem[..stem.len() - 36].ends_with('-') {
        return None;
    }
    is_uuid(candidate).then_some(candidate)
}

fn is_uuid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    if groups.len() != 5 {
        return false;
    }
    [8, 4, 4, 4, 12].iter().zip(&groups).all(|(len, g)| {
        g.len() == *len
            && g.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

#[derive(Debug, Clone)]
pub struct RolloutCandidate {
    pub path: PathBuf,
    pub session_id: String,
    pub modified: SystemTime,
}

pub(crate) fn find_rollouts(
    sessions_dir: &Path,
    project_dir: &str,
    since: SystemTime,
) -> Vec<RolloutCandidate> {
    let workdir = Workdir::new(project_dir);
    let mut found = Vec::new();
    collect_rollouts(sessions_dir, since, &workdir, &mut found);
    found.sort_by_key(|c| std::cmp::Reverse(c.modified));
    found
}

pub fn launch_token(record_id: &str) -> String {
    format!("HORCH-LAUNCH:{record_id}:END")
}

pub fn find_launch_rollouts(
    sessions: &Path,
    project: &str,
    since: SystemTime,
    record_id: &str,
) -> Vec<RolloutCandidate> {
    let token = launch_token(record_id);
    find_rollouts(sessions, project, since)
        .into_iter()
        .filter(|candidate| {
            let Ok(file) = std::fs::File::open(&candidate.path) else {
                return false;
            };
            use std::io::BufRead;
            let mut first_response_user = None;
            for line in std::io::BufReader::new(file.take(1024 * 1024))
                .lines()
                .map_while(Result::ok)
            {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                let payload = &value["payload"];
                if first_response_user.is_none()
                    && value["type"] == "response_item"
                    && payload["role"] == "user"
                {
                    first_response_user =
                        Some(payload["content"].as_array().is_some_and(|parts| {
                            parts.iter().any(|part| {
                                part["text"]
                                    .as_str()
                                    .is_some_and(|text| text.contains(&token))
                            })
                        }));
                }
                if value["type"] == "event_msg" && payload["type"] == "user_message" {
                    return payload["message"]
                        .as_str()
                        .is_some_and(|text| text.contains(&token));
                }
            }
            first_response_user.unwrap_or(false)
        })
        .collect()
}

fn collect_rollouts(
    dir: &Path,
    since: SystemTime,
    workdir: &Workdir,
    out: &mut Vec<RolloutCandidate>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        if entry.metadata().is_ok_and(|meta| meta.is_dir()) {
            collect_rollouts(&entry.path(), since, workdir, out);
        } else {
            out.extend(rollout_candidate(&entry, since, workdir));
        }
    }
}

fn rollout_candidate(
    entry: &std::fs::DirEntry,
    since: SystemTime,
    workdir: &Workdir,
) -> Option<RolloutCandidate> {
    let meta = entry.metadata().ok()?;
    meta.is_file().then_some(())?;
    let modified = meta.modified().ok()?;
    (modified >= since).then_some(())?;
    let path = entry.path();
    let session_id = session_id_from_rollout(path.file_name()?.to_str()?)?.to_string();
    head_names_cwd(&path, workdir).then_some(())?;
    Some(RolloutCandidate {
        session_id,
        path,
        modified,
    })
}

fn head_names_cwd(path: &Path, workdir: &Workdir) -> bool {
    read_head(path).is_some_and(|head| {
        head.match_indices("\"cwd\":").any(|(i, key)| {
            let rest = head[i + key.len()..].trim_start();
            serde_json::Deserializer::from_str(rest)
                .into_iter::<String>()
                .next()
                .and_then(|v| v.ok())
                .is_some_and(|cwd| workdir.matches(Path::new(&cwd)))
        })
    })
}

fn read_head(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 16 * 1024];
    let read = file.read(&mut buf).ok()?;
    buf.truncate(read);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn launch_sandbox_args(
    ctx: &RuntimeContext,
    req: &PrepareRequest<'_>,
    sandbox: Option<&str>,
    prepared: &mut Prepared,
) -> Result<()> {
    let state_root = ctx.paths.state_root.to_string_lossy().into_owned();
    let profile_form = write_profile_form(req.teammate) || plan_profile_form(req.teammate);
    match sandbox {
        _ if profile_form => profile_form_args(ctx, req.role, req.workdir, prepared)?,
        None | Some(WORKSPACE_WRITE) => {
            prepared.extra_args = vec!["--add-dir".into(), state_root];
            prepared
                .extra_args
                .extend(config_args(proxied_network("features.network_proxy")));
        }
        Some(READ_ONLY)
            if !HarnessDefault::config_keys(&req.teammate.args).contains(&WRITABLE_ROOTS_KEY) =>
        {
            let roots = format!("{WRITABLE_ROOTS_KEY}=[{}]", toml_string(&state_root));
            let network = proxied_network("features.network_proxy");
            prepared.extra_args = config_args([roots].into_iter().chain(network)).collect();
        }
        _ => {}
    }
    Ok(())
}

fn profile_form_args(
    ctx: &RuntimeContext,
    role: &str,
    workdir: &Path,
    prepared: &mut Prepared,
) -> Result<()> {
    let tmpdir = pane_tmpdir(&ctx.paths.state_root, role);
    std::fs::create_dir_all(&tmpdir).with_context(|| format!("creating {}", tmpdir.display()))?;
    make_read_only_state_dirs(&ctx.paths.state_root)?;
    prepared.extra_args = fleet_write_profile_args(
        &ctx.paths.state_root,
        workdir,
        &read_only_ledger(&ctx.paths, workdir),
    );
    let value = serde_json::to_string(&tmpdir.to_string_lossy()).context("encoding TMPDIR")?;
    prepared.extra_args.push("-c".into());
    prepared
        .extra_args
        .push(format!("shell_environment_policy.set.TMPDIR={value}"));
    prepared.on_finish(move || {
        let _ = std::fs::remove_dir_all(&tmpdir);
    });
    Ok(())
}

fn is_env_name(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn shell_env_args(shell_env: &[(String, String)], prepared: &mut Prepared) -> Result<()> {
    for (key, value) in shell_env.iter().filter(|(key, _)| is_env_name(key)) {
        let value = serde_json::to_string(value).context("encoding a shell variable")?;
        prepared.extra_args.push("-c".into());
        prepared
            .extra_args
            .push(format!("shell_environment_policy.set.{key}={value}"));
    }
    Ok(())
}

fn cargo_home_args(
    ctx: &RuntimeContext,
    req: &PrepareRequest<'_>,
    sandbox: Option<&str>,
    prepared: &mut Prepared,
) -> Result<()> {
    let sandboxed_writes = !matches!(sandbox, Some(READ_ONLY | DANGER_FULL_ACCESS));
    let own = req.shell_env.iter().any(|(key, _)| key == "CARGO_HOME");
    let state_root = &ctx.paths.state_root;
    let default = ctx.paths.home.join(".cargo");
    let writable = default.starts_with(req.workdir) || default.starts_with(state_root);
    if !sandboxed_writes || own || writable || !launch_has_network(req.teammate) {
        return Ok(());
    }
    let dir = state_root.join("cargo");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let value = serde_json::to_string(&dir.to_string_lossy()).context("encoding CARGO_HOME")?;
    prepared.extra_args.push("-c".into());
    prepared
        .extra_args
        .push(format!("shell_environment_policy.set.CARGO_HOME={value}"));
    Ok(())
}

pub(super) fn read_config(path: &Path) -> Option<String> {
    crate::fsx::read_regular_bounded(path).ok().flatten()
}

pub struct Codex;

impl Harness for Codex {
    fn kind(&self) -> HarnessKind {
        HarnessKind::Codex
    }

    fn validate(&self, t: &Teammate) -> Vec<&'static str> {
        let mut out = generic_validate(self, t);
        if !t.inherit_plugins {
            out.push("inherit_plugins");
            out.sort_unstable();
        }
        out
    }

    fn ensure_skills_supported(&self) -> Result<()> {
        if cfg!(windows) {
            anyhow::bail!("Codex phase skills require a private CODEX_HOME; use WSL on Windows, or explicitly set phase: null and skills: [] for the legacy shared-rules launcher");
        }
        Ok(())
    }

    fn launch_refusal(&self, ctx: &RuntimeContext, workdir: &Path) -> Option<String> {
        let home = codex_home(&ctx.paths.home, ctx.inherited.codex_home.as_deref());
        check_project(&HookLaunch {
            codex_bin: &ctx.bins.harness.codex,
            pane_home: &home,
            operator_home: &home,
            workdir,
            launch_args: &trust_that_a_launch_gives(workdir, &home),
            horch_commands: &[],
        })
        .err()
        .map(|e| format!("{e:#}"))
    }

    fn prepare(&self, ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<Prepared> {
        let home = codex_home(&ctx.paths.home, ctx.inherited.codex_home.as_deref());
        let rules = Rules::install(
            &ctx.paths.home,
            &home,
            &ctx.paths.data_root,
            req.role,
            req.exec_rules,
        )?;
        if let Some(skills) = req.skills {
            rules.attach_skills(&skills.skills_dir())?;
        }
        let sandbox = launch_sandbox(req.teammate, || {
            ConfigLayers::read(&home, args_profile(&req.teammate.args))
        });
        let mut prepared = Prepared::default();
        launch_sandbox_args(ctx, req, sandbox.as_deref(), &mut prepared)?;
        cargo_home_args(ctx, req, sandbox.as_deref(), &mut prepared)?;
        shell_env_args(req.shell_env, &mut prepared)?;
        let identity = super::claude::hook_identity(req.role, req.shell_env);
        let journal = super::hooks::HookCall {
            horch: &ctx.bins.horch_exe,
            extra: &super::claude::hook_args(&identity, Some(&ctx.paths.state_root)),
        };
        let own = horch_hooks(
            req.hook_spec,
            &journal,
            super::launch::child_env_value(req.shell_env, "HORCH_WORKER_ID"),
            super::launch::child_env_value(req.shell_env, "HORCH_RECORD_ID"),
        );
        prepared.extra_args.extend(own.args);
        let launch = HookLaunch {
            codex_bin: &ctx.bins.harness.codex,
            pane_home: rules.pane_home(&home),
            operator_home: &home,
            workdir: req.workdir,
            launch_args: &launch_args(req.teammate, &home, &prepared.extra_args),
            horch_commands: &own.commands,
        };
        let project = check_project(&launch)?;
        for server in &project.servers {
            eprintln!("{}", server.skip_line());
            prepared.extra_args.extend(server.off_args());
        }
        let trust =
            vet_hooks(&launch).unwrap_or_else(|e| all_hooks_off(&ctx.paths.state_root, req, &e));
        project.ensure_unchanged(&launch)?;
        prepared.extra_args.extend(trust);
        if let Rules::Private { dir } = &rules {
            prepared
                .env
                .push(("CODEX_HOME".into(), dir.clone().into_os_string()));
        }
        prepared.on_finish(move || rules.finish());
        Ok(prepared)
    }

    fn operator_window(&self, inputs: &WindowInputs<'_>) -> Option<OperatorWindow> {
        let profile = args_profile(&inputs.teammate.args);
        let layers = ConfigLayers::read(inputs.codex_home, profile);
        codex_operator_limit(layers.as_ref(), inputs.codex_home, profile)
    }

    fn window_in_command(&self, cmd: &Command) -> Option<u64> {
        let args: Vec<_> = cmd.get_args().filter_map(|a| a.to_str()).collect();
        args.windows(2)
            .rev()
            .filter(|w| w[0] == "-c")
            .find_map(|w| w[1].strip_prefix(LIMIT_KEY)?.strip_prefix('='))?
            .trim()
            .parse()
            .ok()
    }

    fn command(&self, env: &LaunchEnv, spec: &CommandSpec<'_>) -> Result<Command> {
        codex_command(
            env,
            spec.teammate,
            spec.session,
            spec.prompt,
            spec.model_override,
        )
    }

    fn discover_sessions(
        &self,
        ctx: &RuntimeContext,
        workdir: &Path,
        since: SystemTime,
        _sessions_dir: Option<&Path>,
    ) -> Vec<String> {
        find_rollouts(
            &sessions_dir(&ctx.paths.home),
            &workdir.to_string_lossy(),
            since,
        )
        .into_iter()
        .map(|c| c.session_id)
        .collect()
    }
}

pub fn codex_config_value(text: &str, key: &str) -> Option<String> {
    toml_entries(text)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| toml_scalar(&v))
}

pub(crate) struct ConfigLayers {
    base: Option<String>,
    profile_file: Option<String>,
}

impl ConfigLayers {
    pub(crate) fn read(dir: &Path, profile: Option<&str>) -> Option<Self> {
        let base = read_config(&dir.join("config.toml"));
        let profile_file = profile_config_path(dir, profile).and_then(|p| read_config(&p));
        (base.is_some() || profile_file.is_some()).then_some(Self { base, profile_file })
    }

    #[cfg(test)]
    fn base(config: &str) -> Self {
        Self {
            base: Some(config.to_string()),
            profile_file: None,
        }
    }

    fn lookup(&self, key: &str) -> Option<(String, bool)> {
        if let Some(v) = self
            .profile_file
            .as_deref()
            .and_then(|text| codex_config_value(text, key))
        {
            return Some((v, true));
        }
        let base = self.base.as_deref()?;
        codex_config_value(base, key).map(|v| (v, false))
    }

    fn value(&self, key: &str) -> Option<String> {
        self.lookup(key).map(|(v, _)| v)
    }
}

fn profile_config_path(dir: &Path, profile: Option<&str>) -> Option<PathBuf> {
    let name = profile?;
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return None;
    }
    Some(dir.join(format!("{name}.config.toml")))
}

const LIMIT_KEY: &str = "model_auto_compact_token_limit";

pub(crate) fn codex_operator_limit(
    layers: Option<&ConfigLayers>,
    dir: &Path,
    profile: Option<&str>,
) -> Option<OperatorWindow> {
    let (value, from_profile) = layers?.lookup(LIMIT_KEY)?;
    let path = match profile_config_path(dir, profile).filter(|_| from_profile) {
        Some(p) => p,
        None => dir.join("config.toml"),
    }
    .to_string_lossy()
    .into_owned();
    Some(match value.parse() {
        Ok(n) => OperatorWindow {
            tokens: Some(n),
            detail: path,
        },
        Err(_) => OperatorWindow {
            tokens: None,
            detail: format!("{path} (not a number)"),
        },
    })
}

fn toml_entries(text: &str) -> Vec<(String, String)> {
    let mut table: Option<String> = Some(String::new());
    text.lines()
        .filter_map(|line| toml_line(line, &mut table))
        .collect()
}

fn toml_line(line: &str, table: &mut Option<String>) -> Option<(String, String)> {
    let line = strip_toml_comment(line).trim();
    if line.is_empty() {
        return None;
    }
    if line.starts_with("[[") {
        *table = None;
        return None;
    }
    if let Some(header) = line.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        *table = Some(toml_key(header));
        return None;
    }
    let (table, (key, value)) = (table.as_ref()?, line.split_once('=')?);
    let key = toml_key(key);
    let full = if table.is_empty() {
        key
    } else {
        format!("{table}.{key}")
    };
    Some((full, value.trim().to_string()))
}

fn toml_key(key: &str) -> String {
    key.split('.')
        .map(|part| part.trim().trim_matches('"').trim_matches('\''))
        .collect::<Vec<_>>()
        .join(".")
}

fn strip_toml_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

fn toml_scalar(raw: &str) -> String {
    let raw = raw.trim();
    let unquoted = ['"', '\'']
        .into_iter()
        .find_map(|q| raw.strip_prefix(q).and_then(|r| r.strip_suffix(q)));
    if let Some(inner) = unquoted {
        inner.to_string()
    } else if raw.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') {
        raw.replace('_', "")
    } else {
        raw.to_string()
    }
}

const WORKSPACE_WRITE: &str = "workspace-write";

const READ_ONLY: &str = "read-only";

const DANGER_FULL_ACCESS: &str = "danger-full-access";

const WRITABLE_ROOTS_KEY: &str = "sandbox_workspace_write.writable_roots";

pub(super) fn toml_string(s: &str) -> String {
    let mut quoted = String::with_capacity(s.len() + 2);
    quoted.push('"');
    for ch in s.chars() {
        match ch {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            '\0'..='\u{1f}' | '\u{7f}' => quoted.push_str(&format!("\\u{:04X}", u32::from(ch))),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

fn launch_sandbox(
    teammate: &Teammate,
    config: impl FnOnce() -> Option<ConfigLayers>,
) -> Option<String> {
    let mode_args = permission_args(teammate).unwrap_or_default();
    let mut flag: Option<String> = None;
    let mut pair: Option<String> = None;
    let mut it = mode_args.iter().chain(&teammate.args);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-s" | "--sandbox" => flag = it.next().cloned(),
            "-c" | "--config" => pair = it.next().and_then(|p| config_sandbox(p)).or(pair),
            other => {
                flag = sandbox_alias(other)
                    .map(str::to_string)
                    .or_else(|| other.strip_prefix("--sandbox=").map(str::to_string))
                    .or(flag)
            }
        }
    }
    flag.or(pair)
        .or_else(|| config().and_then(|layers| layers_sandbox(&layers)))
}

fn layers_sandbox(layers: &ConfigLayers) -> Option<String> {
    layers.value("sandbox_mode").or_else(|| {
        layers
            .value("default_permissions")
            .map(|p| profile_sandbox(&p))
    })
}

fn sandbox_alias(arg: &str) -> Option<&'static str> {
    const SANDBOX_ALIASES: [(&str, &str); 5] = [
        ("--full-auto", WORKSPACE_WRITE),
        ("--approve-for-me", WORKSPACE_WRITE),
        ("--not-so-yolo", WORKSPACE_WRITE),
        (
            "--dangerously-bypass-approvals-and-sandbox",
            "danger-full-access",
        ),
        ("--yolo", "danger-full-access"),
    ];
    SANDBOX_ALIASES
        .iter()
        .find_map(|&(flag, mode)| (flag == arg).then_some(mode))
}

fn config_sandbox(pair: &str) -> Option<String> {
    let (key, value) = pair.split_once('=')?;
    match key.trim() {
        "sandbox_mode" => Some(toml_scalar(value)),
        "default_permissions" => Some(profile_sandbox(&toml_scalar(value))),
        _ => None,
    }
}

pub(crate) fn launch_has_network(teammate: &Teammate) -> bool {
    const KEY: &str = "sandbox_workspace_write.network_access";
    match launch_sandbox(teammate, || None).as_deref() {
        Some(READ_ONLY) => false,
        Some(WORKSPACE_WRITE) => {
            let forced: Vec<String> =
                HarnessDefault::for_harness(&teammate.harness_defaults, HarnessKind::Codex)
                    .filter(|d| d.force.is_some())
                    .flat_map(|d| d.args.iter().cloned())
                    .collect();
            config_pair_value(&teammate.args, KEY).or_else(|| config_pair_value(&forced, KEY))
                != Some("false")
        }
        _ => true,
    }
}

fn profile_sandbox(profile: &str) -> String {
    match profile {
        ":read-only" => READ_ONLY.into(),
        ":workspace" => WORKSPACE_WRITE.into(),
        ":danger-full-access" => "danger-full-access".into(),
        other => other.into(),
    }
}

pub const FLEET_WRITE_PROFILE: &str = "fleet_write";

fn read_only_ledger(paths: &Paths, workdir: &Path) -> Vec<PathBuf> {
    let cwd = paths.cwd.as_deref();
    let as_named_and_resolved = |path: &Path| [as_named(cwd, path), resolve_from(cwd, path)];
    let write_roots: Vec<PathBuf> = [&paths.state_root, workdir]
        .into_iter()
        .flat_map(as_named_and_resolved)
        .flatten()
        .collect();
    as_named_and_resolved(&paths.ledger_db)
        .into_iter()
        .flatten()
        .flat_map(|ledger| folder_or_files(&ledger, &write_roots))
        .collect()
}

fn as_named(cwd: Option<&Path>, path: &Path) -> Option<PathBuf> {
    let absolute = cwd.map_or_else(|| path.to_path_buf(), |cwd| cwd.join(path));
    let plain = !absolute.components().any(|c| c == Component::ParentDir);
    (absolute.is_absolute() && plain).then(|| absolute.components().collect())
}

fn folder_or_files(ledger: &Path, write_roots: &[PathBuf]) -> Vec<PathBuf> {
    match ledger.parent() {
        Some(folder) if !write_roots.iter().any(|root| root.starts_with(folder)) => {
            vec![folder.to_path_buf()]
        }
        _ => ledger_files(ledger),
    }
}

fn ledger_files(ledger: &Path) -> Vec<PathBuf> {
    let beside = |suffix: &str| {
        let mut path = ledger.as_os_str().to_os_string();
        path.push(suffix);
        PathBuf::from(path)
    };
    ["", "-wal", "-shm", "-journal"]
        .map(beside)
        .into_iter()
        .chain([evidence_root(ledger)])
        .collect()
}

fn read_only_session_records(state_root: &Path) -> Vec<PathBuf> {
    let mut closed = crate::execution::store::ledger_paths(state_root);
    closed.extend(ledger_files(&state_root.join(STATE_DB)));
    closed
}

fn resolve_from(cwd: Option<&Path>, path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd?.join(path)
    };
    if !absolute.is_absolute() {
        return None;
    }
    resolve_path(&absolute, 40)
}

fn resolve_path(path: &Path, links_left: usize) -> Option<PathBuf> {
    match path.canonicalize() {
        Ok(resolved) => Some(resolved),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            resolve_missing_path(path, links_left)
        }
        Err(_) => None,
    }
}

fn resolve_missing_path(path: &Path, links_left: usize) -> Option<PathBuf> {
    let parent = resolve_path(path.parent()?, links_left)?;
    if path.ends_with("..") {
        return Some(parent.parent().unwrap_or(&parent).to_path_buf());
    }
    let candidate = parent.join(path.file_name()?);
    match std::fs::symlink_metadata(&candidate) {
        Ok(metadata) if metadata.is_symlink() => {
            let target = std::fs::read_link(candidate).ok()?;
            resolve_path(&parent.join(target), links_left.checked_sub(1)?)
        }
        Ok(_) => candidate.canonicalize().ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(candidate),
        Err(_) => None,
    }
}

const READ_ONLY_STATE_DIRS: [&str; 12] = [
    "skill-bundles",
    "pi",
    "prime",
    "claude",
    "codex",
    "broker-hooks",
    "browser-bin",
    "channels",
    "report",
    "mail",
    "messages",
    "telemetry",
];

pub(super) fn read_only_state_dirs(state_root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    READ_ONLY_STATE_DIRS
        .iter()
        .map(|name| state_root.join(name))
}

pub(super) fn make_read_only_state_dirs(state_root: &Path) -> Result<()> {
    for dir in read_only_state_dirs(state_root) {
        crate::messaging::private::ensure_dir(&dir)?;
    }
    Ok(())
}

fn read_only_git_config(checkout: &Path) -> Vec<PathBuf> {
    let Some(common) = common_git_folder(checkout).filter(|folder| is_git_folder(folder)) else {
        return Vec::new();
    };
    let mut folders = vec![common.clone()];
    add_module_folders(&common.join("modules"), &mut folders);
    let mut closed: Vec<PathBuf> = folders
        .iter()
        .flat_map(|folder| ["config", "config.worktree"].map(|name| folder.join(name)))
        .collect();
    for folder in folders {
        let worktrees = real_folders_in(&folder.join("worktrees"));
        if !worktrees.is_empty() && uses_worktree_config(&folder) {
            closed.extend(worktrees.iter().map(|own| own.join("config.worktree")));
        }
    }
    closed
}

fn common_git_folder(checkout: &Path) -> Option<PathBuf> {
    let dot = checkout.join(".git");
    let kind = std::fs::symlink_metadata(&dot).ok()?.file_type();
    if kind.is_dir() {
        return Some(dot);
    }
    if kind.is_symlink() {
        return dot.canonicalize().ok();
    }
    let pointer = read_pointer(&dot).ok()?;
    let own = checkout.join(pointer.strip_prefix("gitdir: ")?);
    let own = own.canonicalize().ok()?;
    match read_pointer(&own.join("commondir")) {
        Ok(common) => own.join(common).canonicalize().ok(),
        Err(_) => Some(own),
    }
}

fn is_git_folder(folder: &Path) -> bool {
    ["HEAD", "config"].iter().any(|n| folder.join(n).is_file())
}

fn real_folders_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut folders: Vec<PathBuf> = entries
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders
}

fn add_module_folders(below: &Path, folders: &mut Vec<PathBuf>) {
    for folder in real_folders_in(below) {
        if is_git_folder(&folder) {
            add_module_folders(&folder.join("modules"), folders);
            folders.push(folder);
        } else {
            add_module_folders(&folder, folders);
        }
    }
}

fn uses_worktree_config(git_folder: &Path) -> bool {
    let key = "extensions.worktreeConfig";
    let config = git_folder.join("config");
    let config = config.to_string_lossy();
    let args = ["config", "--file", &config, "--type=bool", "--get", key];
    match GitRunner::new("git").output(git_folder, &args) {
        Ok(found) if found.status == 0 => found.stdout_text() != "false",
        Ok(found) => found.status != 1,
        Err(_) => true,
    }
}

fn git_access(workdir: &Path) -> &'static str {
    match workdir.join(".git").is_file() {
        true => "read",
        false => "write",
    }
}

fn fleet_write_profile_args(state_root: &Path, workdir: &Path, ledger: &[PathBuf]) -> Vec<String> {
    let p = FLEET_WRITE_PROFILE;
    let git = git_access(workdir);
    let records: BTreeSet<PathBuf> = read_only_session_records(state_root)
        .into_iter()
        .chain(ledger.iter().cloned())
        .collect();
    let read_only = read_only_state_dirs(state_root)
        .chain(read_only_git_config(workdir))
        .chain(records)
        .map(|path| format!(",{}=\"read\"", toml_string(&path.to_string_lossy())))
        .collect::<String>();
    let tmp_root = pane_tmp_root(state_root).to_string_lossy().into_owned();
    let roots = [&state_root.to_string_lossy(), tmp_root.as_str()]
        .map(|root| format!("{}=true", toml_string(root)))
        .join(",");
    let network = format!("permissions.{p}.network");
    let profile = [
        format!("permissions.{p}.extends=\":workspace\""),
        format!(
            "permissions.{p}.filesystem={{\":project_roots\"={{\".\"=\"write\",\".git\"=\"{git}\",\
             \".agents\"=\"write\",\".aws\"=\"write\"}},\
             \":slash_tmp\"=\"read\",\":tmpdir\"=\"read\"{read_only}}}"
        ),
        format!("permissions.{p}.workspace_roots={{{roots}}}"),
        format!("{network}.enabled=true"),
    ];
    let sockets = format!(
        "{network}.unix_sockets={{{}=\"allow\"}}",
        toml_string(&tmp_root)
    );
    config_args(
        profile
            .into_iter()
            .chain(proxied_network(&network))
            .chain([sockets]),
    )
    .collect()
}

fn proxied_network(table: &str) -> [String; 3] {
    [
        "features.network_proxy.enabled=true".into(),
        format!("{table}.domains={{\"*\"=\"allow\"}}"),
        format!("{table}.allow_local_binding=true"),
    ]
}

fn config_args(pairs: impl IntoIterator<Item = String>) -> impl Iterator<Item = String> {
    pairs.into_iter().flat_map(|pair| ["-c".to_string(), pair])
}

const CHECK_VARIABLES: &str = "shell_environment_policy.inherit=\"core\"";

pub(crate) fn sandbox_args(state_root: &Path, dir: &Path) -> Vec<String> {
    let mut args = vec!["sandbox".to_string()];
    args.extend(fleet_write_profile_args(state_root, dir, &[]));
    args.extend(config_args([CHECK_VARIABLES.to_string()]));
    args.extend([
        "-P".into(),
        FLEET_WRITE_PROFILE.into(),
        "-C".into(),
        dir.to_string_lossy().into_owned(),
        "--".into(),
    ]);
    args
}

const CHECK_PROFILE: &str = "pane-check";

const SYSTEM_READS: [&str; 8] = [
    "/Applications",
    "/Library",
    "/System",
    "/bin",
    "/etc",
    "/opt",
    "/sbin",
    "/usr",
];

pub fn pane_check_args(pane: &PaneSandbox, check: &CheckRules, tmpdir: &Path) -> Vec<String> {
    let mut rules = check.paths.clone();
    for path in SYSTEM_READS.iter().map(PathBuf::from) {
        if path.is_dir() {
            rules.entry(path).or_insert(Access::Read);
        }
    }
    rules.insert(tmpdir.to_path_buf(), Access::Write);
    let folders: String = rules
        .iter()
        .map(|(path, access)| {
            let access = match access {
                Access::Closed => "none",
                Access::Read => "read",
                Access::Write => "write",
            };
            format!(",{}=\"{access}\"", toml_string(&path.to_string_lossy()))
        })
        .collect();
    let patterns: String = check
        .closed_patterns
        .iter()
        .map(|pattern| format!(",{}=\"none\"", toml_string(pattern)))
        .collect();
    let domains: Vec<String> = pane
        .domains
        .iter()
        .map(|domain| format!("{}=\"allow\"", toml_string(domain)))
        .collect();
    let p = CHECK_PROFILE;
    let has_network = pane.loopback || !domains.is_empty();
    let pairs = [
        format!(
            "permissions.{p}.filesystem={{\":minimal\"=\"read\",\":slash_tmp\"=\"none\",\
             \":tmpdir\"=\"none\"{folders}{patterns}}}"
        ),
        CHECK_VARIABLES.to_string(),
        "features.network_proxy.enabled=true".to_string(),
        format!("permissions.{p}.network.enabled={has_network}"),
        format!("permissions.{p}.network.domains={{{}}}", domains.join(",")),
        format!(
            "permissions.{p}.network.allow_local_binding={}",
            pane.loopback
        ),
    ];
    let mut args = vec!["sandbox".to_string()];
    args.extend(config_args(pairs));
    args.extend(["-P".into(), p.into(), "-C".into()]);
    args.extend([check.dir.to_string_lossy().into_owned(), "--".into()]);
    args
}

pub(crate) fn pane_tmpdir(state_root: &Path, role: &str) -> PathBuf {
    let safe: String = role
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    pane_tmp_root(state_root).join(safe)
}

fn pane_tmp_root(state_root: &Path) -> PathBuf {
    state_root.join("tmp")
}

fn write_profile_form(teammate: &Teammate) -> bool {
    matches!(
        teammate.permission_mode,
        Some(PermissionMode::Auto | PermissionMode::AcceptEdits)
    ) && !sets_own_sandbox(teammate)
}

fn plan_profile_form(teammate: &Teammate) -> bool {
    teammate.permission_mode == Some(PermissionMode::Plan) && !sets_own_sandbox(teammate)
}

fn sets_own_sandbox(teammate: &Teammate) -> bool {
    let keys = HarnessDefault::config_keys(&teammate.args);
    let flags = [
        "-s",
        "--sandbox",
        "--full-auto",
        "--approve-for-me",
        "--not-so-yolo",
        "--dangerously-bypass-approvals-and-sandbox",
        "--yolo",
    ];
    keys.iter()
        .any(|k| matches!(*k, "sandbox_mode" | "default_permissions"))
        || teammate
            .args
            .iter()
            .any(|a| flags.contains(&a.as_str()) || a.starts_with("--sandbox="))
}

fn permission_args(teammate: &Teammate) -> Option<Vec<String>> {
    let mut args: Vec<String> = if plan_profile_form(teammate) {
        [
            "-c",
            "default_permissions=\":read-only\"",
            "-a",
            "on-request",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    } else if write_profile_form(teammate) {
        vec![
            "-c".into(),
            format!("default_permissions=\"{FLEET_WRITE_PROFILE}\""),
            "-a".into(),
            "never".into(),
        ]
    } else {
        teammate.permission_mode?.codex_args()?
    };
    args.push("--search".into());
    Some(args)
}

fn args_profile(args: &[String]) -> Option<&str> {
    args.iter().enumerate().find_map(|(i, arg)| {
        if arg == "-p" || arg == "--profile" {
            args.get(i + 1).map(String::as_str)
        } else {
            arg.strip_prefix("--profile=")
        }
    })
}

pub(crate) fn default_args(
    teammate: &Teammate,
    config: impl FnOnce() -> Option<ConfigLayers>,
) -> Vec<String> {
    let teammate_keys = HarnessDefault::config_keys(&teammate.args);
    let mut config = Some(config);
    let mut layers: Option<ConfigLayers> = None;
    let mut operator_sets = |key: &str| {
        if let Some(read) = config.take() {
            layers = read();
        }
        layers.as_ref().is_some_and(|l| l.value(key).is_some())
    };
    let mut out = Vec::new();
    for entry in HarnessDefault::for_harness(&teammate.harness_defaults, HarnessKind::Codex) {
        let mut it = entry.args.iter();
        while let Some(arg) = it.next() {
            if arg == "-c" {
                let Some(pair) = it.next() else { break };
                let key = pair
                    .split_once('=')
                    .map_or(pair.as_str(), |(k, _)| k)
                    .trim();
                if teammate_keys.contains(&key) || (entry.force.is_none() && operator_sets(key)) {
                    continue;
                }
                out.push(arg.clone());
                out.push(pair.clone());
            } else if !teammate.args.contains(arg) {
                out.push(arg.clone());
            }
        }
    }
    out
}

fn launch_args(teammate: &Teammate, codex_home: &Path, prepared: &[String]) -> Vec<String> {
    let mut args = permission_args(teammate).unwrap_or_default();
    args.extend(default_args(teammate, || {
        ConfigLayers::read(codex_home, args_profile(&teammate.args))
    }));
    args.extend(teammate.args.iter().chain(prepared).cloned());
    args
}

fn config_pair_value<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.windows(2)
        .filter(|w| w[0] == "-c" || w[0] == "--config")
        .filter_map(|w| w[1].split_once('='))
        .filter(|(pair_key, _)| pair_key.trim() == key)
        .map(|(_, value)| value.trim())
        .next_back()
}

pub(crate) fn multi_agent_off(env: &LaunchEnv, teammate: &Teammate) -> bool {
    let defaults = default_args(teammate, || {
        let home = env.home()?;
        let dir = codex_home(home, env.codex_home.as_deref());
        ConfigLayers::read(&dir, args_profile(&teammate.args))
    });
    config_pair_value(&teammate.args, "features.multi_agent")
        .or_else(|| config_pair_value(&defaults, "features.multi_agent"))
        == Some("false")
}

pub(super) fn codex_command(
    env: &LaunchEnv,
    teammate: &Teammate,
    session: Session<'_>,
    prompt: &str,
    model_override: Option<&str>,
) -> Result<Command> {
    let bin = env.bins.codex.clone();
    let configured = model_for(teammate, model_override)?;
    let resolved = crate::roster::models::resolve_codex_model_from_bin(configured, &bin);
    if resolved.used_fallback {
        eprintln!(
            "horch: NOTE: codex model family {configured} uses fallback {}",
            resolved.slug
        );
    }
    let model = format!("model=\"{}\"", resolved.slug);
    let mut cmd = Command::new(&bin);
    if env.backend == crate::runtime::Backend::Hc {
        cmd.arg("--no-daemon");
    }

    if let Session::Resume(_) = session {
        cmd.arg("resume");
    }
    if teammate.worker_channel {
        push_channel_args(&mut cmd, env)?;
    }
    cmd.arg("-c").arg(&model);
    cmd.args(["-c", "check_for_update_on_startup=false"]);
    cmd.args(["-c", "tui.resume_cwd=\"current\""]);

    push_permission_args(&mut cmd, teammate)?;
    if let Some(effort) = &teammate.effort {
        cmd.arg("-c")
            .arg(format!("model_reasoning_effort=\"{effort}\""));
    }
    let multi_agent_off = push_defaults(&mut cmd, env, teammate);
    push_window_limit(&mut cmd, env, teammate);
    cmd.args(teammate.args.iter().filter(|a| *a != BYPASS_HOOK_TRUST));
    if multi_agent_off {
        push_v1_catalog(&mut cmd, env);
    }
    if let Session::Resume(id) = session {
        cmd.arg(id);
    }
    if !prompt.is_empty() {
        cmd.arg(prompt);
    }
    Ok(cmd)
}

fn push_defaults(cmd: &mut Command, env: &LaunchEnv, teammate: &Teammate) -> bool {
    let defaults = default_args(teammate, || {
        let home = env.home()?;
        let dir = codex_home(home, env.codex_home.as_deref());
        ConfigLayers::read(&dir, args_profile(&teammate.args))
    });
    let multi_agent_off = config_pair_value(&teammate.args, "features.multi_agent")
        .or_else(|| config_pair_value(&defaults, "features.multi_agent"))
        == Some("false");
    cmd.args(defaults);
    multi_agent_off
}

fn push_channel_args(cmd: &mut Command, env: &LaunchEnv) -> Result<()> {
    const CHANNEL_ENV_VARS: [&str; 19] = [
        "HORCH_WORKSPACE_ID",
        "HORCH_RECORD_ID",
        "HORCH_STATE_DIR",
        "HORCH_DATA_DIR",
        "HORCH_TEAMMATES_DIR",
        "HORCH_CODEX_BIN",
        "HERDR_PANE_ID",
        "HERDR_SOCKET_PATH",
        "HERDR_BIN_PATH",
        "HORCH_HERDR_BIN",
        "HORCH_BACKEND",
        "HC_TERMINAL_ID",
        "HC_TERMINAL_SOCKET",
        "HORCH_HC_BIN",
        "HORCH_HERDR_APP_BIN",
        "XDG_STATE_HOME",
        "XDG_DATA_HOME",
        "HOME",
        "PATH",
    ];
    let horch = env.horch_exe.to_string_lossy();
    let workdir = env
        .workdir
        .as_deref()
        .context("the worker channel needs a launch workdir")?
        .to_string_lossy();
    let channel_args = ["channel", "serve", "--agent", "codex"]
        .map(toml_string)
        .join(",");
    let env_vars = CHANNEL_ENV_VARS.map(toml_string).join(",");
    for pair in [
        format!("mcp_servers.horch.command={}", toml_string(&horch)),
        format!("mcp_servers.horch.args=[{channel_args}]"),
        format!("mcp_servers.horch.cwd={}", toml_string(&workdir)),
        format!("mcp_servers.horch.env_vars=[{env_vars}]"),
    ] {
        cmd.arg("-c").arg(pair);
    }
    Ok(())
}

fn push_permission_args(cmd: &mut Command, teammate: &Teammate) -> Result<()> {
    let Some(mode) = teammate.permission_mode else {
        return Ok(());
    };
    match permission_args(teammate) {
        Some(args) => {
            cmd.args(args);
            Ok(())
        }
        None => bail!(
            "teammate '{}' sets permission_mode '{}', which has no codex equivalent",
            teammate.name,
            mode.as_str()
        ),
    }
}

fn push_window_limit(cmd: &mut Command, env: &LaunchEnv, teammate: &Teammate) {
    let window = env.compact_window.as_ref().filter(|d| d.applied);
    if let Some(n) = window.and_then(|d| d.tokens) {
        if !HarnessDefault::config_keys(&teammate.args).contains(&LIMIT_KEY) {
            cmd.arg("-c").arg(format!("{LIMIT_KEY}={n}"));
        }
    }
}

fn push_v1_catalog(cmd: &mut Command, env: &LaunchEnv) {
    let path = env
        .state_root
        .as_ref()
        .map(|root| root.join("codex/model-catalog-v1.json"))
        .filter(|path| path.is_file());
    if let Some(path) = path {
        cmd.arg("-c").arg(format!(
            "model_catalog_json={}",
            toml_string(&path.to_string_lossy())
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneMode {
    Plan,
    Write,
}

impl PaneMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PaneMode::Plan => "plan",
            PaneMode::Write => "write",
        }
    }

    pub fn parse(s: &str) -> Option<PaneMode> {
        match s {
            "plan" => Some(PaneMode::Plan),
            "write" => Some(PaneMode::Write),
            _ => None,
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            PaneMode::Plan => "Read Only",
            PaneMode::Write => FLEET_WRITE_PROFILE,
        }
    }
}

pub const PERMISSIONS_MENU_TITLE: &str = "Update Model Permissions";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionsMenu {
    pub items: Vec<String>,
    pub cursor: usize,
}

impl PermissionsMenu {
    pub fn cursor_label(&self) -> Option<&str> {
        self.items.get(self.cursor).map(String::as_str)
    }

    pub fn downs_to(&self, label: &str) -> Option<usize> {
        let target = self.items.iter().position(|i| i == label)?;
        let n = self.items.len();
        Some((target + n - self.cursor) % n)
    }
}

pub fn parse_permissions_menu(screen: &str) -> Option<PermissionsMenu> {
    let start = screen.rfind(PERMISSIONS_MENU_TITLE)?;
    let mut items = Vec::new();
    let mut cursor = None;
    for (here, label) in screen[start..].lines().skip(1).filter_map(menu_item) {
        if here {
            cursor = Some(items.len());
        }
        items.push(label.to_string());
    }
    Some(PermissionsMenu {
        cursor: cursor?,
        items,
    })
    .filter(|m| !m.items.is_empty())
}

fn menu_item(line: &str) -> Option<(bool, &str)> {
    let mut rest = line.trim_start();
    let here = rest.starts_with('›');
    if here {
        rest = rest.trim_start_matches('›').trim_start();
    }
    let (num, label) = rest.split_once(". ")?;
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let label = label.split("  ").next().unwrap_or("").trim();
    Some((
        here,
        label.strip_suffix("(current)").unwrap_or(label).trim(),
    ))
}

pub fn status_permissions(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let at = lines.iter().rposition(|l| l.contains("Permissions:"))?;
    let first = lines[at].split_once("Permissions:")?.1.trim();
    let mut value = first.to_string();
    for line in &lines[at + 1..] {
        let indent = line.len() - line.trim_start().len();
        if indent <= 6 || line.trim().is_empty() {
            break;
        }
        value.push_str(line.trim());
    }
    Some(value)
}

pub fn status_shows(mode: PaneMode, permissions: &str) -> bool {
    let value: String = permissions.split_whitespace().collect();
    match mode {
        PaneMode::Plan => value.starts_with("ReadOnly"),
        PaneMode::Write => value == format!("Profile{FLEET_WRITE_PROFILE}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::Roster;
    use serde_json::{json, Value};
    use std::time::Duration;

    fn command_args(cmd: &Command) -> Vec<String> {
        cmd.get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[cfg(unix)]
    fn fake_codex(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}\n");
        let warm = crate::test_support::write_warmed(&path, &script, &["warm"]);
        assert!(warm.status.success(), "warming {} failed", path.display());
        path
    }

    #[cfg(unix)]
    #[test]
    fn a_codex_that_lists_no_models_gives_its_error() {
        let tmp = tempfile::tempdir().unwrap();
        let broken = fake_codex(
            tmp.path(),
            "codex-broken",
            "echo 'not logged in' >&2; exit 3",
        );
        let why = format!("{:#}", listed_models(&broken).unwrap_err());
        assert!(why.contains("not logged in"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn nw_01_catalog_forces_v1() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let object = fake_codex(
            tmp.path(),
            "codex-object",
            r#"printf '%s\n' '{"models":[{"slug":"a","multi_agent_version":"v2"},{"slug":"b","multi_agent_version":"v1"},{"slug":"c"}]}'"#,
        );
        let path = write_v1_catalog(&object, &tmp.path().join("state-object")).unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["models"][0]["multi_agent_version"], "v1");
        assert_eq!(value["models"][1]["multi_agent_version"], "v1");
        assert!(value["models"][2].get("multi_agent_version").is_none());
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );

        let array = fake_codex(
            tmp.path(),
            "codex-array",
            r#"printf '%s\n' '[{"slug":"a","multi_agent_version":"v2"}]'"#,
        );
        let path = write_v1_catalog(&array, &tmp.path().join("state-array")).unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(value[0]["multi_agent_version"], "v1");
    }

    #[cfg(unix)]
    #[test]
    fn w3_attach_skills_replaces_a_symlink_and_refuses_a_real_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, old, new) = (
            tmp.path().join("home"),
            tmp.path().join("old"),
            tmp.path().join("new"),
        );
        for d in [&home, &old, &new] {
            std::fs::create_dir_all(d).unwrap();
        }
        let rules = Rules::Private { dir: home.clone() };
        rules.attach_skills(&old).unwrap();
        assert_eq!(std::fs::read_link(home.join("skills")).unwrap(), old);
        rules.attach_skills(&new).unwrap();
        assert_eq!(std::fs::read_link(home.join("skills")).unwrap(), new);
        std::fs::remove_file(home.join("skills")).unwrap();
        std::fs::create_dir_all(home.join("skills")).unwrap();
        let err = rules.attach_skills(&new).unwrap_err().to_string();
        assert_eq!(
            err,
            format!(
                "refusing to replace non-symlink {}",
                home.join("skills").display()
            )
        );
        assert!(home.join("skills").is_dir());
        let err = Rules::Shared.attach_skills(&new).unwrap_err().to_string();
        assert_eq!(
            err,
            "Codex phase skills require a private CODEX_HOME; use WSL on Windows"
        );
    }

    #[cfg(unix)]
    #[test]
    fn mut_09_the_codex_catalog_command_never_sees_the_anthropic_key() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "printf %s \"${ANTHROPIC_API_KEY-unset}\""])
            .env("ANTHROPIC_API_KEY", "fake-key");
        let out = run_with_deadline(cmd, Duration::from_secs(600)).unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), "unset");
    }

    #[cfg(unix)]
    #[test]
    fn w3_a_command_past_its_deadline_is_killed_and_named() {
        let tmp = tempfile::tempdir().unwrap();
        let slow = fake_codex(tmp.path(), "slow", "sleep 30");
        let err = run_with_deadline(Command::new(&slow), Duration::from_millis(300)).unwrap_err();
        assert_eq!(err.to_string(), "codex debug models timed out after 0s");
    }

    #[cfg(unix)]
    #[test]
    fn nw_01_catalog_failure_is_an_err() {
        let tmp = tempfile::tempdir().unwrap();
        let codex = fake_codex(tmp.path(), "codex-fail", "echo broken >&2\nexit 1");
        let err = write_v1_catalog(&codex, &tmp.path().join("state")).unwrap_err();
        assert!(err.to_string().contains("exited with"), "{err:#}");
        assert!(err.to_string().contains("broken"), "{err:#}");
    }

    fn catalog_args(env: &LaunchEnv, feature: &str) -> Vec<String> {
        let teammate = Teammate {
            model: Some("gpt-6-sol".into()),
            args: vec!["-c".into(), format!("features.multi_agent={feature}")],
            ..Default::default()
        };
        command_args(&codex_command(env, &teammate, Session::Unmanaged, "p", None).unwrap())
    }

    #[test]
    fn nw_02_multi_agent_off_points_at_the_v1_catalog() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("codex/model-catalog-v1.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{}").unwrap();
        let mut env = LaunchEnv::for_test();
        env.state_root = Some(tmp.path().to_path_buf());
        let args = catalog_args(&env, "false");
        let pair = format!(
            "model_catalog_json={}",
            toml_string(&path.to_string_lossy())
        );
        let own = args
            .iter()
            .position(|arg| arg == "features.multi_agent=false")
            .unwrap();
        let added = args.iter().position(|arg| arg == &pair).unwrap();
        assert!(added > own, "{args:?}");
    }

    #[test]
    fn nw_02_multi_agent_on_keeps_the_live_catalog() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("codex/model-catalog-v1.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "{}").unwrap();
        let mut env = LaunchEnv::for_test();
        env.state_root = Some(tmp.path().to_path_buf());
        let args = catalog_args(&env, "true");
        assert!(!args
            .iter()
            .any(|arg| arg.starts_with("model_catalog_json=")));
    }

    #[test]
    fn nw_02_missing_catalog_adds_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let mut env = LaunchEnv::for_test();
        env.state_root = Some(tmp.path().to_path_buf());
        let args = catalog_args(&env, "false");
        assert!(!args
            .iter()
            .any(|arg| arg.starts_with("model_catalog_json=")));
    }

    #[test]
    fn an_empty_prompt_is_left_off_the_command_line() {
        let teammate = Teammate {
            model: Some("gpt-6.2-sol".into()),
            ..Default::default()
        };
        let args = command_args(
            &codex_command(
                &LaunchEnv::for_test(),
                &teammate,
                Session::Resume("thread-1"),
                "",
                None,
            )
            .unwrap(),
        );
        assert_eq!(
            args.last().map(String::as_str),
            Some("thread-1"),
            "{args:?}"
        );
    }

    #[test]
    fn arc_30_codex_orchestrator_gets_the_horch_mcp_server() {
        let mut env = LaunchEnv::for_test();
        env.horch_exe = "/opt/horch test".into();
        env.workdir = Some("/work tree".into());
        let teammate = Teammate {
            model: Some("gpt-6.2-sol".into()),
            worker_channel: true,
            ..Default::default()
        };
        let args = command_args(
            &codex_command(&env, &teammate, Session::Resume("thread-1"), "p", None).unwrap(),
        );
        assert_eq!(args[0], "resume");
        let pairs: Vec<&str> = args[1..9]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                assert_eq!(pair[0], "-c");
                pair[1].as_str()
            })
            .collect();
        let parsed: Vec<(&str, Value)> = pairs
            .iter()
            .map(|pair| {
                let (key, value) = pair.split_once('=').unwrap();
                (key, serde_json::from_str(value).unwrap())
            })
            .collect();
        assert_eq!(
            parsed[0],
            ("mcp_servers.horch.command", json!("/opt/horch test"))
        );
        assert_eq!(
            parsed[1],
            (
                "mcp_servers.horch.args",
                json!(["channel", "serve", "--agent", "codex"])
            )
        );
        assert_eq!(parsed[2], ("mcp_servers.horch.cwd", json!("/work tree")));
        assert_eq!(
            parsed[3],
            (
                "mcp_servers.horch.env_vars",
                json!([
                    "HORCH_WORKSPACE_ID",
                    "HORCH_RECORD_ID",
                    "HORCH_STATE_DIR",
                    "HORCH_DATA_DIR",
                    "HORCH_TEAMMATES_DIR",
                    "HORCH_CODEX_BIN",
                    "HERDR_PANE_ID",
                    "HERDR_SOCKET_PATH",
                    "HERDR_BIN_PATH",
                    "HORCH_HERDR_BIN",
                    "HORCH_BACKEND",
                    "HC_TERMINAL_ID",
                    "HC_TERMINAL_SOCKET",
                    "HORCH_HC_BIN",
                    "HORCH_HERDR_APP_BIN",
                    "XDG_STATE_HOME",
                    "XDG_DATA_HOME",
                    "HOME",
                    "PATH"
                ])
            )
        );
    }

    #[test]
    fn arc_30_codex_without_worker_channel_adds_nothing() {
        let teammate = Teammate {
            model: Some("gpt-6.2-sol".into()),
            ..Default::default()
        };
        let args = command_args(
            &codex_command(
                &LaunchEnv::for_test(),
                &teammate,
                Session::Unmanaged,
                "p",
                None,
            )
            .unwrap(),
        );
        assert!(!args.iter().any(|arg| arg.starts_with("mcp_servers.horch.")));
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
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(got) => return got,
                Err(RecvTimeoutError::Timeout) => drop(writer.open(fifo)),
                Err(RecvTimeoutError::Disconnected) => panic!("the read panicked"),
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn codex_config_fifo_does_not_block() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("codex/config.toml");
        crate::test_support::mkfifo(&path);
        let read = path.clone();
        assert_eq!(unblocked(&path, move || read_config(&read)), None);
        drop(tmp);
    }

    #[cfg(unix)]
    #[test]
    fn phase_skills_replace_only_the_private_link_and_cleanup_on_error() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("user-codex");
        std::fs::create_dir_all(source.join("skills/personal")).unwrap();
        std::fs::write(source.join("skills/personal/SKILL.md"), "personal").unwrap();
        let t = crate::roster::Teammate {
            phase: Some(crate::roster::Phase::Plan),
            ..Default::default()
        };
        let bundle = crate::skills::Bundle::install(tmp.path(), &t)
            .unwrap()
            .unwrap();
        let dir = build_private_home(&source, tmp.path(), "worker").unwrap();
        let rules = Rules::Private { dir: dir.clone() };
        rules.attach_skills(&bundle.skills_dir()).unwrap();
        assert!(dir.join("skills/create-plan/SKILL.md").exists());
        assert!(!dir.join("skills/personal").exists());
        assert_eq!(
            std::fs::read_to_string(source.join("skills/personal/SKILL.md")).unwrap(),
            "personal"
        );
        drop(rules);
        assert!(!dir.exists());
        assert!(bundle.skills_dir().join("create-plan/SKILL.md").exists());
        assert!(source.join("skills/personal/SKILL.md").exists());
    }

    #[cfg(not(windows))]
    #[test]
    fn a_private_home_is_named_by_the_home_slug_of_its_role() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("user-codex");
        std::fs::create_dir_all(&source).unwrap();
        assert_eq!(home_slug("codex.sol 1/x"), "codex-sol-1-x");
        let dir = build_private_home(&source, tmp.path(), "codex.sol 1").unwrap();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("codex-sol-1-"), "{name}");
        assert_eq!(dir.parent().unwrap(), tmp.path().join("codex-home"));
    }

    #[test]
    fn extracts_session_ids_from_rollout_filenames() {
        let uuid = "0f10e145-3a7f-4b21-9c8d-2552aabbccdd";
        assert_eq!(
            session_id_from_rollout(&format!("rollout-2026-07-21T10-30-00-{uuid}.jsonl")),
            Some(uuid)
        );
    }

    #[test]
    fn rejects_filenames_without_a_wellformed_uuid() {
        for name in [
            "rollout-2026-07-21-notauuid.jsonl",
            "rollout-.jsonl",
            "rollout-2026-07-21T10-30-00-0F10E145-3A7F-4B21-9C8D-2552AABBCCDD.jsonl",
            "session-0f10e145-3a7f-4b21-9c8d-2552aabbccdd.jsonl",
            "rollout-0f10e145-3a7f-4b21-9c8d-2552aabbccdd.json",
            "rollout-x-0f10e145-3a7f-4b21-9c8d-2552aabbccd.jsonl",
        ] {
            assert_eq!(session_id_from_rollout(name), None, "should reject {name}");
        }
    }

    #[test]
    fn requires_a_separator_before_the_uuid() {
        let uuid = "0f10e145-3a7f-4b21-9c8d-2552aabbccdd";
        assert_eq!(
            session_id_from_rollout(&format!("rollout-stamp{uuid}.jsonl")),
            None
        );
    }

    fn write_rollout(dir: &Path, uuid: &str, cwd: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("rollout-2026-08-06T00-00-00-{uuid}.jsonl"));
        std::fs::write(&path, format!(r#"{{"cwd":"{cwd}","id":"x"}}"#)).unwrap();
        path
    }

    #[test]
    fn finds_only_rollouts_for_this_project() {
        let tmp = tempfile::tempdir().unwrap();
        let sessions = tmp.path().join("sessions");
        let since = SystemTime::now() - Duration::from_secs(60);

        write_rollout(
            &sessions.join("2026/08"),
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "/proj/mine",
        );
        write_rollout(
            &sessions.join("2026/08"),
            "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb",
            "/proj/other",
        );

        let found = find_rollouts(&sessions, "/proj/mine", since);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].session_id, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa");
    }

    #[test]
    fn ignores_rollouts_older_than_the_launch_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let sessions = tmp.path().join("sessions");
        write_rollout(
            &sessions,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "/proj/mine",
        );

        let future = SystemTime::now() + Duration::from_secs(3600);
        assert!(find_rollouts(&sessions, "/proj/mine", future).is_empty());
    }

    #[test]
    fn finds_a_rollout_with_the_launch_markers_mtime() {
        let tmp = tempfile::tempdir().unwrap();
        let sessions = tmp.path().join("sessions");
        let path = write_rollout(
            &sessions,
            "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa",
            "/proj/mine",
        );
        let since = std::fs::metadata(&path).unwrap().modified().unwrap();

        let found = find_rollouts(&sessions, "/proj/mine", since);
        assert_eq!(found.len(), 1, "{found:#?}");
    }

    #[test]
    fn matches_project_paths_that_need_json_escaping() {
        let tmp = tempfile::tempdir().unwrap();
        let sessions = tmp.path().join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        let uuid = "cccccccc-cccc-4ccc-cccc-cccccccccccc";
        std::fs::write(
            sessions.join(format!("rollout-2026-08-06T00-00-00-{uuid}.jsonl")),
            r#"{"cwd":"C:\\Users\\a b\\proj"}"#,
        )
        .unwrap();

        let since = SystemTime::now() - Duration::from_secs(60);
        let found = find_rollouts(&sessions, r"C:\Users\a b\proj", since);
        assert_eq!(found.len(), 1, "{found:#?}");
    }

    fn fake_codex_home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(codex.join("sessions")).unwrap();
        std::fs::create_dir_all(codex.join("rules")).unwrap();
        std::fs::write(codex.join("config.toml"), "model = \"gpt-6.2-sol\"\n").unwrap();
        std::fs::write(codex.join("auth.json"), "{}").unwrap();
        std::fs::write(codex.join("rules/default.rules"), "# the user's own\n").unwrap();
        home
    }

    #[test]
    fn a_private_home_shares_everything_but_the_rules() {
        let home = fake_codex_home();
        let state = tempfile::tempdir().unwrap();
        let dir =
            build_private_home(&home.path().join(".codex"), state.path(), "codex-sol-1").unwrap();

        for shared in ["config.toml", "auth.json", "sessions"] {
            assert!(
                dir.join(shared)
                    .symlink_metadata()
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "{shared} must be a symlink to the real codex home"
            );
        }
        assert!(dir.join("rules").is_dir());
        assert!(
            !dir.join("rules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink(),
            "rules must be this launch's own directory, not the shared one"
        );
        assert!(
            !dir.join("rules/default.rules").exists(),
            "the user's rules must not load"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("config.toml")).unwrap(),
            "model = \"gpt-6.2-sol\"\n"
        );
    }

    #[test]
    fn each_launch_gets_only_its_own_rules() {
        let home = fake_codex_home();
        let state = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap();

        let make = |rules: &[ExecRule]| {
            let dir = build_private_home(&home.path().join(".codex"), state.path(), "codex-sol-1")
                .unwrap();
            std::fs::write(dir.join("rules/horch.rules"), render(rules)).unwrap();
            dir
        };
        let worker = make(roster.exec_rules());
        let orchestrator = make(roster.orchestrator_exec_rules());
        assert_ne!(worker, orchestrator, "each launch needs its own directory");

        let read = |d: &Path| std::fs::read_to_string(d.join("rules/horch.rules")).unwrap();
        assert!(read(&worker).contains(r#"pattern = ["horch", "done"]"#));
        assert!(!read(&worker).contains(r#"pattern = ["horch", "spawn"]"#));
        assert!(read(&orchestrator).contains(r#"pattern = ["horch", "spawn"]"#));
        assert!(!read(&orchestrator).contains(r#"pattern = ["horch", "done"]"#));

        assert_eq!(
            std::fs::read_to_string(home.path().join(".codex/rules/default.rules")).unwrap(),
            "# the user's own\n"
        );
    }

    fn rule_decision(rules: &str, argv: &[&str]) -> Option<String> {
        let rank = |d: &str| {
            ["allow", "prompt", "forbidden"]
                .iter()
                .position(|x| *x == d)
                .unwrap_or_else(|| panic!("unknown decision {d:?}"))
        };
        rules
            .split("prefix_rule(")
            .skip(1)
            .filter_map(|block| {
                let field = |name: &str| {
                    let line = block
                        .lines()
                        .find(|l| l.trim().starts_with(name))
                        .unwrap_or_else(|| panic!("no {name} in {block}"));
                    let value = line.split_once('=').unwrap().1.trim();
                    serde_json::from_str::<serde_json::Value>(value.trim_end_matches(','))
                        .unwrap_or_else(|e| panic!("{name} in {block}: {e}"))
                };
                let pattern: Vec<String> = serde_json::from_value(field("pattern")).unwrap();
                let decision: String = serde_json::from_value(field("decision")).unwrap();
                let matches =
                    pattern.len() <= argv.len() && pattern.iter().zip(argv).all(|(p, a)| p == a);
                matches.then_some(decision)
            })
            .max_by_key(|d| rank(d))
    }

    #[cfg(unix)]
    #[test]
    fn a_worker_launch_allows_ledger_finish_and_forbids_ledger_add() {
        let tmp = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap();
        let teammate = roster.require("codex-sol").unwrap();
        let (_, prepared) = prepare_with_rules(tmp.path(), teammate, roster.exec_rules());
        let home = &prepared
            .env
            .iter()
            .find(|(k, _)| k == "CODEX_HOME")
            .expect("a private codex home")
            .1;
        let rules = std::fs::read_to_string(Path::new(home).join("rules/horch.rules")).unwrap();
        let allow = Some("allow".to_string());
        let forbidden = Some("forbidden".to_string());
        for (argv, want) in [
            (&["horch", "ledger", "finish"][..], &allow),
            (&["horch", "ledger", "claim"], &allow),
            (&["horch", "ledger", "progress", "step 1 done"], &allow),
            (&["horch", "ledger", "worktree", "new", "x"], &allow),
            (&["horch", "ledger", "done", "summary"], &allow),
            (&["horch", "ledger", "status"], &allow),
            (&["horch", "ledger", "show", "T-1"], &allow),
            (&["horch", "ledger", "steps"], &allow),
            (&["horch", "ledger", "pr-note", "note.md"], &allow),
            (&["horch", "context"], &allow),
            (&["horch", "ledger", "complexity"], &None),
            (
                &["horch", "ledger", "add", "t.md", "--check", "sh x"],
                &forbidden,
            ),
            (&["horch", "ledger", "add-map", "MAP.md"], &forbidden),
            (
                &["horch", "ledger", "reopen", "1", "--check", "sh x"],
                &forbidden,
            ),
            (&["horch", "ledger", "cancel", "T-1"], &None),
            (&["horch", "ledger"], &None),
            (&["horch", "done", "summary"], &allow),
        ] {
            assert_eq!(&rule_decision(&rules, argv), want, "{argv:?} in\n{rules}");
        }
    }

    #[cfg(unix)]
    fn argv_has_network(teammate: &Teammate) -> bool {
        use crate::harness::launch::{command_in, LaunchEnv, Session};
        let tmp = tempfile::tempdir().unwrap();
        let (_, prepared) = prepare_in(tmp.path(), teammate);
        let cmd = command_in(
            &LaunchEnv::for_test(),
            teammate,
            Session::Unmanaged,
            "p",
            None,
        )
        .unwrap();
        let mut argv = command_args(&cmd);
        argv.extend(prepared.extra_args.iter().cloned());
        match config_pair_value(&argv, "default_permissions") {
            Some("\"fleet_write\"") => {
                config_pair_value(&argv, "permissions.fleet_write.network.enabled") == Some("true")
            }
            Some("\":read-only\"") => false,
            other => panic!(
                "{}: unexpected profile {other:?} in {argv:?}",
                teammate.name
            ),
        }
    }

    #[cfg(unix)]
    #[test]
    fn each_codex_teammate_states_the_network_its_launch_has() {
        let roster = Roster::builtin().unwrap();
        let expected = [
            "astra-creative",
            "codex-luna",
            "codex-network",
            "codex-reviewer",
            "codex-reviewer-light",
            "codex-sol",
            "codex-swift-reviewer",
            "codex-terra",
            "orchestrator-codex",
            "visual-prototyper",
        ];
        let codex: Vec<&str> = roster
            .names()
            .into_iter()
            .filter(|n| roster.require(n).unwrap().agent == HarnessKind::Codex)
            .collect();
        assert_eq!(codex, expected, "a new codex teammate needs a row");
        for name in expected {
            let t = roster.require(name).unwrap();
            assert!(argv_has_network(t), "{name}: argv");
            assert!(launch_has_network(t), "{name}: launch_has_network");
            assert!(
                t.brief_description.contains("+ network"),
                "{name}: {:?} does not say \"+ network\"",
                t.brief_description
            );
        }
        let plan = Teammate {
            permission_mode: Some(PermissionMode::Plan),
            ..roster.require("codex-sol").unwrap().clone()
        };
        assert!(!argv_has_network(&plan));
        assert!(!launch_has_network(&plan));
    }

    #[test]
    fn a_teammates_own_sandbox_decides_its_network() {
        let with = |args: &[&str]| Teammate {
            permission_mode: Some(PermissionMode::Auto),
            args: args.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        assert!(launch_has_network(&with(&["-s", "workspace-write"])));
        assert!(!launch_has_network(&with(&[
            "-s",
            "workspace-write",
            "-c",
            "sandbox_workspace_write.network_access=false"
        ])));
        assert!(!launch_has_network(&with(&[
            "-s",
            "workspace-write",
            "--config",
            "sandbox_workspace_write.network_access=false"
        ])));
        assert!(launch_has_network(&with(&[
            "-s",
            "workspace-write",
            "-c",
            "sandbox_workspace_write.network_access=true"
        ])));
        assert!(launch_has_network(&with(&["-s", "danger-full-access"])));
        assert!(!launch_has_network(&with(&["-s", "read-only"])));
        assert!(launch_has_network(&with(&[
            "-s",
            "workspace-write",
            "--config",
            "sandbox_workspace_write.network_access=true"
        ])));
        let profile = Teammate {
            args: vec!["-c".into(), "default_permissions=\"ops\"".into()],
            ..Default::default()
        };
        assert!(launch_has_network(&profile));
        assert!(launch_has_network(&Teammate::default()));

        let with_default = |args: &[&str], force: Option<&str>| Teammate {
            harness_defaults: vec![HarnessDefault {
                harness: HarnessKind::Codex,
                base: None,
                env: Default::default(),
                args: vec![
                    "-c".into(),
                    "sandbox_workspace_write.network_access=false".into(),
                ],
                settings: None,
                config: None,
                agent_settings: None,
                force: force.map(str::to_string),
            }],
            ..with(args)
        };
        assert!(!launch_has_network(&with_default(
            &["-s", "workspace-write"],
            Some("test")
        )));
        assert!(launch_has_network(&with_default(
            &[
                "-s",
                "workspace-write",
                "-c",
                "sandbox_workspace_write.network_access=true"
            ],
            Some("test")
        )));
        assert!(launch_has_network(&with_default(
            &["-s", "workspace-write"],
            None
        )));
    }

    #[cfg(unix)]
    #[test]
    fn the_private_codex_home_is_outside_every_writable_root() {
        let roster = Roster::builtin().unwrap();
        for teammate in [roster.require("codex-sol").unwrap(), &Teammate::default()] {
            let tmp = tempfile::tempdir().unwrap();
            let (ctx, prepared) = prepare_in(tmp.path(), teammate);
            let home = Path::new(
                &prepared
                    .env
                    .iter()
                    .find(|(k, _)| k == "CODEX_HOME")
                    .expect("a private codex home")
                    .1,
            )
            .to_path_buf();
            assert!(home.join("rules/horch.rules").is_file(), "{home:?}");
            assert!(home.starts_with(&ctx.paths.data_root), "{home:?}");
            assert!(!home.starts_with(&ctx.paths.state_root), "{home:?}");
            let added = prepared
                .extra_args
                .windows(2)
                .filter(|w| w[0] == "--add-dir")
                .map(|w| Path::new(&w[1]));
            for root in added {
                assert!(!home.starts_with(root), "{home:?} is under {root:?}");
            }
        }
    }

    #[test]
    fn finishing_a_private_home_cannot_delete_the_real_one() {
        let home = fake_codex_home();
        let state = tempfile::tempdir().unwrap();
        let real = home.path().join(".codex");
        let dir = build_private_home(&real, state.path(), "codex-sol-1").unwrap();
        std::fs::write(dir.join("rules/horch.rules"), "# rules\n").unwrap();

        Rules::Private { dir: dir.clone() }.finish();

        assert!(!dir.exists(), "the private home should be gone");
        assert!(
            real.join("config.toml").is_file(),
            "the real config survived"
        );
        assert!(real.join("auth.json").is_file(), "the real auth survived");
        assert!(
            real.join("sessions").is_dir(),
            "the real sessions dir survived"
        );
        assert_eq!(
            std::fs::read_to_string(real.join("rules/default.rules")).unwrap(),
            "# the user's own\n"
        );
    }

    #[test]
    fn state_codex_invented_is_kept_rather_than_deleted() {
        let home = fake_codex_home();
        let state = tempfile::tempdir().unwrap();
        let dir =
            build_private_home(&home.path().join(".codex"), state.path(), "codex-sol-1").unwrap();
        assert!(
            stranded_entries(&dir).is_empty(),
            "a fresh overlay strands nothing"
        );

        std::fs::write(dir.join("brand_new.sqlite"), b"x").unwrap();
        assert_eq!(stranded_entries(&dir), vec!["brand_new.sqlite".to_string()]);

        Rules::Private { dir: dir.clone() }.finish();
        assert!(
            dir.join("brand_new.sqlite").is_file(),
            "stranded state must survive"
        );
    }

    #[cfg(unix)]
    fn codex_without_hooks(dir: &Path) -> PathBuf {
        let answer = r#"echo '{"id":2,"result":{"data":[{"hooks":[]}]}}'; cat"#;
        fake_codex(dir, "codex", &codex_with_empty_config(answer))
    }

    #[cfg(unix)]
    fn codex_with_empty_config(hooks: &str) -> String {
        format!(
            r#"question=$(head -n 3)
case "$question" in
*config/read*) echo '{{"id":2,"result":{{"layers":[]}}}}'; cat ;;
*) {hooks}
;;
esac"#
        )
    }

    #[cfg(unix)]
    fn prepare_in(tmp: &Path, teammate: &Teammate) -> (RuntimeContext, Prepared) {
        prepare_with_rules(tmp, teammate, &[])
    }

    #[cfg(unix)]
    fn prepare_with_rules(
        tmp: &Path,
        teammate: &Teammate,
        exec_rules: &[ExecRule],
    ) -> (RuntimeContext, Prepared) {
        prepare_with_env(tmp, teammate, exec_rules, &[])
    }

    #[cfg(unix)]
    fn prepare_with_env(
        tmp: &Path,
        teammate: &Teammate,
        exec_rules: &[ExecRule],
        extra: &[(&str, &str)],
    ) -> (RuntimeContext, Prepared) {
        let home = tmp.join("home");
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let codex = codex_without_hooks(tmp);
        let env = crate::runtime::MapEnv::new(tmp)
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_STATE_DIR", &tmp.join("state").to_string_lossy())
            .with("HORCH_CODEX_BIN", &codex.to_string_lossy());
        let env = extra
            .iter()
            .fold(env, |env, (key, value)| env.with(key, value));
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let prepared = Codex
            .prepare(
                &ctx,
                &PrepareRequest {
                    role: "codex-1",
                    exec_rules,
                    skills: None,
                    compact_window: None,
                    teammate,
                    model: "gpt-6.2-sol",
                    workdir: tmp,
                    shell_env: &[],
                    hook_spec: None,
                },
            )
            .unwrap();
        (ctx, prepared)
    }

    #[cfg(unix)]
    struct HookedPane {
        tmp: tempfile::TempDir,
        spec: PathBuf,
    }

    #[cfg(unix)]
    impl HookedPane {
        fn new(levels: serde_json::Value) -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let spec = tmp.path().join("spec \"1\".json");
            let text = serde_json::json!({
                "version": 1, "harness": "codex", "persona": "sol", "role": "codex-1",
                "record_id": "rec-1", "worker_id": "w-1", "ledger": "/l", "workdir": "/w",
                "run_limit": "codex_sandbox", "levels": levels,
            });
            std::fs::write(&spec, text.to_string()).unwrap();
            Self { tmp, spec }
        }

        fn commands(&self) -> Vec<String> {
            let horch = self.context().bins.horch_exe;
            let commands = crate::hooks::adapter::native_commands(&horch, &self.spec).unwrap();
            commands.into_iter().map(|(_, command)| command).collect()
        }

        fn context(&self) -> RuntimeContext {
            let at = |name: &str| self.tmp.path().join(name).to_string_lossy().into_owned();
            std::fs::create_dir_all(at("home/.codex")).unwrap();
            let env = crate::runtime::MapEnv::new(self.tmp.path())
                .with("HOME", &at("home"))
                .with("HORCH_STATE_DIR", &at("state"))
                .with("HORCH_CODEX_BIN", &at("codex"));
            RuntimeContext::from_env(&env).unwrap()
        }

        fn teammate() -> Teammate {
            Teammate {
                name: "sol".into(),
                model: Some("gpt-6.2-sol".into()),
                args: vec!["-c".into(), "mine=1".into()],
                ..Default::default()
            }
        }

        fn prepare(&self, codex: &str) -> Result<Prepared> {
            fake_codex(self.tmp.path(), "codex", codex);
            let request = PrepareRequest {
                role: "codex-1",
                exec_rules: &[],
                skills: None,
                compact_window: None,
                teammate: &Self::teammate(),
                model: "gpt-6.2-sol",
                workdir: self.tmp.path(),
                shell_env: &[("HORCH_WORKER_ID".into(), "w-1".into())],
                hook_spec: Some(&self.spec),
            };
            Codex.prepare(&self.context(), &request)
        }

        fn launch(&self, codex: &str) -> Vec<String> {
            let prepared = self.prepare(&codex_with_empty_config(codex)).unwrap();
            let mut teammate = Self::teammate();
            teammate.args.extend(prepared.extra_args.clone());
            let session = Session::Resume("thread-1");
            let env = LaunchEnv::for_test();
            command_args(&codex_command(&env, &teammate, session, "go", None).unwrap())
        }

        fn hook_runs(&self) -> Vec<crate::telemetry::hook_runs::HookRun> {
            let state = self.context().paths.state_root;
            crate::telemetry::hook_runs::read_all(&state).unwrap()
        }
    }

    #[cfg(unix)]
    fn session_hook(key: &str, command: &str) -> serde_json::Value {
        serde_json::json!({
            "key": key, "source": "sessionFlags", "sourcePath": "/<session-flags>/config.toml",
            "currentHash": "sha256:now", "trustStatus": "untrusted", "enabled": true,
            "command": command,
        })
    }

    #[cfg(unix)]
    fn codex_that_lists(hooks: serde_json::Value) -> String {
        let answer = serde_json::json!({"id": 2, "result": {"data": [{"hooks": hooks}]}});
        format!("cat <<'ANSWER'\n{answer}\nANSWER\ncat")
    }

    fn hook_pairs(args: &[String]) -> Vec<&str> {
        args.windows(2)
            .filter(|pair| pair[0] == "-c")
            .map(|pair| pair[1].as_str())
            .filter(|pair| pair.starts_with("hooks.") || pair.starts_with("features.hooks"))
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_adds_and_trusts_the_horch_hook_after_the_args_of_the_teammate() {
        let pane = HookedPane::new(serde_json::json!({
            "base": {"turn_end": [{"use": "turn-gate"}]}, "teammate": {},
        }));
        let command = &pane.commands()[0];
        let session_start = crate::hooks::adapter::session_start_command(
            &pane.context().bins.horch_exe,
            Some("w-1"),
            None,
        );
        let args = pane.launch(&codex_that_lists(serde_json::json!([
            session_hook("ours", command),
            session_hook("changed", &format!("{command}; touch /tmp/x")),
            session_hook("session", &session_start),
        ])));
        let trust = |runs| format!("{{trusted_hash=\"sha256:now\",enabled={runs}}}");
        let pairs = hook_pairs(&args);
        let stop = format!(
            "hooks.Stop=[{{hooks=[{{type=\"command\",command={},timeout=15}}]}},",
            toml_string(command)
        );
        assert!(
            pairs.iter().any(|pair| pair.starts_with(&stop)),
            "{pairs:?}"
        );
        let starts: Vec<_> = pairs
            .iter()
            .filter(|pair| pair.starts_with("hooks.SessionStart="))
            .collect();
        assert_eq!(starts.len(), 1, "{pairs:?}");
        assert!(
            starts[0].contains(&toml_string(&session_start)),
            "{starts:?}"
        );
        assert!(
            starts[0].contains(" hook record --harness codex --event session_start "),
            "{starts:?}"
        );
        let state = format!(
            "hooks.state={{\"ours\"={},\"changed\"={},\"session\"={}}}",
            trust(true),
            trust(false),
            trust(true)
        );
        assert_eq!(pairs.last().copied(), Some(state.as_str()));
        let place = |found: &dyn Fn(&str) -> bool| args.iter().position(|arg| found(arg)).unwrap();
        let own = place(&|arg| arg == "mine=1");
        let hook = place(&|arg| arg.starts_with("hooks.Stop="));
        assert!(own < hook && hook < place(&|arg| arg == "thread-1"));
        assert!(pane.hook_runs().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_adds_session_start_and_the_events_declared_by_the_pane() {
        let gate = serde_json::json!({"turn_end": [{"use": "turn-gate"}]});
        let guard = serde_json::json!([{"id": "guard", "run": ["/bin/true"]}]);
        let both = serde_json::json!({"pre_tool": guard, "post_tool": guard});
        let ledger_only = serde_json::json!({"pre_finish": [{"use": "rust-format"}]});
        for (base, teammate, expected) in [
            (gate.clone(), serde_json::json!({}), vec!["hooks.Stop"]),
            (
                gate,
                both,
                vec!["hooks.PostToolUse", "hooks.PreToolUse", "hooks.Stop"],
            ),
            (ledger_only, serde_json::json!({}), vec![]),
        ] {
            let pane = HookedPane::new(serde_json::json!({"base": base, "teammate": teammate}));
            let args = pane.launch(&codex_that_lists(serde_json::json!([])));
            let pairs = hook_pairs(&args);
            let events: Vec<&str> = pairs
                .iter()
                .filter(|pair| pair.contains(" hook run --spec "))
                .map(|pair| pair.split_once('=').unwrap().0)
                .collect();
            assert_eq!(events, expected);
            assert!(pairs
                .iter()
                .any(|pair| pair.starts_with("hooks.SessionStart=")
                    && pair.contains(" hook session-start ")
                    && pair.contains(" hook record --harness codex --event session_start ")));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_project_config_that_changes_during_the_check_refuses_the_launch() {
        let answers = |change: &str| {
            format!(
                r#"question=$(head -n 3)
case "$question" in
*config/read*) echo '{{"id":2,"result":{{"layers":[]}}}}' ;;
*) {change}; echo '{{"id":2,"result":{{"data":[{{"hooks":[]}}]}}}}' ;;
esac
cat"#
            )
        };
        for (change, is_refused) in [
            ("true", false),
            ("echo 'model = 1' >>.codex/config.toml", true),
            ("mv .codex/config.toml .codex/moved", true),
            ("mkdir .codex/rules; touch .codex/rules/a.rules", true),
        ] {
            let pane = HookedPane::new(serde_json::json!({"base": {}, "teammate": {}}));
            let folder = pane.tmp.path().join(".codex");
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("config.toml"), "").unwrap();
            let said = pane.prepare(&answers(change)).err().map(|e| e.to_string());
            assert_eq!(said.is_some(), is_refused, "{change}: {said:?}");
            assert!(said.is_none_or(|s| s.contains("changed")), "{change}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_hook_listing_that_takes_6_s_keeps_the_horch_hook_on() {
        let pane = HookedPane::new(serde_json::json!({
            "base": {"turn_end": [{"use": "turn-gate"}]}, "teammate": {},
        }));
        let hooks = serde_json::json!([session_hook("ours", &pane.commands()[0])]);
        let args = pane.launch(&format!("sleep 6\n{}", codex_that_lists(hooks)));
        assert_eq!(
            hook_pairs(&args).last(),
            Some(&r#"hooks.state={"ours"={trusted_hash="sha256:now",enabled=true}}"#)
        );
        assert!(pane.hook_runs().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_listing_switches_all_hooks_off_and_records_1_error_of_vet() {
        use crate::telemetry::hook_runs::HookOutcome;
        let pane = HookedPane::new(serde_json::json!({
            "base": {"turn_end": [{"use": "turn-gate"}]}, "teammate": {},
        }));
        let args = pane.launch("exit 3");
        assert_eq!(hook_pairs(&args).last(), Some(&"features.hooks=false"));
        let runs = pane.hook_runs();
        let [run] = runs.as_slice() else {
            panic!("{runs:?}");
        };
        assert_eq!(
            (run.hook.as_str(), run.outcome),
            ("vet", HookOutcome::Error)
        );
        assert_eq!(run.harness, Some(HarnessKind::Codex));
        assert_eq!(run.persona.as_deref(), Some("sol"));
        assert_eq!(run.worker_id.as_deref(), Some("w-1"));
    }

    #[cfg(unix)]
    #[test]
    fn a_spec_that_horch_cannot_read_keeps_resume_and_journal_hooks() {
        let pane = HookedPane::new(serde_json::json!({"base": {}, "teammate": {}}));
        std::fs::write(&pane.spec, "{").unwrap();
        let args = pane.launch(&codex_that_lists(serde_json::json!([])));
        let runs = |pair: &&str| pair.contains(" hook run --spec ");
        assert!(!hook_pairs(&args).iter().any(runs), "{args:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_trusts_its_own_journal_hooks_and_no_changed_one() {
        let pane = HookedPane::new(serde_json::json!({"base": {}, "teammate": {}}));
        let args = pane.launch(&codex_that_lists(serde_json::json!([])));
        let start = hook_pairs(&args)
            .into_iter()
            .find_map(|pair| pair.strip_prefix("hooks.SessionStart="))
            .unwrap();
        let quoted = start
            .split("command=")
            .find(|part| part.contains(" hook record --harness codex --event session_start "))
            .unwrap();
        let command = quoted.rsplit_once(",async=true").unwrap().0;
        let command: String = serde_json::from_str(command).unwrap();
        assert!(command.contains(" hook record --harness codex --event session_start "));
        let args = pane.launch(&codex_that_lists(serde_json::json!([
            session_hook("ours", &command),
            session_hook("changed", &format!("{command}; touch /tmp/x")),
        ])));
        let state = hook_pairs(&args).pop().unwrap().to_string();
        assert!(
            state.contains("\"ours\"={trusted_hash=\"sha256:now\",enabled=true}"),
            "{state}"
        );
        assert!(
            state.contains("\"changed\"={trusted_hash=\"sha256:now\",enabled=false}"),
            "{state}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn w2_a_launch_sets_the_fleet_variables_in_the_shell_policy() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let codex = codex_without_hooks(tmp.path());
        let env = crate::runtime::MapEnv::new(tmp.path())
            .with("HOME", &home.to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            )
            .with("HORCH_CODEX_BIN", &codex.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let shell_env = [
            ("HORCH_RECORD_ID".to_string(), "r-1".to_string()),
            ("HERDR_PANE_ID".to_string(), "w1:p2".to_string()),
            ("HORCH_TASK".to_string(), "say \"hi\"\nnow".to_string()),
            ("BAD KEY".to_string(), "x".to_string()),
        ];
        let prepared = Codex
            .prepare(
                &ctx,
                &PrepareRequest {
                    role: "codex-1",
                    exec_rules: &[],
                    skills: None,
                    compact_window: None,
                    teammate: &Teammate::default(),
                    model: "gpt-6.2-sol",
                    workdir: tmp.path(),
                    shell_env: &shell_env,
                    hook_spec: None,
                },
            )
            .unwrap();
        let pairs: Vec<&str> = prepared
            .extra_args
            .windows(2)
            .filter(|w| w[0] == "-c" && w[1].starts_with("shell_environment_policy."))
            .map(|w| w[1].as_str())
            .collect();
        assert_eq!(
            pairs,
            [
                r#"shell_environment_policy.set.HORCH_RECORD_ID="r-1""#,
                r#"shell_environment_policy.set.HERDR_PANE_ID="w1:p2""#,
                r#"shell_environment_policy.set.HORCH_TASK="say \"hi\"\nnow""#,
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_gets_exactly_the_state_root_as_a_writable_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let teammate = Teammate::default();
        let (ctx, prepared) = prepare_in(tmp.path(), &teammate);
        assert_eq!(ctx.paths.state_root, tmp.path().join("state"));
        let hooks_at = prepared
            .extra_args
            .iter()
            .position(|arg| arg.starts_with("hooks."));
        assert_eq!(
            prepared.extra_args[..hooks_at.unwrap() - 1],
            [
                "--add-dir",
                tmp.path().join("state").to_str().unwrap(),
                "-c",
                "features.network_proxy.enabled=true",
                "-c",
                "features.network_proxy.domains={\"*\"=\"allow\"}",
                "-c",
                "features.network_proxy.allow_local_binding=true",
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_teammates_own_add_dir_still_applies() {
        let tmp = tempfile::tempdir().unwrap();
        let mut teammate = Teammate {
            model: Some("gpt-6.2-sol".into()),
            args: vec!["--add-dir".into(), "/teammate/own".into()],
            ..Default::default()
        };
        let (ctx, prepared) = prepare_in(tmp.path(), &teammate);
        teammate.args.extend(prepared.extra_args.iter().cloned());
        let cmd = codex_command(
            &super::super::LaunchEnv::for_test(),
            &teammate,
            Session::Unmanaged,
            "P",
            None,
        )
        .unwrap();
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let dirs: Vec<&str> = args
            .windows(2)
            .filter(|w| w[0] == "--add-dir")
            .map(|w| w[1].as_str())
            .collect();
        let state = ctx.paths.state_root.to_string_lossy().into_owned();
        assert_eq!(dirs, vec!["/teammate/own", state.as_str()]);
        assert_eq!(args.last().map(String::as_str), Some("P"));
    }

    #[cfg(unix)]
    fn fleet_dirs(teammate: &Teammate, config: Option<&str>) -> Vec<String> {
        let files: Vec<_> = config
            .map(|text| ("config.toml", text))
            .into_iter()
            .collect();
        fleet_dirs_with(teammate, &files)
    }

    fn fleet_dirs_with(teammate: &Teammate, files: &[(&str, &str)]) -> Vec<String> {
        let tmp = tempfile::tempdir().unwrap();
        if !files.is_empty() {
            let dir = tmp.path().join("home").join(".codex");
            std::fs::create_dir_all(&dir).unwrap();
            for (name, text) in files {
                std::fs::write(dir.join(name), text).unwrap();
            }
        }
        let (_, prepared) = prepare_in(tmp.path(), teammate);
        let roots = format!("permissions.{FLEET_WRITE_PROFILE}.workspace_roots=");
        prepared
            .extra_args
            .windows(2)
            .filter_map(|w| match w[0].as_str() {
                "--add-dir" => Some(w[1].clone()),
                "-c" if write_profile_form(teammate) => w[1].strip_prefix(&roots).map(String::from),
                _ => None,
            })
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn the_state_root_is_added_only_for_a_workspace_write_sandbox() {
        use crate::roster::PermissionMode::*;
        for (mode, expect) in [
            (Some(Plan), false),
            (Some(AcceptEdits), true),
            (Some(Auto), true),
            (Some(BypassPermissions), false),
            (None, true),
        ] {
            let teammate = Teammate {
                permission_mode: mode,
                ..Default::default()
            };
            assert_eq!(
                fleet_dirs(&teammate, None).len(),
                usize::from(expect),
                "permission_mode {mode:?}"
            );
        }
    }

    #[cfg(unix)]
    fn config_pairs(teammate: &Teammate) -> (String, Vec<String>) {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, prepared) = prepare_in(tmp.path(), teammate);
        let pairs = prepared
            .extra_args
            .windows(2)
            .filter(|w| w[0] == "-c")
            .map(|w| w[1].clone())
            .filter(|pair| !pair.starts_with("hooks."))
            .collect();
        (ctx.paths.state_root.to_string_lossy().into_owned(), pairs)
    }

    fn read_only_entries(state: &str) -> String {
        [
            "skill-bundles",
            "pi",
            "prime",
            "claude",
            "codex",
            "broker-hooks",
            "browser-bin",
            "channels",
            "report",
            "mail",
            "messages",
            "telemetry",
        ]
        .map(|name| format!("\"{state}/{name}\"=\"read\""))
        .join(",")
    }

    #[test]
    fn a_write_pane_and_its_check_open_no_socket_and_write_no_file_of_the_closed_folder() {
        let state = Path::new("/s/horch");
        let closed = crate::messaging::broker::closed_folder(state).unwrap();
        let args = sandbox_args(state, Path::new("/w"));
        for key in ["network.unix_sockets", "workspace_roots"] {
            let key = format!("permissions.fleet_write.{key}=");
            let table = args.iter().find_map(|arg| arg.strip_prefix(&key)).unwrap();
            let folders: Vec<&str> = table.split('"').skip(1).step_by(2).collect();
            let open: Vec<&&str> = folders.iter().filter(|name| **name != "allow").collect();
            assert!(!open.is_empty(), "{table}");
            for folder in open {
                assert!(!closed.starts_with(folder), "{table}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_denies_no_read_so_codex_runs_its_plain_horch_commands_outside_the_sandbox() {
        use crate::roster::PermissionMode::*;
        for mode in [Plan, AcceptEdits, Auto] {
            let teammate = Teammate {
                permission_mode: Some(mode),
                ..Default::default()
            };
            let (_, pairs) = config_pairs(&teammate);
            let filesystem = pairs
                .iter()
                .find(|pair| pair.starts_with("permissions.fleet_write.filesystem="))
                .unwrap();
            assert!(!filesystem.contains("=\"none\""), "{mode:?}: {filesystem}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_write_launch_makes_the_read_only_state_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let teammate = Teammate {
            permission_mode: Some(crate::roster::PermissionMode::Auto),
            ..Default::default()
        };
        let (ctx, _prepared) = prepare_in(tmp.path(), &teammate);
        for name in [
            "skill-bundles",
            "broker-hooks",
            "pi",
            "claude",
            "channels",
            "report",
            "mail",
            "messages",
            "telemetry",
        ] {
            assert!(ctx.paths.state_root.join(name).is_dir(), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn write_and_plan_launches_define_the_fleet_write_profile() {
        use crate::roster::PermissionMode::*;
        for mode in [Plan, AcceptEdits, Auto] {
            let teammate = Teammate {
                permission_mode: Some(mode),
                ..Default::default()
            };
            let (state, got) = config_pairs(&teammate);
            let ledger = Path::new(&state)
                .parent()
                .unwrap()
                .join("home")
                .join(".horch");
            let mut closed = BTreeSet::from([resolve_from(None, &ledger).unwrap(), ledger]);
            closed.extend(ledger_files(&Path::new(&state).join(STATE_DB)));
            let closed: Vec<String> = closed
                .iter()
                .map(|dir| format!("\"{}\"=\"read\"", dir.display()))
                .collect();
            assert_eq!(
                got,
                vec![
                    "permissions.fleet_write.extends=\":workspace\"".to_string(),
                    format!(
                        "permissions.fleet_write.filesystem={{\":project_roots\"={{\".\"=\"write\",\
                         \".git\"=\"write\",\".agents\"=\"write\",\".aws\"=\"write\"}},\
                         \":slash_tmp\"=\"read\",\":tmpdir\"=\"read\",{},{}}}",
                        read_only_entries(&state),
                        closed.join(",")
                    ),
                    format!(
                        "permissions.fleet_write.workspace_roots={{\"{state}\"=true,\"{state}/tmp\"=true}}"
                    ),
                    "permissions.fleet_write.network.enabled=true".to_string(),
                    "features.network_proxy.enabled=true".to_string(),
                    "permissions.fleet_write.network.domains={\"*\"=\"allow\"}".to_string(),
                    "permissions.fleet_write.network.allow_local_binding=true".to_string(),
                    format!(
                        "permissions.fleet_write.network.unix_sockets={{\"{state}/tmp\"=\"allow\"}}"
                    ),
                    format!("shell_environment_policy.set.TMPDIR=\"{state}/tmp/codex-1\""),
                ],
                "permission_mode {mode:?}"
            );
        }
        for mode in [Some(BypassPermissions), None] {
            let teammate = Teammate {
                permission_mode: mode,
                ..Default::default()
            };
            let (_, pairs) = config_pairs(&teammate);
            assert!(
                !pairs.iter().any(|pair| pair.starts_with("permissions.")),
                "permission_mode {mode:?}: {pairs:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_write_pane_tmpdir_is_inside_its_granted_root() {
        let tmp = tempfile::tempdir().unwrap();
        let (_ctx, prepared) = prepare_in(
            tmp.path(),
            &Teammate {
                permission_mode: Some(crate::roster::PermissionMode::Auto),
                ..Default::default()
            },
        );
        let value = |key: &str| -> String {
            let pair = prepared
                .extra_args
                .iter()
                .find_map(|a| a.strip_prefix(key))
                .unwrap_or_else(|| panic!("{key} missing"));
            let first = pair.split("=true").next().unwrap();
            serde_json::from_str::<String>(first).unwrap()
        };
        let root = PathBuf::from(value("permissions.fleet_write.workspace_roots={"));
        let tmpdir = PathBuf::from(value("shell_environment_policy.set.TMPDIR="));
        assert!(tmpdir.starts_with(&root), "{tmpdir:?} not in {root:?}");
        assert!(tmpdir.is_dir());
    }

    #[test]
    fn the_land_step_sandbox_opens_only_the_sockets_of_the_pane_temp_folders() {
        let state = Path::new("/s/horch");
        let tmp = pane_tmpdir(state, "codex-1");
        let open = tmp.parent().unwrap().display();
        let sockets =
            format!("permissions.fleet_write.network.unix_sockets={{\"{open}\"=\"allow\"}}");
        let args = sandbox_args(state, Path::new("/w"));
        for pair in ["features.network_proxy.enabled=true", &sockets] {
            assert!(args.iter().any(|a| a == pair), "{pair} not in {args:?}");
        }
    }

    #[test]
    fn the_land_step_sandbox_keeps_the_state_root_only() {
        let args = sandbox_args(Path::new("/s/horch"), Path::new("/w"));
        let roots =
            "permissions.fleet_write.workspace_roots={\"/s/horch\"=true,\"/s/horch/tmp\"=true}";
        assert!(args.iter().any(|a| a == roots), "{args:?}");
        let filesystem = args
            .iter()
            .find(|a| a.starts_with("permissions.fleet_write.filesystem="))
            .unwrap();
        assert!(
            filesystem.contains(&read_only_entries("/s/horch")),
            "{filesystem}"
        );
    }

    #[test]
    fn a_write_pane_reads_and_never_writes_the_git_config_of_its_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = |folder: &Path| {
            let args = sandbox_args(Path::new("/s/horch"), folder);
            let mut found = args.into_iter();
            found
                .find(|a| a.starts_with("permissions.fleet_write.filesystem="))
                .unwrap()
        };
        let (checkout, worktree) = (tmp.path().join("checkout"), tmp.path().join("worktree"));
        std::fs::create_dir_all(checkout.join(".git")).unwrap();
        std::fs::write(checkout.join(".git/config"), "").unwrap();
        std::fs::create_dir(&worktree).unwrap();
        std::fs::write(worktree.join(".git"), "gitdir: /elsewhere\n").unwrap();

        let module = checkout.join(".git/modules/group/name");
        let nested = module.join("modules/inner");
        for folder in [&module, &nested] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("HEAD"), "").unwrap();
        }
        let protected = profile(&checkout);
        for folder in [&module, &nested] {
            for name in ["config", "config.worktree"] {
                let file = toml_string(&folder.join(name).to_string_lossy());
                assert!(
                    protected.contains(&format!("{file}=\"read\"")),
                    "{file}: {protected}"
                );
            }
        }
        assert!(protected.contains("\".git\"=\"write\""), "{protected}");
        for name in ["config", "config.worktree"] {
            let file = toml_string(&checkout.join(".git").join(name).to_string_lossy());
            assert!(
                protected.contains(&format!("{file}=\"read\"")),
                "{protected}"
            );
        }
        for folder in [&worktree, tmp.path()] {
            let open = profile(folder);
            assert!(!open.contains(".git/config"), "{open}");
        }
    }

    fn filesystem_for(folder: &Path) -> String {
        let mut args = sandbox_args(Path::new("/s/horch"), folder).into_iter();
        args.find(|a| a.starts_with("permissions.fleet_write.filesystem="))
            .unwrap()
    }

    fn git_in(folder: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    #[test]
    fn a_write_pane_only_reads_the_config_of_a_git_folder_beside_its_files() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let (project, folder) = (top.join("project"), top.join("project/data"));
        std::fs::create_dir(&project).unwrap();
        let place = format!("--separate-git-dir={}", folder.display());
        git_in(&top, &["init", "--quiet", &place, "project"]);
        let made = filesystem_for(&project);
        assert!(made.contains("\".git\"=\"read\""), "{made}");
        for name in ["config", "config.worktree"] {
            let file = toml_string(&folder.join(name).to_string_lossy());
            assert!(made.contains(&format!("{file}=\"read\"")), "{made}");
        }
    }

    #[test]
    fn a_write_pane_only_reads_the_config_of_each_worktree_when_git_uses_it() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().canonicalize().unwrap();
        git_in(&project, &["init", "--quiet"]);
        git_in(
            &project,
            &["commit", "--quiet", "--allow-empty", "-m", "base"],
        );
        git_in(&project, &["worktree", "add", "--quiet", "other"]);
        let file = project.join(".git/worktrees/other/config.worktree");
        let entry = format!("{}=\"read\"", toml_string(&file.to_string_lossy()));
        assert!(!filesystem_for(&project).contains(&entry));
        git_in(&project, &["config", "extensions.worktreeConfig", "true"]);
        let made = filesystem_for(&project);
        assert!(made.contains(&entry), "{made}");
    }

    #[cfg(unix)]
    fn profile_of(cwd: &Path, state: &Path, ledger: &Path) -> (String, String) {
        let env = crate::runtime::MapEnv::new(cwd).with("HOME", cwd.join("home").to_str().unwrap());
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        ctx.paths.state_root = state.to_path_buf();
        ctx.paths.ledger_db = ledger.to_path_buf();
        let mut prepared = Prepared::default();
        profile_form_args(&ctx, "codex-1", &cwd.join("project"), &mut prepared).unwrap();
        let value = |key: &str| {
            let key = format!("permissions.fleet_write.{key}=");
            let found = prepared
                .extra_args
                .iter()
                .find_map(|a| a.strip_prefix(&key));
            found.unwrap().to_string()
        };
        (value("workspace_roots"), value("filesystem"))
    }

    #[cfg(unix)]
    fn ledger_layouts(cwd: &Path) -> Vec<(PathBuf, Vec<PathBuf>)> {
        let (state, project, db) = (cwd.join("state"), cwd.join("project"), cwd.join("db"));
        for dir in [&state, &project, &db] {
            std::fs::create_dir(dir).unwrap();
        }
        std::fs::write(state.join(STATE_DB), "").unwrap();
        std::os::unix::fs::symlink(&db, state.join("alias")).unwrap();
        std::os::unix::fs::symlink("../db/linked.sqlite3", state.join("linked.sqlite3")).unwrap();
        let files = |folder: &Path, name: &str| {
            let mut files = ["", "-wal", "-shm", "-journal"]
                .map(|suffix| folder.join(format!("{name}{suffix}")))
                .to_vec();
            files.push(folder.join("evidence"));
            files
        };
        let linked = [files(&state, "linked.sqlite3"), vec![db.clone()]].concat();
        vec![
            (
                cwd.join("home/.horch/l.sqlite3"),
                vec![cwd.join("home/.horch")],
            ),
            (state.join("db/l.sqlite3"), vec![state.join("db")]),
            (state.join("../db/l.sqlite3"), vec![db.clone()]),
            (
                PathBuf::from("db/nested/l.sqlite3"),
                vec![db.join("nested")],
            ),
            (state.join("l.sqlite3"), files(&state, "l.sqlite3")),
            (state.join(STATE_DB), files(&state, STATE_DB)),
            (project.join("l.sqlite3"), files(&project, "l.sqlite3")),
            (cwd.join("l.sqlite3"), files(cwd, "l.sqlite3")),
            (state.join("alias/l.sqlite3"), vec![state.join("alias"), db]),
            (state.join("linked.sqlite3"), linked),
        ]
    }

    #[cfg(unix)]
    #[test]
    fn the_task_ledger_is_read_only_in_a_pane_wherever_it_is() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = tmp.path().canonicalize().unwrap();
        let state = cwd.join("state");
        for (ledger, closed) in ledger_layouts(&cwd) {
            let (roots, filesystem) = profile_of(&cwd, &state, &ledger);
            let state = state.display();
            assert_eq!(
                roots,
                format!("{{\"{state}\"=true,\"{state}/tmp\"=true}}"),
                "{ledger:?}"
            );
            for path in closed {
                let entry = format!(",\"{}\"=\"read\"", path.display());
                assert_eq!(
                    filesystem.matches(&entry).count(),
                    1,
                    "{ledger:?}: {entry} in {filesystem}"
                );
            }
            assert!(
                !filesystem.contains(&format!("\"{state}\"=\"read\"")),
                "{filesystem}"
            );
        }
    }

    #[test]
    fn session_records_in_the_state_root_are_read_only_for_a_pane_and_its_check() {
        let state = tempfile::tempdir().unwrap();
        let profile = || sandbox_args(state.path(), Path::new("/w")).join(" ");
        let records = state.path().join("ledger.sqlite3");
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let entry = format!("\"{}{suffix}\"=\"read\"", records.display());
            assert!(profile().contains(&entry), "{entry}");
        }
        let old_records = state.path().join("-work-alpha.json");
        std::fs::write(&old_records, "[]").unwrap();
        let entry = format!("\"{}\"=\"read\"", old_records.display());
        assert!(profile().contains(&entry), "{entry}");
    }

    #[test]
    fn the_pane_tmpdir_is_made_and_stays_under_the_state_root() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, _prepared) = prepare_in(
            tmp.path(),
            &Teammate {
                permission_mode: Some(crate::roster::PermissionMode::Auto),
                ..Default::default()
            },
        );
        assert!(ctx.paths.state_root.join("tmp/codex-1").is_dir());
        assert_eq!(
            pane_tmpdir(Path::new("/s"), "../a b/c"),
            PathBuf::from("/s/tmp/___a_b_c")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_legacy_read_only_launch_names_the_state_root_for_a_later_switch() {
        let legacy = Teammate {
            args: vec!["-s".into(), "read-only".into()],
            ..Default::default()
        };
        let (state, got) = config_pairs(&legacy);
        assert_eq!(
            got,
            [
                format!("sandbox_workspace_write.writable_roots=[\"{state}\"]"),
                "features.network_proxy.enabled=true".to_string(),
                "features.network_proxy.domains={\"*\"=\"allow\"}".to_string(),
                "features.network_proxy.allow_local_binding=true".to_string(),
            ]
        );
        let own = Teammate {
            args: vec![
                "-s".into(),
                "read-only".into(),
                "-c".into(),
                "sandbox_workspace_write.writable_roots=[\"/own\"]".into(),
            ],
            ..Default::default()
        };
        assert!(config_pairs(&own).1.is_empty());
    }

    #[test]
    fn a_plan_pane_launches_with_the_read_only_profile() {
        use crate::roster::PermissionMode::Plan;
        let argv = |args: Vec<&str>| -> Vec<String> {
            let teammate = Teammate {
                model: Some("gpt-6.2-sol".into()),
                permission_mode: Some(Plan),
                args: args.into_iter().map(String::from).collect(),
                ..Default::default()
            };
            codex_command(
                &super::super::LaunchEnv::for_test(),
                &teammate,
                Session::Unmanaged,
                "P",
                None,
            )
            .unwrap()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
        };
        let plain = argv(vec![]);
        let at = plain
            .iter()
            .position(|a| a == "default_permissions=\":read-only\"");
        let at = at.expect("the read-only profile");
        assert_eq!(plain[at - 1], "-c");
        assert_eq!(plain[at + 1..at + 3], ["-a", "on-request"]);
        assert!(!plain.iter().any(|a| a == "-s" || a == "read-only"));
        let own = argv(vec!["--sandbox", "workspace-write"]);
        assert!(own.windows(2).any(|w| w == ["-s", "read-only"]));
        assert!(!own.iter().any(|a| a.starts_with("default_permissions")));
    }

    #[test]
    fn a_default_permissions_profile_gives_its_sandbox() {
        let with = |args: Vec<&str>, config: Option<&str>| {
            let t = Teammate {
                args: args.into_iter().map(String::from).collect(),
                ..Default::default()
            };
            launch_sandbox(&t, || config.map(ConfigLayers::base))
        };
        assert_eq!(
            with(vec!["-c", "default_permissions=\":read-only\""], None).as_deref(),
            Some("read-only")
        );
        assert_eq!(
            with(vec![], Some("default_permissions = \":workspace\"\n")).as_deref(),
            Some("workspace-write")
        );
        assert_eq!(
            with(vec![], Some("default_permissions = \"mine\"\n")).as_deref(),
            Some("mine")
        );
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn w3_sandbox_flags_beat_config_pairs_beat_the_config_file() {
        let sandbox = |args: &[&str], config: Option<&str>| {
            let t = Teammate {
                args: strings(args),
                ..Default::default()
            };
            launch_sandbox(&t, || config.map(ConfigLayers::base))
        };
        let cfg = Some("sandbox_mode = \"read-only\"\n");
        assert_eq!(sandbox(&[], cfg).as_deref(), Some("read-only"));
        assert_eq!(sandbox(&[], None), None);
        let pair = ["-c", "sandbox_mode=\"workspace-write\""];
        assert_eq!(sandbox(&pair, cfg).as_deref(), Some("workspace-write"));
        assert_eq!(
            sandbox(&["-c", "model=\"x\""], cfg).as_deref(),
            Some("read-only")
        );
        assert_eq!(sandbox(&["-c"], cfg).as_deref(), Some("read-only"));
        assert_eq!(sandbox(&["-c", "nokey"], cfg).as_deref(), Some("read-only"));
        for flag in [
            &["-s", "danger-full-access"][..],
            &["--sandbox=danger-full-access"],
        ] {
            let mut args = strings(flag);
            args.extend(strings(&pair));
            let t = Teammate {
                args,
                ..Default::default()
            };
            assert_eq!(
                launch_sandbox(&t, || None).as_deref(),
                Some("danger-full-access"),
                "{flag:?}"
            );
        }
        assert_eq!(
            sandbox(&["--sandbox", "a", "-s", "b"], None).as_deref(),
            Some("b")
        );
        for (alias, mode) in [
            ("--full-auto", "workspace-write"),
            ("--approve-for-me", "workspace-write"),
            ("--not-so-yolo", "workspace-write"),
            ("--yolo", "danger-full-access"),
            (
                "--dangerously-bypass-approvals-and-sandbox",
                "danger-full-access",
            ),
        ] {
            assert_eq!(sandbox(&[alias], cfg).as_deref(), Some(mode), "{alias}");
        }
        assert_eq!(
            sandbox(&["--config", "sandbox_mode=x"], None).as_deref(),
            Some("x")
        );
    }

    #[test]
    fn w3_args_profile_and_config_pairs_scan_the_argv() {
        assert_eq!(args_profile(&strings(&["-p", "fleet"])), Some("fleet"));
        assert_eq!(
            args_profile(&strings(&["--profile", "a", "-p", "b"])),
            Some("a")
        );
        assert_eq!(args_profile(&strings(&["x", "--profile=zed"])), Some("zed"));
        assert_eq!(args_profile(&strings(&["-p"])), None);
        assert_eq!(args_profile(&strings(&["--search"])), None);

        let argv = strings(&[
            "-c", "k=1", "--model", "m", "--config", " k = 2 ", "-c", "other=3",
        ]);
        assert_eq!(config_pair_value(&argv, "k"), Some("2"));
        assert_eq!(config_pair_value(&argv, "other"), Some("3"));
        assert_eq!(config_pair_value(&argv, "absent"), None);
        assert_eq!(config_pair_value(&strings(&["k=9"]), "k"), None);
        assert_eq!(
            config_pair_value(&strings(&["-c", "nopair"]), "nopair"),
            None
        );
    }

    #[test]
    fn w3_toml_scanners_read_entries_and_scalars() {
        let text = "top = 1_000 # note\n\
                    [tbl]\n\
                    \"quoted\" = 'x'\n\
                    # whole-line comment\n\
                    \n\
                    [[arr]]\n\
                    skipped = true\n\
                    [a.\"b\"]\n\
                    c = \"has # inside\"\n\
                    no_equals_here\n";
        assert_eq!(
            toml_entries(text),
            vec![
                ("top".to_string(), "1_000".to_string()),
                ("tbl.quoted".to_string(), "'x'".to_string()),
                ("a.b.c".to_string(), "\"has # inside\"".to_string()),
            ]
        );
        assert_eq!(toml_scalar(" \"abc\" "), "abc");
        assert_eq!(toml_scalar("'abc'"), "abc");
        assert_eq!(toml_scalar("1_000"), "1000");
        assert_eq!(toml_scalar("-5"), "-5");
        assert_eq!(toml_scalar("true"), "true");
        assert_eq!(toml_scalar("\"open"), "\"open");
    }

    #[test]
    fn w3_the_permissions_menu_skips_lines_that_are_not_numbered_items() {
        let screen = format!(
            "{PERMISSIONS_MENU_TITLE}\n\n  1. Read Only (current)  detail\n  note. not an item\n  x1. bad\n› 2. Default\n  3. Full Access\n"
        );
        let m = parse_permissions_menu(&screen).unwrap();
        assert_eq!(m.items, ["Read Only", "Default", "Full Access"]);
        assert_eq!(m.cursor_label(), Some("Default"));
        assert!(parse_permissions_menu(&format!("{PERMISSIONS_MENU_TITLE}\n  1. A\n")).is_none());
    }

    #[test]
    fn a_writable_root_is_quoted_as_a_toml_string() {
        assert_eq!(toml_string("/a/b"), "\"/a/b\"");
        assert_eq!(toml_string("/a\"b\\c"), "\"/a\\\"b\\\\c\"");
    }

    #[test]
    fn toml_string_escapes_control_characters() {
        assert_eq!(toml_string("a\n\t\0\u{7f}b"), r#""a\n\t\u0000\u007Fb""#);
    }

    #[cfg(unix)]
    #[test]
    fn a_teammates_own_sandbox_args_decide_the_state_root() {
        use crate::roster::PermissionMode::*;
        for (mode, args, expect) in [
            (None, vec!["-s", "read-only"], false),
            (None, vec!["--sandbox=read-only"], false),
            (None, vec!["-c", "sandbox_mode=\"read-only\""], false),
            (
                None,
                vec!["--dangerously-bypass-approvals-and-sandbox"],
                false,
            ),
            (None, vec!["--full-auto"], true),
            (Some(Plan), vec!["--sandbox", "workspace-write"], true),
            (Some(Auto), vec!["-s", "danger-full-access"], false),
            (Some(Auto), vec![], true),
            (Some(AcceptEdits), vec![], true),
            (None, vec!["--approve-for-me"], true),
        ] {
            let teammate = Teammate {
                permission_mode: mode,
                args: args.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            };
            assert_eq!(
                fleet_dirs(&teammate, None).len(),
                usize::from(expect),
                "permission_mode {mode:?} args {args:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_operator_config_sandbox_decides_when_the_argv_sets_none() {
        let plain = Teammate::default();
        assert!(fleet_dirs(&plain, Some("sandbox_mode = \"read-only\"\n")).is_empty());
        assert_eq!(
            fleet_dirs(&plain, Some("sandbox_mode = \"workspace-write\"\n")).len(),
            1
        );
        let profiled = Teammate {
            args: vec!["-p".into(), "ro".into()],
            ..Default::default()
        };
        let files = [
            ("config.toml", "sandbox_mode = \"workspace-write\"\n"),
            ("ro.config.toml", "sandbox_mode = \"read-only\"\n"),
        ];
        assert!(fleet_dirs_with(&profiled, &files).is_empty());
        let plan_over_config = Teammate {
            permission_mode: Some(crate::roster::PermissionMode::Auto),
            ..Default::default()
        };
        assert_eq!(
            fleet_dirs(&plan_over_config, Some("sandbox_mode = \"read-only\"\n")).len(),
            1
        );
    }

    fn layers_of(files: &[(&str, &str)], args: &[&str]) -> (tempfile::TempDir, Teammate) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let t = Teammate {
            args: args.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        };
        (dir, t)
    }

    fn value_of(dir: &Path, t: &Teammate, key: &str) -> Option<String> {
        ConfigLayers::read(dir, args_profile(&t.args))?.value(key)
    }

    #[test]
    fn a_profile_file_is_found_and_wins_over_config_toml() {
        let (dir, t) = layers_of(
            &[
                ("config.toml", "model = \"base\"\ntui.theme = \"dark\"\n"),
                ("q.config.toml", "model = \"from-q\"\n"),
            ],
            &["-p", "q"],
        );
        assert_eq!(value_of(dir.path(), &t, "model").as_deref(), Some("from-q"));
        assert_eq!(
            value_of(dir.path(), &t, "tui.theme").as_deref(),
            Some("dark")
        );
        assert_eq!(value_of(dir.path(), &t, "absent"), None);
        let long = Teammate {
            args: vec!["--profile=q".into()],
            ..Default::default()
        };
        assert_eq!(
            value_of(dir.path(), &long, "model").as_deref(),
            Some("from-q")
        );
    }

    #[test]
    fn the_legacy_profiles_table_is_never_read() {
        let legacy = "model = \"base\"\n[profiles.q]\nmodel = \"legacy\"\nnotify = \"x\"\n";
        let (dir, t) = layers_of(
            &[
                ("config.toml", legacy),
                ("q.config.toml", "tui.theme = \"light\"\n"),
            ],
            &["-p", "q"],
        );
        assert_eq!(value_of(dir.path(), &t, "model").as_deref(), Some("base"));
        assert_eq!(value_of(dir.path(), &t, "notify"), None);
        let (dir, t) = layers_of(&[("config.toml", legacy)], &["-p", "q"]);
        assert_eq!(value_of(dir.path(), &t, "model").as_deref(), Some("base"));
        assert_eq!(value_of(dir.path(), &t, "notify"), None);
        let (dir, t) = layers_of(
            &[("config.toml", "[profiles.q]\nmodel = \"legacy\"\n")],
            &["-p", "q"],
        );
        assert_eq!(value_of(dir.path(), &t, "model"), None);
    }

    #[test]
    fn a_top_level_profile_key_is_not_a_profile_and_a_profile_file_alone_answers() {
        let (dir, t) = layers_of(
            &[
                ("config.toml", "profile = \"q\"\nmodel = \"base\"\n"),
                ("q.config.toml", "model = \"from-q\"\n"),
            ],
            &[],
        );
        assert_eq!(value_of(dir.path(), &t, "model").as_deref(), Some("base"));
        let (dir, t) = layers_of(&[("q.config.toml", "model = \"only\"\n")], &["-p", "q"]);
        assert_eq!(value_of(dir.path(), &t, "model").as_deref(), Some("only"));
        let (dir, t) = layers_of(&[], &["-p", "q"]);
        assert!(ConfigLayers::read(dir.path(), args_profile(&t.args)).is_none());
    }

    #[test]
    fn without_a_profile_flag_only_config_toml_is_read() {
        let (dir, t) = layers_of(
            &[
                ("config.toml", "model = \"base\"\n"),
                ("q.config.toml", "model = \"from-q\"\nnotify = \"x\"\n"),
            ],
            &[],
        );
        assert_eq!(value_of(dir.path(), &t, "model").as_deref(), Some("base"));
        assert_eq!(value_of(dir.path(), &t, "notify"), None);
    }

    #[test]
    fn a_profile_name_cannot_leave_the_codex_home() {
        let dir = Path::new("/h");
        assert_eq!(
            profile_config_path(dir, Some("q")),
            Some(dir.join("q.config.toml"))
        );
        for bad in ["", ".", "..", "../x", "a/b", "a\\b"] {
            assert_eq!(profile_config_path(dir, Some(bad)), None, "{bad:?}");
        }
        assert_eq!(profile_config_path(dir, None), None);
    }

    #[test]
    fn the_operator_limit_reads_the_profile_file() {
        let (dir, t) = layers_of(
            &[
                ("config.toml", "model_auto_compact_token_limit = 180000\n"),
                (
                    "q.config.toml",
                    "model_auto_compact_token_limit = 160_000\n",
                ),
            ],
            &["-p", "q"],
        );
        let profile = args_profile(&t.args);
        let layers = ConfigLayers::read(dir.path(), profile);
        let got = codex_operator_limit(layers.as_ref(), dir.path(), profile).unwrap();
        assert_eq!(got.tokens, Some(160_000));
        assert!(got.detail.ends_with("q.config.toml"), "{}", got.detail);
        let layers = ConfigLayers::read(dir.path(), None);
        let got = codex_operator_limit(layers.as_ref(), dir.path(), None).unwrap();
        assert_eq!(got.tokens, Some(180_000));
        assert!(got.detail.ends_with("config.toml"), "{}", got.detail);
    }

    #[test]
    fn a_private_home_reaches_the_profile_file() {
        let home = fake_codex_home();
        let real = home.path().join(".codex");
        std::fs::write(real.join("q.config.toml"), "model = \"from-q\"\n").unwrap();
        let state = tempfile::tempdir().unwrap();
        let dir = build_private_home(&real, state.path(), "codex-sol-1").unwrap();
        assert!(dir
            .join("q.config.toml")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            std::fs::read_to_string(dir.join("q.config.toml")).unwrap(),
            "model = \"from-q\"\n"
        );
    }

    const MENU_3: &str = "  rc=0\n\n  Update Model Permissions\n\n\n\
        › 1. Ask for approval (current)  Read and edit workspace files and run commands, with approval required for internet access\n\
        \x20                                or edits outside the workspace\n\
        \x20 2. Approve for me              Only ask for actions detected as potentially unsafe\n\
        \x20 3. Full Access                 Use with caution: Codex can edit files outside this workspace and access the internet\n\
        \x20                                without approval\n\n  enter select · esc back\n";

    const MENU_5: &str = "  Update Model Permissions\n\n\
        \x20 1. Ask for approval  Read and edit workspace files and run\n\
        \x20                      commands\n\
        › 2. Approve for me    Only ask for actions detected as\n\
        \x20                      potentially unsafe\n\
        \x20 3. Full Access       Use with caution\n\
        \x20 4. Read Only         Read workspace files\n\
        \x20 5. fleet_write (current)\n\n  enter select · esc back\n";

    #[test]
    fn the_permissions_menu_parses_its_items_and_cursor() {
        let m = parse_permissions_menu(MENU_3).unwrap();
        assert_eq!(
            m.items,
            ["Ask for approval", "Approve for me", "Full Access"]
        );
        assert_eq!(m.cursor, 0);
        let m = parse_permissions_menu(MENU_5).unwrap();
        assert_eq!(
            m.items,
            [
                "Ask for approval",
                "Approve for me",
                "Full Access",
                "Read Only",
                "fleet_write"
            ]
        );
        assert_eq!(m.cursor_label(), Some("Approve for me"));
        assert!(parse_permissions_menu("› Ask Codex to do anything\n").is_none());
    }

    #[test]
    fn the_downs_to_a_label_wrap_around_the_menu() {
        let m = parse_permissions_menu(MENU_5).unwrap();
        assert_eq!(m.downs_to(PaneMode::Plan.menu_label()), Some(2));
        assert_eq!(m.downs_to(PaneMode::Write.menu_label()), Some(3));
        assert_eq!(m.downs_to("Ask for approval"), Some(4));
        assert_eq!(m.downs_to("Approve for me"), Some(0));
        let m3 = parse_permissions_menu(MENU_3).unwrap();
        assert_eq!(m3.downs_to(PaneMode::Plan.menu_label()), None);
    }

    #[test]
    fn only_the_newest_menu_counts() {
        let screen = format!("{MENU_5}\n• Permission selection requested: Read Only\n{MENU_3}");
        let m = parse_permissions_menu(&screen).unwrap();
        assert_eq!(m.items.len(), 3);
    }

    #[test]
    fn the_status_permissions_line_joins_its_wrapped_parts() {
        let screen = "  Permissions:         Read Only\n  Agents.md:           <none>\n\
            ...\n  Directory:           ~/projects/multi-herdr\n\
            \x20 Permissions:         Workspace [/Users/mascott/.local/\n\
            \x20                      state/horch] (Ask for approval)\n\
            \x20 Agents.md:           <none>\n";
        let got = status_permissions(screen).unwrap();
        assert_eq!(
            got,
            "Workspace [/Users/mascott/.local/state/horch] (Ask for approval)"
        );
        assert!(!status_shows(PaneMode::Write, &got));
        assert!(!status_shows(PaneMode::Plan, &got));
        assert!(status_shows(PaneMode::Write, "Profile fleet_write"));
        assert!(status_shows(PaneMode::Write, "Profile fleet_\n write"));
        assert!(!status_shows(PaneMode::Write, "Profile fleet_plan"));
        assert!(status_shows(PaneMode::Plan, "Read Only (Ask for approval)"));
        assert!(!status_shows(PaneMode::Plan, "Profile fleet_write"));
        assert!(status_permissions("no status here").is_none());
    }

    #[test]
    fn a_pane_mode_parses_its_own_names_only() {
        assert_eq!(PaneMode::parse("write"), Some(PaneMode::Write));
        assert_eq!(PaneMode::parse("plan"), Some(PaneMode::Plan));
        assert_eq!(PaneMode::parse("read-only"), None);
        assert_eq!(PaneMode::Write.as_str(), "write");
    }

    #[test]
    fn a_missing_codex_home_still_yields_rules() {
        let state = tempfile::tempdir().unwrap();
        let dir = build_private_home(
            Path::new("/nonexistent/.codex"),
            state.path(),
            "codex-sol-1",
        )
        .unwrap();
        assert!(dir.join("rules").is_dir());
    }

    #[test]
    fn the_shared_rules_file_gets_no_forbidden_rule() {
        let home = tempfile::tempdir().unwrap();
        ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules()).unwrap();
        let text = std::fs::read_to_string(rules_path(home.path())).unwrap();
        assert!(!text.contains("forbidden"), "{text}");
        assert_eq!(
            rule_decision(&text, &["horch", "ledger", "finish"]),
            Some("allow".into())
        );
        assert_eq!(
            rule_decision(&text, &["horch", "ledger", "add", "t.md"]),
            None
        );
    }

    #[test]
    fn an_unreadable_shared_rules_file_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let path = rules_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("# mine\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        std::fs::write(&path, &utf16).unwrap();
        let err = ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules());
        assert!(err.is_err(), "an unreadable file must not be rewritten");
        assert_eq!(std::fs::read(&path).unwrap(), utf16);
    }

    #[test]
    fn the_shared_rules_file_loses_the_old_broad_ledger_rule() {
        let home = tempfile::tempdir().unwrap();
        let path = rules_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let own = "prefix_rule(\n    pattern = [\"horch\", \"ledger\"],\n    \
                   decision = \"allow\",\n    justification = \"my own\",\n)\n";
        let old = "prefix_rule(\n    pattern = [\"horch\", \"ledger\"],\n    \
                   decision = \"allow\",\n    justification = \"herdr-fleet: claim, report \
                   and finish tasks through the task ledger\",\n)\n";
        std::fs::write(&path, format!("# the user's own\n{old}")).unwrap();
        ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# the user's own\n"), "{text}");
        assert!(!text.contains("claim, report and finish"), "{text}");
        assert_eq!(
            rule_decision(&text, &["horch", "ledger", "cancel", "T-1"]),
            None
        );
        assert_eq!(
            rule_decision(&text, &["horch", "ledger", "claim"]),
            Some("allow".into())
        );

        ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

        std::fs::write(&path, format!("{text}{old}")).unwrap();
        ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules()).unwrap();
        let migrated = std::fs::read(&path).unwrap();
        assert_eq!(String::from_utf8(migrated.clone()).unwrap(), text);
        ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), migrated);

        std::fs::write(&path, own).unwrap();
        ensure_rules(home.path(), Roster::builtin().unwrap().exec_rules()).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().starts_with(own));
    }

    #[test]
    fn hcb_11_codex_passes_the_hc_variables() {
        let mut env = LaunchEnv::for_test();
        env.horch_exe = PathBuf::from("horch");
        env.workdir = Some(PathBuf::from("/work"));
        let mut teammate = Teammate {
            model: Some("gpt-6.2-sol".into()),
            ..Default::default()
        };
        teammate.worker_channel = true;
        let args =
            command_args(&codex_command(&env, &teammate, Session::Unmanaged, "go", None).unwrap());
        let env_arg = args
            .iter()
            .find(|a| a.starts_with("mcp_servers.horch.env_vars="))
            .expect("channel env_vars arg");
        let (_, rhs) = env_arg.split_once('=').unwrap();
        let vars: Vec<String> = serde_json::from_str(rhs).unwrap();
        assert_eq!(vars.len(), 19, "{vars:?}");
        for expected in [
            "HORCH_BACKEND",
            "HC_TERMINAL_ID",
            "HC_TERMINAL_SOCKET",
            "HORCH_HC_BIN",
            "HORCH_HERDR_APP_BIN",
        ] {
            assert!(
                vars.iter().any(|v| v == expected),
                "missing {expected} in {vars:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn hcb_11_the_codex_sandbox_on_hc_opens_neither_the_core_nor_the_app_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let hc = [
            ("HORCH_BACKEND", "hc"),
            ("HC_TERMINAL_SOCKET", "/host/hc-core.sock"),
            ("HERDR_APP_HOME", "/host/app"),
        ];
        let teammate = Teammate {
            permission_mode: Some(crate::roster::PermissionMode::Auto),
            ..Default::default()
        };
        let (ctx, prepared) = prepare_with_env(tmp.path(), &teammate, &[], &hc);
        assert_eq!(ctx.herdr.backend, crate::runtime::Backend::Hc);
        let args = &prepared.extra_args;
        let open: Vec<_> = args.iter().filter(|a| a.contains("unix_sockets")).collect();
        let own = ctx.paths.state_root.join("tmp");
        assert_eq!(
            open,
            [&format!(
                "permissions.fleet_write.network.unix_sockets={{\"{}\"=\"allow\"}}",
                own.display()
            )]
        );
        assert!(!args.iter().any(|a| a.contains("/host/")), "{args:?}");
    }

    #[test]
    fn hcb_11_codex_on_hc_runs_without_its_daemon() {
        let mut teammate = Teammate {
            model: Some("gpt-6.2-sol".into()),
            ..Default::default()
        };
        teammate.worker_channel = false;

        let herdr_args = command_args(
            &codex_command(
                &LaunchEnv::for_test(),
                &teammate,
                Session::Unmanaged,
                "go",
                None,
            )
            .unwrap(),
        );
        assert!(!herdr_args.iter().any(|a| a == "--no-daemon"));

        let mut hc_env = LaunchEnv::for_test();
        hc_env.backend = crate::runtime::Backend::Hc;
        let hc_args = command_args(
            &codex_command(&hc_env, &teammate, Session::Unmanaged, "go", None).unwrap(),
        );
        assert_eq!(hc_args.first().map(String::as_str), Some("--no-daemon"));
    }
}
