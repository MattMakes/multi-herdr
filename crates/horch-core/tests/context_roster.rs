use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use horch_core::harness::HarnessKind;
use horch_core::prompts::context_message;
use horch_core::roster::{Roster, Teammate};

const MESSAGE_KEYS: [&str; 11] = [
    "request",
    "warning",
    "warning-orchestrator",
    "instructions",
    "instructions-orchestrator",
    "resume",
    "resume-orchestrator",
    "reported",
    "failed",
    "turn-refused",
    "turn-ended-open",
];

fn teammates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates")
}

fn shipped_with(rel: &str, extra: &str) -> String {
    let text = std::fs::read_to_string(teammates_dir().join(rel)).unwrap();
    let rest = text.strip_prefix("---\n").expect("frontmatter");
    format!("---\n{extra}{rest}")
}

fn roster_dir(files: &[(&str, String)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("_base")).unwrap();
    for (rel, text) in files {
        std::fs::write(dir.path().join(rel), text).unwrap();
    }
    dir
}

fn load(dir: &Path) -> Roster {
    Roster::load_layered(None, None, Some(dir.to_str().unwrap())).unwrap()
}

fn load_as_operator_folder(dir: &Path) -> Roster {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join(".config/horch");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::rename(dir, config.join("teammates")).unwrap();
    Roster::load_layered(Some(home.path()), None, None).unwrap()
}

fn builtin() -> Roster {
    Roster::builtin().unwrap()
}

fn teammate_file(name: &str, agent: &str, extra: &str) -> String {
    format!(
        "---\nname: {name}\nbrief_description: test teammate\noffered: false\nbase: fleet-worker\nagent: {agent}\nmodel: m\ncategories: [general]\n{extra}---\nbody\n"
    )
}

fn problems_with(roster: &Roster, parts: &[&str]) -> Vec<String> {
    naming(&roster.context_policy_problems(), parts)
}

fn naming(problems: &[String], parts: &[&str]) -> Vec<String> {
    problems
        .iter()
        .filter(|p| parts.iter().all(|part| p.contains(part)))
        .cloned()
        .collect()
}

fn messages_base(keys: &[&str], extra: &str) -> String {
    let lines: String = keys
        .iter()
        .map(|k| format!("  {k}: \"NOTE: {{role}} {k}.\"\n"))
        .collect();
    format!("---\nname: context-messages\n{extra}messages:\n{lines}---\nbody\n")
}

