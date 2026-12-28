use std::collections::BTreeMap;
use std::path::Path;

use horch_core::execution::SessionMode;
use horch_core::harness::launch;
use horch_core::harness::{HarnessKind, LaunchEnv, Session};
use horch_core::roster::{HorchAccess, Roster, Teammate};
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::skills::BUNDLED_SKILL_FILES;
use serde_json::{json, Value};

const SKILL_BASE: &str = "~/.local/state/skill-intake";
const APP_BASE: &str = "~/.local/state/app-recreate";
const BASES: [&str; 2] = [SKILL_BASE, APP_BASE];
const BOTH_SKILLS: [&str; 2] = ["app-recreate", "skill-intake"];
const IMPORTER: &str = "skill-importer";
const RECREATOR: &str = "app-recreator";
const OBSERVER: &str = "intake-observer";
const CONTROLLERS: [(&str, &str); 2] = [(IMPORTER, SKILL_BASE), (RECREATOR, APP_BASE)];
const GATE_ROOTS: [&str; 2] = ["authority", "operator"];
const SCRIPTS_READ_DENY: &str =
    "Read(~/.local/state/app-recreate/contaminated/*/runs/*/scripts/**)";
const CLEAN_TELL_DENIES: [&str; 2] = [
    "Bash(horch tell intake-writer*)",
    "Bash(horch tell intake-reviewer*)",
];
const CREDENTIALS: [&str; 4] = ["~/.ssh", "~/.aws", "~/.config", "~/Library/Keychains"];
const COMMON_DENIES: [&str; 4] = ["Agent", "WebFetch", "WebSearch", "NotebookEdit"];
const CLONE_HOSTS: [&str; 3] = [
    "github.com",
    "codeload.github.com",
    "objects.githubusercontent.com",
];
const INTERPRETERS: [&str; 10] = [
    "Bash(python*)",
    "Bash(node*)",
    "Bash(sh *)",
    "Bash(bash *)",
    "Bash(zsh *)",
    "Bash(perl *)",
    "Bash(ruby *)",
    "Bash(./*)",
    "Bash(source *)",
    "Bash(chmod *)",
];

struct Role {
    name: &'static str,
    model: &'static str,
    effort: &'static str,
    tools: &'static [&'static str],
    allow_read: &'static [&'static str],
    allow_write: &'static [&'static str],
    deny_read: &'static [&'static str],
    path_rules: &'static [(&'static str, &'static str)],
    interpreters: bool,
    git: bool,
}

const ALL_TOOLS: &[&str] = &["Read", "Grep", "Glob", "Write", "Edit", "Bash"];
const CLEAN_RULES: &[(&str, &str)] = &[
    ("Read", "contaminated"),
    ("Read", "drafts"),
    ("Edit", "contaminated"),
    ("Edit", "drafts"),
];

const ROLES: [Role; 5] = [
    Role {
        name: "intake-auditor",
        model: "opus",
        effort: "high",
        tools: &["Read", "Grep", "Glob", "Write", "Bash"],
        allow_read: &["contaminated"],
        allow_write: &["contaminated"],
        deny_read: &["drafts", "clean"],
        path_rules: &[("Edit", "drafts"), ("Edit", "clean")],
        interpreters: true,
        git: true,
    },
    Role {
        name: "intake-analyst",
        model: "opus",
        effort: "medium",
        tools: ALL_TOOLS,
        allow_read: &["contaminated", "drafts"],
        allow_write: &["drafts"],
        deny_read: &["clean"],
        path_rules: &[("Edit", "contaminated"), ("Edit", "clean")],
        interpreters: true,
        git: false,
    },
    Role {
        name: "intake-sanitizer",
        model: "opus",
        effort: "medium",
        tools: ALL_TOOLS,
        allow_read: &["drafts"],
        allow_write: &["drafts"],
        deny_read: &["contaminated", "clean"],
        path_rules: &[
            ("Read", "contaminated"),
            ("Edit", "contaminated"),
            ("Edit", "clean"),
        ],
        interpreters: true,
        git: false,
    },
    Role {
        name: "intake-writer",
        model: "opus",
        effort: "medium",
        tools: ALL_TOOLS,
        allow_read: &["clean"],
        allow_write: &["clean"],
        deny_read: &["contaminated", "drafts"],
        path_rules: CLEAN_RULES,
        interpreters: false,
        git: false,
    },
    Role {
        name: "intake-reviewer",
        model: "opus",
        effort: "medium",
        tools: ALL_TOOLS,
        allow_read: &["clean"],
        allow_write: &["clean"],
        deny_read: &["contaminated", "drafts"],
        path_rules: CLEAN_RULES,
        interpreters: false,
        git: false,
    },
];

