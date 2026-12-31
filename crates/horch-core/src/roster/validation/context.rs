use std::collections::BTreeMap;

use super::defaults::window_outside_compact_window;
use crate::compaction::window::{
    headroom, native_trigger, threshold, BASE_THRESHOLD, HEADROOM_FLOOR,
};
use crate::harness::capabilities::TriggerRule;
use crate::harness::HarnessKind;
use crate::roster::models::resolve_codex_model;
use crate::roster::parser::{parse_base, parse_teammate};
use crate::roster::repository::{BUILTIN_BASES, BUILTIN_TEAMMATES};
use crate::roster::teammate::{
    CONTEXT_MESSAGES_BASE, CONTEXT_MESSAGE_KEYS, CONTEXT_MESSAGE_PLACEHOLDERS, CONTEXT_WINDOWS_BASE,
};
use crate::roster::{Base, Roster, Teammate};

const COMPACT_AT_RANGE: std::ops::RangeInclusive<u64> = 50_000..=1_000_000;

fn compact_at_missing(name: &str) -> String {
    format!(
        "{name}: compact_at is missing (the token count where horch asks it to hand off; see teammates/README.md)"
    )
}

fn watched(t: &Teammate) -> bool {
    t.agent.capabilities().compaction.has_command()
}

fn builtin_compact_at_problems(builtins: &[(&str, &str)]) -> Vec<String> {
    builtins
        .iter()
        .filter_map(|(name, text)| parse_teammate(name, text).ok())
        .filter(|t| watched(t) && t.compact_at.is_none() && !uses_pi_config_window(t))
        .map(|t| compact_at_missing(&t.name))
        .collect()
}

fn uses_pi_config_window(t: &Teammate) -> bool {
    t.agent == HarnessKind::Pi && t.model.is_none()
}

