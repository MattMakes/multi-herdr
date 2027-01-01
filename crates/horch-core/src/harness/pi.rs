use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::capabilities::Capabilities;
use super::launch::{model_for, FORBIDDEN_ENV};
use super::{
    CommandSpec, Harness, HarnessKind, LaunchEnv, ModelContextSpec, PrepareRequest, Prepared,
    Session, WindowInputs,
};
use crate::compaction::window::{self, OperatorWindow};
use crate::hooks::adapter::native_commands;
use crate::roster::Teammate;
use crate::routing::quota_probe::{probe_version, VersionProbe};
use crate::runtime::{Backend, RuntimeContext};
use crate::skills::Bundle;

const COMPACT_EXTENSION: Extension<'static> = Extension {
    name: "horch-compact",
    text: include_str!("../../assets/pi/horch-compact.ts"),
};
const HOOKS_EXTENSION: Extension<'static> = Extension {
    name: "horch-hooks",
    text: include_str!("../../assets/pi/horch-hooks.ts"),
};
const HOOKS_ENV: &str = "HORCH_PI_HOOKS";
const AGENT_DIR_ENV: &str = "PI_CODING_AGENT_DIR";
const MODELS_FILE: &str = "models.json";
const SETTINGS_FILE: &str = "settings.json";
const MIN_HC_VERSION: (u64, u64, u64) = (1, 1, 0);
const MIN_HC_VERSION_STR: &str = "1.1.0";
const DEFAULT_RESERVE_TOKENS: u64 = 16_384;
const LIST_MODELS_TIMEOUT: Duration = Duration::from_secs(10);

struct Extension<'a> {
    name: &'static str,
    text: &'a str,
}

impl Extension<'_> {
    fn install(&self, state_root: &Path) -> Result<PathBuf> {
        let path = self.path(state_root);
        let dir = path.parent().expect("the path has a parent");
        crate::fsx::ensure_private_dir(&state_root.join("pi"))?;
        crate::fsx::ensure_private_dir(dir)?;
        if !self.is_intact(&path) {
            crate::fsx::write_atomic(&path, self.text.as_bytes(), 0o600)
                .with_context(|| format!("write {}", path.display()))?;
        }
        Ok(path)
    }

    fn path(&self, state_root: &Path) -> PathBuf {
        let digest = Sha256::digest(self.text.as_bytes());
        let hex: String = digest[..6].iter().map(|b| format!("{b:02x}")).collect();
        state_root
            .join("pi")
            .join("extensions")
            .join(format!("{}-{hex}.ts", self.name))
    }

    fn is_intact(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && private_mode(&m))
            && std::fs::read(path).is_ok_and(|bytes| bytes == self.text.as_bytes())
    }
}

#[cfg(unix)]
fn private_mode(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o777 == 0o600
}

#[cfg(not(unix))]
fn private_mode(_meta: &std::fs::Metadata) -> bool {
    true
}

pub(crate) struct Pi;

impl Harness for Pi {
    fn kind(&self) -> HarnessKind {
        HarnessKind::Pi
    }

    fn launch_refusal(&self, ctx: &RuntimeContext, _workdir: &Path) -> Option<String> {
        hc_version_refusal(ctx)
    }

    fn resolve_default_model(&self, ctx: &RuntimeContext) -> Option<String> {
        default_model(ctx)
    }

    fn launch_model_refusal(
        &self,
        ctx: &RuntimeContext,
        _teammate: &Teammate,
        model: &str,
    ) -> Option<String> {
        model_listing_refusal(ctx, model).or_else(|| missing_key_env_refusal(ctx, model))
    }

    fn operator_window(&self, inputs: &WindowInputs<'_>) -> Option<OperatorWindow> {
        let dir = agent_dir(
            inputs.home,
            inputs.teammate.env.get(AGENT_DIR_ENV).map(Path::new),
        );
        operator_window_in(&dir, inputs.model)
    }

    fn model_context_spec(&self, ctx: &RuntimeContext, model: &str) -> Option<ModelContextSpec> {
        let dir = agent_dir(&ctx.paths.home, ctx.inherited.pi_agent_dir.as_deref());
        context_spec_in(&dir, model)
    }

    fn spawn_model_overrides_step(&self) -> bool {
        true
    }