fn shared_roles() -> impl Iterator<Item = &'static str> {
    ROLES.iter().map(|r| r.name)
}

fn report_roles() -> impl Iterator<Item = &'static str> {
    shared_roles().chain([OBSERVER])
}

fn every_intake_teammate() -> impl Iterator<Item = &'static str> {
    report_roles().chain(CONTROLLERS.map(|(name, _)| name))
}

fn sides(roots: &[&str]) -> Vec<String> {
    BASES
        .iter()
        .flat_map(|base| roots.iter().map(move |r| format!("{base}/{r}")))
        .collect()
}

fn path_rules(rules: &[(&str, &str)]) -> Vec<String> {
    BASES
        .iter()
        .flat_map(|base| {
            rules
                .iter()
                .map(move |(tool, side)| format!("{tool}({base}/{side}/**)"))
        })
        .collect()
}

fn quarantine_read_deny(base: &str) -> String {
    format!("Read({base}/contaminated/*/quarantine/**)")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("not a list: {v}"))
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

fn sandbox(t: &Teammate) -> Value {
    Value::Object(
        t.sandbox
            .clone()
            .unwrap_or_else(|| panic!("{}: no sandbox", t.name)),
    )
}

fn sonnet_tools_without_horch(r: &Roster) -> Vec<String> {
    r.require("sonnet")
        .unwrap()
        .allowed_tools
        .iter()
        .filter(|p| !p.starts_with("Bash(horch "))
        .cloned()
        .collect()
}

fn assert_common(t: &Teammate, base: &str, skills: &[&str]) {
    let who = &t.name;
    assert_eq!(t.agent, HarnessKind::Claude, "{who}");
    assert_eq!(t.base.as_deref(), Some(base), "{who}");
    assert_eq!(t.skills, skills, "{who}");
    assert!(!t.allow_subagents, "{who}");
    assert_eq!(t.mcp_servers, Some(BTreeMap::new()), "{who}");
    for tool in COMMON_DENIES {
        assert!(
            t.disallowed_tools.iter().any(|d| d == tool),
            "{who}: {tool}"
        );
    }
}

fn assert_report_role(r: &Roster, t: &Teammate, model: &str, effort: &str, tools: &[&str]) {
    let who = &t.name;
    assert_common(t, "report-worker", &BOTH_SKILLS);
    assert!(!t.offered, "{who}");
    assert!(t.fallbacks.is_empty(), "{who}");
    assert_eq!(t.horch_access, HorchAccess::Report, "{who}");
    assert_eq!(t.allowed_tools, sonnet_tools_without_horch(r), "{who}");
    assert_eq!(t.model.as_deref(), Some(model), "{who}");
    assert_eq!(t.effort.as_deref(), Some(effort), "{who}");
    assert_eq!(t.tools.as_deref().unwrap(), tools, "{who}");
}

fn denies(rules: Vec<String>, interpreters: bool, git: bool) -> Vec<String> {
    let mut out: Vec<String> = COMMON_DENIES.iter().map(|s| s.to_string()).collect();
    out.extend(rules);
    if interpreters {
        out.extend(INTERPRETERS.iter().map(|s| s.to_string()));
    }
    if git {
        out.push("Bash(git *)".into());
    }
    out
}

fn with_credentials(mut deny_read: Vec<String>) -> Vec<String> {
    deny_read.extend(CREDENTIALS.iter().map(|s| s.to_string()));
    deny_read
}

fn gate_roots() -> Vec<String> {
    GATE_ROOTS
        .iter()
        .map(|root| format!("{APP_BASE}/{root}"))
        .collect()
}

fn gate_root_rules() -> Vec<String> {
    gate_roots()
        .iter()
        .flat_map(|root| ["Read", "Edit"].map(|tool| format!("{tool}({root}/**)")))
        .collect()
}

fn with_gate_roots(mut list: Vec<String>) -> Vec<String> {
    list.extend(gate_roots());
    list
}

fn opens(paths: &[String], root: &str) -> bool {
    paths
        .iter()
        .any(|p| root == p || root.starts_with(&format!("{p}/")))
}