impl Roster {
    pub fn context_policy_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for t in self.teammates.values() {
            problems.extend(self.headroom_problem(t));
            if let Some(n) = t.compact_at.filter(|n| !COMPACT_AT_RANGE.contains(n)) {
                problems.push(format!(
                    "{}: compact_at {n} is outside {} to {}",
                    t.name,
                    COMPACT_AT_RANGE.start(),
                    COMPACT_AT_RANGE.end()
                ));
            }
            let settings = self.teammate_settings(t);
            problems.extend(window_outside_compact_window(t, settings.as_ref()));
            let trigger = t.agent.capabilities().compaction.trigger;
            if t.compact_window.is_some()
                && matches!(trigger, TriggerRule::Unknown | TriggerRule::PerModel)
            {
                problems.push(format!(
                    "{}: compact_window does nothing on harness {}: it has no window setting",
                    t.name, t.agent
                ));
            }
        }
        problems.extend(self.windows_key_problems());
        problems.extend(self.context_base_problems());
        problems.extend(builtin_compact_at_problems(BUILTIN_TEAMMATES));
        problems
    }

    fn headroom_problem(&self, t: &Teammate) -> Option<String> {
        let w = t.compact_window?;
        let model = t.model.as_deref().unwrap_or("");
        let rule = t.agent.capabilities().compaction.trigger;
        let native = native_trigger(rule, t.agent.as_str(), model, Some(w), None)?;
        let (t_watch, h) = below_floor(native)?;
        Some(format!(
            "{}: compact window {w} leaves headroom {h} tokens, below the {HEADROOM_FLOOR} floor (native trigger {native}, threshold {t_watch})",
            t.name
        ))
    }

    fn windows_key_problems(&self) -> Vec<String> {
        let file = format!("_base/{CONTEXT_WINDOWS_BASE}.md");
        let Some(windows) = self.context_windows().and_then(|b| b.windows.as_ref()) else {
            return Vec::new();
        };
        windows
            .iter()
            .flat_map(|(key, &w)| self.window_key_problems(&file, key, w))
            .collect()
    }

    fn window_key_problems(&self, file: &str, key: &str, w: u64) -> Vec<String> {
        let Some((kind, name)) = split_window_key(key) else {
            return vec![format!(
                "{file}: windows key {key} is not <harness>/<teammate or model> with a harness name"
            )];
        };
        if name.is_empty() {
            return vec![format!(
                "{file}: windows key {key} has no teammate or model name"
            )];
        }
        let rule = kind.capabilities().compaction.trigger;
        let native = match rule {
            TriggerRule::Unknown | TriggerRule::PerModel => {
                return vec![format!(
                    "{file}: windows key {key} does nothing on harness {kind}: it has no window setting"
                )];
            }
            TriggerRule::WindowMinusReserve { reserve } => {
                native_trigger(rule, kind.as_str(), name, Some(w), None)
                    .unwrap_or_else(|| w.saturating_sub(reserve))
            }
            TriggerRule::CodexLimit => w,
        };
        let mut problems = Vec::new();
        if let Some((t_watch, h)) = below_floor(native) {
            problems.push(format!(
                "{file}: windows {key} {w} leaves headroom {h} tokens, below the {HEADROOM_FLOOR} floor (native trigger {native}, threshold {t_watch})"
            ));
        }
        problems.extend(self.shared_window_name_problem(file, key, kind, name));
        problems
    }

    fn shared_window_name_problem(
        &self,
        file: &str,
        key: &str,
        kind: HarnessKind,
        name: &str,
    ) -> Option<String> {
        let t = self.get(name).filter(|t| t.agent == kind)?;
        let model = t.model.as_deref().unwrap_or("");
        let also_model = self
            .teammates
            .values()
            .any(|o| o.agent == kind && o.model.as_deref() == Some(name));
        (model != name && also_model).then(|| {
            format!(
                "{file}: windows key {key} is teammate {name} (model {model}) and model {name}; set compact_window in {name}.md instead"
            )
        })
    }

    fn context_base_problems(&self) -> Vec<String> {
        let mut problems = self.base_presence_problems();
        problems.extend(self.base_owner_problems());
        if let Some(base) = self.context_windows() {
            problems.extend(windows_base_problems(base));
        }
        if let Some(base) = self.context_messages() {
            problems.extend(messages_base_problems(base));
        }
        problems
    }

    fn base_presence_problems(&self) -> Vec<String> {
        [CONTEXT_WINDOWS_BASE, CONTEXT_MESSAGES_BASE]
            .into_iter()
            .filter(|name| !self.bases.contains_key(*name))
            .map(|name| format!("_base/{name}.md is missing"))
            .collect()
    }

    fn base_owner_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (name, base) in &self.bases {
            let file = format!("_base/{name}.md");
            for (key, set, owner) in [
                ("windows", base.windows.is_some(), CONTEXT_WINDOWS_BASE),
                ("in_place", base.in_place.is_some(), CONTEXT_WINDOWS_BASE),
                ("messages", !base.messages.is_empty(), CONTEXT_MESSAGES_BASE),
            ] {
                if set && name != owner {
                    problems.push(format!(
                        "{file}: {key} belongs in _base/{owner}.md; delete it here"
                    ));
                }
            }
        }
        problems
    }
}

fn windows_base_problems(base: &Base) -> Vec<String> {
    let file = format!("_base/{CONTEXT_WINDOWS_BASE}.md");
    let mut problems = Vec::new();
    for (key, set) in [
        ("windows", base.windows.is_some()),
        ("in_place", base.in_place.is_some()),
    ] {
        if !set {
            problems.push(format!(
                "{file} sets no {key}; a copy replaces the whole file, so keep both keys"
            ));
        }
    }
    for entry in base.in_place.iter().flatten() {
        match harness_kind(entry) {
            None => problems.push(format!(
                "{file}: in_place entry {entry} is not a harness name"
            )),
            Some(kind) if !kind.capabilities().compaction.has_command() => problems.push(format!(
                "{file}: in_place entry {entry}: horch has no compact command for {entry}"
            )),
            Some(_) => {}
        }
    }
    problems
}

