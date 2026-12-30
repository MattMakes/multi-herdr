use std::path::{Path, PathBuf};

use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::routing::policy::Policy;
use horch_core::routing::quota::{
    PoolReading, QuotaFile, QuotaView, State, Window, POOLS, POOL_CLAUDE, POOL_GOOGLE, POOL_ZEN,
};
use horch_core::routing::quota_override::{
    merge_overrides, parse_used, ClearTarget, OverrideChange, OverrideError, OverrideHold,
    OverrideRequest, QuotaOverrides, StateOverride, StateRequest, WindowOverride, WindowRequest,
};
use horch_core::routing::quota_probe::ProbeBins;
use horch_core::routing::snapshot::{self, CommittedOverride, QuotaEnv};

const BEFORE: &str = "2026-12-01T19:00:00Z";
const SET: &str = "2026-12-01T19:50:00Z";
const AFTER: &str = "2026-12-01T19:55:00Z";
const NOW: &str = "2026-12-01T20:00:00Z";
const LATER: &str = "2026-12-04T14:00:00Z";

fn at(stamp: &str) -> DateTime<Utc> {
    clock::parse(stamp).unwrap()
}

fn base(observed: &str) -> QuotaFile {
    let mut file = QuotaFile::default();
    file.pools.insert(
        POOL_CLAUDE.into(),
        PoolReading {
            observed_at: Some(observed.into()),
            windows: vec![
                Window::new(300, 0.1, Some("2026-12-01T22:00:00Z".into()), None),
                Window::new(10_080, 0.4, Some(LATER.into()), None),
                Window::new(10_080, 0.2, Some(LATER.into()), Some("fable".into())),
            ],
            ..PoolReading::default()
        },
    );
    file
}

fn window(pool: &str, used: f64) -> WindowOverride {
    WindowOverride {
        pool: pool.into(),
        window: "7d".into(),
        minutes: 10_080,
        scope_model: None,
        used,
        resets_at: None,
        set_at: SET.into(),
        hold: OverrideHold::UntilProbe,
        note: Some("from the settings page".into()),
    }
}

fn forced(pool: &str, force_state: State) -> StateOverride {
    StateOverride {
        pool: pool.into(),
        force_state,
        resets_at: None,
        set_at: SET.into(),
        hold: OverrideHold::UntilProbe,
        note: None,
    }
}

fn windows(list: Vec<WindowOverride>) -> QuotaOverrides {
    QuotaOverrides {
        overrides: list,
        ..QuotaOverrides::default()
    }
}

fn states(list: Vec<StateOverride>) -> QuotaOverrides {
    QuotaOverrides {
        state_overrides: list,
        ..QuotaOverrides::default()
    }
}

fn merged_state(base: &QuotaFile, o: &QuotaOverrides, pool: &str) -> (State, String) {
    let a = view(merge_overrides(base, o, at(NOW))).assess_pool(pool, None, None);
    (a.state, a.reason)
}

fn view(file: QuotaFile) -> QuotaView {
    QuotaView::new(file, at(NOW), Policy::default(), false)
}

#[test]
fn no_override_changes_nothing() {
    let file = base(BEFORE);
    assert_eq!(
        merge_overrides(&file, &QuotaOverrides::default(), at(NOW)),
        file
    );
}

#[test]
fn an_active_window_override_keeps_the_measured_value_beside_it() {
    let file = base(BEFORE);
    let got = merge_overrides(&file, &windows(vec![window(POOL_CLAUDE, 0.85)]), at(NOW));
    let mut want = Window::new(10_080, 0.85, Some(LATER.into()), None);
    want.probe_used = Some(0.4);
    want.manual = true;
    want.override_hold = Some(OverrideHold::UntilProbe);
    want.override_set_at = Some(SET.into());
    want.override_note = Some("from the settings page".into());
    let pool = &got.pools[POOL_CLAUDE];
    assert_eq!(pool.windows[1], want);
    assert_eq!(pool.windows[0], file.pools[POOL_CLAUDE].windows[0]);
    assert_eq!(pool.windows[2], file.pools[POOL_CLAUDE].windows[2]);
}