#[test]
fn t26_the_role_teammates_match_the_spec_table() {
    let r = Roster::builtin().unwrap();
    for role in &ROLES {
        let t = r.require(role.name).unwrap();
        let who = role.name;
        assert_report_role(&r, t, role.model, role.effort, role.tools);
        let mut rules = path_rules(role.path_rules);
        rules.extend(gate_root_rules());
        assert_eq!(
            t.disallowed_tools,
            denies(rules, role.interpreters, role.git),
            "{who}"
        );

        let block = sandbox(t);
        assert!(
            block.pointer("/network/allowedDomains").is_none(),
            "{who}: a role has no network"
        );
        let fs = &block["filesystem"];
        assert_eq!(strings(&fs["allowRead"]), sides(role.allow_read), "{who}");
        assert_eq!(strings(&fs["allowWrite"]), sides(role.allow_write), "{who}");
        assert_eq!(
            strings(&fs["denyRead"]),
            with_credentials(with_gate_roots(sides(role.deny_read))),
            "{who}"
        );
    }
}

#[test]
fn every_shared_role_launches_with_its_side_isolated_under_both_bases() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let expand = |p: &str| {
        home.path()
            .join(p.trim_start_matches("~/"))
            .to_string_lossy()
            .into_owned()
    };
    let r = Roster::builtin().unwrap();
    for role in &ROLES {
        let t = r.require(role.name).unwrap();
        let settings = launched_settings(&env, t);
        let fs = &settings["sandbox"]["filesystem"];
        let reads = strings(&fs["allowRead"]);
        let writes = strings(&fs["allowWrite"]);
        let closed = strings(&fs["denyRead"]);
        let dirs = strings(&settings["permissions"]["additionalDirectories"]);
        for base in BASES {
            for side in ["contaminated", "drafts", "clean"] {
                let path = format!("{base}/{side}");
                let who = format!("{}: launched {path}", role.name);
                let read = role.allow_read.contains(&side);
                let write = role.allow_write.contains(&side);
                assert_eq!(opens(&reads, &path), read, "{who} allowRead");
                assert_eq!(opens(&writes, &path), write, "{who} allowWrite");
                assert_eq!(closed.contains(&path), !read, "{who} denyRead");
                assert_eq!(opens(&dirs, &expand(&path)), read, "{who} directories");
            }
        }
    }
}

#[test]
fn the_intake_observer_is_a_hidden_contaminated_role_on_the_app_base_only() {
    let r = Roster::builtin().unwrap();
    let t = r.require(OBSERVER).unwrap();
    assert_report_role(
        &r,
        t,
        "opus",
        "medium",
        &["Read", "Grep", "Glob", "Write", "Bash"],
    );
    assert_eq!(t.system_prompt.as_deref(), Some("sr_eng_system_prompt"));
    let mut rules = vec![
        format!("Read({SKILL_BASE}/**)"),
        format!("Edit({SKILL_BASE}/**)"),
        format!("Edit({APP_BASE}/contaminated/*/quarantine/**)"),
        format!("Edit({APP_BASE}/drafts/**)"),
        format!("Edit({APP_BASE}/clean/**)"),
    ];
    rules.extend(gate_root_rules());
    assert_eq!(t.disallowed_tools, denies(rules, true, true));

    let block = sandbox(t);
    assert!(
        block.pointer("/network/allowedDomains").is_none(),
        "the observer has no network"
    );
    assert!(block.get("excludedCommands").is_none());
    let fs = &block["filesystem"];
    let contaminated = format!("{APP_BASE}/contaminated");
    assert_eq!(
        strings(&fs["allowRead"]),
        std::slice::from_ref(&contaminated)
    );
    assert_eq!(strings(&fs["allowWrite"]), [contaminated]);
    assert_eq!(
        strings(&fs["denyRead"]),
        with_credentials(vec![
            format!("{APP_BASE}/drafts"),
            format!("{APP_BASE}/clean"),
            format!("{APP_BASE}/authority"),
            format!("{APP_BASE}/operator"),
            SKILL_BASE.to_string(),
        ])
    );
}

#[test]
fn no_role_reads_or_writes_the_authority_or_operator_root() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let expand = |p: &str| home.path().join(p.trim_start_matches("~/"));
    let r = Roster::builtin().unwrap();
    for name in report_roles() {
        let t = r.require(name).unwrap();
        let fs = &sandbox(t)["filesystem"];
        let settings = launched_settings(&env, t);
        let launched = &settings["sandbox"]["filesystem"];
        let dirs = strings(&settings["permissions"]["additionalDirectories"]);
        for root in gate_roots() {
            for key in ["allowRead", "allowWrite"] {
                assert!(!opens(&strings(&fs[key]), &root), "{name}: {key} {root}");
                assert!(
                    !opens(&strings(&launched[key]), &root),
                    "{name}: launched {key} {root}"
                );
            }
            let full = expand(&root).to_string_lossy().into_owned();
            assert!(!opens(&dirs, &full), "{name}: {full} in {dirs:?}");
            assert!(strings(&fs["denyRead"]).contains(&root), "{name}: {root}");
            assert!(
                strings(&launched["denyRead"]).contains(&root),
                "{name}: launched denyRead {root}"
            );
        }
        for rule in gate_root_rules() {
            assert!(t.disallowed_tools.contains(&rule), "{name}: {rule}");
        }
    }
}