    fn model_locality(&self, ctx: &RuntimeContext, model: &str) -> Option<&'static str> {
        (!model.is_empty()).then(|| model_info(ctx, model).locality.as_str())
    }

    fn model_locality_for_home(&self, home: Option<&Path>, model: &str) -> Option<&'static str> {
        (!model.is_empty()).then(|| model_info_for_home(home, None, model).locality.as_str())
    }

    fn default_model_for_home(&self, home: Option<&Path>) -> Option<String> {
        default_model_in_settings(&agent_dir(home?, None))
    }

    fn model_costs_money(&self, home: Option<&Path>, model: &str) -> Option<bool> {
        Some(model_info_for_home(home, None, model).costs_money())
    }

    fn prepare(&self, ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<Prepared> {
        if let Some(why) = missing_key_env_refusal(ctx, req.model) {
            bail!("{why}");
        }
        let mut prepared = Prepared::default();
        match COMPACT_EXTENSION.install(&ctx.paths.state_root) {
            Ok(path) => load_extension(&mut prepared, &path),
            Err(e) => eprintln!(
                "horch[{}]: pi compaction extension not installed, pi summarizes with its model: {e:#}",
                req.role
            ),
        }
        if let Some(spec) = req.hook_spec.filter(|_| cfg!(unix)) {
            install_hooks(&mut prepared, ctx, spec).unwrap_or_else(|e| {
                eprintln!(
                    "horch[{}]: NOTE: the native hooks of horch are off in this pane: {e:#}",
                    req.role
                )
            });
        }
        match install_journal_extension(ctx, req) {
            Ok(path) => load_extension(&mut prepared, &path),
            Err(e) => eprintln!(
                "horch[{}]: pi journal extension not installed, the journal reads the task ledger only: {e:#}",
                req.role
            ),
        }
        Ok(prepared)
    }

    fn expose_skills(
        &self,
        teammate: &Teammate,
        skills: &Bundle,
        _home: Option<&Path>,
    ) -> Result<Teammate> {
        Ok(with_skill_flag(teammate, skills))
    }

    fn command(&self, env: &LaunchEnv, spec: &CommandSpec<'_>) -> Result<Command> {
        pi_family_command(
            env.bins.pi.clone(),
            spec.teammate,
            spec.session,
            spec.prompt,
            spec.model_override,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PiLocality {
    Local,
    Remote,
}

impl PiLocality {
    pub fn as_str(self) -> &'static str {
        match self {
            PiLocality::Local => "local",
            PiLocality::Remote => "remote",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PiPricing {
    Free,
    Paid,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PiModelInfo {
    pub locality: PiLocality,
    pub pricing: PiPricing,
}

impl PiModelInfo {
    pub fn costs_money(self) -> bool {
        self.locality == PiLocality::Remote && self.pricing != PiPricing::Free
    }
}

pub fn model_info(ctx: &RuntimeContext, model: &str) -> PiModelInfo {
    model_info_for_home(
        Some(&ctx.paths.home),
        ctx.inherited.pi_agent_dir.as_deref(),
        model,
    )
}

pub(crate) fn model_info_for_home(
    home: Option<&Path>,
    pi_agent_dir: Option<&Path>,
    model: &str,
) -> PiModelInfo {
    let dir = match (home, pi_agent_dir) {
        (Some(home), override_dir) => Some(agent_dir(home, override_dir)),
        (None, Some(override_dir)) => Some(override_dir.to_path_buf()),
        (None, None) => None,
    };
    let doc = dir
        .as_deref()
        .and_then(|d| read_json(&d.join(MODELS_FILE)).ok().flatten());
    model_info_in_doc(doc.as_ref(), model)
}

pub fn list_models_with_locality(ctx: &RuntimeContext) -> BTreeMap<String, PiLocality> {
    let Ok(models) = list_models(ctx) else {
        return BTreeMap::new();
    };
    models
        .into_iter()
        .map(|m| {
            let locality = model_info(ctx, &m).locality;
            (m, locality)
        })
        .collect()
}

fn model_info_in_doc(doc: Option<&Value>, model: &str) -> PiModelInfo {
    let Some((provider_name, id)) = model.split_once('/') else {
        return PiModelInfo {
            locality: PiLocality::Remote,
            pricing: PiPricing::Unknown,
        };
    };
    let provider = doc
        .and_then(|d| d.get("providers"))
        .and_then(|p| p.get(provider_name));
    let base_url = provider.and_then(|p| {
        find_model_entry(p, id)
            .and_then(|m| m.get("baseUrl"))
            .and_then(Value::as_str)
            .or_else(|| p.get("baseUrl").and_then(Value::as_str))
    });
    let locality = match base_url {
        Some(url) if is_local_url(url) => PiLocality::Local,
        Some(_) => PiLocality::Remote,
        None if provider_name.eq_ignore_ascii_case("llama.cpp") => PiLocality::Local,
        None => PiLocality::Remote,
    };
    let pricing = provider
        .map(|p| model_pricing(p, id))
        .unwrap_or(PiPricing::Unknown);
    PiModelInfo { locality, pricing }
}

fn is_local_url(url: &str) -> bool {
    let Some(host) = extract_url_host(url) else {
        return false;
    };
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => false,
    }
}

fn extract_url_host(url: &str) -> Option<String> {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after_scheme.split(['/', '?', '#']).next()?.trim();
    let host_port = authority.rsplit('@').next()?;
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next()?
    } else {
        host_port.split(':').next()?
    };
    let host = host.trim().to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn model_pricing(provider: &Value, id: &str) -> PiPricing {
    let base_cost = find_model_entry(provider, id).and_then(|m| m.get("cost"));
    let over_cost = find_model_override(provider, id).and_then(|o| o.get("cost"));
    let mut merged = serde_json::Map::new();
    for source in [base_cost, over_cost].into_iter().flatten() {
        if let Some(obj) = source.as_object() {
            for (k, v) in obj {
                merged.insert(k.clone(), v.clone());
            }
        }
    }
    if merged.is_empty() {
        return PiPricing::Unknown;
    }
    let rates = collect_cost_rates(&merged);
    if rates.is_empty() {
        PiPricing::Unknown
    } else if rates.iter().any(|r| *r > 0.0) {
        PiPricing::Paid
    } else {
        PiPricing::Free
    }
}

fn collect_cost_rates(cost: &serde_json::Map<String, Value>) -> Vec<f64> {
    const KEYS: [&str; 5] = ["input", "output", "cacheRead", "cacheWrite", "imageOutput"];
    let mut rates: Vec<f64> = KEYS
        .iter()
        .filter_map(|k| cost.get(*k).and_then(Value::as_f64))
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect();
    for tier in cost
        .get("tiers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(obj) = tier.as_object() {
            rates.extend(
                KEYS.iter()
                    .filter_map(|k| obj.get(*k).and_then(Value::as_f64))
                    .filter(|v| v.is_finite() && *v >= 0.0),
            );
        }
    }
    rates
}

pub fn resolve_model_order(
    spawn_model: Option<&str>,
    step_model: Option<&str>,
    teammate_model: Option<&str>,
    pi_default: Option<&str>,
) -> Option<String> {
    [spawn_model, step_model, teammate_model, pi_default]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|m| !m.is_empty())
        .map(str::to_string)
}

pub(crate) fn agent_dir(home: &Path, override_dir: Option<&Path>) -> PathBuf {
    match override_dir
        .and_then(|p| p.to_str())
        .filter(|s| !s.is_empty())
    {
        Some(raw) => crate::roster::expand_home(raw, Some(home)),
        None => home.join(".pi").join("agent"),
    }
}

fn hc_version_refusal(ctx: &RuntimeContext) -> Option<String> {
    if ctx.herdr.backend != Backend::Hc {
        return None;
    }
    let VersionProbe::Version(raw) = probe_version(&ctx.bins.harness.pi) else {
        return None;
    };
    let found = parse_semver(&raw)?;
    (found < MIN_HC_VERSION).then(|| {
        format!(
            "pi {raw} is older than {MIN_HC_VERSION_STR}: under hc it sends no status, \
             so mail never reaches it; update pi to {MIN_HC_VERSION_STR} or newer"
        )
    })
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    raw.split_whitespace().find_map(parse_semver_token)
}

fn parse_semver_token(token: &str) -> Option<(u64, u64, u64)> {
    let trimmed = token.trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch))
}

fn default_model(ctx: &RuntimeContext) -> Option<String> {
    let dir = agent_dir(&ctx.paths.home, ctx.inherited.pi_agent_dir.as_deref());
    default_model_in_settings(&dir).or_else(|| {
        list_models(ctx)
            .ok()
            .and_then(|models| models.into_iter().next())
    })
}

fn default_model_in_settings(dir: &Path) -> Option<String> {
    let doc = read_json(&dir.join(SETTINGS_FILE)).ok()??;
    let model = doc.get("defaultModel").and_then(Value::as_str)?.trim();
    if model.is_empty() {
        return None;
    }
    if model.contains('/') {
        return Some(model.to_string());
    }
    let provider = doc.get("defaultProvider").and_then(Value::as_str)?.trim();
    (!provider.is_empty()).then(|| format!("{provider}/{model}"))
}

fn model_listing_refusal(ctx: &RuntimeContext, model: &str) -> Option<String> {
    let models = match list_models(ctx) {
        Ok(models) => models,
        Err(why) => {
            return Some(format!(
                "pi could not list its models ({why}); configure a provider in \
                 ~/.pi/agent/models.json or run `pi` and `/login`"
            ));
        }
    };
    if models.is_empty() {
        let named = if model.is_empty() {
            String::new()
        } else {
            format!(" for '{model}'")
        };
        return Some(format!(
            "pi has no models available{named}; add a provider in ~/.pi/agent/models.json \
             or run `pi` and `/login`"
        ));
    }
    let available = models.join(", ");
    if model.is_empty() {
        return Some(format!(
            "pi has no default model configured; available models: {available}; \
             set defaultProvider and defaultModel in ~/.pi/agent/settings.json, pass --model, \
             or add a model in ~/.pi/agent/models.json"
        ));
    }
    if models.iter().any(|listed| listed == model) {
        return None;
    }
    Some(format!(
        "pi does not list model '{model}'; available models: {available}; \
         add it in ~/.pi/agent/models.json or run `pi` and `/login`"
    ))
}

pub(crate) fn list_models(ctx: &RuntimeContext) -> Result<Vec<String>, String> {
    let mut cmd = Command::new(&ctx.bins.harness.pi);
    cmd.arg("--list-models")
        .env("HOME", &ctx.paths.home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match &ctx.inherited.pi_agent_dir {
        Some(dir) => {
            cmd.env(AGENT_DIR_ENV, dir);
        }
        None => {
            cmd.env_remove(AGENT_DIR_ENV);
        }
    }
    crate::runtime::process::scrub_child_env(&mut cmd);
    let (status, out, err) = run_command_with_deadline(cmd, LIST_MODELS_TIMEOUT)?;
    if !status.success() {
        let detail = err
            .lines()
            .chain(out.lines())
            .find(|l| !l.trim().is_empty());
        return Err(match detail {
            Some(line) => format!("pi --list-models failed: {}", line.trim()),
            None => format!("pi --list-models exited with {status}"),
        });
    }
    Ok(parse_list_models(&out))
}

fn run_command_with_deadline(
    mut cmd: Command,
    timeout: Duration,
) -> Result<(std::process::ExitStatus, String, String), String> {
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("could not start pi: {e}"))?;
    let stdout = drain_pipe(child.stdout.take());
    let stderr = drain_pipe(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = match crate::runtime::process::wait_until(
        &mut child,
        deadline,
        Duration::from_millis(20),
    ) {
        Ok(Some(status)) => status,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "pi --list-models timed out after {}s",
                timeout.as_secs()
            ));
        }
    };
    Ok((
        status,
        stdout.join().unwrap_or_default(),
        stderr.join().unwrap_or_default(),
    ))
}

