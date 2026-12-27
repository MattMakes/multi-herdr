use std::collections::BTreeMap;

use crate::harness::codex_hooks::{config_options, BYPASS_HOOK_TRUST};
use crate::harness::launch::FORBIDDEN_ENV;
use crate::harness::HarnessKind;
use crate::roster::teammate::HARNESS_DEFAULTS_BASE;
use crate::roster::{HarnessDefault, Roster, Teammate};
use crate::runtime::context::DEFAULT_ENV_YIELD;

const WINDOW_KEYS: [&str; 4] = [
    "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
    "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE",
    "model_auto_compact_token_limit",
    "autoCompactWindow",
];

impl Roster {
    pub(super) fn harness_default_problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = self
            .defaults_set_in_file
            .iter()
            .map(|name| {
                format!(
                    "{name}: harness_defaults is set by _base/{HARNESS_DEFAULTS_BASE}.md; delete it from the teammate file"
                )
            })
            .collect();
        for t in self.teammates.values() {
            problems.extend(repeated_defaults(t));
            if t.agent == HarnessKind::Codex {
                let refused = hook_trust_problems(&t.args);
                problems.extend(refused.into_iter().map(|p| format!("{}: {p}", t.name)));
            }
        }
        let Some(base) = self.bases.get(HARNESS_DEFAULTS_BASE) else {
            return problems;
        };
        for (i, entry) in base.defaults.iter().enumerate() {
            let who = format!(
                "_base/{HARNESS_DEFAULTS_BASE}.md entry {} ({})",
                i + 1,
                entry.harness
            );
            problems.extend(
                harness_default_entry_problems(entry)
                    .into_iter()
                    .map(|p| format!("{who}: {p}")),
            );
        }
        problems
    }
}

pub(super) fn window_outside_compact_window(
    t: &Teammate,
    settings: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Vec<String> {
    let mut places: Vec<String> = t
        .env
        .keys()
        .filter(|k| WINDOW_KEYS.contains(&k.as_str()))
        .map(|k| format!("env {k}"))
        .collect();
    let mut paths = Vec::new();
    if let Some(settings) = settings {
        json_paths(settings, "", &mut paths);
    }
    paths.sort();
    places.extend(
        paths
            .iter()
            .filter(|p| {
                p.rsplit('.')
                    .next()
                    .is_some_and(|k| WINDOW_KEYS.contains(&k))
            })
            .map(|p| format!("settings {p}")),
    );
    places.extend(
        HarnessDefault::config_keys(&t.args)
            .into_iter()
            .filter(|k| WINDOW_KEYS.contains(k))
            .map(|k| format!("args {k}")),
    );
    places
        .into_iter()
        .map(|place| {
            format!(
                "{}: set the compaction window with compact_window, not {place}",
                t.name
            )
        })
        .collect()
}

fn repeated_defaults(t: &Teammate) -> Vec<String> {
    let mut env = BTreeMap::new();
    let mut args = Vec::new();
    let mut settings = serde_json::Map::new();
    let mut config = serde_json::Map::new();
    for entry in HarnessDefault::for_harness(&t.harness_defaults, t.agent) {
        env.extend(entry.env.iter());
        args.extend(entry.args.iter().map(String::as_str));
        for (from, into) in [
            (&entry.settings, &mut settings),
            (&entry.config, &mut config),
        ] {
            if let Some(from) = from {
                into.extend(from.clone());
            }
        }
    }
    let kind = t.agent;
    let who = &t.name;
    let mut out = Vec::new();
    for (key, value) in &t.env {
        if env.get(key) == Some(&value) {
            out.push(format!(
                "{who}: env {key} repeats the {kind} harness default; delete the line"
            ));
        }
    }
    out.extend(repeated_args(who, kind, &t.args, &args));
    out.extend(repeated_inline_json(t, &settings, &config));
    out
}

fn repeated_inline_json(
    t: &Teammate,
    settings: &serde_json::Map<String, serde_json::Value>,
    config: &serde_json::Map<String, serde_json::Value>,
) -> Vec<String> {
    let (who, kind) = (&t.name, t.agent);
    let mut out = Vec::new();
    let inline = |text: Option<&String>| {
        text.filter(|s| s.trim_start().starts_with('{'))
            .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
    };
    for (what, own, defaults) in [
        ("settings", inline(t.settings.as_ref()), settings),
        (
            "OPENCODE_CONFIG_CONTENT",
            inline(t.env.get("OPENCODE_CONFIG_CONTENT")),
            config,
        ),
    ] {
        if let Some(serde_json::Value::Object(own)) = own {
            out.extend(repeated_json_leaves(who, kind, what, &own, defaults));
        }
    }
    out
}

fn repeated_args(who: &str, kind: HarnessKind, own: &[String], defaults: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut own = own.iter();
    while let Some(arg) = own.next() {
        if arg == "-c" {
            let Some(pair) = own.next() else { break };
            if defaults.windows(2).any(|w| w[0] == "-c" && w[1] == pair) {
                out.push(format!(
                    "{who}: args -c {pair} repeats the {kind} harness default; delete the pair"
                ));
            }
        } else if defaults.contains(&arg.as_str()) {
            out.push(format!(
                "{who}: args {arg} repeats the {kind} harness default; delete it"
            ));
        }
    }
    out
}

fn repeated_json_leaves(
    who: &str,
    kind: HarnessKind,
    what: &str,
    own: &serde_json::Map<String, serde_json::Value>,
    defaults: &serde_json::Map<String, serde_json::Value>,
) -> Vec<String> {
    let mut paths = Vec::new();
    json_leaves(defaults, "", &mut paths);
    paths
        .into_iter()
        .filter(|(path, value)| json_leaf(own, path) == Some(value))
        .map(|(path, _)| {
            format!("{who}: {what} {path} repeats the {kind} harness default; delete it")
        })
        .collect()
}

fn json_leaf<'a>(
    obj: &'a serde_json::Map<String, serde_json::Value>,
    path: &str,
) -> Option<&'a serde_json::Value> {
    let parts: Vec<&str> = path.split('.').collect();
    let (last, parents) = parts.split_last()?;
    let mut node = obj;
    for part in parents {
        node = node.get(*part)?.as_object()?;
    }
    node.get(*last)
}

