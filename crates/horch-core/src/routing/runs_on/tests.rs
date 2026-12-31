use super::*;

fn roster() -> Roster {
    Roster::builtin().unwrap()
}

fn computer() -> Computer {
    Computer {
        installed: HarnessKind::ALL.to_vec(),
        listed: Vec::new(),
        unlisted: Vec::new(),
    }
}

fn on(harness: Option<HarnessKind>, model: Option<&str>, effort: Option<&str>) -> RunChoice {
    RunChoice {
        harness,
        model: model.map(String::from),
        effort: effort.map(String::from),
        is_approved: false,
    }
}

fn chosen(name: &str, choice: &RunChoice) -> Result<Chosen, String> {
    let roster = roster();
    choose(&roster, roster.get(name).unwrap(), choice, &computer())
}

fn refusal(name: &str, choice: &RunChoice) -> String {
    chosen(name, choice).unwrap_err()
}

#[test]
fn a_ticket_without_a_choice_starts_the_teammate_as_it_is() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let plain = chosen("rust-developer", &RunChoice::default()).unwrap();
    assert_eq!(&plain.teammate, developer);
    assert_eq!((plain.seat, plain.falls_away), (None, Vec::new()));
}

#[test]
fn a_model_and_an_effort_change_on_the_own_harness_loses_nothing() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let sonnet = chosen("rust-developer", &on(None, Some("sonnet"), Some("high"))).unwrap();
    assert_eq!(sonnet.teammate.model.as_deref(), Some("sonnet"));
    assert_eq!(sonnet.teammate.effort.as_deref(), Some("high"));
    assert_eq!(sonnet.teammate.allowed_tools, developer.allowed_tools);
    assert_eq!((sonnet.seat, sonnet.falls_away), (None, Vec::new()));
}

#[test]
fn another_harness_keeps_the_role_and_the_skills_and_takes_the_permissions_of_its_seat() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let choice = on(Some(HarnessKind::Codex), Some("terra"), Some("high"));
    let codex = chosen("rust-developer", &choice).unwrap();
    let seat = roster.get("codex-sol").unwrap();

    assert_eq!(codex.seat.as_deref(), Some("codex-sol"));
    assert_eq!(codex.teammate.agent, HarnessKind::Codex);
    assert_eq!(codex.teammate.model.as_deref(), Some("terra"));
    assert_eq!(codex.teammate.effort.as_deref(), Some("high"));
    assert_eq!(codex.teammate.args, seat.args);
    for (kept, original) in [
        (&codex.teammate.name, &developer.name),
        (&codex.teammate.persona, &developer.persona),
    ] {
        assert_eq!(kept, original);
    }
    assert_eq!(codex.teammate.skills, developer.skills);
    assert_eq!(codex.teammate.available_skills, developer.available_skills);
    assert_eq!(codex.teammate.skill_links, developer.skill_links);
}

#[test]
fn a_choice_is_exact_so_the_fallbacks_of_the_teammate_file_do_not_replace_it() {
    let sonnet = chosen("rust-developer", &on(None, Some("sonnet"), None)).unwrap();
    assert!(sonnet.teammate.fallbacks.is_empty());
}

#[test]
fn another_harness_says_which_parts_of_the_teammate_fall_away() {
    let mut roster = roster();
    let mut developer = roster.get("rust-developer").unwrap().clone();
    developer.mcp_servers = Some([("godot".to_string(), serde_json::json!({}))].into());
    developer.env.insert("BLENDER_PATH".into(), "/x".into());
    roster.insert_for_test(developer.clone());
    let codex = on(Some(HarnessKind::Codex), Some("sol"), None);

    let falls_away = choose(&roster, &developer, &codex, &computer())
        .unwrap()
        .falls_away;
    assert_eq!(
        falls_away,
        [
            "the MCP server godot",
            "the block on Agent",
            "its list of tools that need no question",
            "the environment variable BLENDER_PATH",
            "the system prompt sr_eng_system_prompt",
        ]
    );
}

#[test]
fn hooks_and_skill_files_fall_away_on_a_harness_that_has_none() {
    let mut roster = roster();
    let mut developer = roster.get("rust-developer").unwrap().clone();
    developer.hooks = roster.get("sonnet").unwrap().hooks.clone();
    roster.insert_for_test(developer.clone());
    let options = options(&roster, &developer, &computer());
    let lost_on = |harness| {
        let option = options.iter().find(|o| o.harness == harness).unwrap();
        option.falls_away.join("; ")
    };
    let has_hooks = !roster.merged_hooks(&developer).is_empty();
    assert!(has_hooks);
    assert!(lost_on(HarnessKind::Prime).contains("the hooks of this teammate"));
    assert!(!lost_on(HarnessKind::Codex).contains("hooks"));
    assert!(lost_on(HarnessKind::Antigravity).contains("the skill files of this teammate"));
    assert!(!lost_on(HarnessKind::Codex).contains("skill files"));
}