fn drain_pipe(
    pipe: Option<impl std::io::Read + Send + 'static>,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_string(&mut buf);
        }
        buf
    })
}

fn parse_list_models(stdout: &str) -> Vec<String> {
    let mut models = Vec::new();
    let mut saw_header = false;
    for raw in stdout.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let mut cols = line.split_whitespace();
        let (Some(first), Some(second)) = (cols.next(), cols.next()) else {
            continue;
        };
        if !saw_header {
            if first.eq_ignore_ascii_case("provider") && second.eq_ignore_ascii_case("model") {
                saw_header = true;
            }
            continue;
        }
        if first.chars().all(|c| c == '-') {
            continue;
        }
        models.push(format!("{first}/{second}"));
    }
    models
}

pub(crate) fn configured_key_env_vars(dir: &Path) -> BTreeSet<String> {
    let Ok(Some(doc)) = read_json(&dir.join(MODELS_FILE)) else {
        return BTreeSet::new();
    };
    let Some(providers) = doc.get("providers").and_then(Value::as_object) else {
        return BTreeSet::new();
    };
    let mut vars = BTreeSet::new();
    for provider in providers.values() {
        if let Some(key) = provider.get("apiKey").and_then(Value::as_str) {
            collect_env_vars(key, &mut vars);
        }
        collect_header_env_vars(provider.get("headers"), &mut vars);
        for entry in provider
            .get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            collect_header_env_vars(entry.get("headers"), &mut vars);
        }
        for over in provider
            .get("modelOverrides")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|m| m.values())
        {
            collect_header_env_vars(over.get("headers"), &mut vars);
        }
    }
    vars
}

fn missing_key_env_refusal(ctx: &RuntimeContext, model: &str) -> Option<String> {
    let dir = agent_dir(&ctx.paths.home, ctx.inherited.pi_agent_dir.as_deref());
    let doc = read_json(&dir.join(MODELS_FILE)).ok()??;
    let vars = key_env_vars_for_model(&doc, model);
    for var in vars {
        if FORBIDDEN_ENV.contains(&var.as_str()) {
            return Some(format!(
                "pi model '{model}' references forbidden environment variable {var}; \
                 horch never passes {var}; use `pi` `/login` or another provider"
            ));
        }
        if !ctx.inherited.has_env_key(&var) {
            return Some(format!(
                "pi model '{model}' requires environment variable {var}, which is not set; \
                 export {var} so it reaches the pane"
            ));
        }
    }
    None
}

fn key_env_vars_for_model(doc: &Value, model: &str) -> Vec<String> {
    let Some((provider_name, id)) = model.split_once('/') else {
        return Vec::new();
    };
    let Some(provider) = doc.get("providers").and_then(|p| p.get(provider_name)) else {
        return Vec::new();
    };
    let mut vars = BTreeSet::new();
    if let Some(key) = provider.get("apiKey").and_then(Value::as_str) {
        collect_env_vars(key, &mut vars);
    }
    collect_header_env_vars(provider.get("headers"), &mut vars);
    if let Some(entry) = find_model_entry(provider, id) {
        collect_header_env_vars(entry.get("headers"), &mut vars);
    }
    if let Some(over) = find_model_override(provider, id) {
        collect_header_env_vars(over.get("headers"), &mut vars);
    }
    vars.into_iter().collect()
}

fn collect_header_env_vars(headers: Option<&Value>, out: &mut BTreeSet<String>) {
    let Some(map) = headers.and_then(Value::as_object) else {
        return;
    };
    for value in map.values().filter_map(Value::as_str) {
        collect_env_vars(value, out);
    }
}

fn collect_env_vars(raw: &str, out: &mut BTreeSet<String>) {
    if raw.starts_with('!') {
        return;
    }
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'$' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            break;
        }
        if matches!(bytes[i], b'$' | b'!') {
            i += 1;
            continue;
        }
        let (name, next) = read_env_var_name(raw, i);
        if let Some(name) = name {
            out.insert(name.to_string());
        }
        i = next;
    }
}

fn read_env_var_name(raw: &str, start: usize) -> (Option<&str>, usize) {
    let bytes = raw.as_bytes();
    if bytes[start] == b'{' {
        let rest = &raw[start + 1..];
        let Some(close) = rest.find('}') else {
            return (None, bytes.len());
        };
        let candidate = &rest[..close];
        let valid = is_env_var_name(candidate).then_some(candidate);
        return (valid, start + 1 + close + 1);
    }
    let end = raw[start..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(raw.len(), |offset| start + offset);
    let candidate = &raw[start..end];
    let valid = is_env_var_name(candidate).then_some(candidate);
    (valid, end)
}

fn is_env_var_name(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn operator_window_in(dir: &Path, model: &str) -> Option<OperatorWindow> {
    let models_path = dir.join(MODELS_FILE);
    match read_json(&models_path) {
        Err(detail) => {
            return Some(OperatorWindow {
                tokens: None,
                detail,
            })
        }
        Ok(Some(doc)) => {
            if let Some(window) = model_context_window(&doc, model) {
                return Some(OperatorWindow {
                    tokens: Some(window),
                    detail: format!("{} (model {model})", models_path.display()),
                });
            }
        }
        Ok(None) => {}
    }
    let settings_path = dir.join(SETTINGS_FILE);
    match read_json(&settings_path) {
        Err(detail) => Some(OperatorWindow {
            tokens: None,
            detail,
        }),
        Ok(Some(doc)) if compaction_disabled(&doc) => Some(OperatorWindow {
            tokens: None,
            detail: format!("{} (compaction disabled)", settings_path.display()),
        }),
        _ => None,
    }
}

fn context_spec_in(dir: &Path, model: &str) -> Option<ModelContextSpec> {
    let models_doc = read_json(&dir.join(MODELS_FILE)).ok()??;
    let window = model_context_window(&models_doc, model)?;
    let settings_doc = read_json(&dir.join(SETTINGS_FILE)).ok().flatten();
    if settings_doc.as_ref().is_some_and(compaction_disabled) {
        return None;
    }
    let reserve = settings_doc
        .as_ref()
        .and_then(|doc| compaction_reserve(doc, model))
        .unwrap_or(DEFAULT_RESERVE_TOKENS);
    let native_trigger = window.saturating_sub(reserve);
    let threshold = window::threshold(native_trigger, Some(native_trigger));
    Some(ModelContextSpec {
        window,
        reserve,
        native_trigger,
        threshold,
    })
}

fn model_context_window(doc: &Value, model: &str) -> Option<u64> {
    let (provider_name, id) = model.split_once('/')?;
    let provider = doc.get("providers")?.get(provider_name)?;
    find_model_override(provider, id)
        .and_then(|o| o.get("contextWindow"))
        .and_then(Value::as_u64)
        .or_else(|| {
            find_model_entry(provider, id)
                .and_then(|m| m.get("contextWindow"))
                .and_then(Value::as_u64)
        })
}

fn find_model_entry<'a>(provider: &'a Value, id: &str) -> Option<&'a Value> {
    provider
        .get("models")?
        .as_array()?
        .iter()
        .find(|m| m.get("id").and_then(Value::as_str) == Some(id))
}

fn find_model_override<'a>(provider: &'a Value, id: &str) -> Option<&'a Value> {
    provider.get("modelOverrides")?.get(id)
}

fn compaction_disabled(doc: &Value) -> bool {
    doc.get("compaction")
        .and_then(|c| c.get("enabled"))
        .and_then(Value::as_bool)
        == Some(false)
}

