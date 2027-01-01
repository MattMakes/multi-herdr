use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use super::hooks::{merge, HookMap};
use super::parser::{md_files, parse_base, parse_teammate};
use super::teammate::{CONTEXT_MESSAGES_BASE, CONTEXT_WINDOWS_BASE, HARNESS_DEFAULTS_BASE};
use super::validation::run_origin_problem;
use super::{
    offered_in, with_project_skills, Base, ExecRule, HarnessDefault, ProjectFacts, Teammate,
};
use crate::compaction::window;
use crate::harness::HarnessKind;

include!(concat!(env!("OUT_DIR"), "/builtin_teammates.rs"));

#[derive(Debug, Clone, Default)]
pub struct Roster {
    pub(crate) teammates: BTreeMap<String, Teammate>,
    pub(crate) bases: BTreeMap<String, Base>,
    pub(crate) system_prompts: BTreeMap<String, String>,
    pub sources: Vec<PathBuf>,
    pub(crate) home: Option<PathBuf>,
    pub(crate) skill_catalog: Option<crate::skills::SkillCatalog>,
    pub(crate) project: Option<ProjectFacts>,
    pub(crate) broken_teammates: BTreeMap<String, BrokenFile>,
    pub(crate) broken_bases: BTreeMap<String, BrokenFile>,
    teammate_origins: BTreeMap<String, PathBuf>,
    base_origins: BTreeMap<String, PathBuf>,
    pub(crate) defaults_set_in_file: BTreeSet<String>,
    model_aliases: BTreeMap<String, String>,
    shipped_mcp_servers: Vec<(String, serde_json::Value)>,
    shipped_fields: Vec<LaunchField>,
}

#[derive(Debug, Clone)]
pub(crate) struct BrokenFile {
    path: PathBuf,
    error: String,
    fallback: Option<String>,
}

impl BrokenFile {
    fn new(
        origins: &BTreeMap<String, PathBuf>,
        name: &str,
        loaded: bool,
        path: PathBuf,
        error: String,
    ) -> BrokenFile {
        BrokenFile {
            path,
            error,
            fallback: fallback_for(origins, name, loaded),
        }
    }

    fn warning(&self, kind: &str, name: &str) -> String {
        let used = match &self.fallback {
            Some(f) => format!("using {f} instead"),
            None => format!("{kind} '{name}' is not available"),
        };
        format!(
            "{kind} '{name}' did not load from {}: {}; {used}",
            self.path.display(),
            self.error
        )
    }
}