fn json_leaves(
    obj: &serde_json::Map<String, serde_json::Value>,
    prefix: &str,
    out: &mut Vec<(String, serde_json::Value)>,
) {
    for (key, value) in obj {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            serde_json::Value::Object(inner) if !inner.is_empty() => json_leaves(inner, &path, out),
            _ => out.push((path, value.clone())),
        }
    }
}

fn field_owner_problems(entry: &HarnessDefault) -> Vec<String> {
    let kind = entry.harness;
    let mut out = Vec::new();
    for (field, set, owner) in [
        ("settings", entry.settings.is_some(), HarnessKind::Claude),
        ("config", entry.config.is_some(), HarnessKind::OpenCode),
        (
            "agent_settings",
            entry.agent_settings.is_some(),
            HarnessKind::Prime,
        ),
    ] {
        if set && kind != owner {
            out.push(format!("{field} is only for harness {owner}"));
        }
    }
    out
}

fn args_problems(kind: HarnessKind, args: &[String]) -> Vec<String> {
    match kind {
        HarnessKind::Codex => codex_args_problems(args),
        _ => flag_value_problems(kind, args),
    }
}

fn hook_trust_problems(args: &[String]) -> Vec<String> {
    let flag = args
        .iter()
        .filter(|arg| *arg == BYPASS_HOOK_TRUST)
        .map(String::as_str);
    let options = config_options(args)
        .into_iter()
        .filter_map(|(name, value)| {
            let key = value.split_once('=').map_or(value, |(key, _)| key);
            let key = key.replace([' ', '"', '\''], "");
            let sets_trust = match name {
                "-c" => {
                    matches!(key.as_str(), "hooks" | "features" | "features.hooks")
                        || key == "hooks.state"
                        || key.starts_with("hooks.state.")
                }
                "--enable" | "--disable" => key == "hooks",
                _ => false,
            };
            sets_trust.then_some(value)
        });
    flag.chain(options)
        .map(|what| {
            format!("args {what} changes the trust of Codex hooks, which horch decides at each launch; delete it")
        })
        .collect()
}

fn codex_args_problems(args: &[String]) -> Vec<String> {
    let mut out = hook_trust_problems(args);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "-c" {
            match args.next() {
                Some(pair) if pair.contains('=') => {}
                _ => out.push("args: -c needs a <key>=<value> after it".into()),
            }
        } else if !arg.starts_with('-') {
            out.push(format!(
                "args: '{arg}' is neither a -c <key>=<value> pair nor a flag"
            ));
        }
    }
    out
}

fn flag_value_problems(kind: HarnessKind, args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut after_flag = false;
    for arg in args {
        let is_flag = arg.starts_with('-');
        if !is_flag && !after_flag {
            out.push(format!(
                "args: '{arg}' is neither a flag nor the 1 value of the flag before it ({kind})"
            ));
        }
        after_flag = is_flag;
    }
    out
}

fn env_problems(kind: HarnessKind, env: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for key in env.keys() {
        if FORBIDDEN_ENV.contains(&key.as_str()) || key.starts_with("ANTHROPIC_") {
            out.push(format!("env {key} is forbidden in a fleet launch"));
        } else if kind != HarnessKind::Claude && !DEFAULT_ENV_YIELD.contains(&key.as_str()) {
            out.push(format!(
                "env {key}: add it to runtime::context::DEFAULT_ENV_YIELD"
            ));
        }
    }
    out
}

fn harness_default_entry_problems(entry: &HarnessDefault) -> Vec<String> {
    let mut out = Vec::new();
    let kind = entry.harness;
    out.extend(field_owner_problems(entry));
    if entry.force.as_deref().is_some_and(|f| f.trim().is_empty()) {
        out.push("force must give the reason and the decision that allowed it".into());
    }
    out.extend(args_problems(kind, &entry.args));
    out.extend(env_problems(kind, &entry.env));
    let mut settings_paths = Vec::new();
    if let Some(settings) = &entry.settings {
        json_paths(settings, "", &mut settings_paths);
    }
    let window = entry
        .env
        .keys()
        .map(String::as_str)
        .chain(HarnessDefault::config_keys(&entry.args))
        .chain(settings_paths.iter().flat_map(|p| p.rsplit('.').next()))
        .find(|k| WINDOW_KEYS.contains(k));
    if let Some(key) = window {
        out.push(format!(
            "{key} sets a compaction window; windows belong in _base/context-windows.md"
        ));
    }
    out
}

fn json_paths(
    obj: &serde_json::Map<String, serde_json::Value>,
    prefix: &str,
    out: &mut Vec<String>,
) {
    for (key, value) in obj {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        if let serde_json::Value::Object(inner) = value {
            json_paths(inner, &path, out);
        }
        out.push(path);
    }
}

#[cfg(test)]
mod tests;