fn compaction_reserve(doc: &Value, model: &str) -> Option<u64> {
    let compaction = doc.get("compaction")?;
    compaction
        .get("modelOverrides")
        .and_then(|o| o.get(model))
        .and_then(|m| m.get("reserveTokens"))
        .and_then(Value::as_u64)
        .or_else(|| compaction.get("reserveTokens").and_then(Value::as_u64))
}

fn read_json(path: &Path) -> std::result::Result<Option<Value>, String> {
    let Some(text) = crate::fsx::read_regular_bounded(path)
        .map_err(|why| format!("{} ({})", path.display(), why.reason()))?
    else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|_| format!("{} (not valid JSON)", path.display()))
}

fn install_hooks(prepared: &mut Prepared, ctx: &RuntimeContext, spec: &Path) -> Result<()> {
    let commands: BTreeMap<&str, String> = native_commands(&ctx.bins.horch_exe, spec)?
        .into_iter()
        .map(|(event, command)| (event.as_str(), command))
        .collect();
    if commands.is_empty() {
        return Ok(());
    }
    let commands = serde_json::to_string(&commands)?;
    load_extension(prepared, &HOOKS_EXTENSION.install(&ctx.paths.state_root)?);
    prepared.env.push((HOOKS_ENV.to_owned(), commands.into()));
    Ok(())
}

