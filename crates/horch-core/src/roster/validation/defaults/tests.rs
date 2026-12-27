use super::*;

const EXPECTED_ENTRY: &str = "settings is only for harness claude\n\
config is only for harness opencode\n\
agent_settings is only for harness prime\n\
force must give the reason and the decision that allowed it\n\
args: -c needs a <key>=<value> after it\n\
args: 'bare' is neither a -c <key>=<value> pair nor a flag\n\
args: -c needs a <key>=<value> after it\n\
env ANTHROPIC_FOO is forbidden in a fleet launch\n\
env W3_NOT_YIELDED: add it to runtime::context::DEFAULT_ENV_YIELD\n\
model_auto_compact_token_limit sets a compaction window; windows belong in _base/context-windows.md";
const EXPECTED_REPEATED: &str =
    "opus: env W3_A repeats the claude harness default; delete the line\n\
opus: args --f repeats the claude harness default; delete it\n\
opus: args -c k=v repeats the claude harness default; delete the pair\n\
opus: settings a.b repeats the claude harness default; delete it\n\
opus: settings d repeats the claude harness default; delete it";

#[test]
fn w3_rule_families_keep_their_text_and_order() {
    let pin = |name: &str, got: Vec<String>, expected: &str| {
        let expected: Vec<&str> = expected.lines().collect();
        assert_eq!(got, expected, "{name}: {got:#?}");
    };
    let r = Roster::builtin().unwrap();

    let entry = HarnessDefault {
        harness: HarnessKind::Codex,
        base: None,
        env: [
            ("ANTHROPIC_FOO".to_string(), "1".to_string()),
            ("W3_NOT_YIELDED".to_string(), "1".to_string()),
        ]
        .into(),
        args: [
            "-c",
            "nokey",
            "bare",
            "--flag",
            "-c",
            "model_auto_compact_token_limit=5",
            "-c",
        ]
        .map(String::from)
        .to_vec(),
        settings: Some(serde_json::Map::new()),
        config: Some(serde_json::Map::new()),
        agent_settings: Some(serde_json::Map::new()),
        force: Some(" ".into()),
    };
    pin(
        "ENTRY",
        harness_default_entry_problems(&entry),
        EXPECTED_ENTRY,
    );

    let default = HarnessDefault {
        harness: HarnessKind::Claude,
        base: None,
        env: [("W3_A".to_string(), "1".to_string())].into(),
        args: ["-c", "k=v", "--f"].map(String::from).to_vec(),
        settings: serde_json::from_str(r#"{"a":{"b":1},"c":2,"d":{}}"#).ok(),
        config: None,
        agent_settings: None,
        force: None,
    };
    let mut t = r.require("opus").unwrap().clone();
    t.harness_defaults = vec![default];
    t.env.insert("W3_A".into(), "1".into());
    t.env.insert("W3_B".into(), "2".into());
    t.args = ["--f", "-c", "k=v", "-c", "other=1", "-c"]
        .map(String::from)
        .to_vec();
    t.settings = Some(r#"{"a":{"b":1},"c":3,"d":{}}"#.into());
    pin("REPEATED", repeated_defaults(&t), EXPECTED_REPEATED);
}

fn args_of(harness: HarnessKind, args: &[&str]) -> Vec<String> {
    let entry = HarnessDefault {
        harness,
        base: None,
        env: BTreeMap::new(),
        args: args.iter().map(|a| a.to_string()).collect(),
        settings: None,
        config: None,
        agent_settings: None,
        force: None,
    };
    harness_default_entry_problems(&entry)
}

#[test]
fn claude_flag_takes_one_value() {
    assert_eq!(
        args_of(
            HarnessKind::Claude,
            &["--mcp-config", r#"{"mcpServers":{}}"#]
        ),
        Vec::<String>::new()
    );
}

#[test]
fn claude_word_at_the_start_fails() {
    assert_eq!(
        args_of(HarnessKind::Claude, &["bare"]),
        ["args: 'bare' is neither a flag nor the 1 value of the flag before it (claude)"]
    );
}

#[test]
fn claude_second_value_fails() {
    assert_eq!(
        args_of(HarnessKind::Claude, &["--a", "v1", "v2"]),
        ["args: 'v2' is neither a flag nor the 1 value of the flag before it (claude)"]
    );
}

#[test]
fn codex_flag_value_keeps_the_pair_rule() {
    assert_eq!(
        args_of(HarnessKind::Codex, &["--enable", "x"]),
        ["args: 'x' is neither a -c <key>=<value> pair nor a flag"]
    );
}

#[test]
fn a_codex_teammate_cannot_change_the_trust_of_hooks() {
    let check = |args: &[&str]| {
        let mut r = Roster::builtin().unwrap();
        let t = r.teammates.get_mut("codex-sol").unwrap();
        t.args.extend(args.iter().map(|a| a.to_string()));
        r.harness_default_problems()
    };
    for args in [
        &["--dangerously-bypass-hook-trust"][..],
        &["-c", "hooks.state={}"],
        &["-c", "hooks.state.\"/p:stop:0:0\".trusted_hash=\"x\""],
        &["--config", "hooks={state={}}"],
        &["-c", "features.hooks=true"],
        &["-c", "features={hooks=true}"],
        &["--config=\"features\".hooks = false"],
        &["--enable", "hooks"],
        &["--disable=hooks"],
    ] {
        let problems = check(args);
        assert_eq!(problems.len(), 1, "{args:?}: {problems:?}");
        assert!(
            problems[0].starts_with("codex-sol: args ")
                && problems[0].contains("changes the trust of Codex hooks"),
            "{problems:?}"
        );
    }
    for args in [
        &["-c", "features.apps=false"][..],
        &["--enable", "apps"],
        &["-c", "hooks.Stop=[]"],
    ] {
        assert!(check(args).is_empty(), "{args:?}: {:?}", check(args));
    }
}