#[test]
fn the_app_recreator_cannot_write_the_operator_root() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let r = Roster::builtin().unwrap();
    let t = r.require(RECREATOR).unwrap();
    let operator = format!("{APP_BASE}/operator");
    let rule = format!("Edit({operator}/**)");
    assert_eq!(
        strings(&sandbox(t)["filesystem"]["denyWrite"]),
        std::slice::from_ref(&operator)
    );
    let launched = launched_settings(&env, t);
    assert!(
        strings(&launched["sandbox"]["filesystem"]["denyWrite"]).contains(&operator),
        "launched denyWrite"
    );
    let args = launch_args(&env, t);
    let i = args
        .iter()
        .position(|a| a == "--disallowedTools")
        .expect("--disallowedTools");
    assert!(args[i + 1].contains(&rule), "{}", args[i + 1]);
    assert!(
        words(&t.persona).contains(
            "GATE 1: only the operator records the GATE 1 decision. When the packet is ready, \
             `recreate gate1 --decision` refuses in your pane and prints the exact command \
             `recreate gate1 --task <T> --decision <file>`. Send that command to the operator \
             the same way."
        ),
        "the operator runs it"
    );
}

fn assert_controller(r: &Roster, name: &str, base: &str, skills: &[&str]) {
    let t = r.require(name).unwrap();
    assert_common(t, "fleet-worker", skills);
    assert!(t.offered, "{name}");
    assert!(t.offer_when.is_empty(), "{name}: offered everywhere");
    assert!(t.fallbacks.is_empty(), "{name}");
    assert_eq!(t.horch_access, HorchAccess::Full, "{name}");
    assert_eq!(t.model.as_deref(), Some("opus"), "{name}");
    assert_eq!(t.effort.as_deref(), Some("high"), "{name}");
    assert_eq!(
        t.system_prompt.as_deref(),
        Some("sr_eng_system_prompt"),
        "{name}"
    );
    assert_eq!(
        &t.allowed_tools,
        &r.require("sonnet").unwrap().allowed_tools,
        "{name}"
    );
    let block = sandbox(t);
    assert!(block.get("excludedCommands").is_none(), "{name}");
    assert_eq!(
        block["network"]["allowedDomains"],
        json!(CLONE_HOSTS),
        "{name}"
    );
    let fs = &block["filesystem"];
    assert_eq!(strings(&fs["allowRead"]), [base], "{name}");
    assert_eq!(strings(&fs["allowWrite"]), [base], "{name}");
    for target in &t.spawn_only {
        assert!(
            t.persona.contains(target.as_str()),
            "{name}: grant names {target}"
        );
    }
    assert!(t.persona.contains("--exact"), "{name}");
}

#[test]
fn t26_the_skill_importer_is_the_offered_controller() {
    let r = Roster::builtin().unwrap();
    assert_controller(&r, IMPORTER, SKILL_BASE, &["skill-intake"]);
    let t = r.require(IMPORTER).unwrap();
    assert!(t
        .disallowed_tools
        .iter()
        .any(|d| d == &quarantine_read_deny(SKILL_BASE)));
}

#[test]
fn the_app_recreator_is_the_offered_controller_of_the_app_base() {
    let r = Roster::builtin().unwrap();
    assert_controller(&r, RECREATOR, APP_BASE, &BOTH_SKILLS);
    let t = r.require(RECREATOR).unwrap();
    let mut want: Vec<String> = COMMON_DENIES.iter().map(|s| s.to_string()).collect();
    want.push(quarantine_read_deny(APP_BASE));
    want.push(SCRIPTS_READ_DENY.to_string());
    want.push(format!("Edit({APP_BASE}/operator/**)"));
    want.extend(CLEAN_TELL_DENIES.iter().map(|s| s.to_string()));
    assert_eq!(t.disallowed_tools, want);
    let persona = words(&t.persona);
    for rule in [
        "`recreate observe-run --task <T> --plan <plan> --plan-sha256 <digest>`. Do not run that \
         command. Send it to \
         the operator with `horch tell orchestrator` as a BLOCKED line, then end your turn.",
        "prints the exact command `recreate export --task <T> --dest <path>`. Send that command \
         to the operator the same way.",
        "`recreate next` lists each `verify` command for the operator, because the test \
         commands need an OS sandbox that your pane cannot start. Do not run it.",
        "Never decide that a name is public.",
    ] {
        assert!(persona.contains(rule), "the operator runs it: {rule}");
    }
}

