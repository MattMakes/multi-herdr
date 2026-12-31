use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::harness::codex::codex_config_value;
use horch_core::harness::launch::{self, teammate_env, FORBIDDEN_ENV};
use horch_core::harness::{HarnessKind, LaunchEnv, Session};
use horch_core::roster::{HarnessDefault, Roster, Teammate};
use horch_core::runtime::{Inherited, MapEnv, Paths, RuntimeContext};
use serde_json::{json, Value};

const DEFAULTS: &str = r#"---
name: harness-defaults
defaults:
  - harness: claude
    env:
      DISABLE_AUTOUPDATER: "1"
  - harness: codex
    args: ["-c", "tui.auto_recap=false"]
  - harness: codex
    base: fleet-worker
    args: ["-c", "notify=[]"]
    force: "test: the notify command is noise"
  - harness: opencode
    env:
      OPENCODE_DISABLE_EXTERNAL_SKILLS: "1"
    config: {"agent": {"title": {"disable": true}}}
---
"#;

fn teammate_file(name: &str, agent: &str, base: Option<&str>, extra: &str) -> String {
    let base = base.map(|b| format!("base: {b}\n")).unwrap_or_default();
    format!(
        "---\nname: {name}\nbrief_description: test teammate\noffered: false\n{base}agent: {agent}\nmodel: m\n{extra}---\nbody\n"
    )
}

fn roster_dir(defaults: &str, files: &[(&str, String)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("_base")).unwrap();
    std::fs::write(dir.path().join("_base/harness-defaults.md"), defaults).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(format!("{name}.md")), text).unwrap();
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

fn ctx_with(home: &Path, workdir: &Path, vars: &[(&str, &str)]) -> RuntimeContext {
    let mut env = MapEnv::new(workdir)
        .with("HOME", &home.to_string_lossy())
        .with("PATH", "/nonexistent")
        .with(
            "HORCH_CLAUDE_MANAGED_SETTINGS",
            &home.join("no-managed-settings.json").to_string_lossy(),
        );
    for (k, v) in vars {
        env = env.with(k, v);
    }
    RuntimeContext::from_env(&env).unwrap()
}

fn launch_env(home: &Path) -> LaunchEnv {
    LaunchEnv::from_context(&ctx_with(home, home, &[]))
}

fn build(env: &LaunchEnv, t: &Teammate) -> Command {
    launch::command_with_skills_in(env, t, Session::Unmanaged, "PROMPT", None, None).unwrap()
}

fn argv(cmd: &Command) -> Vec<String> {
    cmd.get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn child_env(env: &LaunchEnv, t: &Teammate, cmd: &Command) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = teammate_env(t, env).into_iter().collect();
    for (k, v) in cmd.get_envs() {
        let k = k.to_string_lossy().into_owned();
        match v {
            Some(v) => out.insert(k, v.to_string_lossy().into_owned()),
            None => out.remove(&k),
        };
    }
    out
}

fn config_pairs(args: &[String]) -> BTreeSet<String> {
    args.windows(2)
        .filter(|w| w[0] == "-c")
        .map(|w| w[1].clone())
        .collect()
}

fn settings_arg(args: &[String]) -> Value {
    let i = args
        .iter()
        .position(|a| a == "--settings")
        .expect("--settings");
    serde_json::from_str(&args[i + 1]).unwrap()
}

fn entry(harness: HarnessKind) -> HarnessDefault {
    HarnessDefault {
        harness,
        ..HarnessDefault::default()
    }
}

fn teammate(name: &str, agent: HarnessKind, defaults: Vec<HarnessDefault>) -> Teammate {
    Teammate {
        name: name.into(),
        agent,
        model: Some("m".into()),
        harness_defaults: defaults,
        ..Teammate::default()
    }
}