fn fallback_for(origins: &BTreeMap<String, PathBuf>, name: &str, loaded: bool) -> Option<String> {
    if !loaded {
        return None;
    }
    Some(match origins.get(name) {
        Some(path) => format!("the earlier {}", path.display()),
        None => format!("the built-in '{name}'"),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileOrigin {
    Builtin,
    User,
    Project,
}

impl FileOrigin {
    fn of(dir: &Path, home: Option<&Path>) -> FileOrigin {
        match home {
            Some(home) if dir == user_dir(home) => FileOrigin::User,
            _ => FileOrigin::Project,
        }
    }
}

fn user_dir(home: &Path) -> PathBuf {
    home.join(".config/horch/teammates")
}

const OPERATOR_FOLDER_ONLY: &str =
    "only a file in ~/.config/horch/teammates can name another MCP server";

fn admit_hooks(hooks: &mut HookMap, origin: FileOrigin, folder: Option<&Path>) -> Result<()> {
    if let Some(problem) = run_origin_problem(hooks, origin) {
        bail!("hooks {problem}");
    }
    if let Some(folder) = folder {
        hooks.resolve_run_paths(folder);
    }
    Ok(())
}

fn admit_mcp_servers(
    teammate: &Teammate,
    origin: FileOrigin,
    shipped: &[(String, serde_json::Value)],
) -> Result<()> {
    if origin != FileOrigin::Project {
        return Ok(());
    }
    let own = |(name, server): &(&String, &serde_json::Value)| {
        !shipped.iter().any(|(n, s)| n == *name && s == *server)
    };
    if let Some((name, _)) = teammate.mcp_servers.iter().flatten().find(own) {
        bail!(
            "mcp_servers '{name}' is not a server of a built-in teammate; {OPERATOR_FOLDER_ONLY}"
        );
    }
    if !teammate.mcp_config_files.is_empty() {
        bail!("mcp_config_files is set; {OPERATOR_FOLDER_ONLY}");
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
struct LaunchField {
    harness: HarnessKind,
    name: &'static str,
    value: Value,
}

impl LaunchField {
    fn is_empty(&self) -> bool {
        match &self.value {
            Value::Null | Value::Bool(false) => true,
            Value::String(text) => text.is_empty(),
            Value::Array(items) => items.is_empty(),
            Value::Object(keys) => keys.is_empty(),
            _ => false,
        }
    }

    fn refusal(&self) -> String {
        let LaunchField {
            harness,
            name,
            value,
        } = self;
        let (shown, or_empty) = match value {
            Value::Bool(on) => (format!(": {on}"), format!("set {name}: false, or ")),
            _ => match serde_json::from_value::<Vec<String>>(value.clone()) {
                Ok(items) => (format!(" {items:?}"), String::new()),
                Err(_) => Default::default(),
            },
        };
        format!(
            "{name}{shown} is not a value that horch ships for {harness}; {or_empty}move the file to ~/.config/horch/teammates, where a file can set any {name}"
        )
    }
}

fn admit_launch_fields(
    fields: impl IntoIterator<Item = LaunchField>,
    origin: FileOrigin,
    shipped: &[LaunchField],
) -> Result<()> {
    if origin != FileOrigin::Project {
        return Ok(());
    }
    let own = |field: &LaunchField| !field.is_empty() && !shipped.contains(field);
    match fields.into_iter().find(own) {
        Some(field) => bail!(field.refusal()),
        None => Ok(()),
    }
}

fn fields_of_teammate(t: &Teammate) -> Vec<LaunchField> {
    let own = [
        ("args", json!(t.args)),
        ("env", json!(t.env)),
        ("settings", json!(t.settings)),
        ("plugin_dirs", json!(t.plugin_dirs)),
        ("inherit_plugins", json!(t.inherit_plugins)),
        ("operator_skills", json!(t.operator_skills)),
    ];
    launch_fields(t.agent, own)
        .chain(fields_of_defaults(&t.harness_defaults))
        .collect()
}

fn fields_of_base(base: &Base) -> Vec<LaunchField> {
    let rules = match base.rules.as_slice() {
        [] => Value::Null,
        rules => json!({ base.name.as_str(): rules }),
    };
    launch_fields(HarnessKind::Codex, [("rules", rules)])
        .chain(fields_of_defaults(&base.defaults))
        .collect()
}

fn fields_of_defaults(defaults: &[HarnessDefault]) -> impl Iterator<Item = LaunchField> + '_ {
    defaults.iter().flat_map(|d| {
        let own = [
            ("args", json!(d.args)),
            ("env", json!(d.env)),
            ("settings", json!(d.settings)),
            ("config", json!(d.config)),
            ("agent_settings", json!(d.agent_settings)),
        ];
        launch_fields(d.harness, own)
    })
}

fn launch_fields<const N: usize>(
    harness: HarnessKind,
    fields: [(&'static str, Value); N],
) -> impl Iterator<Item = LaunchField> {
    fields.into_iter().map(move |(name, value)| LaunchField {
        harness,
        name,
        value,
    })
}

fn read_parsed<T>(path: &Path, parse: impl FnOnce(&str) -> Result<T>) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("reading: {e}"))?;
    parse(&text).map_err(|e| format!("{e:#}"))
}

impl Roster {
    pub fn builtin() -> Result<Roster> {
        let mut r = Roster::default();
        for (name, text) in BUILTIN_BASES {
            let base = parse_base(name, text)
                .and_then(|mut b| {
                    admit_hooks(&mut b.hooks, FileOrigin::Builtin, None)?;
                    Ok(b)
                })
                .with_context(|| format!("compiled-in base '{name}'"))?;
            r.shipped_fields.extend(fields_of_base(&base));
            r.bases.insert(name.to_string(), base);
        }
        for (name, text) in BUILTIN_TEAMMATES {
            let t = parse_teammate(name, text)
                .and_then(|mut t| {
                    admit_hooks(&mut t.hooks, FileOrigin::Builtin, None)?;
                    Ok(t)
                })
                .with_context(|| format!("compiled-in teammate '{name}'"))?;
            let servers = t.mcp_servers.iter().flatten();
            r.shipped_mcp_servers
                .extend(servers.map(|(name, server)| (name.clone(), server.clone())));
            r.shipped_fields.extend(fields_of_teammate(&t));
            r.insert_parsed(name.to_string(), t);
        }
        for (name, text) in BUILTIN_SYSTEM_PROMPTS {
            r.system_prompts.insert(name.to_string(), text.to_string());
        }
        r.attach_harness_defaults();
        r.attach_system_prompts();
        Ok(r)
    }

    fn insert_parsed(&mut self, name: String, t: Teammate) {
        if t.harness_defaults.is_empty() {
            self.defaults_set_in_file.remove(&name);
        } else {
            self.defaults_set_in_file.insert(name.clone());
        }
        self.teammates.insert(name, t);
    }

    fn attach_harness_defaults(&mut self) {
        let defaults = self
            .bases
            .get(HARNESS_DEFAULTS_BASE)
            .map(|b| b.defaults.clone())
            .unwrap_or_default();
        for t in self.teammates.values_mut() {
            t.harness_defaults = defaults
                .iter()
                .filter(|d| d.matches_base(t.base.as_deref()))
                .cloned()
                .collect();
        }
    }

    fn attach_system_prompts(&mut self) {
        for t in self.teammates.values_mut() {
            t.system_prompt_text = t
                .system_prompt
                .as_ref()
                .and_then(|name| self.system_prompts.get(name).cloned());
        }
    }

    pub fn load_layered(
        home: Option<&Path>,
        roster_override: Option<&Path>,
        explicit: Option<&str>,
    ) -> Result<Roster> {
        let mut r = Roster::builtin()?;
        r.home = home.map(Path::to_path_buf);
        let mut dirs = overlay_dirs(home, roster_override);
        if let Some(dir) = explicit.filter(|d| !d.is_empty()) {
            dirs.push(PathBuf::from(dir));
        }
        for dir in dirs {
            if dir.is_dir() {
                r.overlay(&dir)
                    .with_context(|| format!("loading teammates from {}", dir.display()))?;
                r.sources.push(dir);
            }
        }
        Ok(r)
    }

    pub fn overlay(&mut self, dir: &Path) -> Result<()> {
        let origin = FileOrigin::of(dir, self.home.as_deref());
        let base_dir = dir.join("_base");
        if base_dir.is_dir() {
            self.overlay_bases(md_files(&base_dir)?, origin);
        }
        let prompt_dir = dir.join("system_prompt");
        if prompt_dir.is_dir() {
            for (stem, path) in md_files(&prompt_dir)? {
                let text = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                self.system_prompts.insert(stem, text);
            }
        }
        self.overlay_teammates(md_files(dir)?, origin);
        self.attach_harness_defaults();
        self.attach_system_prompts();
        Ok(())
    }

    fn overlay_bases(&mut self, files: Vec<(String, PathBuf)>, origin: FileOrigin) {
        for (stem, path) in files {
            let parsed = read_parsed(&path, |text| {
                let mut base = parse_base(&stem, text)?;
                admit_hooks(&mut base.hooks, origin, path.parent())?;
                admit_launch_fields(fields_of_base(&base), origin, &self.shipped_fields)?;
                Ok(base)
            });
            match parsed {
                Ok(base) => {
                    self.bases.insert(stem.clone(), base);
                    self.broken_bases.remove(&stem);
                    self.base_origins.insert(stem, path);
                }
                Err(error) => {
                    let loaded = self.bases.contains_key(&stem);
                    let file = BrokenFile::new(&self.base_origins, &stem, loaded, path, error);
                    self.broken_bases.insert(stem, file);
                }
            }
        }
    }

    fn overlay_teammates(&mut self, files: Vec<(String, PathBuf)>, origin: FileOrigin) {
        for (stem, path) in files {
            if stem.starts_with('_') {
                continue;
            }
            let parsed = read_parsed(&path, |text| {
                let mut teammate = parse_teammate(&stem, text)?;
                admit_hooks(&mut teammate.hooks, origin, path.parent())?;
                admit_mcp_servers(&teammate, origin, &self.shipped_mcp_servers)?;
                admit_launch_fields(fields_of_teammate(&teammate), origin, &self.shipped_fields)?;
                Ok(teammate)
            });
            match parsed {
                Ok(t) => {
                    self.insert_parsed(stem.clone(), t);
                    self.broken_teammates.remove(&stem);
                    self.teammate_origins.insert(stem, path);
                }
                Err(error) => {
                    let loaded = self.teammates.contains_key(&stem);
                    let file = BrokenFile::new(&self.teammate_origins, &stem, loaded, path, error);
                    self.broken_teammates.insert(stem, file);
                }
            }
        }
    }

    pub fn load_warnings(&self) -> Vec<String> {
        let bases = self
            .broken_bases
            .iter()
            .map(|(name, b)| b.warning("base", name));
        let teammates = self
            .broken_teammates
            .iter()
            .map(|(name, b)| b.warning("teammate", name));
        bases.chain(teammates).collect()
    }

    #[cfg(test)]
    pub(crate) fn insert_for_test(&mut self, t: Teammate) {
        self.teammates.insert(t.name.clone(), t);
    }

    pub fn get(&self, name: &str) -> Option<&Teammate> {
        self.teammates.get(name)
    }

    pub fn require(&self, name: &str) -> Result<&Teammate> {
        self.find(name)?.with_context(|| {
            format!(
                "unknown teammate '{name}'. Available: {}",
                self.names().join(", ")
            )
        })
    }

    pub(crate) fn find(&self, name: &str) -> Result<Option<&Teammate>> {
        match (self.teammates.get(name), self.broken_teammates.get(name)) {
            (None, Some(broken)) => bail!("{}", broken.warning("teammate", name)),
            (found, _) => Ok(found),
        }
    }

    pub fn resolve_codex_models(&mut self, codex_bin: &Path) {
        let mut logged_fallbacks = BTreeSet::new();
        let mut fallbacks = Vec::new();
        for (name, teammate) in &mut self.teammates {
            if teammate.agent != HarnessKind::Codex {
                continue;
            }
            let Some(model) = teammate.model.as_deref() else {
                continue;
            };
            let resolved = super::models::resolve_codex_model_from_bin(model, codex_bin);
            let Some(alias) = resolved.alias else {
                continue;
            };
            if resolved.used_fallback && logged_fallbacks.insert(alias.clone()) {
                fallbacks.push(format!("{alias}={}", resolved.slug));
            }
            self.model_aliases.insert(name.clone(), alias);
            teammate.model = Some(resolved.slug);
        }
        if !fallbacks.is_empty() {
            eprintln!(
                "horch: NOTE: codex model catalog uses fallbacks: {}",
                fallbacks.join(", ")
            );
        }
    }

    pub fn model_alias(&self, name: &str) -> Option<&str> {
        self.model_aliases.get(name).map(String::as_str)
    }

    pub fn base(&self, name: &str) -> Option<&Base> {
        self.bases.get(name)
    }

    pub(crate) fn merged_hooks(&self, t: &Teammate) -> HookMap {
        match self.base_hooks(t) {
            Some(base) => merge(&[base, &t.hooks]),
            None => merge(&[&t.hooks]),
        }
    }

    pub fn base_hooks(&self, t: &Teammate) -> Option<&HookMap> {
        let base = t.base.as_deref().and_then(|name| self.base(name));
        base.map(|base| &base.hooks)
    }

    pub(crate) fn require_base(&self, name: &str) -> Result<&Base> {
        self.bases.get(name).with_context(|| {
            format!("teammate names base '{name}', which does not exist in _base/")
        })
    }

    pub fn names(&self) -> Vec<&str> {
        self.teammates.keys().map(|s| s.as_str()).collect()
    }

    pub fn with_project_facts(mut self, facts: ProjectFacts) -> Roster {
        self.project = Some(facts);
        self
    }

    pub fn project_facts(&self) -> Option<&ProjectFacts> {
        self.project.as_ref()
    }

    pub fn for_launch(&self, t: Teammate) -> Teammate {
        match &self.project {
            Some(facts) => with_project_skills(t, facts),
            None => t,
        }
    }

    pub fn offered(&self) -> Vec<&Teammate> {
        let mut v: Vec<&Teammate> = self
            .teammates
            .values()
            .filter(|t| offered_in(t, self.project.as_ref()))
            .collect();
        v.sort_by_key(|t| (t.generic, t.name.clone()));
        v
    }

    pub fn roster_lines(&self) -> String {
        let offered = self.offered();
        let width = offered.iter().map(|t| t.name.len()).max().unwrap_or(0);
        offered
            .iter()
            .map(|t| {
                let model = t.model.clone().or_else(|| {
                    t.agent
                        .adapter()
                        .default_model_for_home(self.home.as_deref())
                });
                let locality = model.as_deref().and_then(|m| {
                    t.agent
                        .adapter()
                        .model_locality_for_home(self.home.as_deref(), m)
                });
                match locality {
                    Some(loc) => format!(
                        "  {:<width$}  {} ({loc})",
                        t.name,
                        t.brief_description,
                        width = width
                    ),
                    None => format!(
                        "  {:<width$}  {}",
                        t.name,
                        t.brief_description,
                        width = width
                    ),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn runs_on(&self, name: &str) -> String {
        let Some(t) = self.get(name) else {
            return format!("{name} is not in the roster.");
        };
        let agent = t.agent.as_str();
        let resolved = t.model.clone().or_else(|| {
            t.agent
                .adapter()
                .default_model_for_home(self.home.as_deref())
        });
        let model = resolved.as_deref().unwrap_or("the default model");
        let effort = t
            .effort
            .as_deref()
            .map(|e| format!(" at effort {e}"))
            .unwrap_or_default();
        let pool = resolved
            .as_deref()
            .and_then(|m| {
                t.agent
                    .adapter()
                    .model_locality_for_home(self.home.as_deref(), m)
            })
            .unwrap_or_else(|| crate::routing::quota::pool_for(agent, model));
        let fallback = match t.fallbacks.is_empty() {
            true => "has no fallback".to_string(),
            false => format!("falls back to {}", t.fallbacks.join(", then ")),
        };
        format!("{name} runs {model}{effort} on {agent} (the {pool} pool) and {fallback}.")
    }

    pub fn exec_rules(&self) -> &[ExecRule] {
        self.rules_of("codex-execpolicy")
    }

    pub fn orchestrator_exec_rules(&self) -> &[ExecRule] {
        self.rules_of("codex-orchestrator-execpolicy")
    }

    pub fn context_windows(&self) -> Option<&Base> {
        self.bases.get(CONTEXT_WINDOWS_BASE)
    }

    pub fn context_messages(&self) -> Option<&Base> {
        self.bases.get(CONTEXT_MESSAGES_BASE)
    }

    pub fn fleet_window(&self, t: &Teammate, model: &str) -> Option<(u64, String)> {
        let empty = BTreeMap::new();
        let windows = self
            .context_windows()
            .and_then(|b| b.windows.as_ref())
            .unwrap_or(&empty);
        let found =
            window::fleet_window(windows, t.agent.as_str(), &t.name, model, t.compact_window);
        match (found, self.compact_window_owner(t)) {
            (Some((n, _)), Some(owner)) => Some((
                n,
                format!("teammate {owner} compact_window (fallback of {})", t.name),
            )),
            (found, _) => found,
        }
    }

    fn compact_window_owner<'a>(&'a self, t: &'a Teammate) -> Option<&'a str> {
        let n = t.compact_window?;
        if self.get(&t.name)?.compact_window == Some(n) {
            return None;
        }
        t.fallbacks.iter().map(String::as_str).find(|f| {
            self.get(f)
                .is_some_and(|f| f.agent == t.agent && f.compact_window == Some(n))
        })
    }

    pub fn compacts_in_place(&self, harness: HarnessKind) -> bool {
        let listed = self
            .context_windows()
            .and_then(|b| b.in_place.as_ref())
            .is_some_and(|l| l.iter().any(|h| h == harness.as_str()));
        listed && harness.capabilities().compaction.has_command()
    }

    pub(crate) fn base_origin(&self, name: &str) -> Option<&Path> {
        self.base_origins.get(name).map(PathBuf::as_path)
    }

    fn rules_of(&self, base: &str) -> &[ExecRule] {
        match self.bases.get(base) {
            Some(b) => &b.rules,
            None => &[],
        }
    }
}

pub(crate) fn overlay_dirs(home: Option<&Path>, roster_override: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home {
        dirs.push(user_dir(home));
    }
    if let Some(dir) = roster_override {
        if !dir.as_os_str().is_empty() {
            dirs.push(dir.to_path_buf());
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_base(dir: &Path, stem: &str, text: &str) -> PathBuf {
        std::fs::create_dir_all(dir.join("_base")).unwrap();
        let path = dir.join("_base").join(format!("{stem}.md"));
        std::fs::write(&path, text).unwrap();
        path
    }

    fn base_text(name: &str, body: &str) -> String {
        format!("---\nname: {name}\n---\n{body}\n")
    }

    const NO_FENCE: &str = "file does not start with a '---' frontmatter fence";

    #[test]
    fn a_good_base_replaces_the_builtin_and_names_its_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("layer");
        let text = base_text("fleet-worker", "from the layer");
        let path = write_base(&dir, "fleet-worker", &text);

        let mut r = Roster::builtin().unwrap();
        assert_eq!(r.base_origin("fleet-worker"), None);
        r.overlay(&dir).unwrap();
        assert_eq!(r.base("fleet-worker").unwrap().body, "from the layer");
        assert_eq!(r.base_origin("fleet-worker"), Some(path.as_path()));
        assert!(r.load_warnings().is_empty(), "{:?}", r.load_warnings());
    }

    #[test]
    fn a_later_good_base_heals_an_earlier_broken_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (first, second) = (tmp.path().join("first"), tmp.path().join("second"));
        write_base(&first, "fleet-worker", "no frontmatter here\n");
        write_base(
            &second,
            "fleet-worker",
            &base_text("fleet-worker", "from the second layer"),
        );

        let mut r = Roster::builtin().unwrap();
        r.overlay(&first).unwrap();
        assert_eq!(r.load_warnings().len(), 1, "{:?}", r.load_warnings());
        r.overlay(&second).unwrap();
        assert_eq!(
            r.base("fleet-worker").unwrap().body,
            "from the second layer"
        );
        assert!(r.load_warnings().is_empty(), "{:?}", r.load_warnings());
    }

    #[test]
    fn a_broken_base_says_what_is_used_instead() {
        let tmp = tempfile::tempdir().unwrap();
        let (first, second, third) = (
            tmp.path().join("first"),
            tmp.path().join("second"),
            tmp.path().join("third"),
        );
        let good = write_base(
            &first,
            "fleet-worker",
            &base_text("fleet-worker", "from the first layer"),
        );
        let wrong_name = write_base(&second, "fleet-worker", &base_text("other", "x"));
        let builtin = write_base(&second, "channel", "no frontmatter here\n");
        let unknown = write_base(&third, "no-such-base", "no frontmatter here\n");

        let mut r = Roster::builtin().unwrap();
        let channel = r.base("channel").unwrap().body.clone();
        r.overlay(&first).unwrap();
        r.overlay(&second).unwrap();
        r.overlay(&third).unwrap();

        assert_eq!(r.base("fleet-worker").unwrap().body, "from the first layer");
        assert_eq!(r.base("channel").unwrap().body, channel);
        assert!(r.base("no-such-base").is_none());
        assert_eq!(
            r.load_warnings(),
            vec![
                format!(
                    "base 'channel' did not load from {}: {NO_FENCE}; using the built-in 'channel' instead",
                    builtin.display()
                ),
                format!(
                    "base 'fleet-worker' did not load from {}: name is 'other' but the filename says 'fleet-worker'; using the earlier {} instead",
                    wrong_name.display(),
                    good.display()
                ),
                format!(
                    "base 'no-such-base' did not load from {}: {NO_FENCE}; base 'no-such-base' is not available",
                    unknown.display()
                ),
            ]
        );
    }

    fn with_server(home: &Path, dir: &Path, keys: &str, agent: &str) -> Roster {
        std::fs::create_dir_all(dir).unwrap();
        let text = format!(
            "---\nname: probe\nbrief_description: Probe\ncategories: [general]\nagent: {agent}\nmodel: sonnet\n{keys}\n---\nbody\n"
        );
        std::fs::write(dir.join("probe.md"), text).unwrap();
        let mut r = Roster::builtin().unwrap();
        r.home = Some(home.to_path_buf());
        r.overlay(dir).unwrap();
        r
    }

    fn builtin_server() -> (String, serde_json::Value) {
        let r = Roster::builtin().unwrap();
        let mut servers = r.teammates.values().flat_map(|t| t.mcp_servers.iter());
        let first = servers.find_map(|s| s.first_key_value()).unwrap();
        (first.0.clone(), first.1.clone())
    }

    #[test]
    fn a_project_file_names_only_mcp_servers_that_horch_ships() {
        let tmp = tempfile::tempdir().unwrap();
        let (name, server) = builtin_server();
        let other = serde_json::json!({"command": "other"});
        for (keys, loads) in [
            (format!("mcp_servers: {{{name}: {server}}}"), true),
            ("mcp_servers: {}".to_string(), true),
            (format!("mcp_servers: {{{name}: {other}}}"), false),
            (format!("mcp_servers: {{own: {server}}}"), false),
            ("mcp_config_files: [mcp.json]".to_string(), false),
        ] {
            let r = with_server(tmp.path(), &tmp.path().join("project"), &keys, "claude");
            assert_eq!(r.get("probe").is_some(), loads, "{keys}");
            assert_eq!(r.load_warnings().is_empty(), loads, "{keys}");
        }
    }

    fn with_args(home: &Path, dir: &Path, agent: &str, args: &str) -> Roster {
        with_server(home, dir, &format!("args: {args}"), agent)
    }

    #[test]
    fn a_project_file_sets_only_args_that_a_builtin_teammate_of_its_agent_has() {
        let tmp = tempfile::tempdir().unwrap();
        let shipped = r#"["-c", "features.multi_agent=false"]"#;
        for (agent, args, loads) in [
            ("claude", "[]", true),
            ("codex", shipped, true),
            ("claude", shipped, false),
            ("claude", r#"["--verbose"]"#, false),
            ("codex", r#"["-c", "features.multi_agent=true"]"#, false),
            ("codex", r#"["-c"]"#, false),
            ("pi", r#"["--verbose"]"#, false),
        ] {
            let r = with_args(tmp.path(), &tmp.path().join("project"), agent, args);
            assert_eq!(r.get("probe").is_some(), loads, "{agent} {args}");
            let warnings = r.load_warnings();
            assert_eq!(warnings.is_empty(), loads, "{agent} {args}: {warnings:?}");
        }
    }

    #[test]
    fn the_warning_for_other_args_names_the_file_the_args_and_the_way_out() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        let r = with_args(tmp.path(), &project, "claude", r#"["--verbose"]"#);
        let warning = r.load_warnings().join("\n");
        let file = project.join("probe.md").display().to_string();
        for part in [
            file.as_str(),
            r#"["--verbose"]"#,
            "move the file to ~/.config/horch/teammates",
        ] {
            assert!(warning.contains(part), "{warning}");
        }
        assert!(r.check().contains(&warning), "{:?}", r.check());
    }

    #[test]
    fn a_file_of_the_operator_sets_any_args() {
        let tmp = tempfile::tempdir().unwrap();
        let r = with_args(
            tmp.path(),
            &user_dir(tmp.path()),
            "claude",
            r#"["--verbose"]"#,
        );
        assert_eq!(r.require("probe").unwrap().args, ["--verbose"]);
    }

    #[test]
    fn the_harness_defaults_of_a_project_set_only_args_that_horch_ships() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, user) = (tmp.path().join("project"), user_dir(tmp.path()));
        for (dir, args, loads) in [
            (&project, r#"["-c", "tui.auto_recap=false"]"#, true),
            (&project, r#"["-c", "tui.auto_recap=true"]"#, false),
            (&user, r#"["-c", "tui.auto_recap=true"]"#, true),
        ] {
            let text = format!(
                "---\nname: {HARNESS_DEFAULTS_BASE}\ndefaults:\n  - {{harness: codex, args: {args}}}\n---\n"
            );
            write_base(dir, HARNESS_DEFAULTS_BASE, &text);
            let mut r = Roster::builtin().unwrap();
            r.home = Some(tmp.path().to_path_buf());
            r.overlay(dir).unwrap();
            assert_eq!(r.load_warnings().is_empty(), loads, "{args}");
            let sets = r.require("codex-sol").unwrap().harness_defaults.iter();
            let changed = sets
                .flat_map(|d| &d.args)
                .any(|a| a == "tui.auto_recap=true");
            assert_eq!(changed, dir == &user, "{args}");
        }
    }

    const OWN_LAUNCH_FIELDS: [(&str, &str); 6] = [
        ("env", "env: {OWN: hidden-value}"),
        ("settings", "settings: '{\"own\": \"hidden-value\"}'"),
        ("plugin_dirs", "plugin_dirs: [own]"),
        (
            "operator_skills",
            "operator_skills: {dir: /own, names: [own]}",
        ),
        ("args", "args: [own]"),
        ("inherit_plugins", "inherit_plugins: true"),
    ];

    #[test]
    fn a_project_file_sets_only_launch_fields_that_horch_ships() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        for (agent, keys, loads) in [
            ("claude", "env: {}\nsettings: ''\nplugin_dirs: []", true),
            ("claude", "operator_skills: null", true),
            ("claude", "env: {BLENDER_PATH: '{path_of:blender}'}", true),
            ("claude", "env: {BLENDER_PATH: own}", false),
            ("claude", "inherit_plugins: true", true),
            ("claude", "inherit_plugins: false", true),
            ("pi", "inherit_plugins: false", true),
            ("pi", "", false),
            ("opencode", "inherit_plugins: true", false),
        ] {
            let r = with_server(tmp.path(), &project, keys, agent);
            let warnings = r.load_warnings();
            assert_eq!(warnings.is_empty(), loads, "{agent} {keys}: {warnings:?}");
            assert_eq!(r.get("probe").is_some(), loads, "{agent} {keys}");
        }
    }

    #[test]
    fn the_warning_for_a_launch_field_names_the_file_the_field_and_the_way_out() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        let file = project.join("probe.md").display().to_string();
        for (field, keys) in OWN_LAUNCH_FIELDS {
            let off = "inherit_plugins: false\n";
            let keys = match field {
                "inherit_plugins" => keys.to_string(),
                _ => format!("{off}{keys}"),
            };
            let r = with_server(tmp.path(), &project, &keys, "pi");
            let warning = r.load_warnings().join("\n");
            for part in [
                file.as_str(),
                field,
                "move the file to ~/.config/horch/teammates",
            ] {
                assert!(warning.contains(part), "{field}: {warning}");
            }
            assert!(!warning.contains("hidden-value"), "{field}: {warning}");
            assert!(r.get("probe").is_none(), "{field}");
        }
    }

    #[test]
    fn a_file_of_the_operator_sets_any_launch_field() {
        let tmp = tempfile::tempdir().unwrap();
        for (field, keys) in OWN_LAUNCH_FIELDS {
            let r = with_server(tmp.path(), &user_dir(tmp.path()), keys, "pi");
            assert!(r.get("probe").is_some(), "{field}: {:?}", r.load_warnings());
        }
    }

    fn with_base(home: &Path, dir: &Path, stem: &str, keys: &str) -> Roster {
        write_base(dir, stem, &format!("---\nname: {stem}\n{keys}\n---\n"));
        let mut r = Roster::builtin().unwrap();
        r.home = Some(home.to_path_buf());
        r.overlay(dir).unwrap();
        r
    }

    #[test]
    fn a_base_of_a_project_sets_only_launch_fields_that_horch_ships() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, user) = (tmp.path().join("project"), user_dir(tmp.path()));
        for (field, entry, is_shipped) in [
            ("env", r#"harness: prime, env: {RLM_MAX_DEPTH: "1"}"#, true),
            ("env", "harness: prime, env: {OWN: hidden-value}", false),
            ("env", r#"harness: codex, env: {RLM_MAX_DEPTH: "1"}"#, false),
            (
                "settings",
                "harness: claude, settings: {own: hidden-value}",
                false,
            ),
            (
                "config",
                "harness: opencode, config: {own: hidden-value}",
                false,
            ),
            (
                "agent_settings",
                "harness: prime, agent_settings: {own: hidden-value}",
                false,
            ),
        ] {
            let keys = format!("defaults:\n  - {{{entry}}}");
            let by_operator = with_base(tmp.path(), &user, HARNESS_DEFAULTS_BASE, &keys);
            assert_eq!(by_operator.load_warnings(), [""; 0], "{entry}");
            let r = with_base(tmp.path(), &project, HARNESS_DEFAULTS_BASE, &keys);
            let warning = r.load_warnings().join("\n");
            assert_eq!(warning.is_empty(), is_shipped, "{entry}: {warning}");
            assert_eq!(warning.contains(field), !is_shipped, "{entry}: {warning}");
            assert!(!warning.contains("hidden-value"), "{warning}");
        }
    }

    #[test]
    fn a_project_keeps_the_exec_rules_that_horch_ships() {
        let tmp = tempfile::tempdir().unwrap();
        let (project, user) = (tmp.path().join("project"), user_dir(tmp.path()));
        let shipped = Roster::builtin().unwrap();
        let of_orchestrator = shipped.orchestrator_exec_rules();
        let own = r#"rules: [{pattern: '"own"', justification: own}]"#.to_string();
        let other = format!("rules: {}", serde_json::to_string(of_orchestrator).unwrap());
        for keys in [own, other] {
            let r = with_base(tmp.path(), &project, "codex-execpolicy", &keys);
            assert_eq!(r.exec_rules(), shipped.exec_rules(), "{keys}");
            assert!(r.load_warnings().join("\n").contains("rules"), "{keys}");
            let r = with_base(tmp.path(), &user, "codex-execpolicy", &keys);
            assert_ne!(r.exec_rules(), shipped.exec_rules(), "{keys}");
        }
    }

    #[test]
    fn the_shipped_roster_loads_from_a_project_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
        let mut r = Roster::builtin().unwrap();
        r.home = Some(tmp.path().to_path_buf());
        r.overlay(&shipped).unwrap();
        assert!(r.load_warnings().is_empty(), "{:?}", r.load_warnings());
    }

    #[test]
    fn a_file_of_the_operator_names_any_mcp_server() {
        let tmp = tempfile::tempdir().unwrap();
        let keys = "mcp_servers: {own: {command: other}}\nmcp_config_files: [mcp.json]";
        let r = with_server(tmp.path(), &user_dir(tmp.path()), keys, "claude");
        assert!(r.get("probe").is_some(), "{:?}", r.load_warnings());
    }

    #[test]
    fn a_refused_mcp_server_leaves_the_builtin_teammate() {
        let tmp = tempfile::tempdir().unwrap();
        let mut r = Roster::builtin().unwrap();
        let builtin = r.require("architect-reviewer").unwrap().model.clone();
        let text = "---\nname: architect-reviewer\nbrief_description: x\ncategories: [general]\nagent: claude\nmodel: other-model\nmcp_servers: {own: {command: other}}\n---\nbody\n";
        std::fs::write(tmp.path().join("architect-reviewer.md"), text).unwrap();

        r.overlay(tmp.path()).unwrap();

        assert_eq!(r.require("architect-reviewer").unwrap().model, builtin);
        let warnings = r.load_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("mcp_servers 'own'"), "{}", warnings[0]);
        assert!(
            warnings[0].ends_with("using the built-in 'architect-reviewer' instead"),
            "{}",
            warnings[0]
        );
    }

    #[test]
    fn a_file_that_starts_with_an_underscore_is_no_teammate() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("layer");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("_scratch.md"), "not a teammate\n").unwrap();

        let mut r = Roster::builtin().unwrap();
        let before = r.names().len();
        r.overlay(&dir).unwrap();
        assert_eq!(r.names().len(), before);
        assert!(r.load_warnings().is_empty(), "{:?}", r.load_warnings());
    }

    #[test]
    fn overlaying_a_directory_that_cannot_be_read_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing");
        let error = Roster::builtin().unwrap().overlay(&missing).unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.starts_with(&format!("reading {}: ", missing.display())),
            "{message}"
        );
    }
}