#[test]
fn the_window_key_ignores_case_and_holds_the_scope() {
    let mut o = window("Claude", 0.9);
    o.scope_model = Some("FABLE".into());
    let got = merge_overrides(&base(BEFORE), &windows(vec![o]), at(NOW));
    let used: Vec<f64> = got.pools[POOL_CLAUDE]
        .windows
        .iter()
        .map(|w| w.used)
        .collect();
    assert_eq!(used, [0.1, 0.4, 0.9]);
    assert_eq!(got.pools.len(), 1);
}

#[test]
fn a_hold_and_a_reset_decide_when_an_override_ends() {
    use OverrideHold::{Pinned, UntilProbe};
    for (hold, observed, resets, active) in [
        (UntilProbe, Some(BEFORE), None, true),
        (UntilProbe, Some(SET), None, true),
        (UntilProbe, Some(AFTER), None, false),
        (UntilProbe, None, None, true),
        (UntilProbe, Some(BEFORE), Some(LATER), true),
        (UntilProbe, Some(BEFORE), Some(NOW), false),
        (Pinned, Some(AFTER), None, true),
        (Pinned, Some(AFTER), Some(LATER), true),
        (Pinned, Some(AFTER), Some(NOW), false),
        (Pinned, Some(BEFORE), Some(AFTER), false),
    ] {
        let mut file = base(BEFORE);
        file.pools.get_mut(POOL_CLAUDE).unwrap().observed_at = observed.map(str::to_owned);
        let mut w = window(POOL_CLAUDE, 0.85);
        let mut s = forced(POOL_CLAUDE, State::Exhausted);
        (w.hold, s.hold) = (hold, hold);
        w.resets_at = resets.map(str::to_owned);
        s.resets_at = resets.map(str::to_owned);
        let case = format!("{hold:?} {observed:?} {resets:?}");

        let got = merge_overrides(&file, &windows(vec![w]), at(NOW));
        assert_eq!(got.pools[POOL_CLAUDE].windows[1].manual, active, "{case}");
        let got = merge_overrides(&file, &states(vec![s]), at(NOW));
        assert_eq!(
            got.pools[POOL_CLAUDE].manual_state.is_some(),
            active,
            "{case}"
        );
        assert!(active || got == file, "{case}");
    }
}

#[test]
fn an_override_reset_replaces_the_measured_reset() {
    let mut o = window(POOL_CLAUDE, 0.85);
    o.resets_at = Some("2026-12-02T09:00:00Z".into());
    let got = merge_overrides(&base(BEFORE), &windows(vec![o]), at(NOW));
    assert_eq!(
        got.pools[POOL_CLAUDE].windows[1].resets_at.as_deref(),
        Some("2026-12-02T09:00:00Z")
    );
}

#[test]
fn a_reset_that_is_older_than_the_override_does_not_zero_it() {
    let mut file = base(BEFORE);
    let pool = file.pools.get_mut(POOL_CLAUDE).unwrap();
    pool.windows[1].resets_at = Some("2026-12-01T19:30:00Z".into());
    let got = merge_overrides(&file, &windows(vec![window(POOL_CLAUDE, 0.85)]), at(NOW));
    assert_eq!(got.pools[POOL_CLAUDE].windows[1].used_at(at(NOW)), 0.85);
}

#[test]
fn a_missing_window_is_created_and_counts_in_a_keyless_pool() {
    for (used, state) in [
        (0.5, State::Ok),
        (0.9, State::Tight),
        (0.99, State::Exhausted),
    ] {
        let mut file = QuotaFile::default();
        file.pools.insert(
            POOL_ZEN.into(),
            PoolReading {
                no_signal: true,
                ..PoolReading::default()
            },
        );
        let o = windows(vec![window(POOL_ZEN, used)]);
        let got = merge_overrides(&file, &o, at(NOW));
        let pool = &got.pools[POOL_ZEN];
        assert!(!pool.no_signal);
        assert_eq!(pool.windows.len(), 1);
        assert_eq!(pool.windows[0].probe_used, None);
        assert!(pool.windows[0].manual);
        let (got, reason) = merged_state(&file, &o, POOL_ZEN);
        assert_eq!(got, state, "{used}");
        assert!(reason.contains("(manual)"), "{reason}");
    }
}