#[test]
fn the_app_recreator_sends_a_clean_role_only_its_brief() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let r = Roster::builtin().unwrap();
    let t = r.require(RECREATOR).unwrap();
    let args = launch_args(&env, t);
    let i = args
        .iter()
        .position(|a| a == "--disallowedTools")
        .expect("--disallowedTools");
    for rule in CLEAN_TELL_DENIES.iter().chain([&SCRIPTS_READ_DENY]) {
        assert!(args[i + 1].contains(rule), "{rule}: {}", args[i + 1]);
    }
    let persona = words(&t.persona);
    for rule in [
        "Never open a file under `quarantine/` or a script body under `runs/*/scripts/` with Read, Grep, cat or any other command.",
        "Never send a clean role (`intake-writer`, `intake-reviewer`) free text. Its brief, which passed the leakage scan, is the only text that it gets from you.",
    ] {
        assert!(persona.contains(rule), "{rule}");
    }
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shared_role_persona(role: &str) -> String {
    words(&format!(
        "Your task text names your brief file. Read it first, and do only what it \
         says. The brief selects your role file. A brief with a `Role file:` line \
         is an app recreation: follow that file, `roles/{role}.md` of the \
         `app-recreate` skill. A brief with no `Role file:` line is a skill \
         harvest: follow `roles/{role}.md` of the `skill-intake` skill. \
         == Commands == Your pane blocks a read that it cannot check, and then it \
         waits for a person who is not there. So write every path in full, as \
         literal text, in each command. Do not use cd, a shell variable, xargs or a \
         relative path. Prefer Read, Grep and Glob over Bash. Name no path outside \
         your folders, also not /dev/null. The controller validates your JSON \
         files, so do not check them. Run 1 command in each call. Keep each horch \
         message under 400 characters."
    ))
}

#[test]
fn each_shared_role_follows_the_role_file_that_its_brief_names() {
    let r = Roster::builtin().unwrap();
    let bundled: Vec<&str> = BUNDLED_SKILL_FILES.iter().map(|(p, _)| *p).collect();
    for name in shared_roles() {
        let role = name.strip_prefix("intake-").unwrap();
        for skill in BOTH_SKILLS {
            let file = format!("{skill}/roles/{role}.md");
            assert!(bundled.contains(&file.as_str()), "{name}: {file}");
        }
        let t = r.require(name).unwrap();
        let want = shared_role_persona(role);
        assert_eq!(words(&t.persona), want, "{name}");
        let task = format!("Read and follow /k/units/u/briefs/{role}-1.md exactly.");
        let p =
            crate::common::worker_prompt(&r, t, "w-1", &task, &SessionMode::Fresh(None)).unwrap();
        assert!(words(&p).contains(&want), "{name}");
    }
}