fn messages_base_problems(base: &Base) -> Vec<String> {
    let file = format!("_base/{CONTEXT_MESSAGES_BASE}.md");
    let mut problems = Vec::new();
    for key in CONTEXT_MESSAGE_KEYS {
        if !base.messages.contains_key(key) {
            problems.push(format!("{file}: message {key} is missing"));
        }
    }
    let known: BTreeMap<&str, &str> = CONTEXT_MESSAGE_PLACEHOLDERS
        .into_iter()
        .map(|p| (p, ""))
        .collect();
    for (key, message) in &base.messages {
        if message.trim().is_empty() {
            problems.push(format!("{file}: message {key} is empty"));
        }
        if message.contains(['\n', '\r']) {
            problems.push(format!(
                "{file}: message {key} has a newline; a newline submits the line early"
            ));
        }
        if let Err(e) = crate::prompts::render(message, &known) {
            problems.push(format!("{file}: message {key}: {e}"));
        }
    }
    problems
}

pub fn context_policy_warnings(roster: &Roster) -> Vec<String> {
    let mut out: Vec<String> = roster
        .teammates
        .values()
        .filter(|t| watched(t) && t.compact_at.is_none() && !uses_pi_config_window(t))
        .filter(|t| !builtin_lacks_compact_at(t))
        .map(|t| {
            format!(
                "{}; the fleet base {BASE_THRESHOLD} applies",
                compact_at_missing(&t.name)
            )
        })
        .collect();
    out.extend(unknown_window_warnings(roster));
    out.extend(stale_builtin_warning(roster));
    out
}

fn builtin_lacks_compact_at(t: &Teammate) -> bool {
    BUILTIN_TEAMMATES
        .iter()
        .find(|(name, _)| *name == t.name)
        .and_then(|(name, text)| parse_teammate(name, text).ok())
        .is_some_and(|b| b.compact_at.is_none())
}

fn unknown_window_warnings(roster: &Roster) -> Vec<String> {
    let Some(windows) = roster.context_windows().and_then(|b| b.windows.as_ref()) else {
        return Vec::new();
    };
    windows
        .keys()
        .filter_map(|key| Some((key, split_window_key(key)?)))
        .filter(|(_, (kind, name))| !window_name_known(roster, *kind, name))
        .map(|(key, (kind, _))| {
            format!(
                "_base/{CONTEXT_WINDOWS_BASE}.md: windows key {key} names no teammate and no model of a teammate on {kind}"
            )
        })
        .collect()
}

fn window_name_known(roster: &Roster, kind: HarnessKind, name: &str) -> bool {
    let lever = !matches!(
        kind.capabilities().compaction.trigger,
        TriggerRule::Unknown | TriggerRule::PerModel
    );
    name.is_empty()
        || !lever
        || roster.get(name).is_some()
        || roster.teammates.values().any(|t| {
            let model = t.model.as_deref().unwrap_or_default();
            t.agent == kind
                && (model == name
                    || (kind == HarnessKind::Codex
                        && resolve_codex_model(model, Err("validation fallback")) == name))
        })
}

fn stale_builtin_warning(roster: &Roster) -> Option<String> {
    let builtin = BUILTIN_BASES
        .iter()
        .find(|(name, _)| *name == CONTEXT_MESSAGES_BASE)
        .and_then(|(name, text)| parse_base(name, text).ok())?;
    let loaded = roster.context_messages()?;
    let path = roster.base_origin(CONTEXT_MESSAGES_BASE)?;
    (*loaded != builtin).then(|| {
        format!(
            "_base/{CONTEXT_MESSAGES_BASE}.md: {} replaces the built-in protocol messages; the briefings name their prefixes, so delete the copy",
            path.display()
        )
    })
}

fn split_window_key(key: &str) -> Option<(HarnessKind, &str)> {
    let (harness, name) = key.split_once('/')?;
    Some((harness_kind(harness)?, name))
}

fn harness_kind(name: &str) -> Option<HarnessKind> {
    HarnessKind::ALL
        .iter()
        .copied()
        .find(|k| k.as_str() == name)
}

fn below_floor(native: u64) -> Option<(u64, u64)> {
    let t_watch = threshold(BASE_THRESHOLD, Some(native));
    let h = headroom(native, t_watch);
    (h < HEADROOM_FLOOR).then_some((t_watch, h))
}

#[cfg(test)]
mod tests;