#[test]
fn a_manual_window_does_not_hide_a_cooldown() {
    let mut file = QuotaFile::default();
    file.pools.insert(
        POOL_ZEN.into(),
        PoolReading {
            cooling_until: Some(LATER.into()),
            ..PoolReading::default()
        },
    );
    let o = windows(vec![window(POOL_ZEN, 0.5)]);
    assert_eq!(merged_state(&file, &o, POOL_ZEN).0, State::Cooling);
}

#[test]
fn a_pool_without_a_reading_takes_both_kinds_of_override() {
    let file = QuotaFile::default();
    let w = windows(vec![window(POOL_GOOGLE, 0.9)]);
    assert_eq!(merged_state(&file, &w, POOL_GOOGLE).0, State::Tight);
    let s = states(vec![forced(POOL_GOOGLE, State::Exhausted)]);
    assert_eq!(merged_state(&file, &s, POOL_GOOGLE).0, State::Exhausted);
}

#[test]
fn a_forced_state_wins_over_every_measured_rule() {
    let mut full = base(BEFORE);
    let pool = full.pools.get_mut(POOL_CLAUDE).unwrap();
    pool.windows[1].used = 1.0;
    pool.refusal_seen_at = Some(BEFORE.into());
    pool.ordinary_usage_allowed = Some(false);
    let mut zen = QuotaFile::default();
    zen.pools.insert(POOL_ZEN.into(), PoolReading::default());
    for (file, pool) in [
        (&base(BEFORE), POOL_CLAUDE),
        (&full, POOL_CLAUDE),
        (&zen, POOL_ZEN),
    ] {
        for state in [State::Ok, State::Tight, State::Exhausted] {
            let got = merged_state(file, &states(vec![forced(pool, state)]), pool);
            assert_eq!(got, (state, format!("manual override ({state})")));
        }
    }
}

#[test]
fn a_forced_state_shows_its_note_and_its_headroom() {
    let mut s = forced(POOL_CLAUDE, State::Exhausted);
    s.note = Some("100% on the page".into());
    s.hold = OverrideHold::Pinned;
    let got = merge_overrides(&base(BEFORE), &states(vec![s.clone()]), at(NOW));
    let pool = &got.pools[POOL_CLAUDE];
    assert_eq!(pool.manual_state, Some(State::Exhausted));
    assert_eq!(pool.manual_state_hold, Some(OverrideHold::Pinned));
    assert_eq!(pool.manual_state_set_at.as_deref(), Some(SET));
    assert_eq!(pool.manual_state_note, s.note);
    let a = view(got).assess_pool(POOL_CLAUDE, None, None);
    assert_eq!(a.reason, "manual override (exhausted): 100% on the page");
    assert_eq!(a.headroom_per_h, Some(0.0));

    let measured = view(base(BEFORE)).assess_pool(POOL_CLAUDE, None, None);
    s.force_state = State::Tight;
    let got = merge_overrides(&base(BEFORE), &states(vec![s]), at(NOW));
    let tight = view(got).assess_pool(POOL_CLAUDE, None, None);
    assert_eq!(tight.headroom_per_h, measured.headroom_per_h);
}

#[test]
fn a_reading_without_an_override_serializes_as_before() {
    let text = serde_json::to_string(&base(BEFORE)).unwrap();
    for key in ["manual", "override_", "probe_used"] {
        assert!(!text.contains(key), "{key} in {text}");
    }
}

fn env(root: &Path, quota_file: Option<PathBuf>) -> QuotaEnv {
    let gone = root.join("no-such-binary");
    QuotaEnv {
        quota_file,
        probe_timeout: None,
        temp_root: root.to_path_buf(),
        bins: ProbeBins {
            claude: gone.clone(),
            codex: gone.clone(),
            antigravity: gone.clone(),
            pi: gone.clone(),
            ollama: gone,
            codex_sessions: root.join("no-sessions"),
            harnesses: Vec::new(),
            local_timeout: std::time::Duration::from_secs(1),
        },
    }
}

fn pinned_exhausted(pool: &str) -> OverrideRequest {
    OverrideRequest::Set {
        pool: pool.into(),
        windows: vec![WindowRequest {
            window: "7d".into(),
            scope_model: None,
            used: 0.5,
            resets_at: None,
        }],
        state: Some(StateRequest {
            state: "exhausted".into(),
            resets_at: None,
        }),
        hold: "pinned".into(),
        note: None,
    }
}