fn bundled_source(path: &str) -> String {
    let (_, bytes) = BUNDLED_SKILL_FILES
        .iter()
        .find(|(p, _)| *p == path)
        .unwrap_or_else(|| panic!("{path} is not bundled"));
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn only_the_app_brief_generator_writes_the_marker_that_selects_the_app_role_file() {
    let marker = "Role file:";
    for name in shared_roles() {
        let role = name.strip_prefix("intake-").unwrap();
        assert!(shared_role_persona(role).contains(&format!("`{marker}` line")));
    }
    let roles = bundled_source("skill-intake/scripts/intakelib/recreate/app_roles.py");
    assert!(roles.contains(&format!("f\"- {marker} {{role_file(c.role)}}\"")));
    assert!(roles.contains("ROLE_FILES = state.SKILLS_ROOT / state.SKILL / \"roles\""));
    let state = bundled_source("skill-intake/scripts/intakelib/recreate/state.py");
    assert!(state.lines().any(|l| l == "SKILL = \"app-recreate\""));
    let harvest: Vec<&str> = BUNDLED_SKILL_FILES
        .iter()
        .filter(|(p, b)| {
            p.starts_with("skill-intake/scripts/")
                && !p.starts_with("skill-intake/scripts/intakelib/recreate/")
                && String::from_utf8_lossy(b).contains(marker)
        })
        .map(|(p, _)| *p)
        .collect();
    assert!(
        harvest.is_empty(),
        "a harvest file writes {marker}: {harvest:?}"
    );
}

#[test]
fn only_the_app_recreator_may_spawn_the_intake_observer() {
    let r = Roster::builtin().unwrap();
    let importer = r.require(IMPORTER).unwrap();
    let recreator = r.require(RECREATOR).unwrap();
    let shared: Vec<String> = shared_roles().map(String::from).collect();
    let with_observer: Vec<String> = ["intake-auditor", OBSERVER]
        .into_iter()
        .chain(shared_roles().skip(1))
        .map(String::from)
        .collect();
    assert_eq!(importer.spawn_only, shared);
    assert_eq!(recreator.spawn_only, with_observer);
    assert!(!importer.may_spawn(OBSERVER));
    assert!(recreator.may_spawn(OBSERVER));
    for name in shared_roles() {
        assert!(importer.may_spawn(name), "{name}");
        assert!(recreator.may_spawn(name), "{name}");
    }
    for outsider in [IMPORTER, RECREATOR, "opus", "intake-", "intake-observer2"] {
        assert!(!importer.may_spawn(outsider), "{outsider}");
        assert!(!recreator.may_spawn(outsider), "{outsider}");
    }
}

fn launch_env(home: &Path) -> LaunchEnv {
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in ["bwrap", "socat"] {
        let path = bin.join(tool);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
    }
    let env = MapEnv::new(home)
        .with("HOME", &home.to_string_lossy())
        .with("PATH", &bin.to_string_lossy())
        .with(
            "HERDR_SOCKET_PATH",
            &home.join("herdr.sock").to_string_lossy(),
        )
        .with(
            "HORCH_CLAUDE_MANAGED_SETTINGS",
            &home.join("no-managed-settings.json").to_string_lossy(),
        );
    LaunchEnv::from_context(&RuntimeContext::from_env(&env).unwrap())
}

fn launch_args(env: &LaunchEnv, t: &Teammate) -> Vec<String> {
    launch::command_with_skills_in(env, t, Session::Unmanaged, "PROMPT", None, None)
        .unwrap()
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn t26_every_intake_teammate_launches_sandboxed() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let r = Roster::builtin().unwrap();
    for name in every_intake_teammate() {
        let t = r.require(name).unwrap();
        let args = launch_args(&env, t);
        let i = args
            .iter()
            .position(|a| a == "--settings")
            .unwrap_or_else(|| panic!("{name}: no --settings"));
        let settings: Value = serde_json::from_str(&args[i + 1]).unwrap();
        let s = &settings["sandbox"];
        assert_eq!(s["enabled"], true, "{name}: no sandbox block at launch");
        assert_eq!(s["allowUnsandboxedCommands"], false, "{name}");
        assert_eq!(s["network"]["strictAllowlist"], true, "{name}");
        let own = sandbox(t);
        for key in ["allowRead", "allowWrite"] {
            let launched = strings(&s["filesystem"][key]);
            for path in strings(&own["filesystem"][key]) {
                assert!(launched.contains(&path), "{name}: {key} {path}");
            }
        }
    }
}

fn launched_settings(env: &LaunchEnv, t: &Teammate) -> Value {
    let args = launch_args(env, t);
    let i = args.iter().position(|a| a == "--settings").unwrap();
    serde_json::from_str(&args[i + 1]).unwrap()
}

fn assert_names_the_broker_folder_only_in_the_key_deny(name: &str, sandbox: &Value, state: &Path) {
    let key = horch_core::harness::codex::page_key_dir(state).unwrap();
    let mut rest = sandbox.clone();
    let denied = rest["filesystem"]["denyRead"].as_array_mut().unwrap();
    let before = denied.len();
    denied.retain(|path| *path != json!(key.to_string_lossy()));
    assert_eq!(before - denied.len(), 1, "{name}: {sandbox}");
    let text = rest.to_string();
    for path in ["herdr.sock", "horch-broker"] {
        assert!(!text.contains(path), "{name}: {path} {text}");
    }
}

#[test]
fn t20_the_roles_launch_with_only_the_report_socket() {
    let home = tempfile::tempdir().unwrap();
    let mut env = launch_env(home.path());
    let state_root = env.state_root.clone().unwrap();
    let ledger_dir = env.ledger_dir.clone().unwrap();
    let broker = home.path().join("horch-broker").join("r1.sock");
    env.broker_socket = Some(broker.clone());
    let socket = state_root.join("report").join("r1.sock");
    env.report_socket = Some(socket.clone());
    let r = Roster::builtin().unwrap();
    for name in report_roles() {
        let t = r.require(name).unwrap();
        assert_eq!(t.horch_access, HorchAccess::Report, "{name}");
        let s = &launched_settings(&env, t)["sandbox"];
        assert_eq!(
            s["network"]["allowUnixSockets"],
            json!([socket.to_string_lossy()]),
            "{name}"
        );
        for key in ["allowRead", "allowWrite"] {
            let launched = strings(&s["filesystem"][key]);
            for path in [&state_root, &ledger_dir] {
                let path = path.to_string_lossy().into_owned();
                assert!(!launched.contains(&path), "{name}: {key} {path}");
            }
        }
        assert_names_the_broker_folder_only_in_the_key_deny(name, s, &state_root);
    }
    for (name, _) in CONTROLLERS {
        let controller = r.require(name).unwrap();
        assert_eq!(controller.horch_access, HorchAccess::Full, "{name}");
        let s = &launched_settings(&env, controller)["sandbox"];
        assert_eq!(
            s["network"]["allowUnixSockets"],
            json!([broker.to_string_lossy()]),
            "{name}"
        );
        let writes = strings(&s["filesystem"]["allowWrite"]);
        for path in [&state_root, &ledger_dir] {
            let path = path.to_string_lossy().into_owned();
            assert!(!writes.contains(&path), "{name}: {path}");
        }
    }
}

const REFUSED: [&str; 21] = [
    "horch note",
    "horch skills",
    "horch ledger claim",
    "horch ledger worktree",
    "horch ledger status",
    "horch ledger show",
    "horch ledger steps",
    "horch ledger finish",
    "horch ledger done",
    "horch worktree",
    "horch spawn",
    "horch assign",
    "horch inbox",
    "horch compact",
    "horch context",
    "horch mode",
    "horch teammates",
    "horch route",
    "horch tell orchestrator",
    "horch done --unlanded",
    "horch fleet",
];

#[test]
fn t22_the_role_briefings_name_no_refused_horch_command() {
    let r = Roster::builtin().unwrap();
    let sessions = [
        ("task", "Read the brief", SessionMode::Fresh(None)),
        ("idle", "", SessionMode::Fresh(None)),
    ];
    for name in report_roles() {
        let t = r.require(name).unwrap();
        for (label, task, session) in &sessions {
            let p = crate::common::worker_prompt(&r, t, "w-1", task, session).unwrap();
            for cmd in REFUSED {
                assert!(!p.contains(cmd), "{name} {label}: names `{cmd}`");
            }
            assert!(
                p.contains("horch ledger progress \"<milestone>\""),
                "{name}"
            );
            assert!(p.contains("horch tell <controller>"), "{name}");
            assert!(p.contains("horch message <file>"), "{name}");
            assert!(p.contains("horch done \"<summary>\""), "{name}");
        }
    }
    let mut t = r.require("intake-writer").unwrap().clone();
    t.base = Some("fleet-worker".into());
    let p =
        crate::common::worker_prompt(&r, &t, "w-1", "Read the brief", &SessionMode::Fresh(None))
            .unwrap();
    assert!(REFUSED.iter().any(|cmd| p.contains(cmd)));
}

#[test]
fn t27_every_intake_teammate_reads_but_does_not_write_its_bundle() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let state_root = env.state_root.clone().unwrap();
    let r = Roster::builtin().unwrap();
    for name in every_intake_teammate() {
        let t = r.require(name).unwrap();
        let bundle = horch_core::skills::Bundle::install(&state_root, t)
            .unwrap()
            .unwrap_or_else(|| panic!("{name}: no skills bundle"));
        assert!(!bundle.plan().activated.is_empty(), "{name}: no skills");
        let cmd = launch::command_with_skills_in(
            &env,
            t,
            Session::Unmanaged,
            "PROMPT",
            None,
            Some(&bundle),
        )
        .unwrap();
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let i = args.iter().position(|a| a == "--settings").unwrap();
        let settings: Value = serde_json::from_str(&args[i + 1]).unwrap();
        let dir = bundle.root().to_string_lossy().into_owned();
        let fs = &settings["sandbox"]["filesystem"];
        assert!(strings(&fs["allowRead"]).contains(&dir), "{name}");
        assert!(!strings(&fs["allowWrite"]).contains(&dir), "{name}");
        let denied = strings(&fs["denyWrite"]);
        assert_eq!(denied.last(), Some(&dir), "{name}");
        let perms = &settings["permissions"];
        assert_eq!(perms["blockReadsOutsideWorkingDirectories"], true, "{name}");
        let dirs = strings(&perms["additionalDirectories"]);
        assert_eq!(dirs.last(), Some(&dir), "{name}");
        let deny = strings(&perms["deny"]);
        for tool in ["Edit", "Write"] {
            assert!(
                deny.contains(&format!("{tool}(/{dir}/**)")),
                "{name}: {deny:?}"
            );
        }
        let root = state_root.to_string_lossy().into_owned();
        let opened = strings(&fs["allowRead"]).contains(&root);
        assert_eq!(opened, t.horch_access == HorchAccess::Full, "{name}");
    }
}

