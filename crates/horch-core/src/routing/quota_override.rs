use std::fmt;

use crate::clock::civil::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::clock;
use crate::routing::quota::{window_name, PoolReading, QuotaFile, QuotaView, State, Window, POOLS};

pub const QUOTA_HISTORY_RETENTION_DAYS: i64 = 400;
pub const NOTE_MAX: usize = 240;
const MAX_WINDOW_MINUTES: u32 = 365 * 1_440;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideHold {
    UntilProbe,
    Pinned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowOverride {
    pub pool: String,
    pub window: String,
    pub minutes: u64,
    pub scope_model: Option<String>,
    pub used: f64,
    pub resets_at: Option<String>,
    pub set_at: String,
    pub hold: OverrideHold,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateOverride {
    pub pool: String,
    pub force_state: State,
    pub resets_at: Option<String>,
    pub set_at: String,
    pub hold: OverrideHold,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaOverrides {
    pub schema: u32,
    pub overrides: Vec<WindowOverride>,
    pub state_overrides: Vec<StateOverride>,
}

impl Default for QuotaOverrides {
    fn default() -> Self {
        QuotaOverrides {
            schema: 1,
            overrides: Vec::new(),
            state_overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuotaHistoryEntry {
    pub ts: String,
    pub pool: String,
    pub window: Option<String>,
    pub minutes: Option<u64>,
    pub scope_model: Option<String>,
    pub used: Option<f64>,
    pub resets_at: Option<String>,
    pub state: State,
    pub source: String,
    pub action: Option<String>,
    pub note: Option<String>,
}

pub fn merge_overrides(
    base: &QuotaFile,
    overrides: &QuotaOverrides,
    now: DateTime<Utc>,
) -> QuotaFile {
    let mut merged = base.clone();
    let active = |pool: &str, hold, set_at: &str, resets_at: Option<&str>| {
        let observed = base.pools.get(pool).and_then(|r| r.observed_at.as_deref());
        !ended(hold, set_at, resets_at, observed, now)
    };
    for o in &overrides.overrides {
        let pool = o.pool.to_ascii_lowercase();
        if active(&pool, o.hold, &o.set_at, o.resets_at.as_deref()) {
            merged.pools.entry(pool).or_default().set_window(o);
        }
    }
    for o in &overrides.state_overrides {
        let pool = o.pool.to_ascii_lowercase();
        if active(&pool, o.hold, &o.set_at, o.resets_at.as_deref()) {
            let reading = merged.pools.entry(pool).or_default();
            reading.manual_state = Some(o.force_state);
            reading.manual_state_hold = Some(o.hold);
            reading.manual_state_set_at = Some(o.set_at.clone());
            reading.manual_state_note = o.note.clone();
        }
    }
    merged
}

fn ended(
    hold: OverrideHold,
    set_at: &str,
    resets_at: Option<&str>,
    observed_at: Option<&str>,
    now: DateTime<Utc>,
) -> bool {
    let reset = resets_at.and_then(clock::parse).is_some_and(|r| r <= now);
    let probed = || {
        observed_at
            .and_then(clock::parse)
            .zip(clock::parse(set_at))
            .is_some_and(|(observed, set)| observed > set)
    };
    reset || (hold == OverrideHold::UntilProbe && probed())
}

impl WindowOverride {
    fn same_key(&self, other: &WindowOverride) -> bool {
        self.pool == other.pool
            && self.window == other.window
            && self.scope_model == other.scope_model
    }

    fn names(&self, w: &Window) -> bool {
        w.name == self.window && same_scope(&w.scope_model, &self.scope_model)
    }
}

fn same_scope(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

impl PoolReading {
    fn set_window(&mut self, o: &WindowOverride) {
        let found = self.windows.iter().position(|w| o.names(w));
        let at = found.unwrap_or_else(|| {
            let mut w = Window::new(o.minutes, o.used, None, o.scope_model.clone());
            w.name = o.window.clone();
            self.windows.push(w);
            self.no_signal = false;
            self.windows.len() - 1
        });
        let w = &mut self.windows[at];
        w.probe_used = found.map(|_| w.used);
        w.used = o.used;
        w.resets_at = o.resets_at.clone().or_else(|| {
            let passed = |r: &String| clock::parse(r) <= clock::parse(&o.set_at);
            w.resets_at.take().filter(|r| !passed(r))
        });
        w.manual = true;
        w.override_hold = Some(o.hold);
        w.override_set_at = Some(o.set_at.clone());
        w.override_note = o.note.clone();
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WindowRequest {
    pub window: String,
    #[serde(default)]
    pub scope_model: Option<String>,
    pub used: f64,
    #[serde(default)]
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StateRequest {
    pub state: String,
    #[serde(default)]
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverrideRequest {
    MarkExhausted {
        pool: String,
        prior: Option<StateOverride>,
    },
    UndoState {
        pool: String,
        expected: StateOverride,
        prior: Option<StateOverride>,
    },
    Set {
        pool: String,
        windows: Vec<WindowRequest>,
        state: Option<StateRequest>,
        hold: String,
        note: Option<String>,
    },
    Clear {
        pool: String,
        window: Option<String>,
        scope_model: Option<String>,
        state: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverrideError {
    Pool { given: String, known: Vec<String> },
    Nothing,
    WindowSyntax(String),
    Used(f64),
    UsedSyntax(String),
    Hold(String),
    State(String),
    Reset(String),
    NoteLength(usize),
    ScopeWithoutWindow,
    PriorState,
}

const USED_FORMS: &str = "a percentage from 0% to 100% (85%) or a fraction from 0.0 to 1.0 (0.85)";

impl fmt::Display for OverrideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OverrideError::Pool { given, known } => {
                write!(f, "unknown pool '{given}' (known: {})", known.join(", "))
            }
            OverrideError::Nothing => f.write_str("give a window with its used value, or a state"),
            OverrideError::WindowSyntax(w) => write!(
                f,
                "invalid window '{w}': use <n>m, <n>h or <n>d up to 365d, for example 5h or 7d"
            ),
            OverrideError::Used(u) => write!(f, "invalid used value {u}: use {USED_FORMS}"),
            OverrideError::UsedSyntax(u) => write!(f, "invalid used value '{u}': use {USED_FORMS}"),
            OverrideError::Hold(h) => write!(f, "invalid hold '{h}' (until_probe, pinned)"),
            OverrideError::State(s) => write!(f, "invalid state '{s}' (ok, tight, exhausted)"),
            OverrideError::Reset(r) => write!(
                f,
                "invalid reset time '{r}': use RFC 3339, for example 2026-12-04T14:00:00Z"
            ),
            OverrideError::NoteLength(n) => {
                write!(f, "the note has {n} characters (max {NOTE_MAX})")
            }
            OverrideError::ScopeWithoutWindow => f.write_str("a scope needs a window"),
            OverrideError::PriorState => f.write_str("invalid prior state override for the pool"),
        }
    }
}

impl std::error::Error for OverrideError {}

#[derive(Debug, Clone, PartialEq)]
pub enum OverrideChange {
    ReplaceState {
        pool: String,
        expected: Option<StateOverride>,
        replacement: Option<StateOverride>,
    },
    Set {
        pool: String,
        windows: Vec<WindowOverride>,
        state: Option<StateOverride>,
    },
    Clear {
        pool: String,
        target: ClearTarget,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClearTarget {
    Pool,
    Parts {
        window: Option<(String, Option<String>)>,
        state: bool,
    },
}

impl OverrideChange {
    pub fn pool(&self) -> &str {
        match self {
            OverrideChange::Set { pool, .. }
            | OverrideChange::Clear { pool, .. }
            | OverrideChange::ReplaceState { pool, .. } => pool,
        }
    }
}

pub fn parse_used(text: &str) -> Result<f64, OverrideError> {
    let text = text.trim();
    let (number, scale) = match text.strip_suffix('%') {
        Some(number) => (number.trim_end(), 100.0),
        None => (text, 1.0),
    };
    let used = number
        .parse::<f64>()
        .map_err(|_| OverrideError::UsedSyntax(text.into()))?
        / scale;
    if (0.0..=1.0).contains(&used) {
        Ok(used)
    } else {
        Err(OverrideError::UsedSyntax(text.into()))
    }
}

impl OverrideRequest {
    pub fn check(
        &self,
        measured: &QuotaFile,
        now: DateTime<Utc>,
    ) -> Result<OverrideChange, OverrideError> {
        match self {
            OverrideRequest::MarkExhausted { pool, prior } => {
                let pool = known_pool(pool, measured)?;
                Ok(OverrideChange::ReplaceState {
                    replacement: Some(marked_exhausted(&pool, now)),
                    expected: prior.clone(),
                    pool,
                })
            }
            OverrideRequest::UndoState {
                pool,
                expected,
                prior,
            } => {
                let pool = known_pool(pool, measured)?;
                if let Some(prior) = prior {
                    prior.check_restore(&pool)?;
                }
                Ok(OverrideChange::ReplaceState {
                    pool,
                    expected: Some(expected.clone()),
                    replacement: prior.clone(),
                })
            }
            OverrideRequest::Set {
                pool,
                windows,
                state,
                hold,
                note,
            } => {
                if windows.is_empty() && state.is_none() {
                    return Err(OverrideError::Nothing);
                }
                let common = Common {
                    pool: known_pool(pool, measured)?,
                    set_at: clock::stamp(now),
                    hold: hold_of(hold)?,
                    note: note_of(note.as_deref())?,
                };
                Ok(OverrideChange::Set {
                    windows: windows
                        .iter()
                        .map(|w| common.window(w))
                        .collect::<Result<_, _>>()?,
                    state: state.as_ref().map(|s| common.state(s)).transpose()?,
                    pool: common.pool,
                })
            }
            OverrideRequest::Clear {
                pool,
                window,
                scope_model,
                state,
            } => Ok(OverrideChange::Clear {
                pool: known_pool(pool, measured)?,
                target: clear_target(window.as_deref(), scope_model.as_deref(), *state)?,
            }),
        }
    }
}

fn marked_exhausted(pool: &str, now: DateTime<Utc>) -> StateOverride {
    StateOverride {
        pool: pool.into(),
        force_state: State::Exhausted,
        resets_at: None,
        set_at: now.to_rfc3339_opts(SecondsFormat::Nanos, true),
        hold: OverrideHold::Pinned,
        note: Some("Marked exhausted".into()),
    }
}

impl StateOverride {
    fn check_restore(&self, pool: &str) -> Result<(), OverrideError> {
        if self.pool != pool || DateTime::parse_from_rfc3339(&self.set_at).is_err() {
            return Err(OverrideError::PriorState);
        }
        state_of(self.force_state.as_str())?;
        reset_of(self.resets_at.as_deref())?;
        note_of(self.note.as_deref())?;
        Ok(())
    }
}

struct Common {
    pool: String,
    set_at: String,
    hold: OverrideHold,
    note: Option<String>,
}

impl Common {
    fn window(&self, w: &WindowRequest) -> Result<WindowOverride, OverrideError> {
        if !(0.0..=1.0).contains(&w.used) {
            return Err(OverrideError::Used(w.used));
        }
        let minutes = window_minutes(&w.window)?;
        Ok(WindowOverride {
            pool: self.pool.clone(),
            window: window_name(minutes),
            minutes,
            scope_model: scope_of(w.scope_model.as_deref()),
            used: w.used,
            resets_at: reset_of(w.resets_at.as_deref())?,
            set_at: self.set_at.clone(),
            hold: self.hold,
            note: self.note.clone(),
        })
    }

    fn state(&self, s: &StateRequest) -> Result<StateOverride, OverrideError> {
        Ok(StateOverride {
            pool: self.pool.clone(),
            force_state: state_of(&s.state)?,
            resets_at: reset_of(s.resets_at.as_deref())?,
            set_at: self.set_at.clone(),
            hold: self.hold,
            note: self.note.clone(),
        })
    }
}

fn known_pool(given: &str, measured: &QuotaFile) -> Result<String, OverrideError> {
    let pool = given.trim().to_ascii_lowercase();
    let mut known: Vec<String> = POOLS.iter().map(|p| p.to_string()).collect();
    known.extend(
        measured
            .pools
            .keys()
            .filter(|p| !POOLS.contains(&p.as_str()))
            .cloned(),
    );
    if known.contains(&pool) {
        Ok(pool)
    } else {
        Err(OverrideError::Pool {
            given: given.into(),
            known,
        })
    }
}

fn window_minutes(text: &str) -> Result<u64, OverrideError> {
    let lower = text.trim().to_ascii_lowercase();
    [("m", 1), ("h", 60), ("d", 1_440)]
        .into_iter()
        .find_map(|(unit, minutes)| {
            let digits = lower.strip_suffix(unit)?;
            digits.parse::<u32>().ok()?.checked_mul(minutes)
        })
        .filter(|n| (1..=MAX_WINDOW_MINUTES).contains(n) && !lower.starts_with('+'))
        .map(u64::from)
        .ok_or_else(|| OverrideError::WindowSyntax(text.into()))
}

fn scope_of(scope: Option<&str>) -> Option<String> {
    scope
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
}

fn hold_of(hold: &str) -> Result<OverrideHold, OverrideError> {
    match hold {
        "until_probe" => Ok(OverrideHold::UntilProbe),
        "pinned" => Ok(OverrideHold::Pinned),
        other => Err(OverrideError::Hold(other.into())),
    }
}

fn state_of(state: &str) -> Result<State, OverrideError> {
    match state {
        "ok" => Ok(State::Ok),
        "tight" => Ok(State::Tight),
        "exhausted" => Ok(State::Exhausted),
        other => Err(OverrideError::State(other.into())),
    }
}

fn reset_of(resets_at: Option<&str>) -> Result<Option<String>, OverrideError> {
    resets_at
        .map(|r| {
            DateTime::parse_from_rfc3339(r.trim())
                .map(|t| clock::stamp(t.with_timezone(&Utc)))
                .map_err(|_| OverrideError::Reset(r.into()))
        })
        .transpose()
}

fn note_of(note: Option<&str>) -> Result<Option<String>, OverrideError> {
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    match note.map(|n| n.chars().count()) {
        Some(n) if n > NOTE_MAX => Err(OverrideError::NoteLength(n)),
        _ => Ok(note.map(str::to_owned)),
    }
}

fn clear_target(
    window: Option<&str>,
    scope: Option<&str>,
    state: bool,
) -> Result<ClearTarget, OverrideError> {
    let scope = scope_of(scope);
    match window {
        None if scope.is_some() => Err(OverrideError::ScopeWithoutWindow),
        None if !state => Ok(ClearTarget::Pool),
        window => Ok(ClearTarget::Parts {
            window: window
                .map(|w| window_minutes(w).map(|m| (window_name(m), scope)))
                .transpose()?,
            state,
        }),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverrideEffect {
    SetWindow(WindowOverride),
    ForceState(StateOverride),
    ClearWindow(WindowOverride),
    ClearPool(String),
}

impl QuotaOverrides {
    pub fn apply(&mut self, change: OverrideChange) -> Vec<OverrideEffect> {
        match change {
            OverrideChange::ReplaceState {
                pool,
                expected,
                replacement,
            } => self.replace_state(pool, expected.as_ref(), replacement),
            OverrideChange::Set { windows, state, .. } => {
                let mut effects = Vec::new();
                for w in windows {
                    self.overrides.retain(|o| !o.same_key(&w));
                    self.overrides.push(w.clone());
                    effects.push(OverrideEffect::SetWindow(w));
                }
                if let Some(s) = state {
                    self.state_overrides.retain(|o| o.pool != s.pool);
                    self.state_overrides.push(s.clone());
                    effects.push(OverrideEffect::ForceState(s));
                }
                effects
            }
            OverrideChange::Clear {
                pool,
                target: ClearTarget::Pool,
            } => {
                let windows = self.overrides.extract_if(.., |o| o.pool == pool).count();
                let state = self.clear_state(&pool);
                if windows > 0 || state {
                    vec![OverrideEffect::ClearPool(pool)]
                } else {
                    Vec::new()
                }
            }
            OverrideChange::Clear {
                pool,
                target: ClearTarget::Parts { window, state },
            } => {
                let mut effects: Vec<OverrideEffect> = window
                    .into_iter()
                    .flat_map(|(name, scope)| self.clear_window(&pool, &name, &scope))
                    .map(OverrideEffect::ClearWindow)
                    .collect();
                if state && self.clear_state(&pool) {
                    effects.push(OverrideEffect::ClearPool(pool));
                }
                effects
            }
        }
    }

    fn replace_state(
        &mut self,
        pool: String,
        expected: Option<&StateOverride>,
        replacement: Option<StateOverride>,
    ) -> Vec<OverrideEffect> {
        let current = self.state_overrides.iter().rev().find(|o| o.pool == pool);
        if current != expected {
            return Vec::new();
        }
        self.clear_state(&pool);
        let effect = match replacement {
            Some(state) => {
                self.state_overrides.push(state.clone());
                OverrideEffect::ForceState(state)
            }
            None => OverrideEffect::ClearPool(pool),
        };
        vec![effect]
    }

    fn clear_window(
        &mut self,
        pool: &str,
        name: &str,
        scope: &Option<String>,
    ) -> Vec<WindowOverride> {
        self.overrides
            .extract_if(.., |o| {
                o.pool == pool && o.window == name && o.scope_model == *scope
            })
            .collect()
    }

    fn clear_state(&mut self, pool: &str) -> bool {
        let before = self.state_overrides.len();
        self.state_overrides.retain(|o| o.pool != pool);
        self.state_overrides.len() < before
    }
}

impl OverrideEffect {
    pub fn history(&self, view: &QuotaView) -> QuotaHistoryEntry {
        match self {
            OverrideEffect::SetWindow(o) => {
                let resets_at = shown_window(view, o)
                    .and_then(|w| w.resets_at.clone())
                    .or_else(|| o.resets_at.clone());
                QuotaHistoryEntry {
                    used: Some(o.used),
                    resets_at,
                    note: o.note.clone(),
                    ..window_line(view, o, "set")
                }
            }
            OverrideEffect::ClearWindow(o) => {
                let w = shown_window(view, o);
                QuotaHistoryEntry {
                    used: w.map(|w| w.used),
                    resets_at: w.and_then(|w| w.resets_at.clone()),
                    ..window_line(view, o, "clear")
                }
            }
            OverrideEffect::ForceState(o) => QuotaHistoryEntry {
                resets_at: o.resets_at.clone(),
                note: o.note.clone(),
                ..pool_line(view, &o.pool, "force_state")
            },
            OverrideEffect::ClearPool(pool) => pool_line(view, pool, "clear"),
        }
    }
}

fn shown_window<'a>(view: &'a QuotaView, o: &WindowOverride) -> Option<&'a Window> {
    let reading = view.file.pools.get(&o.pool)?;
    reading.windows.iter().find(|w| o.names(w))
}

fn window_line(view: &QuotaView, o: &WindowOverride, action: &str) -> QuotaHistoryEntry {
    QuotaHistoryEntry {
        window: Some(o.window.clone()),
        minutes: Some(o.minutes),
        scope_model: o.scope_model.clone(),
        ..pool_line(view, &o.pool, action)
    }
}

fn pool_line(view: &QuotaView, pool: &str, action: &str) -> QuotaHistoryEntry {
    QuotaHistoryEntry {
        ts: clock::stamp(view.now),
        pool: pool.into(),
        window: None,
        minutes: None,
        scope_model: None,
        used: None,
        resets_at: None,
        state: view.assess_shown(pool).state,
        source: "manual".into(),
        action: Some(action.into()),
        note: None,
    }
}

pub fn measured_history(prior: Option<&QuotaFile>, view: &QuotaView) -> Vec<QuotaHistoryEntry> {
    let mut lines = Vec::new();
    for (pool, reading) in &view.file.pools {
        let before = prior.and_then(|p| p.pools.get(pool));
        let line = measured_line(view, pool, reading);
        let changed = (reading.windows.iter()).filter(|w| window_changed(before, w));
        let windows: Vec<QuotaHistoryEntry> = changed
            .map(|w| QuotaHistoryEntry {
                window: Some(w.name.clone()),
                minutes: Some(w.minutes),
                scope_model: w.scope_model.clone(),
                used: Some(w.used),
                resets_at: w.resets_at.clone(),
                ..line.clone()
            })
            .collect();
        let state_changed = before.is_none_or(|b| b.state != reading.state);
        if windows.is_empty() && state_changed {
            lines.push(line);
        }
        lines.extend(windows);
    }
    lines
}

fn window_changed(before: Option<&PoolReading>, w: &Window) -> bool {
    let same = |b: &&Window| b.name == w.name && same_scope(&b.scope_model, &w.scope_model);
    let prior = before.and_then(|b| b.windows.iter().find(same));
    prior.is_none_or(|b| (b.minutes, b.used, &b.resets_at) != (w.minutes, w.used, &w.resets_at))
}

fn measured_line(view: &QuotaView, pool: &str, reading: &PoolReading) -> QuotaHistoryEntry {
    QuotaHistoryEntry {
        source: reading.source.clone().unwrap_or_else(|| "unknown".into()),
        action: None,
        ..pool_line(view, pool, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_spec_quota_overrides_round_trip() {
        let want = json!({
            "schema": 1,
            "overrides": [{
                "pool": "claude",
                "window": "7d",
                "minutes": 10080,
                "scope_model": null,
                "used": 0.85,
                "resets_at": "2026-12-04T14:00:00Z",
                "set_at": "2026-12-01T19:50:00Z",
                "hold": "until_probe",
                "note": "claude.ai settings page shows 85%"
            }],
            "state_overrides": [{
                "pool": "claude",
                "force_state": "exhausted",
                "resets_at": null,
                "set_at": "2026-12-01T19:55:00Z",
                "hold": "pinned",
                "note": "Marked exhausted"
            }]
        });
        let read: QuotaOverrides = serde_json::from_value(want.clone()).unwrap();
        assert_eq!(read.overrides[0].hold, OverrideHold::UntilProbe);
        assert_eq!(read.state_overrides[0].force_state, State::Exhausted);
        assert_eq!(serde_json::to_value(&read).unwrap(), want);
    }

    #[test]
    fn no_overrides_is_an_empty_file_of_schema_1() {
        assert_eq!(
            serde_json::to_value(QuotaOverrides::default()).unwrap(),
            json!({"schema": 1, "overrides": [], "state_overrides": []})
        );
    }

    #[test]
    fn the_spec_quota_history_entry_round_trips() {
        let want = json!({
            "ts": "2026-12-01T19:45:00Z",
            "pool": "claude",
            "window": "7d",
            "minutes": 10080,
            "scope_model": null,
            "used": 0.79,
            "resets_at": "2026-12-04T14:00:00Z",
            "state": "tight",
            "source": "get_usage",
            "action": null,
            "note": null
        });
        let read: QuotaHistoryEntry = serde_json::from_value(want.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), want);
    }

    fn reading(state: &str, windows: &[(u64, f64)]) -> PoolReading {
        PoolReading {
            state: state.into(),
            source: Some("get_usage".into()),
            windows: (windows.iter())
                .map(|(m, u)| Window::new(*m, *u, None, None))
                .collect(),
            ..PoolReading::default()
        }
    }

    fn file(pools: &[(&str, PoolReading)]) -> QuotaFile {
        QuotaFile {
            pools: (pools.iter())
                .map(|(n, r)| (n.to_string(), r.clone()))
                .collect(),
            ..QuotaFile::default()
        }
    }

    fn history_of(prior: &QuotaFile, next: &QuotaFile) -> Vec<QuotaHistoryEntry> {
        let now = clock::parse("2026-09-28T18:00:00Z").unwrap();
        let policy = crate::routing::policy::Policy::default();
        let view = QuotaView::new(next.clone(), now, policy, false);
        measured_history(Some(prior), &view)
    }

    #[test]
    fn an_unchanged_reading_has_no_history() {
        let f = file(&[("claude", reading("ok", &[(300, 0.1), (10_080, 0.2)]))]);
        assert_eq!(history_of(&f, &f), []);
    }

    #[test]
    fn each_changed_window_has_one_line() {
        let prior = file(&[("claude", reading("ok", &[(300, 0.1), (10_080, 0.2)]))]);
        let next = file(&[("claude", reading("ok", &[(300, 0.1), (10_080, 0.3)]))]);
        let lines = history_of(&prior, &next);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let line = &lines[0];
        assert_eq!(line.window.as_deref(), Some("7d"));
        assert_eq!((line.minutes, line.used), (Some(10_080), Some(0.3)));
        assert_eq!(
            (line.source.as_str(), line.action.as_deref()),
            ("get_usage", None)
        );
        assert_eq!(line.ts, "2026-09-28T18:00:00Z");
    }

    #[test]
    fn a_state_change_alone_has_one_windowless_line() {
        let prior = file(&[("local", reading("ok", &[]))]);
        let next = file(&[("local", reading("broken", &[]))]);
        let lines = history_of(&prior, &next);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!((lines[0].window.as_deref(), lines[0].used), (None, None));
        assert_eq!(lines[0].pool, "local");
    }

    #[test]
    fn a_new_pool_logs_its_windows_and_no_extra_state_line() {
        let prior = file(&[]);
        let next = file(&[("codex", reading("ok", &[(10_080, 0.5)]))]);
        let lines = history_of(&prior, &next);
        let windows: Vec<Option<&str>> = lines.iter().map(|l| l.window.as_deref()).collect();
        assert_eq!(windows, [Some("7d")]);
    }
}