fn install_journal_extension(ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<PathBuf> {
    let state_root = &ctx.paths.state_root;
    let identity = super::claude::hook_identity(req.role, req.shell_env);
    let extra = super::claude::hook_args(&identity, Some(state_root));
    let text = super::hooks::pi_extension(&super::hooks::HookCall {
        horch: &ctx.bins.horch_exe,
        extra: &extra,
    });
    let extension = Extension {
        name: "horch-journal",
        text: &text,
    };
    extension.install(state_root)
}

fn load_extension(prepared: &mut Prepared, path: &Path) {
    prepared.extra_args.extend([
        "--extension".to_owned(),
        path.to_string_lossy().into_owned(),
    ]);
}

pub(super) fn with_skill_flag(teammate: &Teammate, skills: &Bundle) -> Teammate {
    let mut adjusted = teammate.clone();
    adjusted.args.extend([
        "--skill".to_owned(),
        skills.skills_dir().to_string_lossy().into_owned(),
    ]);
    adjusted
}

pub(super) fn pi_family_command(
    bin: std::path::PathBuf,
    teammate: &Teammate,
    session: Session<'_>,
    prompt: &str,
    model_override: Option<&str>,
) -> Result<Command> {
    let mut cmd = Command::new(bin);
    if teammate.agent == HarnessKind::Pi {
        if let Some(model) = model_override
            .or(teammate.model.as_deref())
            .filter(|m| !m.is_empty())
        {
            crate::ids::ModelId::new(model)?;
            cmd.arg("--model").arg(model);
        }
    } else {
        cmd.arg("--model").arg(model_for(teammate, model_override)?);
    }

    if let Some(effort) = &teammate.effort {
        cmd.arg("--thinking").arg(effort);
    }
    let caps = teammate.agent.capabilities();
    push_tool_args(&mut cmd, teammate, caps);
    push_isolation_args(&mut cmd, teammate, caps);
    if teammate.agent == HarnessKind::Pi {
        cmd.arg("--no-approve");
    }
    push_session_args(&mut cmd, session, caps);
    cmd.args(&teammate.args);
    cmd.arg("--").arg(prompt);
    Ok(cmd)
}

fn push_tool_args(cmd: &mut Command, teammate: &Teammate, caps: &Capabilities) {
    if !caps.tool_selection {
        return;
    }
    if let Some(tools) = &teammate.tools {
        if tools.is_empty() {
            cmd.arg("--no-tools");
        } else {
            cmd.arg("--tools").arg(tools.join(","));
        }
    }
    if !teammate.disallowed_tools.is_empty() && caps.tool_denylist {
        cmd.arg("--exclude-tools")
            .arg(teammate.disallowed_tools.join(","));
    }
}

fn push_isolation_args(cmd: &mut Command, teammate: &Teammate, caps: &Capabilities) {
    if teammate.inherit_plugins {
        return;
    }
    if caps.extensions_flag {
        cmd.arg("--no-extensions");
    }
    cmd.arg("--no-skills")
        .arg("--no-prompt-templates")
        .arg("--no-themes");
}

fn push_session_args(cmd: &mut Command, session: Session<'_>, caps: &Capabilities) {
    let (flag, id) = match (session, caps.caller_minted_session) {
        (Session::Fresh(id) | Session::Resume(id), true) => ("--session-id", id),
        (Session::Resume(id), false) => ("--resume", id),
        _ => return,
    };
    cmd.arg(flag).arg(id);
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    use serde_json::{json, Value};

    use super::*;
    use crate::runtime::MapEnv;

    fn prepare_in(tmp: &Path) -> (RuntimeContext, Prepared) {
        prepare_with_hooks(tmp, None)
    }

    fn prepare_with_hooks(tmp: &Path, hook_spec: Option<&Path>) -> (RuntimeContext, Prepared) {
        let home = tmp.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env = MapEnv::new(tmp)
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_STATE_DIR", &tmp.join("state").to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let teammate = Teammate::default();
        let prepared = Pi
            .prepare(
                &ctx,
                &PrepareRequest {
                    role: "pi-1",
                    exec_rules: &[],
                    skills: None,
                    compact_window: None,
                    teammate: &teammate,
                    model: "ollama/qwen3.8",
                    workdir: tmp,
                    shell_env: &[],
                    hook_spec,
                },
            )
            .unwrap();
        (ctx, prepared)
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn x3_each_launch_loads_the_compaction_extension_from_the_state_root() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, prepared) = prepare_in(tmp.path());
        let path = COMPACT_EXTENSION.path(&ctx.paths.state_root);
        assert!(path.starts_with(tmp.path().join("state/pi/extensions")));
        assert_eq!(prepared.extra_args.len(), 4, "{:?}", prepared.extra_args);
        assert_eq!(
            prepared.extra_args[..2],
            [
                "--extension".to_string(),
                path.to_string_lossy().into_owned()
            ]
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            COMPACT_EXTENSION.text
        );
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(mode(&tmp.path().join("state/pi")), 0o700);

        let mut teammate = Teammate {
            agent: HarnessKind::Pi,
            model: Some("ollama/qwen3.8".into()),
            inherit_plugins: false,
            ..Teammate::default()
        };
        teammate.args.extend(prepared.extra_args.iter().cloned());
        let cmd =
            pi_family_command("pi".into(), &teammate, Session::Fresh("s"), "PROMPT", None).unwrap();
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let at = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert!(at("--no-extensions") < at("--extension"));
        assert!(at("--extension") < at("--"));
        assert_eq!(args[at("--extension") + 1], path.to_string_lossy());
    }

    #[test]
    fn each_launch_loads_the_journal_extension_after_the_compaction_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, prepared) = prepare_in(tmp.path());
        let state = tmp.path().join("state");
        let extensions: Vec<&str> = prepared
            .extra_args
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair[0], "--extension");
                pair[1].as_str()
            })
            .collect();
        assert_eq!(extensions.len(), 2, "{:?}", prepared.extra_args);
        assert_eq!(
            Path::new(extensions[0]),
            COMPACT_EXTENSION.path(&ctx.paths.state_root)
        );
        let journal = Path::new(extensions[1]);
        assert_eq!(journal.parent().unwrap(), state.join("pi/extensions"));
        let name = journal.file_name().unwrap().to_string_lossy();
        assert!(
            name.starts_with("horch-journal-") && name.ends_with(".ts"),
            "{name}"
        );
        assert_eq!(mode(journal), 0o600);
        let extra = vec![
            "--role".to_string(),
            "pi-1".to_string(),
            "--state-dir".to_string(),
            state.to_string_lossy().into_owned(),
        ];
        let expected = super::super::hooks::pi_extension(&super::super::hooks::HookCall {
            horch: &ctx.bins.horch_exe,
            extra: &extra,
        });
        assert_eq!(std::fs::read_to_string(journal).unwrap(), expected);

        let (_, again) = prepare_in(tmp.path());
        assert_eq!(again.extra_args, prepared.extra_args);
    }

    fn command_args(teammate: &Teammate) -> Vec<String> {
        pi_family_command("bin".into(), teammate, Session::Fresh("s"), "PROMPT", None)
            .unwrap()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    const PRIME_REFUSED: [&str; 6] = [
        "--no-extensions",
        "-e",
        "--extension",
        "--tools",
        "--no-tools",
        "--exclude-tools",
    ];

    #[test]
    fn arc_10_a_prime_command_has_no_flag_prime_refuses() {
        for tools in [Some(vec![]), Some(vec!["read".to_string()])] {
            let prime = Teammate {
                agent: HarnessKind::Prime,
                model: Some("anthropic/claude-opus-5-5".into()),
                inherit_plugins: false,
                tools: tools.clone(),
                disallowed_tools: vec!["bash".into()],
                ..Teammate::default()
            };
            let args = command_args(&prime);
            for flag in PRIME_REFUSED {
                assert!(!args.iter().any(|a| a == flag), "{flag} in {args:?}");
            }
            for flag in ["--no-skills", "--no-prompt-templates", "--no-themes"] {
                assert!(args.iter().any(|a| a == flag), "{flag} missing: {args:?}");
            }

            let pi = Teammate {
                agent: HarnessKind::Pi,
                ..prime.clone()
            };
            let args = command_args(&pi);
            let tool_flag = if tools.as_ref().is_some_and(Vec::is_empty) {
                "--no-tools"
            } else {
                "--tools"
            };
            for flag in ["--no-extensions", tool_flag, "--exclude-tools"] {
                assert!(args.iter().any(|a| a == flag), "{flag} missing: {args:?}");
            }
        }
    }

    fn full_args(teammate: &Teammate, session: Session<'_>) -> Vec<String> {
        pi_family_command("bin".into(), teammate, session, "PROMPT", None)
            .unwrap()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn pi_with(f: impl FnOnce(&mut Teammate)) -> Teammate {
        let mut t = Teammate {
            agent: HarnessKind::Pi,
            model: Some("ollama/qwen3.8".into()),
            inherit_plugins: true,
            args: vec!["--skill".into(), "/s".into()],
            ..Teammate::default()
        };
        f(&mut t);
        t
    }

    #[test]
    fn pi_flags_per_tool_capability() {
        let session = Session::Unmanaged;
        let none = full_args(&pi_with(|_| {}), session);
        assert_eq!(
            none,
            [
                "--model",
                "ollama/qwen3.8",
                "--no-approve",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );

        let empty = full_args(&pi_with(|t| t.tools = Some(vec![])), session);
        assert_eq!(empty[2], "--no-tools");
        assert!(!empty.iter().any(|a| a == "--tools"), "{empty:?}");

        let some = full_args(
            &pi_with(|t| t.tools = Some(vec!["read".into(), "grep".into()])),
            session,
        );
        assert_eq!(some[2..4], ["--tools", "read,grep"]);

        let deny = full_args(
            &pi_with(|t| t.disallowed_tools = vec!["bash".into(), "edit".into()]),
            session,
        );
        assert_eq!(deny[2..4], ["--exclude-tools", "bash,edit"]);

        let all = full_args(
            &pi_with(|t| {
                t.effort = Some("high".into());
                t.tools = Some(vec!["read".into()]);
                t.disallowed_tools = vec!["bash".into()];
                t.inherit_plugins = false;
            }),
            session,
        );
        assert_eq!(
            all,
            [
                "--model",
                "ollama/qwen3.8",
                "--thinking",
                "high",
                "--tools",
                "read",
                "--exclude-tools",
                "bash",
                "--no-extensions",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-approve",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );
    }

    #[test]
    fn prime_flags_skip_tool_and_extension_flags() {
        let prime = Teammate {
            agent: HarnessKind::Prime,
            model: Some("anthropic/claude-opus-5-5".into()),
            inherit_plugins: false,
            tools: Some(vec![]),
            disallowed_tools: vec!["bash".into()],
            ..Teammate::default()
        };
        assert_eq!(
            full_args(&prime, Session::Unmanaged),
            [
                "--model",
                "anthropic/claude-opus-5-5",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--",
                "PROMPT"
            ]
        );
    }

    #[test]
    fn session_flag_follows_who_mints_the_id() {
        let pi = pi_with(|_| {});
        let tail = |t: &Teammate, s| full_args(t, s)[2..].to_vec();
        assert_eq!(
            tail(&pi, Session::Fresh("s1")),
            [
                "--no-approve",
                "--session-id",
                "s1",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );
        assert_eq!(
            tail(&pi, Session::Resume("s1")),
            [
                "--no-approve",
                "--session-id",
                "s1",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );
        assert_eq!(
            tail(&pi, Session::Unmanaged),
            ["--no-approve", "--skill", "/s", "--", "PROMPT"]
        );

        let prime = Teammate {
            agent: HarnessKind::Prime,
            model: Some("m".into()),
            inherit_plugins: true,
            ..Teammate::default()
        };
        assert_eq!(tail(&prime, Session::Fresh("s1")), ["--", "PROMPT"]);
        assert_eq!(
            tail(&prime, Session::Resume("s1")),
            ["--resume", "s1", "--", "PROMPT"]
        );
        assert_eq!(tail(&prime, Session::Unmanaged), ["--", "PROMPT"]);
    }

    #[test]
    fn is_intact_rejects_missing_dir_link_and_wrong_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("ext.ts");
        assert!(!COMPACT_EXTENSION.is_intact(&file), "missing file");
        std::fs::create_dir(&file).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&file), "directory");
        std::fs::remove_dir(&file).unwrap();

        std::fs::write(&file, COMPACT_EXTENSION.text).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&file), "wrong mode");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(COMPACT_EXTENSION.is_intact(&file));

        std::fs::write(&file, "other").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&file), "other bytes");

        let link = tmp.path().join("link.ts");
        std::fs::write(&file, COMPACT_EXTENSION.text).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&link), "symlink");
    }

    #[test]
    fn x3_an_intact_file_is_left_as_it_is() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, _) = prepare_in(tmp.path());
        let path = COMPACT_EXTENSION.path(&ctx.paths.state_root);
        let before = std::fs::metadata(&path).unwrap().ino();
        prepare_in(tmp.path());
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), before);
    }

    #[test]
    fn x3_a_changed_extension_file_is_written_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, _) = prepare_in(tmp.path());
        let path = COMPACT_EXTENSION.path(&ctx.paths.state_root);

        std::fs::write(&path, "export default (pi) => { /* changed */ };").unwrap();
        prepare_in(tmp.path());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            COMPACT_EXTENSION.text
        );
        assert_eq!(mode(&path), 0o600);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        prepare_in(tmp.path());
        assert_eq!(mode(&path), 0o600);

        let elsewhere = tmp.path().join("elsewhere.ts");
        std::fs::write(&elsewhere, COMPACT_EXTENSION.text).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        prepare_in(tmp.path());
        assert!(!std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            COMPACT_EXTENSION.text
        );
        assert_eq!(
            std::fs::read_to_string(&elsewhere).unwrap(),
            COMPACT_EXTENSION.text
        );
    }

    #[test]
    fn x3_the_operators_pi_agent_dir_is_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let agent = tmp.path().join("home/.pi/agent");
        std::fs::create_dir_all(agent.join("extensions")).unwrap();
        std::fs::write(agent.join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
        let listing = |dir: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let before = (listing(&agent), listing(&agent.join("extensions")));
        let (_, prepared) = prepare_in(tmp.path());
        assert!(
            prepared.env.is_empty(),
            "no PI_CODING_AGENT_DIR: {:?}",
            prepared.env
        );
        assert_eq!(
            (listing(&agent), listing(&agent.join("extensions"))),
            before
        );
        assert_eq!(
            std::fs::read_to_string(agent.join("settings.json")).unwrap(),
            r#"{"theme":"dark"}"#
        );
        assert!(!tmp
            .path()
            .join("home/.pi/agent/pi-vcc-config.json")
            .exists());
    }

    #[test]
    fn project_hooks_of_a_pi_extension_stay_off_without_inherit_plugins() {
        let off = full_args(&pi_with(|t| t.inherit_plugins = false), Session::Unmanaged);
        assert!(off.iter().any(|a| a == "--no-extensions"), "{off:?}");
    }

    fn hook_spec(dir: &Path, teammate_hooks: Value) -> PathBuf {
        let spec = json!({
            "version": 1, "harness": "pi", "persona": "p", "role": "pi-1",
            "record_id": "r", "worker_id": null, "ledger": "/l", "workdir": dir,
            "run_limit": "unlimited",
            "levels": {"base": {}, "teammate": teammate_hooks},
        });
        let path = dir.join("spec.json");
        std::fs::write(&path, spec.to_string()).unwrap();
        path
    }

    fn hook_commands(prepared: &Prepared) -> Value {
        let [(name, commands)] = prepared.env.as_slice() else {
            panic!("{:?}", prepared.env);
        };
        assert_eq!(name, "HORCH_PI_HOOKS");
        serde_json::from_str(commands.to_str().unwrap()).unwrap()
    }

    #[test]
    fn a_pane_with_native_hooks_loads_the_hook_extension_with_1_command_per_event() {
        let tmp = tempfile::tempdir().unwrap();
        let guard = json!([{"id": "guard", "run": ["/bin/true"]}]);
        let hooks = json!({"pre_tool": guard, "turn_end": [{"use": "turn-gate"}]});
        let spec = hook_spec(tmp.path(), hooks);
        let (ctx, prepared) = prepare_with_hooks(tmp.path(), Some(&spec));
        let path = HOOKS_EXTENSION.path(&ctx.paths.state_root);
        assert_eq!(
            prepared.extra_args[2..4],
            ["--extension".to_string(), path.to_string_lossy().into()]
        );
        let installed = std::fs::read_to_string(&path).unwrap();
        assert_eq!(installed, HOOKS_EXTENSION.text);
        assert_eq!(mode(&path), 0o600);
        let commands = hook_commands(&prepared);
        let events: Vec<&String> = commands.as_object().unwrap().keys().collect();
        assert_eq!(events, ["pre_tool", "turn_end"]);
        for event in events {
            let command = commands[event].as_str().unwrap();
            let run = format!("hook run --spec '{}' --event {event} ", spec.display());
            assert!(command.contains(&run), "{command}");
        }
    }

    #[test]
    fn a_pane_without_a_usable_native_hook_starts_without_the_hook_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger_only = json!({"pre_finish": [{"use": "rust-format"}]});
        let ledger_only = hook_spec(tmp.path(), ledger_only);
        for spec in [ledger_only.as_path(), Path::new("/no/such/spec.json")] {
            let (_, prepared) = prepare_with_hooks(tmp.path(), Some(spec));
            let hooks = |arg: &String| arg.contains("/horch-hooks-");
            assert!(
                !prepared.extra_args.iter().any(hooks),
                "{:?}",
                prepared.extra_args
            );
            assert!(prepared.env.is_empty(), "{:?}", prepared.env);
        }
    }

    const HOOK_DRIVER: &str = r#"