#[test]
fn t28_a_full_sandboxed_teammate_writes_no_skills_bundle() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let state_root = env.state_root.clone().unwrap();
    let root = state_root.to_string_lossy().into_owned();
    let bundles = state_root
        .join("skill-bundles")
        .to_string_lossy()
        .into_owned();
    let r = Roster::builtin().unwrap();
    for name in [IMPORTER, RECREATOR, "app-release-preparer"] {
        let t = r.require(name).unwrap();
        assert!(t.sandbox.is_some(), "{name}");
        assert_eq!(t.horch_access, HorchAccess::Full, "{name}");
        let bundle = horch_core::skills::Bundle::install(&state_root, t).unwrap();
        for own in [None, bundle.as_ref()] {
            let cmd =
                launch::command_with_skills_in(&env, t, Session::Unmanaged, "PROMPT", None, own)
                    .unwrap();
            let args: Vec<String> = cmd
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let i = args.iter().position(|a| a == "--settings").unwrap();
            let settings: Value = serde_json::from_str(&args[i + 1]).unwrap();
            let fs = &settings["sandbox"]["filesystem"];
            assert!(!strings(&fs["allowWrite"]).contains(&root), "{name}");
            assert!(strings(&fs["denyWrite"]).contains(&bundles), "{name}");
            let deny = strings(&settings["permissions"]["deny"]);
            for tool in ["Edit", "Write"] {
                assert!(
                    deny.contains(&format!("{tool}(/{bundles}/**)")),
                    "{name}: {deny:?}"
                );
            }
        }
    }
    for name in report_roles() {
        let text = launched_settings(&env, r.require(name).unwrap()).to_string();
        assert!(!text.contains(&bundles), "{name}: {text}");
    }
}