#[test]
fn ctx_08_roster_check_fails_headroom_below_floor() {
    let dir = roster_dir(&[(
        "sonnet.md",
        shipped("sonnet.md").replace("compact_window: 150000\n", "compact_window: 100000\n"),
    )]);
    let roster = load(dir.path());
    let errors = naming(&roster.check(), &["headroom"]);
    assert_eq!(errors.len(), 1, "{errors:?}");
    for part in ["sonnet", "13400", "20000"] {
        assert!(errors[0].contains(part), "{part} missing: {}", errors[0]);
    }
    assert_eq!(
        errors[0],
        "sonnet: compact window 100000 leaves headroom 13400 tokens, below the 20000 floor \
         (native trigger 67000, threshold 53600)"
    );

    let errors = problems_with(&builtin(), &["headroom"]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn ctx_17_in_place_only_for_listed_harnesses() {
    let roster = builtin();
    for kind in [
        HarnessKind::Claude,
        HarnessKind::Codex,
        HarnessKind::OpenCode,
    ] {
        assert!(roster.compacts_in_place(kind), "{kind:?}");
    }
    let fresh = [
        HarnessKind::Pi,
        HarnessKind::Prime,
        HarnessKind::Antigravity,
        HarnessKind::None,
    ];
    for kind in fresh {
        assert!(!roster.compacts_in_place(kind), "{kind:?}");
    }

    let dir = roster_dir(&[(
        "_base/context-windows.md",
        "---\nname: context-windows\nwindows:\n  claude/opus: 200000\nin_place: []\n---\nbody\n"
            .into(),
    )]);
    let overlaid = load(dir.path());
    for kind in HarnessKind::ALL {
        assert!(!overlaid.compacts_in_place(*kind), "{kind:?}");
    }
    let vars = BTreeMap::from([
        ("role", "sonnet-1"),
        ("tokens", "311225"),
        ("threshold", "300000"),
        ("handoff", "ai_docs/handoffs/sonnet-1-whats-next.md"),
    ]);
    assert_eq!(
        context_message(&overlaid, "request", &vars).unwrap(),
        context_message(&roster, "request", &vars).unwrap()
    );
    assert!(context_message(&overlaid, "request", &vars)
        .unwrap()
        .starts_with("NOTE: Your context is 311225 tokens."));
}

#[test]
fn fleet_window_takes_teammate_then_model_key() {
    let roster = builtin();
    let window = |name: &str, model: &str| {
        let mut t = roster.get(name).unwrap().clone();
        t.compact_window = None;
        roster.fleet_window(&t, model)
    };
    assert_eq!(
        window("orchestrator", "opus"),
        Some((300_000, "context-policy windows claude/orchestrator".into()))
    );
    assert_eq!(
        window("opus", "opus"),
        Some((200_000, "context-policy windows claude/opus".into()))
    );
    assert_eq!(
        window("sonnet-bugfix", "sonnet"),
        Some((150_000, "context-policy windows claude/sonnet".into()))
    );
    assert_eq!(
        window("codex-sol", "gpt-6.2-sol"),
        Some((200_000, "context-policy windows codex/gpt-6.2-sol".into()))
    );
    assert_eq!(window("codex-luna", "gpt-6-luna"), None);

    for (name, model) in [
        ("orchestrator", "fable"),
        ("opus", "opus"),
        ("sonnet-bugfix", "sonnet"),
        ("codex-sol", "gpt-6.2-sol"),
        ("codex-terra", "gpt-6.1-terra"),
    ] {
        let own = roster
            .fleet_window(roster.get(name).unwrap(), model)
            .map(|(n, _)| n);
        assert_eq!(own, window(name, model).map(|(n, _)| n), "{name}");
    }

    let own = Teammate {
        name: "wide".into(),
        compact_window: Some(180_000),
        ..Teammate::default()
    };
    assert_eq!(
        roster.fleet_window(&own, "sonnet"),
        Some((180_000, "teammate wide compact_window".into()))
    );
}

#[test]
fn compact_window_parses_and_defaults_to_none() {
    let dir = roster_dir(&[("plain.md", teammate_file("plain", "claude", ""))]);
    assert_eq!(load(dir.path()).get("plain").unwrap().compact_window, None);
    assert_eq!(
        builtin().get("sonnet").unwrap().compact_window,
        Some(150_000)
    );
}

#[test]
fn context_message_renders_the_warning_line() {
    let vars = BTreeMap::from([
        ("role", "sonnet-1"),
        ("tokens", "311225"),
        ("threshold", "300000"),
        ("handoff", "ai_docs/handoffs/sonnet-1-whats-next.md"),
    ]);
    assert_eq!(
        context_message(&builtin(), "warning", &vars).unwrap(),
        "NOTE: Context warning. Your context is 311225 tokens. Your threshold is 300000 tokens. \
         This horch note call is your stopping point. Do not start new work. Write \
         ai_docs/handoffs/sonnet-1-whats-next.md with the horch:handoff skill. Then run: horch \
         note \"handoff: ai_docs/handoffs/sonnet-1-whats-next.md\". Then send: horch tell \
         orchestrator \"[sonnet-1] NOTE: COMPACT-READY ai_docs/handoffs/sonnet-1-whats-next.md\". \
         Then end your turn. If DONE WHEN is met, run horch ledger finish, then horch ledger done (or horch done) instead."
    );
}

#[test]
fn context_message_fails_on_an_unknown_key() {
    let err = context_message(&builtin(), "nope", &BTreeMap::new()).unwrap_err();
    assert!(err.to_string().contains("nope"), "{err:#}");
}

#[test]
fn builtin_messages_have_every_key_on_one_line() {
    let roster = builtin();
    let vars: BTreeMap<&str, &str> = [
        "role",
        "tokens",
        "threshold",
        "handoff",
        "pre",
        "post",
        "step",
        "reason",
        "log",
        "task",
    ]
    .into_iter()
    .map(|k| (k, "x"))
    .collect();
    for key in MESSAGE_KEYS {
        let line = context_message(&roster, key, &vars).unwrap();
        assert!(!line.contains('\n'), "{key}: {line}");
    }
    let orchestrator = context_message(&roster, "instructions-orchestrator", &vars).unwrap();
    assert!(orchestrator.contains("every COMPACT-READY line you did not yet act on"));
    let errors = problems_with(&roster, &["context-"]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn check_refuses_a_window_set_outside_compact_window() {
    let dir = roster_dir(&[
        (
            "in-env.md",
            teammate_file(
                "in-env",
                "claude",
                "env:\n  CLAUDE_CODE_AUTO_COMPACT_WINDOW: \"200000\"\n",
            ),
        ),
        (
            "in-settings.md",
            teammate_file(
                "in-settings",
                "claude",
                "settings: '{\"env\": {\"CLAUDE_CODE_AUTO_COMPACT_WINDOW\": \"200000\"}}'\n",
            ),
        ),
        (
            "in-args.md",
            teammate_file(
                "in-args",
                "codex",
                "args: [\"-c\", \"model_auto_compact_token_limit=200000\"]\n",
            ),
        ),
    ]);
    let roster = load_as_operator_folder(dir.path());
    for name in ["in-env", "in-settings", "in-args"] {
        let errors = problems_with(
            &roster,
            &[
                &format!("{name}: "),
                "set the compaction window with compact_window, not",
            ],
        );
        assert_eq!(errors.len(), 1, "{name}: {errors:?}");
    }
}

#[test]
fn check_refuses_compact_window_on_a_harness_without_a_lever() {
    let dir = roster_dir(&[
        (
            "oc.md",
            teammate_file(
                "oc",
                "opencode",
                "compact_window: 200000\ninherit_plugins: false\n",
            ),
        ),
        (
            "ag.md",
            teammate_file("ag", "antigravity", "compact_window: 200000\n"),
        ),
        (
            "cx.md",
            teammate_file("cx", "codex", "compact_window: 200000\n"),
        ),
    ]);
    let roster = load(dir.path());
    assert_eq!(
        problems_with(&roster, &["oc: compact_window"]).len(),
        1,
        "{:?}",
        roster.check()
    );
    assert_eq!(problems_with(&roster, &["ag: compact_window"]).len(), 1);
    assert!(problems_with(&roster, &["cx: compact_window"]).is_empty());
}

#[test]
fn check_holds_the_messages_base_to_its_keys_and_lines() {
    let valid = roster_dir(&[(
        "_base/context-messages.md",
        messages_base(&MESSAGE_KEYS, ""),
    )]);
    let errors = problems_with(&load(valid.path()), &["context-messages"]);
    assert!(errors.is_empty(), "{errors:?}");

    let newline = messages_base(&MESSAGE_KEYS, "").replace(
        "request: \"NOTE: {role} request.\"",
        "request: \"NOTE: {role}\\nrequest.\"",
    );
    let dir = roster_dir(&[("_base/context-messages.md", newline)]);
    assert_eq!(
        problems_with(
            &load(dir.path()),
            &["context-messages", "request", "newline"]
        )
        .len(),
        1
    );

    let unknown = messages_base(&MESSAGE_KEYS, "").replace(
        "resume: \"NOTE: {role} resume.\"",
        "resume: \"NOTE: {nope} resume.\"",
    );
    let dir = roster_dir(&[("_base/context-messages.md", unknown)]);
    assert_eq!(
        problems_with(&load(dir.path()), &["context-messages", "resume", "{nope}"]).len(),
        1
    );

    let dir = roster_dir(&[(
        "_base/context-messages.md",
        messages_base(&MESSAGE_KEYS[1..], ""),
    )]);
    assert_eq!(
        problems_with(
            &load(dir.path()),
            &["context-messages", "request", "missing"]
        )
        .len(),
        1
    );

    let dir = roster_dir(&[(
        "_base/context-messages.md",
        messages_base(&MESSAGE_KEYS, "in_place: [claude]\n"),
    )]);
    assert_eq!(
        problems_with(&load(dir.path()), &["context-messages", "in_place"]).len(),
        1
    );
}

#[test]
fn check_holds_the_windows_base_to_harness_names() {
    let dir = roster_dir(&[(
        "_base/context-windows.md",
        "---\nname: context-windows\nwindows:\n  foo/opus: 200000\n  claude/opus: 200000\nin_place: [claude, foo]\n---\nbody\n"
            .into(),
    )]);
    let roster = load(dir.path());
    assert_eq!(
        problems_with(&roster, &["context-windows", "foo/opus"]).len(),
        1,
        "{:?}",
        roster.check()
    );
    assert_eq!(
        problems_with(&roster, &["context-windows", "in_place", "foo"]).len(),
        1
    );

    let dir = roster_dir(&[(
        "_base/context-windows.md",
        "---\nname: context-windows\nin_place: [claude]\nmessages:\n  request: \"NOTE: x\"\n---\nbody\n"
            .into(),
    )]);
    assert_eq!(
        problems_with(&load(dir.path()), &["context-windows", "messages"]).len(),
        1
    );
}

#[test]
fn check_refuses_context_keys_in_another_base() {
    let dir = roster_dir(&[(
        "_base/harness-defaults.md",
        shipped_with("_base/harness-defaults.md", "in_place: [claude]\n"),
    )]);
    assert_eq!(
        problems_with(&load(dir.path()), &["harness-defaults", "in_place"]).len(),
        1
    );
}

#[test]
fn check_names_a_missing_context_base() {
    let errors = Roster::default().check();
    for base in ["context-windows", "context-messages"] {
        assert_eq!(
            errors
                .iter()
                .filter(|p| p.contains(base) && p.contains("missing"))
                .count(),
            1,
            "{base}: {errors:?}"
        );
    }
}

fn shipped(rel: &str) -> String {
    std::fs::read_to_string(teammates_dir().join(rel)).unwrap()
}

fn windows_with(extra: &str) -> String {
    shipped("_base/context-windows.md").replace("windows:\n", &format!("windows:\n{extra}"))
}

fn messages_with(key: &str, value: &str) -> String {
    let text = shipped("_base/context-messages.md");
    let old = text
        .lines()
        .find(|l| l.starts_with(&format!("  {key}: ")))
        .unwrap()
        .to_string();
    text.replace(&old, &format!("  {key}: {value}"))
}

fn all_vars() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("role", "sonnet-1"),
        ("tokens", "311225"),
        ("threshold", "300000"),
        ("handoff", "ai_docs/handoffs/sonnet-1-whats-next.md"),
        ("pre", "311225"),
        ("post", "20000"),
        ("step", "send"),
        ("reason", "pane closed"),
        ("log", "ai_docs/x.log"),
    ])
}

fn warnings(roster: &Roster) -> Vec<String> {
    horch_core::roster::validation::context_policy_warnings(roster)
}

#[test]
fn ctx_08_check_holds_every_windows_key_to_the_floor() {
    let dir = roster_dir(&[(
        "_base/context-windows.md",
        windows_with("  claude/codex-sol: 50000\n  claude/claude-haiku-4-5: 100000\n"),
    )]);
    let roster = load(dir.path());
    assert_eq!(
        problems_with(&roster, &["headroom"]),
        vec![
            "_base/context-windows.md: windows claude/claude-haiku-4-5 100000 leaves headroom 13400 tokens, \
             below the 20000 floor (native trigger 67000, threshold 53600)"
                .to_string(),
            "_base/context-windows.md: windows claude/codex-sol 50000 leaves headroom 3400 tokens, \
             below the 20000 floor (native trigger 17000, threshold 13600)"
                .to_string(),
        ]
    );
}

#[test]
fn check_refuses_a_blank_context_message() {
    for (key, value) in [("failed", "\"\""), ("resume", "\"   \"")] {
        let dir = roster_dir(&[("_base/context-messages.md", messages_with(key, value))]);
        assert_eq!(
            problems_with(&load(dir.path()), &[]),
            vec![format!("_base/context-messages.md: message {key} is empty")],
            "{key}"
        );
    }
}

#[test]
fn context_policy_warnings_name_a_copied_messages_base() {
    let text = messages_with(
        "failed",
        "\"Compaction of {role} failed at step {step}: {reason}. Log: {log}.\"",
    );
    let dir = roster_dir(&[("_base/context-messages.md", text)]);
    let roster = load(dir.path());
    assert!(
        problems_with(&roster, &[]).is_empty(),
        "{:?}",
        roster.check()
    );
    let path = dir.path().join("_base/context-messages.md");
    assert_eq!(
        warnings(&roster),
        vec![format!(
            "_base/context-messages.md: {} replaces the built-in protocol messages; the \
             briefings name their prefixes, so delete the copy",
            path.display()
        )]
    );

    assert!(warnings(&builtin()).is_empty());
    assert!(warnings(&load(&teammates_dir())).is_empty());
}

#[test]
fn check_refuses_a_windows_key_with_two_readings() {
    let opus = shipped("opus.md").replace("\nmodel: opus\n", "\nmodel: sonnet\n");
    assert!(opus.contains("\nmodel: sonnet\n"));
    let dir = roster_dir(&[("opus.md", opus)]);
    assert_eq!(
        problems_with(&load(dir.path()), &["windows key"]),
        vec![
            "_base/context-windows.md: windows key claude/opus is teammate opus (model sonnet) \
             and model opus; set compact_window in opus.md instead"
                .to_string()
        ]
    );
    assert!(problems_with(&builtin(), &["windows key"]).is_empty());
}

#[test]
fn check_refuses_dead_windows_keys() {
    let dir = roster_dir(&[(
        "_base/context-windows.md",
        windows_with(
            "  claude/sonet: 150000\n  opencode/opencode/big-pickle: 100000\n  antigravity/x: 1\n  claude/: 5\n",
        ),
    )]);
    let roster = load(dir.path());
    assert_eq!(
        problems_with(&roster, &["windows key"]),
        vec![
            "_base/context-windows.md: windows key antigravity/x does nothing on harness \
             antigravity: it has no window setting"
                .to_string(),
            "_base/context-windows.md: windows key claude/ has no teammate or model name"
                .to_string(),
            "_base/context-windows.md: windows key opencode/opencode/big-pickle does nothing on \
             harness opencode: it has no window setting"
                .to_string(),
        ]
    );
    assert!(problems_with(&roster, &["sonet"]).is_empty());
    assert_eq!(
        warnings(&roster),
        vec![
            "_base/context-windows.md: windows key claude/sonet names no teammate and no model \
             of a teammate on claude"
                .to_string()
        ]
    );
    assert!(warnings(&builtin()).is_empty());
}

#[test]
fn check_refuses_in_place_without_a_compact_command() {
    let text = shipped("_base/context-windows.md").replace(
        "in_place: [claude, codex, opencode]",
        "in_place: [claude, codex, opencode, antigravity, none]",
    );
    let dir = roster_dir(&[("_base/context-windows.md", text)]);
    let roster = load(dir.path());
    assert_eq!(
        problems_with(&roster, &["in_place"]),
        vec![
            "_base/context-windows.md: in_place entry antigravity: horch has no compact command \
             for antigravity"
                .to_string(),
            "_base/context-windows.md: in_place entry none: horch has no compact command for none"
                .to_string(),
        ]
    );
    assert!(roster.compacts_in_place(HarnessKind::Claude));
    for kind in [HarnessKind::Antigravity, HarnessKind::None] {
        assert!(!roster.compacts_in_place(kind), "{kind:?}");
    }
}

#[test]
fn context_message_renders_one_line_whatever_the_values() {
    let mut vars = all_vars();
    vars.insert("reason", "exit 1\r\nstderr: boom");
    assert_eq!(
        context_message(&builtin(), "failed", &vars).unwrap(),
        "[horch] BLOCKED: Compaction of sonnet-1 failed at step send: exit 1  stderr: boom. \
         Log: ai_docs/x.log. Run horch compact sonnet-1 --request, or use horch ledger handoff."
    );
}

#[test]
fn check_refuses_a_windows_base_without_both_keys() {
    let dir = roster_dir(&[(
        "_base/context-windows.md",
        "---\nname: context-windows\nin_place: [claude]\n---\nbody\n".into(),
    )]);
    assert_eq!(
        problems_with(&load(dir.path()), &[]),
        vec![
            "_base/context-windows.md sets no windows; a copy replaces the whole file, so keep \
             both keys"
                .to_string()
        ]
    );
    let dir = roster_dir(&[(
        "_base/context-windows.md",
        "---\nname: context-windows\nwindows:\n  claude/opus: 200000\n---\nbody\n".into(),
    )]);
    assert_eq!(
        problems_with(&load(dir.path()), &[]),
        vec![
            "_base/context-windows.md sets no in_place; a copy replaces the whole file, so keep \
             both keys"
                .to_string()
        ]
    );
    let dir = roster_dir(&[(
        "_base/context-windows.md",
        "---\nname: context-windows\nwindows: {}\nin_place: []\n---\nbody\n".into(),
    )]);
    assert!(problems_with(&load(dir.path()), &[]).is_empty());
}

#[test]
fn check_refuses_every_window_key_in_env_and_a_settings_file() {
    let settings_dir = tempfile::tempdir().unwrap();
    let settings = settings_dir.path().join("win.json");
    std::fs::write(
        &settings,
        r#"{"statusLine": {"type": "command", "command": "true"}, "env": {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "100000"}}"#,
    )
    .unwrap();
    let dir = roster_dir(&[
        (
            "pct.md",
            teammate_file(
                "pct",
                "claude",
                "env:\n  CLAUDE_AUTOCOMPACT_PCT_OVERRIDE: \"50\"\n",
            ),
        ),
        (
            "winfile.md",
            teammate_file(
                "winfile",
                "claude",
                &format!("settings: {}\n", settings.display()),
            ),
        ),
        (
            "inline.md",
            teammate_file(
                "inline",
                "claude",
                "settings: '{\"statusLine\": {\"type\": \"command\", \"command\": \"true\"}, \"autoCompactWindow\": 100000}'\n",
            ),
        ),
    ]);
    let roster = load_as_operator_folder(dir.path());
    assert_eq!(
        problems_with(&roster, &["set the compaction window"]),
        vec![
            "inline: set the compaction window with compact_window, not settings autoCompactWindow"
                .to_string(),
            "pct: set the compaction window with compact_window, not env \
             CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"
                .to_string(),
            "winfile: set the compaction window with compact_window, not settings \
             env.CLAUDE_CODE_AUTO_COMPACT_WINDOW"
                .to_string(),
        ]
    );
}

#[test]
fn fleet_window_names_the_fallback_after_a_substitution() {
    let opus = shipped("opus.md").replace("compact_window: 200000\n", "compact_window: 180000\n");
    let dir = roster_dir(&[("opus.md", opus)]);
    let roster = load(dir.path());
    let original = roster.get("codex-sol").unwrap();
    assert_eq!(original.compact_window, Some(200_000));
    let merged = horch_core::routing::decision::merge(original, roster.get("opus").unwrap());
    assert_eq!(
        roster.fleet_window(&merged, "opus"),
        Some((
            180_000,
            "teammate opus compact_window (fallback of codex-sol)".into()
        ))
    );
    assert_eq!(
        roster.fleet_window(roster.get("opus").unwrap(), "opus"),
        Some((180_000, "teammate opus compact_window".into()))
    );
}

#[test]
fn check_accepts_inline_settings_json() {
    let dir = roster_dir(&[
        (
            "good.md",
            teammate_file(
                "good",
                "claude",
                "settings: '{\"statusLine\": {\"type\": \"command\", \"command\": \"true\"}}'\n",
            ),
        ),
        (
            "nostatus.md",
            teammate_file("nostatus", "claude", "settings: '{\"env\": {}}'\n"),
        ),
        (
            "broken.md",
            teammate_file("broken", "claude", "settings: '{\"env\": '\n"),
        ),
        (
            "nofile.md",
            teammate_file("nofile", "claude", "settings: /no/such/settings.json\n"),
        ),
    ]);
    let problems = load_as_operator_folder(dir.path()).check();
    assert!(naming(&problems, &["good:"]).is_empty(), "{problems:?}");
    assert_eq!(
        naming(&problems, &["nostatus:"]),
        vec!["nostatus: inline settings define no statusLine, so this pane would be the only one in the fleet without one".to_string()]
    );
    assert_eq!(
        naming(&problems, &["broken:"]),
        vec!["broken: inline settings are not a JSON object".to_string()]
    );
    assert_eq!(
        naming(&problems, &["nofile:"]),
        vec![
            "nofile: settings file '/no/such/settings.json' is missing or not valid JSON"
                .to_string()
        ]
    );
}

#[test]
fn sol_orchestrator_takes_its_model_window() {
    let roster = builtin();
    let mut orchestrator = roster.get("orchestrator-codex").unwrap().clone();
    orchestrator.model = Some("gpt-6.2-sol".into());
    assert_eq!(
        roster.fleet_window(&orchestrator, "gpt-6.2-sol"),
        Some((200_000, "context-policy windows codex/gpt-6.2-sol".into()))
    );
}

#[test]
fn ctx_21_compact_at_range_checked() {
    let dir = roster_dir(&[(
        "low.md",
        teammate_file("low", "claude", "compact_at: 40000\n"),
    )]);
    let errors = problems_with(&load(dir.path()), &["compact_at"]);
    assert_eq!(
        errors,
        vec!["low: compact_at 40000 is outside 50000 to 1000000".to_string()]
    );

    let dir = roster_dir(&[(
        "high.md",
        teammate_file("high", "claude", "compact_at: 1000001\n"),
    )]);
    let errors = problems_with(&load(dir.path()), &["compact_at"]);
    assert_eq!(
        errors,
        vec!["high: compact_at 1000001 is outside 50000 to 1000000".to_string()]
    );

    for ok in [50_000, 60_000, 1_000_000] {
        let dir = roster_dir(&[(
            "fine.md",
            teammate_file("fine", "claude", &format!("compact_at: {ok}\n")),
        )]);
        let roster = load(dir.path());
        assert_eq!(roster.get("fine").unwrap().compact_at, Some(ok));
        let errors = problems_with(&roster, &["compact_at"]);
        assert!(errors.is_empty(), "{ok}: {errors:?}");
    }
}

#[test]
fn ctx_21_every_watched_builtin_teammate_sets_compact_at() {
    let roster = builtin();
    for name in roster.names() {
        let t = roster.get(name).unwrap();
        let needs_fixed_threshold = t.agent.capabilities().compaction.has_command() && name != "pi";
        assert_eq!(
            t.compact_at.is_some(),
            needs_fixed_threshold,
            "{name} on {}: compact_at {:?}",
            t.agent,
            t.compact_at
        );
    }
    assert!(roster.require("pi").unwrap().model.is_none());
    assert!(problems_with(&roster, &["compact_at is missing"]).is_empty());
    assert!(warnings(&roster)
        .iter()
        .all(|w| !w.contains("compact_at is missing")));
}

#[test]
fn ctx_21_overlay_without_compact_at_warns() {
    let dir = roster_dir(&[
        ("bare.md", teammate_file("bare", "claude", "")),
        (
            "set.md",
            teammate_file("set", "codex", "compact_at: 160000\n"),
        ),
        ("agy.md", teammate_file("agy", "antigravity", "")),
    ]);
    let roster = load(dir.path());
    assert!(problems_with(&roster, &["compact_at is missing"]).is_empty());
    let missing: Vec<String> = warnings(&roster)
        .into_iter()
        .filter(|w| w.contains("compact_at is missing"))
        .collect();
    assert_eq!(
        missing,
        vec![
            "bare: compact_at is missing (the token count where horch asks it to hand off; \
             see teammates/README.md); the fleet base 300000 applies"
                .to_string()
        ]
    );
}

#[test]
fn ctx_21_overlay_copy_without_compact_at_warns() {
    let text: String = shipped("sonnet.md")
        .lines()
        .filter(|l| !l.starts_with("compact_at:"))
        .map(|l| format!("{l}\n"))
        .collect();
    let dir = roster_dir(&[("sonnet.md", text)]);
    let roster = load(dir.path());
    assert_eq!(roster.get("sonnet").unwrap().compact_at, None);
    assert!(problems_with(&roster, &["compact_at is missing"]).is_empty());
    assert!(
        warnings(&roster)
            .iter()
            .any(|w| w.starts_with("sonnet: compact_at is missing")),
        "{:?}",
        warnings(&roster)
    );
}

#[test]
fn orchestrator_compact_instructions_preserve_run_and_decisions() {
    let vars = BTreeMap::from([("role", "orchestrator"), ("handoff", "handoff.md")]);
    let actual = context_message(&builtin(), "instructions-orchestrator", &vars).unwrap();
    assert_eq!(actual, "Keep in the summary: your actual run slug, its decisions log path ai_docs/plans/<run-slug>/decisions.md, your plan file, every open question and its answer, every COMPACT-READY line you did not yet act on, and your decisions. Use the actual slug and path from your run, not placeholder text. In a ledger run, rebuild the roster and ownership from horch ledger status instead of retaining them. Outside a ledger run, keep the live roster and ownership map. The full state is in handoff.md.");
    assert!(!actual.contains('\n'));
}

fn skills_when_teammates() -> Vec<Teammate> {
    let roster = builtin();
    roster
        .names()
        .into_iter()
        .map(|name| roster.require(name).unwrap().clone())
        .filter(|t| !t.skills_when.is_empty())
        .collect()
}

fn with_links_cleared(t: &Teammate) -> Teammate {
    let mut t = t.clone();
    assert!(!t.skill_links.is_empty(), "{} lost its skill_links", t.name);
    t.skill_links.clear();
    t
}

#[test]
fn skill_links_leave_every_skills_when_teammate_unchanged() {
    let shipped = skills_when_teammates();
    assert_eq!(shipped.len(), 23);
    let files: Vec<(String, String)> = shipped
        .iter()
        .map(|t| {
            let rel = format!("{}.md", t.name);
            let text = shipped_with(&rel, "");
            (rel, text)
        })
        .collect();
    let refs: Vec<(&str, String)> = files.iter().map(|(r, t)| (r.as_str(), t.clone())).collect();
    let roster = load(roster_dir(&refs).path());
    for t in &shipped {
        assert_eq!(
            with_links_cleared(roster.require(&t.name).unwrap()),
            with_links_cleared(t)
        );
    }
    assert_eq!(
        naming(&roster.check(), &["skill_links"]),
        Vec::<String>::new()
    );
}

#[test]
fn skill_links_with_body_source_load_on_a_harness_without_skills() {
    let dir = roster_dir(&[
        (
            "agy-links.md",
            teammate_file(
                "agy-links",
                "antigravity",
                "effort: high\nskill_links: {audio-review: {when: [always], body_source: persona_body}}\n",
            ),
        ),
        (
            "agy-skills.md",
            teammate_file(
                "agy-skills",
                "antigravity",
                "effort: high\nskills: [tdd]\nskill_links: {tdd: {when: [always], body_source: persona_body}}\n",
            ),
        ),
    ]);
    let problems = load(dir.path()).check();
    assert_eq!(naming(&problems, &["agy-links"]), Vec::<String>::new());
    assert_eq!(
        naming(&problems, &["agy-skills"]),
        vec![
            "teammate 'agy-skills': selected skills cannot load with disabled skills or no agent"
                .to_string()
        ]
    );
}

#[test]
fn skill_links_need_body_source_on_a_harness_without_skills_and_a_when() {
    let dir = roster_dir(&[
        (
            "agy-bare.md",
            teammate_file(
                "agy-bare",
                "antigravity",
                "effort: high\nskill_links: {audio-review: {when: [always]}}\n",
            ),
        ),
        (
            "no-when.md",
            teammate_file(
                "no-when",
                "claude",
                "disallowed_tools: [Agent]\nskill_links: {tdd: {class: gating}}\n",
            ),
        ),
    ]);
    let roster = load(dir.path());
    assert_eq!(
        naming(&roster.check(), &["skill_links"]),
        vec![
            "agy-bare: skill_links 'audio-review' needs body_source, because antigravity loads no skills".to_string(),
            "no-when: skill_links 'tdd' has no when predicate".to_string(),
            "agy-bare: skill_links 'audio-review' is not activated by skills, available_skills, phase or skills_when; add body_source".to_string(),
            "no-when: skill_links 'tdd' is not activated by skills, available_skills, phase or skills_when; add body_source".to_string(),
        ]
    );
}

fn skills_dir(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join(name);
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: The {name} skill for coverage tests.\n---\n# Body\n"
        ),
    )
    .unwrap();
    dir
}

#[test]
fn check_names_a_catalog_skill_that_no_teammate_links() {
    use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
    let skills = skills_dir("orphan");
    let roster = builtin();
    let catalog = Inputs::load(
        SkillsFrom::Dir(skills.path()),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap()
    .catalog;
    let roster = roster.with_skill_catalog(catalog);
    let found = naming(&roster.check(), &["'orphan'", "no teammate link"]);
    assert_eq!(found.len(), 1, "{found:#?}");
}

#[test]
fn check_names_a_skill_link_to_an_unknown_skill() {
    let extra = "skill_links:\n  nope:\n    when: [always]\n    body_source: persona_body\n";
    let dir = roster_dir(&[("linker.md", teammate_file("linker", "claude", extra))]);
    let found = naming(
        &load(dir.path()).check(),
        &["linker", "'nope'", "not a catalog skill"],
    );
    assert_eq!(found.len(), 1, "{found:#?}");
}

#[test]
fn the_builtin_roster_links_every_bundled_skill_and_passes_check() {
    let problems = builtin().check();
    assert!(problems.is_empty(), "{problems:#?}");
}