#[test]
fn an_unknown_or_a_missing_model_is_refused_with_the_models_to_choose_from() {
    let unknown = refusal("rust-developer", &on(None, Some("opus-9"), None));
    assert!(
        unknown.starts_with("claude has no model 'opus-9' that horch knows; choose 1 of: "),
        "{unknown}"
    );
    assert!(unknown.contains("sonnet"), "{unknown}");

    let missing = refusal("rust-developer", &on(Some(HarnessKind::Codex), None, None));
    assert!(
        missing.starts_with(
            "rust-developer runs on claude, so the harness codex needs a model; choose 1 of: "
        ),
        "{missing}"
    );
    assert!(missing.contains("terra"), "{missing}");
}

#[test]
fn an_effort_that_the_model_lacks_is_refused_with_the_efforts_to_choose_from() {
    let wrong = refusal("rust-developer", &on(None, None, Some("ultra")));
    assert!(
        wrong.ends_with("choose 1 of: low, medium, high, xhigh, max"),
        "{wrong}"
    );
    let haiku = on(None, Some("claude-haiku-4-5"), Some("low"));
    let none = refusal("rust-developer", &haiku);
    assert!(none.ends_with("; remove the effort"), "{none}");
}

#[test]
fn the_default_effort_stays_only_when_the_chosen_model_takes_it() {
    let haiku = chosen("rust-developer", &on(None, Some("claude-haiku-4-5"), None)).unwrap();
    assert_eq!(haiku.teammate.effort, None);
    let sonnet = chosen("rust-developer", &on(None, Some("sonnet"), None)).unwrap();
    assert_eq!(sonnet.teammate.effort.as_deref(), Some("medium"));
}

#[test]
fn a_harness_that_this_computer_lacks_is_refused_and_named_in_the_options() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let claude_only = Computer {
        installed: vec![HarnessKind::Claude],
        listed: Vec::new(),
        unlisted: Vec::new(),
    };
    let codex = on(Some(HarnessKind::Codex), Some("sol"), None);
    let why = choose(&roster, developer, &codex, &claude_only).unwrap_err();
    assert_eq!(
        why,
        "codex is not on this computer; install it, or choose another harness"
    );
    let options = options(&roster, developer, &claude_only);
    let problem_of = |harness| {
        let option = options.iter().find(|o| o.harness == harness).unwrap();
        option.problem.clone()
    };
    assert_eq!(problem_of(HarnessKind::Codex), Some(why));
    assert_eq!(problem_of(HarnessKind::Claude), None);
}

#[test]
fn a_teammate_with_a_safety_limit_stays_on_its_harness() {
    let codex = on(Some(HarnessKind::Codex), Some("sol"), None);
    let why = refusal("intake-writer", &codex);
    assert!(
        why.starts_with("intake-writer has the safety limit sandbox, which only claude keeps"),
        "{why}"
    );
    assert!(chosen("intake-writer", &on(None, Some("sonnet"), None)).is_ok());
}

#[test]
fn a_reserved_or_a_paid_model_needs_the_approval_of_the_operator() {
    for (harness, model, why) in [
        (
            HarnessKind::Claude,
            "fable",
            "fable is of the reserved tier fable",
        ),
        (
            HarnessKind::Codex,
            "gpt-6-astra",
            "gpt-6-astra is of the reserved tier astra",
        ),
        (
            HarnessKind::OpenCode,
            "opencode/big-pickle",
            "opencode/big-pickle on opencode trains on its input",
        ),
    ] {
        let mut choice = on(Some(harness), Some(model), None);
        let refused = refusal("rust-developer", &choice);
        assert!(refused.starts_with(why), "{refused}");
        choice.is_approved = true;
        let approved = chosen("rust-developer", &choice).unwrap();
        assert_eq!(approved.teammate.model.as_deref(), Some(model));
    }
}

#[test]
fn a_model_of_an_unknown_provider_says_that_it_can_cost_money() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let paid = Computer {
        listed: vec![(HarnessKind::Pi, "openrouter/big".into())],
        ..computer()
    };
    let choice = on(Some(HarnessKind::Pi), Some("openrouter/big"), None);
    let why = choose(&roster, developer, &choice, &paid).unwrap_err();
    assert!(
        why.starts_with("openrouter/big on pi can cost money outside your subscription"),
        "{why}"
    );
}

#[test]
fn the_reserved_model_of_the_teammate_itself_needs_no_new_approval() {
    let choice = on(None, Some("fable"), Some("medium"));
    let juicer = chosen("game-design-juicer", &choice).unwrap();
    assert_eq!(juicer.teammate.effort.as_deref(), Some("medium"));
}

#[test]
fn the_models_come_from_the_teammates_the_price_table_and_the_list_of_the_harness() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let computer = Computer {
        listed: vec![(HarnessKind::Codex, "gpt-7-sol".into())],
        ..computer()
    };
    let options = options(&roster, developer, &computer);
    let codex = options
        .iter()
        .find(|o| o.harness == HarnessKind::Codex)
        .unwrap();
    for model in ["terra", "gpt-6-luna", "gpt-7-sol"] {
        assert!(codex.models.iter().any(|m| m.model == model), "{model}");
    }
    assert!(!codex.models.iter().any(|m| m.model.contains("claude")));
}