#[test]
fn t31_an_intake_teammate_works_in_its_own_sandbox_paths() {
    let home = tempfile::tempdir().unwrap();
    let env = launch_env(home.path());
    let expand = |p: &str| match p.strip_prefix("~/") {
        Some(rest) => home.path().join(rest).to_string_lossy().into_owned(),
        None => p.to_string(),
    };
    let r = Roster::builtin().unwrap();
    for name in every_intake_teammate() {
        let t = r.require(name).unwrap();
        let own = sandbox(t);
        let reads: Vec<String> = strings(&own["filesystem"]["allowRead"])
            .iter()
            .map(|p| expand(p))
            .collect();
        let writes: Vec<String> = strings(&own["filesystem"]["allowWrite"])
            .iter()
            .map(|p| expand(p))
            .collect();
        let settings = launched_settings(&env, t);
        let perms = &settings["permissions"];
        let dirs = strings(&perms["additionalDirectories"]);
        for dir in reads.iter().chain(&writes) {
            assert!(dirs.contains(dir), "{name}: {dir} not in {dirs:?}");
        }
        for dir in &dirs {
            assert!(
                reads.contains(dir) || writes.contains(dir),
                "{name}: {dir} is not its own sandbox path"
            );
        }
        let deny = perms.get("deny").map(strings).unwrap_or_default();
        for dir in reads.iter().filter(|d| !writes.contains(d)) {
            assert!(
                deny.contains(&format!("Edit(/{dir}/**)")),
                "{name}: {deny:?}"
            );
        }
    }
    for (name, base) in CONTROLLERS {
        let controller = r.require(name).unwrap();
        let workspace = expand(base);
        let dirs =
            strings(&launched_settings(&env, controller)["permissions"]["additionalDirectories"]);
        assert!(dirs.contains(&workspace), "{name}: {dirs:?}");
        let args = launch_args(&env, controller);
        let i = args
            .iter()
            .position(|a| a == "--disallowedTools")
            .expect("--disallowedTools");
        let quarantine = quarantine_read_deny(base);
        assert!(args[i + 1].contains(&quarantine), "{name}: {}", args[i + 1]);
    }
}