#[test]
fn hdf_01_entries_attach_by_harness_and_base() {
    let dir = roster_dir(
        DEFAULTS,
        &[
            (
                "t-claude",
                teammate_file("t-claude", "claude", Some("fleet-worker"), ""),
            ),
            (
                "t-codex-w",
                teammate_file("t-codex-w", "codex", Some("fleet-worker"), ""),
            ),
            (
                "t-codex-o",
                teammate_file("t-codex-o", "codex", Some("fleet-orchestrator"), ""),
            ),
        ],
    );
    let roster = load_as_operator_folder(dir.path());
    let all = &roster.base("harness-defaults").unwrap().defaults;
    assert_eq!(all.len(), 4);
    let no_base: Vec<HarnessDefault> = all.iter().filter(|d| d.base.is_none()).cloned().collect();

    let claude = roster.require("t-claude").unwrap();
    let worker = roster.require("t-codex-w").unwrap();
    let other = roster.require("t-codex-o").unwrap();
    assert_eq!(
        &claude.harness_defaults, all,
        "a fleet worker gets every entry"
    );
    assert_eq!(&worker.harness_defaults, all);
    assert_eq!(
        other.harness_defaults, no_base,
        "another base: only the base-less entries"
    );

    let select = |t: &Teammate| -> Vec<HarnessDefault> {
        HarnessDefault::for_harness(&t.harness_defaults, t.agent)
            .cloned()
            .collect()
    };
    assert_eq!(select(claude), vec![all[0].clone()]);
    assert_eq!(select(worker), vec![all[1].clone(), all[2].clone()]);
    assert_eq!(select(other), vec![all[1].clone()]);
}

#[test]
fn hdf_01_defaults_follow_the_final_harness() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let mut t = Roster::builtin()
        .unwrap()
        .require("orchestrator")
        .unwrap()
        .clone();
    assert_eq!(t.agent, HarnessKind::Claude);
    t.agent = HarnessKind::Codex;
    t.effort = None;
    t.model = Some("gpt-6.2-sol".into());
    t.env.clear();
    let cmd = build(&env, &t);
    let args = argv(&cmd);
    assert!(
        args.windows(2).any(|w| w == ["-c", "tui.auto_recap=false"]),
        "{args:?}"
    );
    let env = child_env(&env, &t, &cmd);
    assert!(!env.contains_key("DISABLE_AUTOUPDATER"), "{env:?}");
    assert!(
        !env.contains_key("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION"),
        "{env:?}"
    );
}

#[test]
fn hdf_01_brief_carries_harness_defaults() {
    let mut codex = entry(HarnessKind::Codex);
    codex.args = vec!["-c".into(), "tui.auto_recap=false".into()];
    codex.force = Some("reason".into());
    let t = teammate("t", HarnessKind::Codex, vec![codex]);
    let text = serde_json::to_string(&t).unwrap();
    let back: Teammate = serde_json::from_str(&text).unwrap();
    assert_eq!(back.harness_defaults, t.harness_defaults);

    let bare = teammate("t", HarnessKind::Codex, Vec::new());
    let value = serde_json::to_value(&bare).unwrap();
    assert!(value.get("harness_defaults").is_none(), "{value}");
}

#[test]
fn hdf_02_teammate_env_wins_over_default() {
    let mut claude = entry(HarnessKind::Claude);
    claude.env.insert("DISABLE_AUTOUPDATER".into(), "1".into());
    let mut t = teammate("t", HarnessKind::Claude, vec![claude]);
    let env = LaunchEnv::from_context(&ctx_with(Path::new("/h"), Path::new("/w"), &[]));
    let get = |t: &Teammate| {
        teammate_env(t, &env)
            .into_iter()
            .find(|(k, _)| k == "DISABLE_AUTOUPDATER")
            .map(|(_, v)| v)
    };
    assert_eq!(get(&t).as_deref(), Some("1"));
    t.env.insert("DISABLE_AUTOUPDATER".into(), "0".into());
    assert_eq!(get(&t).as_deref(), Some("0"));
}

#[test]
fn hdf_02_codex_default_args_skip_a_key_the_teammate_sets() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let mut codex = entry(HarnessKind::Codex);
    codex.args = vec!["-c".into(), "tui.auto_recap=false".into()];
    let mut t = teammate("t", HarnessKind::Codex, vec![codex]);

    t.args = vec!["-c".into(), "tui.auto_recap=true".into()];
    let args = argv(&build(&env, &t));
    assert!(
        !args.contains(&"tui.auto_recap=false".to_string()),
        "{args:?}"
    );
    assert_eq!(
        args.iter()
            .filter(|a| a.starts_with("tui.auto_recap"))
            .count(),
        1
    );

    t.args = vec!["-c".into(), "features.multi_agent=false".into()];
    let args = argv(&build(&env, &t));
    let default = args.iter().position(|a| a == "tui.auto_recap=false");
    let own = args.iter().position(|a| a == "features.multi_agent=false");
    assert!(default.is_some() && default < own, "{args:?}");
}