#[test]
fn a_model_of_a_harness_that_did_not_list_its_models_asks_for_a_new_try() {
    let roster = roster();
    let developer = roster.get("rust-developer").unwrap();
    let silent = Computer {
        unlisted: vec![(HarnessKind::Codex, "it timed out after 5s".into())],
        ..computer()
    };
    let on_model = |model| on(Some(HarnessKind::Codex), Some(model), None);
    let why = choose(&roster, developer, &on_model("gpt-7-sol"), &silent).unwrap_err();
    assert!(
        why.starts_with(
            "codex did not list its models (it timed out after 5s), so horch cannot tell \
             whether it has 'gpt-7-sol'; try again, or choose 1 of: "
        ),
        "{why}"
    );
    assert!(choose(&roster, developer, &on_model("sol"), &silent).is_ok());
}

#[cfg(unix)]
#[test]
fn antigravity_with_no_quota_reading_says_that_its_list_was_not_read() {
    let tmp = tempfile::tempdir().unwrap();
    let agy = tmp.path().join("agy");
    crate::test_support::write_warmed(&agy, "#!/bin/sh\nexit 0\n", &[]);
    let at = |name: &str| tmp.path().join(name).to_string_lossy().into_owned();
    let env = crate::runtime::MapEnv::new(tmp.path())
        .with("HOME", &at("home"))
        .with("HORCH_CODEX_BIN", &at("no-codex"))
        .with("HORCH_ANTIGRAVITY_BIN", &at("agy"));
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let unread = Computer::read(&ctx, None).unlisted;
    assert!(
        unread
            .iter()
            .any(|(harness, why)| *harness == HarnessKind::Antigravity
                && why.contains("horch quota --refresh")),
        "{unread:?}"
    );
}

#[cfg(unix)]
#[test]
fn rule_5_pi_local_and_remote_models_are_measured_from_base_url_and_cost() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let agent = home.join(".pi/agent");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(
        agent.join("models.json"),
        serde_json::json!({
            "providers": {
                "localbox": {
                    "baseUrl": "http://127.0.0.1:11434/v1",
                    "api": "openai-completions",
                    "apiKey": "dummy",
                    "models": [{"id": "m-local"}]
                },
                "cloudpaid": {
                    "baseUrl": "https://api.example.invalid/v1",
                    "api": "openai-completions",
                    "apiKey": "$KEY",
                    "models": [
                        {"id": "m-paid", "cost": {"input": 3.0, "output": 15.0, "cacheRead": 0.0, "cacheWrite": 0.0}},
                        {"id": "m-free", "cost": {"input": 0.0, "output": 0.0, "cacheRead": 0.0, "cacheWrite": 0.0}},
                        {"id": "m-unknown"}
                    ]
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    let pi_bin = tmp.path().join("fake-pi");
    crate::test_support::write_warmed(
        &pi_bin,
        "#!/bin/sh\nif [ \"$1\" = \"--list-models\" ]; then\nprintf 'provider model context max-out thinking images\\nlocalbox m-local 64K 8K no no\\ncloudpaid m-paid 128K 16K no no\\ncloudpaid m-free 128K 16K no no\\ncloudpaid m-unknown 128K 16K no no\\n'\nfi\n",
        &[],
    );
    let at = |name: &str| tmp.path().join(name).to_string_lossy().into_owned();
    let env = crate::runtime::MapEnv::new(tmp.path())
        .with("HOME", &home.to_string_lossy())
        .with("HORCH_PI_BIN", &pi_bin.to_string_lossy())
        .with("HORCH_CODEX_BIN", &at("no-codex"))
        .with("HORCH_ANTIGRAVITY_BIN", &at("no-agy"));
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let comp = Computer::read(&ctx, None);
    let roster = Roster::load_layered(Some(&home), None, None).unwrap();
    let pi = roster.get("pi").unwrap();
    let opts = options(&roster, pi, &comp);
    let pi_opt = opts.iter().find(|o| o.harness == HarnessKind::Pi).unwrap();

    let find = |id: &str| pi_opt.models.iter().find(|m| m.model == id).unwrap();
    let local = find("localbox/m-local");
    let paid = find("cloudpaid/m-paid");
    let free = find("cloudpaid/m-free");
    let unknown = find("cloudpaid/m-unknown");

    assert_eq!(local.needs_approval, None);
    assert_eq!(free.needs_approval, None);
    assert!(
        paid.needs_approval
            .as_deref()
            .is_some_and(|w| w.contains("can cost money outside your subscription")),
        "{:?}",
        paid.needs_approval
    );
    assert!(
        unknown
            .needs_approval
            .as_deref()
            .is_some_and(|w| w.contains("can cost money outside your subscription")),
        "{:?}",
        unknown.needs_approval
    );
    let local_json = serde_json::to_value(local).unwrap();
    let paid_json = serde_json::to_value(paid).unwrap();
    assert_eq!(local_json["locality"], "local");
    assert_eq!(paid_json["locality"], "remote");
}