const handlers = {}, told = [];
const pi = { on: (name, fn) => { handlers[name] = fn; }, sendMessage: (m) => told.push(m.content) };
(await import(process.argv[2])).default(pi);
const out = [];
for (const [name, event] of JSON.parse(process.argv[3])) {
  out.push((await handlers[name](event, { cwd: "/work" })) ?? null);
}
console.log(JSON.stringify({ out, told }));
"#;

    fn drive_extension(commands: Value, events: Value) -> Value {
        let tmp = tempfile::tempdir().unwrap();
        let extension = tmp.path().join("horch-hooks.mts");
        std::fs::write(&extension, HOOKS_EXTENSION.text).unwrap();
        let driver = tmp.path().join("driver.mjs");
        std::fs::write(&driver, HOOK_DRIVER).unwrap();
        let ran = Command::new("node")
            .arg("--no-warnings")
            .args([&driver, &extension])
            .arg(events.to_string())
            .env(HOOKS_ENV, commands.to_string())
            .output()
            .expect("this test needs node on PATH");
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{errors}");
        serde_json::from_slice(&ran.stdout).unwrap()
    }

    #[test]
    fn the_extension_refuses_1_stop_for_each_prompt() {
        let refuse = r#"grep -q 'Active":false' && echo '{"continue":true,"entries":["no"]}'"#;
        let stop = json!(["agent_before_settle", {"entries": ["old"], "continue": false}]);
        let events = json!([stop, stop, ["input", {}], stop]);
        let ran = drive_extension(json!({"turn_end": refuse}), events);
        let refused = json!({"continue": true, "entries": ["old", "no"]});
        let passed = json!({"continue": false, "entries": ["old"]});
        assert_eq!(ran["out"], json!([refused, passed, null, refused]));
    }

    #[test]
    fn the_extension_sends_no_file_content_and_an_absolute_path() {
        let echo = r#"printf '{"block":true,"reason":%s}' "$(sed 's/"/\\"/g; s/.*/"&"/')""#;
        let input = json!({"path": "src/a.rs", "content": "SECRET"});
        let events = json!([["tool_call", {"toolName": "write", "input": input}]]);
        let ran = drive_extension(json!({"pre_tool": echo}), events);
        let sent = r#"{"toolName":"write","input":{"path":"/work/src/a.rs"}}"#;
        assert_eq!(ran["out"], json!([{"block": true, "reason": sent}]));
    }

    #[test]
    fn a_runner_that_fails_or_answers_no_json_lets_the_tool_run() {
        let events = json!([["tool_call", {"toolName": "bash", "input": {"command": "ls"}}]]);
        for broken in ["exit 3", "echo no json", "kill -9 $$"] {
            let ran = drive_extension(json!({"pre_tool": broken}), events.clone());
            assert_eq!(ran, json!({"out": [null], "told": []}), "{broken}");
        }
    }

    #[test]
    fn a_hook_that_only_tells_sends_its_text_to_the_model() {
        let tell = r#"echo '{"entries":[{"content":"a note"}]}'"#;
        let event = json!({"toolName": "bash", "input": {"command": "ls"}});
        let events = json!([["tool_call", event], ["tool_result", event]]);
        let commands = json!({"pre_tool": tell, "post_tool": tell});
        let ran = drive_extension(commands, events);
        let expected = json!({"out": [null, null], "told": ["a note", "a note"]});
        assert_eq!(ran, expected);
    }

    fn fake_pi(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("fake-pi");
        crate::test_support::write_warmed(&path, &format!("#!/bin/sh\n{body}\n"), &[]);
        path
    }

    fn pi_ctx(tmp: &Path, home: &Path, bin: &Path, extra: &[(&str, &str)]) -> RuntimeContext {
        let mut env = MapEnv::new(tmp)
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_STATE_DIR", &tmp.join("state").to_string_lossy())
            .with("HORCH_PI_BIN", &bin.to_string_lossy());
        for (k, v) in extra {
            env = env.with(k, v);
        }
        RuntimeContext::from_env(&env).unwrap()
    }

    #[test]
    fn rule_1_pi_teammate_names_no_fixed_model_or_local_only_promise() {
        let roster = crate::roster::Roster::builtin().unwrap();
        let pi = roster.require("pi").unwrap();
        assert_eq!(pi.model, None);
        assert_eq!(pi.compact_at, None);
        let brief = pi.brief_description.to_ascii_lowercase();
        assert!(!brief.contains("ollama"), "{brief}");
        assert!(!brief.contains("nothing leaves"), "{brief}");
        assert!(!pi.persona.to_ascii_lowercase().contains("pi local"));
        assert!(roster.check().is_empty(), "{:?}", roster.check());
    }

    #[test]
    fn rule_2_pi_resolves_default_model_from_settings_or_list_models() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let agent = home.join(".pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(
            agent.join("settings.json"),
            r#"{"defaultProvider":"localbox","defaultModel":"default-m"}"#,
        )
        .unwrap();
        let bin = fake_pi(
            tmp.path(),
            r#"if [ "$1" = "--list-models" ]; then printf 'provider model context max-out thinking images\nlocalbox default-m 64K 8K no no\n'; fi"#,
        );
        let ctx = pi_ctx(tmp.path(), &home, &bin, &[]);
        assert_eq!(
            Pi.resolve_default_model(&ctx).as_deref(),
            Some("localbox/default-m")
        );
    }

    #[test]
    fn rule_3_pi_refuses_unlisted_model_and_empty_model_list_before_pane_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let bin = fake_pi(
            tmp.path(),
            r#"if [ "$1" = "--list-models" ]; then printf 'provider model context max-out thinking images\nlocalbox m1 64K 8K no no\ncloudbox m2 128K 16K yes no\n'; fi"#,
        );
        let ctx = pi_ctx(tmp.path(), &home, &bin, &[]);
        let t = Teammate {
            name: "pi".into(),
            agent: HarnessKind::Pi,
            ..Teammate::default()
        };
        assert_eq!(Pi.launch_model_refusal(&ctx, &t, "localbox/m1"), None);
        let why = Pi
            .launch_model_refusal(&ctx, &t, "localbox/missing")
            .expect("unlisted model must refuse");
        assert!(why.contains("localbox/missing"), "{why}");
        assert!(why.contains("localbox/m1"), "{why}");
        assert!(why.contains("cloudbox/m2"), "{why}");
        assert!(why.contains("models.json"), "{why}");

        let empty_bin = fake_pi(
            tmp.path(),
            r#"if [ "$1" = "--list-models" ]; then printf 'No models available. Use /login to log into a provider.\n'; fi"#,
        );
        let empty_ctx = pi_ctx(tmp.path(), &home, &empty_bin, &[]);
        let empty_why = Pi
            .launch_model_refusal(&empty_ctx, &t, "")
            .expect("empty model list must refuse");
        assert!(empty_why.contains("models.json"), "{empty_why}");
    }

    #[test]
    fn rule_4_pi_key_env_var_missing_refuses_with_name_and_never_value() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let agent = home.join(".pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(
            agent.join("models.json"),
            json!({
                "providers": {
                    "cloudbox": {
                        "baseUrl": "https://api.example.invalid/v1",
                        "api": "openai-completions",
                        "apiKey": "$CLOUD_BOX_TOKEN",
                        "models": [{"id": "m1", "contextWindow": 131072}]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let bin = fake_pi(
            tmp.path(),
            r#"if [ "$1" = "--list-models" ]; then printf 'provider model context max-out thinking images\ncloudbox m1 131K 16K no no\n'; fi"#,
        );
        let t = Teammate {
            name: "pi".into(),
            agent: HarnessKind::Pi,
            ..Teammate::default()
        };
        let missing = pi_ctx(tmp.path(), &home, &bin, &[]);
        let why = Pi
            .launch_model_refusal(&missing, &t, "cloudbox/m1")
            .expect("missing key env var must refuse");
        assert!(why.contains("CLOUD_BOX_TOKEN"), "{why}");
        let prep_err = Pi
            .prepare(
                &missing,
                &PrepareRequest {
                    role: "pi-1",
                    exec_rules: &[],
                    skills: None,
                    compact_window: None,
                    teammate: &t,
                    model: "cloudbox/m1",
                    workdir: tmp.path(),
                    shell_env: &[],
                    hook_spec: None,
                },
            )
            .err()
            .expect("missing key env var must fail prepare")
            .to_string();
        assert!(prep_err.contains("CLOUD_BOX_TOKEN"), "{prep_err}");

        let secret = "secret-value-must-never-appear";
        let present = pi_ctx(tmp.path(), &home, &bin, &[("CLOUD_BOX_TOKEN", secret)]);
        assert_eq!(Pi.launch_model_refusal(&present, &t, "cloudbox/m1"), None);
    }

    #[test]
    fn rule_6_pi_window_comes_from_models_json_not_a_fixed_table() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let agent = home.join(".pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(
            agent.join("models.json"),
            json!({
                "providers": {
                    "localbox": {
                        "baseUrl": "http://127.0.0.1:11434/v1",
                        "api": "openai-completions",
                        "apiKey": "dummy",
                        "models": [{"id": "small", "contextWindow": 65536}]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let t = Teammate {
            name: "pi".into(),
            agent: HarnessKind::Pi,
            ..Teammate::default()
        };
        let inputs = crate::harness::WindowInputs {
            home: &home,
            claude_config_dir: None,
            claude_managed_settings: Path::new("/nonexistent"),
            codex_home: Path::new("/nonexistent"),
            prime_agent_dir: Path::new("/nonexistent"),
            workdir: tmp.path(),
            process_window: None,
            teammate: &t,
            model: "localbox/small",
        };
        let got = Pi
            .operator_window(&inputs)
            .expect("models.json window must be read");
        assert_eq!(got.tokens, Some(65536));
        assert!(crate::compaction::window::MODEL_WINDOWS.is_empty());
    }

    #[test]
    fn rule_8_pi_under_hc_refuses_older_than_1_1_0_and_allows_newer_or_unreadable() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let old = fake_pi(tmp.path(), r#"echo 1.0.9"#);
        let hc_old = pi_ctx(tmp.path(), &home, &old, &[("HORCH_BACKEND", "hc")]);
        let why = Pi
            .launch_refusal(&hc_old, tmp.path())
            .expect("pi 1.0.9 under hc must refuse");
        assert!(why.contains("1.0.9"), "{why}");
        assert!(why.contains("1.1.0"), "{why}");

        let herdr_old = pi_ctx(tmp.path(), &home, &old, &[("HORCH_BACKEND", "herdr")]);
        assert_eq!(Pi.launch_refusal(&herdr_old, tmp.path()), None);

        let exact = fake_pi(tmp.path(), r#"echo 1.1.0"#);
        let hc_exact = pi_ctx(tmp.path(), &home, &exact, &[("HORCH_BACKEND", "hc")]);
        assert_eq!(Pi.launch_refusal(&hc_exact, tmp.path()), None);

        let newer = fake_pi(tmp.path(), r#"echo 1.10.0"#);
        let hc_newer = pi_ctx(tmp.path(), &home, &newer, &[("HORCH_BACKEND", "hc")]);
        assert_eq!(Pi.launch_refusal(&hc_newer, tmp.path()), None);

        let broken = fake_pi(tmp.path(), r#"exit 1"#);
        let hc_broken = pi_ctx(tmp.path(), &home, &broken, &[("HORCH_BACKEND", "hc")]);
        assert_eq!(Pi.launch_refusal(&hc_broken, tmp.path()), None);

        let garbage = fake_pi(tmp.path(), r#"echo unknown-build"#);
        let hc_garbage = pi_ctx(tmp.path(), &home, &garbage, &[("HORCH_BACKEND", "hc")]);
        assert_eq!(Pi.launch_refusal(&hc_garbage, tmp.path()), None);
    }

    #[test]
    fn rule_2_model_order_prefers_spawn_then_step_then_overlay_then_pi_default() {
        assert_eq!(
            resolve_model_order(
                Some("p/spawn"),
                Some("p/step"),
                Some("p/overlay"),
                Some("p/default")
            )
            .as_deref(),
            Some("p/spawn")
        );
        assert_eq!(
            resolve_model_order(None, Some("p/step"), Some("p/overlay"), Some("p/default"))
                .as_deref(),
            Some("p/step")
        );
        assert_eq!(
            resolve_model_order(None, None, Some("p/overlay"), Some("p/default")).as_deref(),
            Some("p/overlay")
        );
        assert_eq!(
            resolve_model_order(None, None, None, Some("p/default")).as_deref(),
            Some("p/default")
        );
        assert_eq!(resolve_model_order(None, None, None, None), None);
    }

    #[test]
    fn rule_4_header_vars_literals_commands_escapes_and_forbidden_key() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let agent = home.join(".pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(
            agent.join("models.json"),
            json!({
                "providers": {
                    "literal": {
                        "baseUrl": "http://127.0.0.1:11434/v1",
                        "apiKey": "dummy-literal",
                        "headers": {"X-Lit": "$$ESCAPED", "X-Bang": "$!KEEP"},
                        "models": [{"id": "m"}]
                    },
                    "cmd": {
                        "baseUrl": "https://api.example.invalid/v1",
                        "apiKey": "!echo ok",
                        "models": [{"id": "m"}]
                    },
                    "hdr": {
                        "baseUrl": "https://api.example.invalid/v1",
                        "apiKey": "dummy",
                        "headers": {"Authorization": "Bearer ${CUSTOM_HDR_KEY}"},
                        "models": [{"id": "m"}]
                    },
                    "bad": {
                        "baseUrl": "https://api.example.invalid/v1",
                        "apiKey": format!("${}", FORBIDDEN_ENV[0]),
                        "models": [{"id": "m"}]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let bin = fake_pi(
            tmp.path(),
            r#"if [ "$1" = "--list-models" ]; then printf 'provider model\nliteral m\ncmd m\nhdr m\nbad m\n'; fi"#,
        );
        let t = Teammate {
            name: "pi".into(),
            agent: HarnessKind::Pi,
            ..Teammate::default()
        };
        let empty = pi_ctx(tmp.path(), &home, &bin, &[]);
        assert_eq!(Pi.launch_model_refusal(&empty, &t, "literal/m"), None);
        assert_eq!(Pi.launch_model_refusal(&empty, &t, "cmd/m"), None);
        let hdr_why = Pi
            .launch_model_refusal(&empty, &t, "hdr/m")
            .expect("missing header env var must refuse");
        assert!(hdr_why.contains("CUSTOM_HDR_KEY"), "{hdr_why}");
        let bad_why = Pi
            .launch_model_refusal(&empty, &t, "bad/m")
            .expect("forbidden env var must refuse");
        assert!(bad_why.contains(FORBIDDEN_ENV[0]), "{bad_why}");

        let with_hdr = pi_ctx(tmp.path(), &home, &bin, &[("CUSTOM_HDR_KEY", "val")]);
        assert_eq!(Pi.launch_model_refusal(&with_hdr, &t, "hdr/m"), None);
        let cmd = Pi
            .build_command(
                &LaunchEnv::from_context(&with_hdr),
                &CommandSpec {
                    teammate: &Teammate {
                        model: Some("hdr/m".into()),
                        ..t
                    },
                    session: Session::Unmanaged,
                    prompt: "hi",
                    model_override: None,
                },
            )
            .unwrap();
        assert!(
            !cmd.get_envs()
                .any(|(k, v)| k == "CUSTOM_HDR_KEY" && v.is_none()),
            "provider key variable must not be removed from the pi child"
        );
    }

    #[test]
    fn rule_6_pi_context_spec_reads_window_and_reserve_from_config() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let agent = home.join(".pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(
            agent.join("models.json"),
            json!({
                "providers": {
                    "localbox": {
                        "baseUrl": "http://127.0.0.1:11434/v1",
                        "apiKey": "dummy",
                        "models": [{"id": "small", "contextWindow": 65536}]
                    },
                    "cloudbox": {
                        "baseUrl": "https://api.example.invalid/v1",
                        "apiKey": "$KEY",
                        "models": [{"id": "huge", "contextWindow": 500000}]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            agent.join("settings.json"),
            json!({
                "compaction": {
                    "reserveTokens": 8192,
                    "modelOverrides": {
                        "cloudbox/huge": {"reserveTokens": 20000}
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let bin = fake_pi(tmp.path(), "exit 0");
        let ctx = pi_ctx(tmp.path(), &home, &bin, &[]);
        let small = Pi.model_context_spec(&ctx, "localbox/small").unwrap();
        assert_eq!(small.window, 65536);
        assert_eq!(small.reserve, 8192);
        assert_eq!(small.native_trigger, 57344);
        assert_eq!(small.threshold, 45875);

        let huge = Pi.model_context_spec(&ctx, "cloudbox/huge").unwrap();
        assert_eq!(huge.window, 500000);
        assert_eq!(huge.reserve, 20000);
        assert_eq!(huge.native_trigger, 480000);
        assert_eq!(huge.threshold, 384000);
    }

    #[test]
    fn mut_09_pi_list_models_scrubs_forbidden_env() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let key = FORBIDDEN_ENV[0];
        let bin = fake_pi(
            tmp.path(),
            &format!(
                r#"if [ -n "${{{key}:-}}" ]; then echo "leaked" >&2; exit 2; fi
printf 'provider model\nlocalbox m1\n'"#
            ),
        );
        let ctx = pi_ctx(tmp.path(), &home, &bin, &[]);
        let models = list_models(&ctx).unwrap();
        assert_eq!(models, ["localbox/m1"]);
    }

    #[test]
    fn rule_5_is_local_url_and_model_info_measure_address_and_price() {
        for local in [
            "http://localhost:11434/v1",
            "http://127.0.0.1:8080/v1",
            "http://127.1.2.3:9000/v1",
            "http://[::1]:11434/v1",
            "http://0.0.0.0:11434/v1",
            "http://api.localhost/v1",
        ] {
            assert!(is_local_url(local), "expected local: {local}");
        }
        for remote in [
            "https://api.example.invalid/v1",
            "http://192.168.1.50:11434/v1",
            "http://10.0.0.5:8000/v1",
            "http://gpu-box.local:11434/v1",
        ] {
            assert!(!is_local_url(remote), "expected remote: {remote}");
        }

        let doc = json!({
            "providers": {
                "localbox": {
                    "baseUrl": "http://127.0.0.1:11434/v1",
                    "models": [
                        {"id": "m-local"},
                        {"id": "m-override-remote", "baseUrl": "https://api.example.invalid/v1"}
                    ]
                },
                "cloudbox": {
                    "baseUrl": "https://api.example.invalid/v1",
                    "models": [
                        {"id": "free", "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0}},
                        {"id": "paid", "cost": {"input": 1.5, "output": 6.0}},
                        {"id": "unknown"}
                    ],
                    "modelOverrides": {
                        "free": {"cost": {"output": 0.5}}
                    }
                }
            }
        });
        let local = model_info_in_doc(Some(&doc), "localbox/m-local");
        assert_eq!(local.locality, PiLocality::Local);
        assert!(!local.costs_money());

        let over_remote = model_info_in_doc(Some(&doc), "localbox/m-override-remote");
        assert_eq!(over_remote.locality, PiLocality::Remote);
        assert!(over_remote.costs_money());

        let overridden_paid = model_info_in_doc(Some(&doc), "cloudbox/free");
        assert_eq!(overridden_paid.locality, PiLocality::Remote);
        assert_eq!(overridden_paid.pricing, PiPricing::Paid);
        assert!(overridden_paid.costs_money());

        let unknown = model_info_in_doc(Some(&doc), "cloudbox/unknown");
        assert_eq!(unknown.locality, PiLocality::Remote);
        assert_eq!(unknown.pricing, PiPricing::Unknown);
        assert!(unknown.costs_money());

        let llama = model_info_in_doc(None, "llama.cpp/local-gguf");
        assert_eq!(llama.locality, PiLocality::Local);
        assert!(!llama.costs_money());
    }
}