fn commit(root: &Path, request: &OverrideRequest) -> CommittedOverride {
    let env = env(root, None);
    let measured = snapshot::measured(root, &env).unwrap();
    let change = request.check(&measured, at(NOW)).unwrap();
    snapshot::commit_override(root, change, at(NOW), &Policy::default(), &env).unwrap()
}

#[test]
fn a_probe_write_holds_only_measured_readings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    base(BEFORE)
        .write(root, at(BEFORE), &Policy::default())
        .unwrap();
    commit(root, &pinned_exhausted(POOL_CLAUDE));
    let policy = Policy::default();
    let view = snapshot::obtain(root, at(NOW), &policy, true, &env(root, None)).unwrap();
    assert_eq!(
        view.file.pools[POOL_CLAUDE].manual_state,
        Some(State::Exhausted)
    );
    let text = std::fs::read_to_string(root.join("telemetry/quota.json")).unwrap();
    assert!(
        text.contains(&format!("\"written_at\": \"{NOW}\"")),
        "{text}"
    );
    assert!(!text.contains("manual"), "{text}");
    let stored = QuotaFile::load(root, None).unwrap();
    assert_eq!(stored.pools[POOL_CLAUDE].windows[1].used, 0.4);
}

#[test]
fn commits_at_the_same_time_keep_every_override() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::thread::scope(|s| {
        for pool in POOLS {
            s.spawn(move || commit(root, &pinned_exhausted(pool)));
        }
    });
    let saved = QuotaOverrides::load(root).unwrap();
    assert_eq!((saved.overrides.len(), saved.state_overrides.len()), (5, 5));
    let history = snapshot::read_quota_history(root, "2026-12").unwrap();
    assert_eq!(history.len(), 10);
}

#[test]
fn a_set_replaces_the_override_of_the_same_key() {
    let tmp = tempfile::tempdir().unwrap();
    commit(tmp.path(), &pinned_exhausted(POOL_CLAUDE));
    let done = commit(tmp.path(), &pinned_exhausted("CLAUDE"));
    let saved = &done.overrides;
    assert_eq!((saved.overrides.len(), saved.state_overrides.len()), (1, 1));
    let actions: Vec<_> = done.history.iter().map(|e| e.action.as_deref()).collect();
    assert_eq!(actions, [Some("set"), Some("force_state")]);
}

#[test]
fn a_full_clear_writes_1_line_and_a_repeat_writes_none() {
    let tmp = tempfile::tempdir().unwrap();
    commit(tmp.path(), &pinned_exhausted(POOL_CLAUDE));
    let clear = OverrideRequest::Clear {
        pool: POOL_CLAUDE.into(),
        window: None,
        scope_model: None,
        state: false,
    };
    let done = commit(tmp.path(), &clear);
    assert_eq!(done.history.len(), 1);
    assert_eq!(done.history[0].window, None);
    assert_eq!(done.overrides, QuotaOverrides::default());
    assert!(commit(tmp.path(), &clear).history.is_empty());
}