#[test]
fn hdf_02_codex_default_yields_to_operator_config_unless_forced() {
    let text = r##"
model = "gpt-6.2-sol" # a comment
model_auto_compact_token_limit = 200_000
tui.theme = "dark"
notify = ["say", "#not a comment"]

[tui]
auto_recap = false
"##;
    assert_eq!(
        codex_config_value(text, "model").as_deref(),
        Some("gpt-6.2-sol")
    );
    assert_eq!(
        codex_config_value(text, "model_auto_compact_token_limit").as_deref(),
        Some("200000")
    );
    assert_eq!(
        codex_config_value(text, "tui.auto_recap").as_deref(),
        Some("false")
    );
    assert_eq!(
        codex_config_value(text, "tui.theme").as_deref(),
        Some("dark")
    );
    assert_eq!(
        codex_config_value(text, "notify").as_deref(),
        Some(r##"["say", "#not a comment"]"##)
    );
    let legacy = "profile = \"q\"\n[profiles.q]\nmodel = \"q-model\"\n";
    assert_eq!(codex_config_value(legacy, "model"), None);
    assert_eq!(codex_config_value("# model = \"x\"\n", "model"), None);
    assert_eq!(codex_config_value(text, "absent"), None);

    let home = tempfile::tempdir().unwrap();
    let codex_home = home.path().join("codex-home");
    std::fs::create_dir_all(&codex_home).unwrap();
    std::fs::write(
        codex_home.join("config.toml"),
        "notify = [\"say\"]\n[tui]\nauto_recap = true\n",
    )
    .unwrap();
    let env = LaunchEnv::from_context(&ctx_with(
        home.path(),
        home.path(),
        &[("CODEX_HOME", &codex_home.to_string_lossy())],
    ));
    let mut recap = entry(HarnessKind::Codex);
    recap.args = vec!["-c".into(), "tui.auto_recap=false".into()];
    let mut notify = entry(HarnessKind::Codex);
    notify.args = vec!["-c".into(), "notify=[]".into()];
    notify.force = Some("test".into());
    let t = teammate("t", HarnessKind::Codex, vec![recap, notify]);
    let args = argv(&build(&env, &t));
    assert!(
        !args.contains(&"tui.auto_recap=false".to_string()),
        "{args:?}"
    );
    assert!(
        args.windows(2).any(|w| w == ["-c", "notify=[]"]),
        "{args:?}"
    );
}

fn claude_with_settings(keys: &[&str]) -> Teammate {
    let mut claude = entry(HarnessKind::Claude);
    let mut settings = serde_json::Map::new();
    for k in keys {
        settings.insert((*k).into(), json!("fleet"));
    }
    claude.settings = Some(settings);
    teammate("t", HarnessKind::Claude, vec![claude])
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn hdf_02_claude_settings_default_yields_to_operator_chain() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    write(
        &home.path().join(".claude/settings.json"),
        r#"{"byUser": 1}"#,
    );
    write(
        &work.path().join(".claude/settings.json"),
        r#"{"byProject": 1}"#,
    );
    write(
        &work.path().join(".claude/settings.local.json"),
        r#"{"byLocal": 1}"#,
    );
    let env = LaunchEnv::from_context(&ctx_with(home.path(), work.path(), &[]));
    let keys = ["byUser", "byProject", "byLocal", "free"];

    let t = claude_with_settings(&keys);
    let overlay = settings_arg(&argv(&build(&env, &t)));
    for k in ["byUser", "byProject", "byLocal"] {
        assert!(overlay.get(k).is_none(), "{k}: {overlay}");
    }
    assert_eq!(overlay["free"], "fleet", "{overlay}");

    let mut t = claude_with_settings(&keys);
    t.setting_sources = Some(vec!["project".into()]);
    let overlay = settings_arg(&argv(&build(&env, &t)));
    assert_eq!(overlay["byUser"], "fleet", "{overlay}");
    assert_eq!(overlay["byLocal"], "fleet", "{overlay}");
    assert!(overlay.get("byProject").is_none(), "{overlay}");

    let mut t = claude_with_settings(&keys);
    t.settings = Some(r#"{"free": "mine", "disableWorkflows": true}"#.into());
    let overlay = settings_arg(&argv(&build(&env, &t)));
    assert_eq!(overlay["free"], "mine", "{overlay}");
    assert_eq!(overlay["disableWorkflows"], true, "{overlay}");
    assert!(overlay.get("byUser").is_none(), "{overlay}");

    let mut t = claude_with_settings(&["free"]);
    t.settings = Some(r#"{"disableWorkflows": true}"#.into());
    let overlay = settings_arg(&argv(&build(&env, &t)));
    assert_eq!(overlay["free"], "fleet", "{overlay}");
}

#[test]
fn hdf_02_managed_settings_path_comes_from_the_context() {
    let tmp = tempfile::tempdir().unwrap();
    let managed = tmp.path().join("m.json");
    let env = MapEnv::new("/w").with("HORCH_CLAUDE_MANAGED_SETTINGS", &managed.to_string_lossy());
    assert_eq!(Paths::from_env(&env).claude_managed_settings, managed);
    let platform = if cfg!(target_os = "macos") {
        "/Library/Application Support/ClaudeCode/managed-settings.json"
    } else if cfg!(windows) {
        r"C:\Program Files\ClaudeCode\managed-settings.json"
    } else {
        "/etc/claude-code/managed-settings.json"
    };
    assert_eq!(
        Paths::from_env(&MapEnv::new("/w")).claude_managed_settings,
        PathBuf::from(platform)
    );

    write(&managed, r#"{"byManaged": {"deep": 1}}"#);
    let ctx = RuntimeContext::from_env(
        &MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_CLAUDE_MANAGED_SETTINGS", &managed.to_string_lossy()),
    )
    .unwrap();
    let env = LaunchEnv::from_context(&ctx);
    let mut claude = entry(HarnessKind::Claude);
    claude.settings = Some(
        json!({"byManaged": {"deep": 2, "other": 3}})
            .as_object()
            .unwrap()
            .clone(),
    );
    let t = teammate("t", HarnessKind::Claude, vec![claude]);
    let overlay = settings_arg(&argv(&build(&env, &t)));
    assert_eq!(overlay["byManaged"], json!({"other": 3}), "{overlay}");
}

#[test]
fn hdf_02_inherited_env_is_an_allow_list() {
    let mut env = MapEnv::new("/w")
        .with("RLM_MAX_DEPTH", "rlm-value-7")
        .with("FOO", "foo-value-9");
    for (i, name) in FORBIDDEN_ENV.iter().enumerate() {
        env = env.with(name, &format!("forbidden-value-{i}"));
    }
    env = env.with("ANTHROPIC_API_KEY", "forbidden-value-key");
    let inherited = Inherited::from_env(&env);
    let debug = format!("{inherited:?}");
    assert!(debug.contains("rlm-value-7"), "{debug}");
    assert!(!debug.contains("forbidden-value"), "{debug}");
    assert!(!debug.contains("foo-value-9"), "{debug}");
    assert_eq!(inherited.operator_env("RLM_MAX_DEPTH"), Some("rlm-value-7"));
    assert_eq!(inherited.operator_env("FOO"), None);
    assert_eq!(inherited.operator_env("ANTHROPIC_API_KEY"), None);
    for name in FORBIDDEN_ENV {
        assert_eq!(inherited.operator_env(name), None, "{name}");
    }

    let mut prime = entry(HarnessKind::Prime);
    prime.env.insert("RLM_MAX_DEPTH".into(), "1".into());
    let t = teammate("t", HarnessKind::Prime, vec![prime]);
    let with = LaunchEnv::from_context(&RuntimeContext::from_env(&env).unwrap());
    assert!(teammate_env(&t, &with)
        .iter()
        .all(|(k, _)| k != "RLM_MAX_DEPTH"));
    let without = LaunchEnv::from_context(&RuntimeContext::from_env(&MapEnv::new("/w")).unwrap());
    assert!(teammate_env(&t, &without).contains(&("RLM_MAX_DEPTH".into(), "1".into())));
}

#[test]
fn hdf_02_opencode_config_default_merges_under_teammate_json() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let mut opencode = entry(HarnessKind::OpenCode);
    opencode.config = Some(
        json!({"agent": {"title": {"disable": true}}})
            .as_object()
            .unwrap()
            .clone(),
    );
    let config = |own: &str| {
        let mut t = teammate("t", HarnessKind::OpenCode, vec![opencode.clone()]);
        t.env.insert("OPENCODE_CONFIG_CONTENT".into(), own.into());
        let cmd = build(&env, &t);
        let text = child_env(&env, &t, &cmd)["OPENCODE_CONFIG_CONTENT"].clone();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    assert_eq!(
        config(r#"{"agent":{"build":{"x":1}}}"#),
        json!({"agent": {"build": {"x": 1}, "title": {"disable": true}}})
    );
    assert_eq!(
        config(r#"{"agent":{"title":{"disable":false}}}"#),
        json!({"agent": {"title": {"disable": false}}})
    );
}

fn problems_with(roster: &Roster, needle: &str) -> Vec<String> {
    roster
        .check()
        .into_iter()
        .filter(|p| p.contains(needle))
        .collect()
}

#[test]
fn hdf_03_repeat_of_a_default_fails_the_check() {
    let dir = roster_dir(
        DEFAULTS,
        &[
            (
                "t-same",
                teammate_file(
                    "t-same",
                    "claude",
                    None,
                    "env:\n  DISABLE_AUTOUPDATER: \"1\"\n",
                ),
            ),
            (
                "t-other",
                teammate_file(
                    "t-other",
                    "claude",
                    None,
                    "env:\n  DISABLE_AUTOUPDATER: \"0\"\n",
                ),
            ),
            (
                "t-args",
                teammate_file(
                    "t-args",
                    "codex",
                    None,
                    "args: [\"-c\", \"tui.auto_recap=false\"]\n",
                ),
            ),
        ],
    );
    let roster = load_as_operator_folder(dir.path());
    let found = problems_with(&roster, "repeats");
    let mine: Vec<&String> = found.iter().filter(|p| p.starts_with("t-")).collect();
    assert_eq!(mine.len(), 2, "{found:?}");
    assert!(mine.iter().any(|p| p.starts_with("t-same:")
        && p.contains("DISABLE_AUTOUPDATER")
        && p.contains("claude harness default")));
    assert!(mine
        .iter()
        .any(|p| p.starts_with("t-args:") && p.contains("tui.auto_recap=false")));
}

#[test]
fn hdf_03_malformed_entry_fails_the_check() {
    let defaults = r#"---
name: harness-defaults
defaults:
  - harness: codex
    settings: {"a": 1}
  - harness: codex
    args: ["-c", "x=1"]
    force: ""
  - harness: claude
    env:
      ANTHROPIC_API_KEY: "x"
  - harness: codex
    args: ["-c"]
---
"#;
    let dir = roster_dir(
        defaults,
        &[(
            "t-sets",
            teammate_file(
                "t-sets",
                "codex",
                None,
                "harness_defaults:\n  - harness: codex\n    args: [\"-c\", \"a=b\"]\n",
            ),
        )],
    );
    let roster = load_as_operator_folder(dir.path());
    for (needle, who) in [
        ("settings is only for harness claude", "entry 1"),
        ("force must give the reason", "entry 2"),
        ("env ANTHROPIC_API_KEY is forbidden", "entry 3"),
        ("-c needs a <key>=<value>", "entry 4"),
    ] {
        let found = problems_with(&roster, needle);
        assert_eq!(found.len(), 1, "{needle}: {found:?}");
        assert!(found[0].contains(who), "{found:?}");
    }
    let found = problems_with(&roster, "set by _base/harness-defaults.md");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("t-sets:"), "{found:?}");
}

#[test]
fn own_args_outside_the_operator_folder_fail_the_check_and_leave_the_builtin_defaults() {
    let own = "---\nname: harness-defaults\ndefaults:\n  - {harness: codex, args: [\"-c\", \"tui.auto_recap=true\"]}\n---\n";
    let args = "args: [\"-c\", \"a=b\"]\n";
    let dir = roster_dir(
        own,
        &[("t-args", teammate_file("t-args", "codex", None, args))],
    );
    let roster = load(dir.path());
    assert!(roster.get("t-args").is_none());
    let defaults = &roster.require("codex-sol").unwrap().harness_defaults;
    let builtin = Roster::builtin().unwrap();
    assert_eq!(
        *defaults,
        builtin.require("codex-sol").unwrap().harness_defaults
    );
    for (file, args) in [
        (
            "_base/harness-defaults.md",
            r#"["-c", "tui.auto_recap=true"]"#,
        ),
        ("t-args.md", r#"["-c", "a=b"]"#),
    ] {
        let file = dir.path().join(file).display().to_string();
        let found = problems_with(&roster, &file);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(args) && found[0].contains("move the file to"),
            "{found:?}"
        );
    }
}

#[test]
fn hdf_04_migrated_launch_env_and_args_match_w2() {
    let home = tempfile::tempdir().unwrap();
    let mut env = launch_env(home.path());
    env.bins.codex = home.path().join("no-codex");
    let roster = Roster::builtin().unwrap();
    let claude_env = [
        ("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION", "false"),
        ("DISABLE_AUTOUPDATER", "1"),
    ];
    let codex_worker = [
        "check_for_update_on_startup=false",
        "default_permissions=\"fleet_write\"",
        "features.multi_agent=false",
        "model=\"gpt-6.2-sol\"",
        "model_reasoning_effort=\"medium\"",
        "notify=[]",
        "tui.auto_recap=false",
        "tui.resume_cwd=\"current\"",
    ];
    let codex_orchestrator = [
        "check_for_update_on_startup=false",
        "default_permissions=\"fleet_write\"",
        "features.multi_agent=false",
        "model=\"gpt-6-astra\"",
        "model_reasoning_effort=\"medium\"",
        "tui.auto_recap=false",
        "tui.resume_cwd=\"current\"",
    ];
    let launch = |name: &str| {
        let t = roster.require(name).unwrap();
        let cmd = build(&env, t);
        (child_env(&env, t, &cmd), config_pairs(&argv(&cmd)))
    };
    for name in ["opus", "sonnet", "orchestrator"] {
        let (got, _) = launch(name);
        for (k, v) in claude_env {
            assert_eq!(got.get(k).map(String::as_str), Some(v), "{name}: {k}");
        }
    }
    for (name, want) in [
        ("codex-sol", &codex_worker[..]),
        ("orchestrator-codex", &codex_orchestrator[..]),
    ] {
        let (_, mut pairs) = launch(name);
        pairs.retain(|pair| {
            !pair.starts_with("model_catalog_json=")
                && (name != "orchestrator-codex" || !pair.starts_with("mcp_servers.horch."))
        });
        let want: BTreeSet<String> = want.iter().map(|s| s.to_string()).collect();
        assert_eq!(pairs, want, "{name}");
    }
    let (got, _) = launch("opencode-pickle");
    assert_eq!(got["OPENCODE_DISABLE_EXTERNAL_SKILLS"], "1");
    let config: Value = serde_json::from_str(&got["OPENCODE_CONFIG_CONTENT"]).unwrap();
    assert_eq!(config, json!({"agent": {"title": {"disable": true}}}));
    let (got, _) = launch("prime");
    assert_eq!(got["RLM_MAX_DEPTH"], "1");
}

#[test]
fn hdf_05_every_claude_launch_turns_attribution_off() {
    let home = tempfile::tempdir().unwrap();
    write(
        &home.path().join(".claude/settings.json"),
        r#"{"includeCoAuthoredBy": true, "attribution": {"commit": "operator text"}}"#,
    );
    let bin = home.path().join("bin");
    for tool in ["bwrap", "socat"] {
        let path = bin.join(tool);
        write(&path, "#!/bin/sh\nexit 0\n");
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
    }
    let env = LaunchEnv::from_context(&ctx_with(
        home.path(),
        home.path(),
        &[("PATH", &bin.to_string_lossy())],
    ));
    let roster = Roster::builtin().unwrap();
    let mut bases = BTreeSet::new();
    for name in roster.names() {
        let t = roster.require(name).unwrap();
        if t.agent != HarnessKind::Claude {
            continue;
        }
        let model = t.model.is_none().then_some("opus");
        let cmd =
            launch::command_with_skills_in(&env, t, Session::Unmanaged, "PROMPT", model, None)
                .unwrap();
        let settings = settings_arg(&argv(&cmd));
        assert_eq!(settings["includeCoAuthoredBy"], json!(false), "{}", t.name);
        assert_eq!(
            settings["attribution"],
            json!({"commit": "", "pr": "", "sessionUrl": false}),
            "{}",
            t.name
        );
        bases.insert(t.base.clone().unwrap_or_default());
    }
    for base in ["fleet-orchestrator", "fleet-worker"] {
        assert!(
            bases.contains(base),
            "no Claude teammate with base {base}: {bases:?}"
        );
    }
}