#[test]
fn a_month_file_is_read_without_its_damaged_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let done = commit(tmp.path(), &pinned_exhausted(POOL_CLAUDE));
    let path = snapshot::quota_history_path(tmp.path(), "2026-12");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{{broken\n{text}")).unwrap();
    let read = snapshot::read_quota_history(tmp.path(), "2026-12").unwrap();
    assert_eq!(read, done.history);
    assert!(snapshot::read_quota_history(tmp.path(), "2026-11")
        .unwrap()
        .is_empty());
}

fn window_name_of(text: &str) -> Result<String, OverrideError> {
    let request = OverrideRequest::Clear {
        pool: POOL_CLAUDE.into(),
        window: Some(text.into()),
        scope_model: None,
        state: false,
    };
    match request.check(&QuotaFile::default(), at(NOW))? {
        OverrideChange::Clear {
            target:
                ClearTarget::Parts {
                    window: Some((name, _)),
                    ..
                },
            ..
        } => Ok(name),
        other => panic!("{other:?}"),
    }
}

#[test]
fn window_syntax_gives_the_canonical_name() {
    for (text, name) in [
        ("5h", "5h"),
        ("300m", "5h"),
        ("7d", "7d"),
        ("168H", "7d"),
        ("1d", "1440m"),
        ("365d", "525600m"),
    ] {
        assert_eq!(window_name_of(text).as_deref(), Ok(name), "{text}");
    }
    for text in [
        "",
        "d",
        "0m",
        "+5h",
        "-5h",
        "5",
        "5w",
        "1.5h",
        "366d",
        "é",
        "99999999999m",
    ] {
        assert_eq!(
            window_name_of(text),
            Err(OverrideError::WindowSyntax(text.into())),
            "{text}"
        );
    }
}

#[test]
fn a_used_value_is_a_percentage_or_a_fraction() {
    for (text, used) in [
        ("0%", 0.0),
        ("12.5%", 0.125),
        ("100 %", 1.0),
        ("0", 0.0),
        ("0.85", 0.85),
        ("1", 1.0),
    ] {
        assert_eq!(parse_used(text), Ok(used), "{text}");
    }
    for text in ["", "%", "85", "1.01", "-0.1", "101%", "nan", "inf%", "x"] {
        assert_eq!(
            parse_used(text),
            Err(OverrideError::UsedSyntax(text.into())),
            "{text}"
        );
    }
}

#[test]
fn the_check_covers_the_input_that_the_cli_cannot_send() {
    let check = |edit: &dyn Fn(&mut WindowRequest, &mut String)| {
        let OverrideRequest::Set {
            pool,
            mut windows,
            state,
            mut hold,
            note,
        } = pinned_exhausted(POOL_CLAUDE)
        else {
            unreachable!()
        };
        edit(&mut windows[0], &mut hold);
        OverrideRequest::Set {
            pool,
            windows,
            state,
            hold,
            note,
        }
        .check(&QuotaFile::default(), at(NOW))
        .map(|_| ())
    };
    assert_eq!(check(&|_, _| ()), Ok(()));
    assert_eq!(
        check(&|_, hold| *hold = "forever".into()),
        Err(OverrideError::Hold("forever".into()))
    );
    assert_eq!(check(&|w, _| w.used = 1.5), Err(OverrideError::Used(1.5)));
    assert!(matches!(
        check(&|w, _| w.used = f64::NAN),
        Err(OverrideError::Used(_))
    ));
}

#[test]
fn a_pool_that_only_the_quota_file_names_is_known() {
    let mut file = QuotaFile::default();
    let request = pinned_exhausted("extra");
    assert!(matches!(
        request.check(&file, at(NOW)),
        Err(OverrideError::Pool { .. })
    ));
    file.pools.insert("extra".into(), PoolReading::default());
    assert_eq!(request.check(&file, at(NOW)).unwrap().pool(), "extra");
}

fn damaged_quota(root: &Path) -> PathBuf {
    let path = root.join("telemetry/quota.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{\"schema\": 1,").unwrap();
    path
}

fn files_set_aside(root: &Path) -> Vec<String> {
    let files = std::fs::read_dir(root.join("telemetry")).unwrap();
    files
        .map(|f| f.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("quota.damaged-"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

#[test]
fn a_damaged_quota_file_stops_no_spawn_and_is_set_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let path = damaged_quota(root);

    for _ in 0..2 {
        snapshot::obtain(root, at(NOW), &Policy::default(), true, &env(root, None)).unwrap();
    }

    assert_eq!(files_set_aside(root), ["{\"schema\": 1,"]);
    QuotaFile::read(&path).unwrap();
}

#[test]
fn a_quota_refresh_sets_a_damaged_file_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let path = damaged_quota(root);

    snapshot::refresh(root, at(NOW), &Policy::default(), &env(root, None)).unwrap();

    assert_eq!(files_set_aside(root), ["{\"schema\": 1,"]);
    QuotaFile::read(&path).unwrap();
}

#[cfg(unix)]
#[test]
fn a_quota_file_that_cannot_be_read_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let path = damaged_quota(root);
    let mode = |mode| {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o000);

    let spawn = snapshot::obtain(root, at(NOW), &Policy::default(), true, &env(root, None));
    let refresh = snapshot::refresh(root, at(NOW), &Policy::default(), &env(root, None));

    mode(0o600);
    spawn.unwrap();
    let error = format!("{:#}", refresh.unwrap_err());
    assert!(error.contains(&path.display().to_string()), "{error}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"schema\": 1,");
    assert!(files_set_aside(root).is_empty());
}
