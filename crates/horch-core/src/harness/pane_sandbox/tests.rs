use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use super::{access_of, record, recorded, Access, PaneSandbox};
use crate::harness::claude::{pane_sandbox, sandbox_tools_path};
use crate::harness::codex::pane_check_args;
use crate::harness::launch::command_in;
use crate::harness::{LaunchEnv, Session};
use crate::roster::Roster;

const PANES: [&str; 3] = ["app-recreator", "app-release-preparer", "skill-importer"];

fn made(sandbox: Value) -> anyhow::Result<PaneSandbox> {
    let home = Some(Path::new("/home/op"));
    PaneSandbox::of(&json!({ "sandbox": sandbox }), Path::new("/work"), home)
}

fn refusal(sandbox: Value) -> String {
    format!("{:#}", made(sandbox).unwrap_err())
}

struct Pane {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    settings: Value,
    sandbox: PaneSandbox,
}

fn launched(name: &str) -> Pane {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap().join("home");
    let at = |path: &str| home.join(path);
    for dir in ["proj", "state/horch-broker", "state/horch", "ledger"] {
        std::fs::create_dir_all(at(dir)).unwrap();
    }
    let env = LaunchEnv {
        path: Some(sandbox_tools_path(&tmp.path().join("tools"), true)),
        home: Some(home.clone()),
        state_root: Some(at("state/horch")),
        ledger_dir: Some(at("ledger")),
        broker_socket: Some(at("state/horch-broker/r1.sock")),
        workdir: Some(at("proj")),
        ..LaunchEnv::for_test()
    };
    let teammate = Roster::builtin().unwrap().get(name).unwrap().clone();
    let cmd = command_in(&env, &teammate, Session::Fresh("id"), "go", None).unwrap();
    let sandbox = pane_sandbox(&env, &teammate, &cmd).unwrap();
    Pane {
        settings: settings_of(&cmd),
        _tmp: tmp,
        home,
        sandbox,
    }
}

fn settings_of(cmd: &Command) -> Value {
    let args: Vec<String> = cmd
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let at = args.iter().position(|arg| arg == "--settings").unwrap();
    serde_json::from_str(&args[at + 1]).unwrap()
}

impl Pane {
    fn check_in(&self, dir: &Path, tmpdir: &Path) -> BTreeMap<PathBuf, Access> {
        let check = self.sandbox.check_rules(dir).unwrap();
        check_rules(&pane_check_args(&self.sandbox, &check, tmpdir))
    }

    fn listed(&self, pointer: &str) -> Vec<PathBuf> {
        let list = self.settings.pointer(pointer).and_then(Value::as_array);
        let home = self.home.to_string_lossy();
        list.into_iter()
            .flatten()
            .map(|path| PathBuf::from(path.as_str().unwrap().replacen('~', &home, 1)))
            .collect()
    }

    fn filesystem(&self, key: &str) -> Vec<PathBuf> {
        self.listed(&format!("/sandbox/filesystem/{key}"))
    }

    fn access(&self, path: &Path) -> Access {
        let nearest = |dirs: &[PathBuf]| {
            let above = dirs.iter().filter(|dir| path.starts_with(dir));
            above.map(|dir| dir.components().count()).max()
        };
        let mut writes = self.filesystem("allowWrite");
        writes.push(self.home.join("proj"));
        let mut reads = self.filesystem("allowRead");
        reads.extend(writes.clone());
        reads.extend(self.listed("/permissions/additionalDirectories"));
        let mut closed = self.filesystem("denyRead");
        closed.push(self.home.clone());
        if nearest(&closed) > nearest(&reads) {
            return Access::Closed;
        }
        let may_write =
            nearest(&writes).is_some() && nearest(&self.filesystem("denyWrite")).is_none();
        match may_write {
            true => Access::Write,
            false => Access::Read,
        }
    }

    fn named_paths(&self) -> BTreeSet<PathBuf> {
        let keys = ["allowRead", "allowWrite", "denyRead", "denyWrite"];
        let mut paths: BTreeSet<PathBuf> =
            keys.iter().flat_map(|key| self.filesystem(key)).collect();
        paths.extend(["other", "ledger", "state", "proj", ".ssh"].map(|dir| self.home.join(dir)));
        paths.extend(["/etc", "/usr", "/private/var", "/tmp"].map(PathBuf::from));
        let below: Vec<PathBuf> = paths.iter().map(|path| path.join("below")).collect();
        paths.extend(below);
        paths
    }
}

fn value_of<'a>(args: &'a [String], key: &str) -> &'a str {
    let found = args.iter().find_map(|arg| arg.strip_prefix(key));
    found.unwrap_or_else(|| panic!("{key}: {args:?}"))
}

fn check_rules(args: &[String]) -> BTreeMap<PathBuf, Access> {
    let table = value_of(args, "permissions.pane-check.filesystem=");
    let entries = table.trim_matches(['{', '}']).split(',');
    entries
        .map(|entry| {
            let (path, access) = entry.split_once("\"=\"").unwrap();
            let access = match access.trim_end_matches('"') {
                "none" => Access::Closed,
                "read" => Access::Read,
                "write" => Access::Write,
                other => panic!("{other}"),
            };
            (PathBuf::from(path.trim_start_matches('"')), access)
        })
        .collect()
}

#[test]
fn the_check_of_each_sandboxed_teammate_opens_no_folder_that_its_pane_closes() {
    for name in PANES {
        let pane = launched(name);
        let (dir, tmpdir) = (pane.home.join("proj"), pane.home.join("check-tmp"));
        let rules = pane.check_in(&dir, &tmpdir);

        let mut paths = pane.named_paths();
        paths.extend(rules.keys().filter(|path| path.is_absolute()).cloned());
        for path in &paths {
            let (check, open) = (access_of(&rules, path), pane.access(path));
            assert!(
                check <= open || path.starts_with(&tmpdir),
                "{name}: {} is {check:?} in the check and {open:?} in the pane",
                path.display()
            );
        }
        assert_eq!(access_of(&rules, &dir.join("src")), Access::Write);
        assert_eq!(access_of(&rules, &dir.join(".git")), Access::Read);
    }
}

#[test]
fn a_check_in_a_worktree_only_reads_the_project() {
    let pane = launched("skill-importer");
    let own = pane.sandbox.writes.iter().find(|dir| {
        let top = dir.parent().and_then(Path::file_name);
        top.is_some_and(|top| top == "horch-worktrees")
    });
    let worktree = own.unwrap().join("T1");

    let rules = pane.check_in(&worktree, &pane.home.join("check-tmp"));

    assert_eq!(access_of(&rules, &worktree.join("src")), Access::Write);
    let project = pane.home.join("proj");
    assert_eq!(access_of(&rules, &project.join("src")), Access::Read);
    assert!(!rules.keys().any(|path| path.starts_with(&worktree)));
}

#[test]
fn a_check_in_the_project_keeps_the_names_that_its_pane_cannot_write() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().canonicalize().unwrap();
    std::fs::write(project.join(".mcp.json"), "{}").unwrap();
    std::os::unix::fs::symlink("/elsewhere", project.join(".vscode")).unwrap();
    let sandbox = PaneSandbox::of(&json!({ "sandbox": {} }), &project, None).unwrap();

    let check = sandbox.check_rules(&project).unwrap();

    for (name, expected) in [
        (".mcp.json", Access::Read),
        (".claude/settings.json", Access::Read),
        (".git/config", Access::Read),
        (".vscode", Access::Closed),
        ("src/main.rs", Access::Write),
    ] {
        assert_eq!(
            access_of(&check.paths, &project.join(name)),
            expected,
            "{name}"
        );
    }
    for name in [".mcp.json", ".vscode", ".vscode/**"] {
        let nested = format!("{}/*/**/{name}", project.display());
        assert!(check.closed_patterns.contains(&nested), "{name}");
    }
}

#[test]
fn a_read_grant_in_a_folder_that_the_pane_writes_makes_no_rule_of_its_own() {
    let sandbox = made(json!({"filesystem": {
        "allowWrite": ["/a"], "allowRead": ["/a/in", "/b"],
    }}))
    .unwrap();

    let rules = sandbox.rules();

    assert!(!rules.contains_key(Path::new("/a/in")));
    assert_eq!(rules[Path::new("/b")], Access::Read);
}

#[test]
fn a_folder_and_a_link_to_it_are_1_read_grant() {
    let tmp = tempfile::tempdir().unwrap();
    let writes = tmp.path().canonicalize().unwrap();
    let (folder, link) = (writes.join("in"), writes.join("link"));
    std::fs::create_dir(&folder).unwrap();
    std::os::unix::fs::symlink(&folder, &link).unwrap();
    let sandbox = made(json!({"filesystem": {
        "allowWrite": [writes], "allowRead": [folder, link],
    }}))
    .unwrap();

    let rules = sandbox.rules();

    assert!(!rules.contains_key(&folder));
    assert_eq!(access_of(&rules, &folder), Access::Write);
}

#[test]
fn a_folder_that_horch_made_is_open_to_its_check_and_no_other_folder_is() {
    let sandbox = made(json!({"filesystem": {
        "allowRead": ["/ledger"], "denyWrite": ["/ledger", "/work/kept"],
    }}))
    .unwrap();
    let copy = Path::new("/ledger/evidence/t/w/copy");

    let check = sandbox.check_rules(copy).unwrap();
    assert_eq!(access_of(&check.paths, &copy.join("src")), Access::Write);
    assert_eq!(access_of(&check.paths, &copy.join(".git")), Access::Read);
    assert_eq!(access_of(&check.paths, Path::new("/work")), Access::Read);

    for closed in ["/ledger", "/work/kept", "/", "/work/../x"] {
        assert!(sandbox.check_rules(Path::new(closed)).is_err(), "{closed}");
    }
}

#[test]
fn the_check_of_each_sandboxed_teammate_reaches_no_host_that_its_pane_closes() {
    for name in PANES {
        let pane = launched(name);
        let network = &pane.settings["sandbox"]["network"];
        let allowed = network["allowedDomains"].as_array().unwrap();
        let check = pane.sandbox.check_rules(Path::new("/work")).unwrap();
        let args = pane_check_args(&pane.sandbox, &check, Path::new("/tmp/t"));

        let domains: Vec<String> = allowed
            .iter()
            .map(|domain| format!("{domain}=\"allow\""))
            .collect();
        let table = value_of(&args, "permissions.pane-check.network.domains=");
        assert_eq!(table, format!("{{{}}}", domains.join(",")), "{name}");
        let binds = value_of(&args, "permissions.pane-check.network.allow_local_binding=");
        assert_eq!(binds, "false", "{name}");
        assert_eq!(value_of(&args, "features.network_proxy.enabled="), "true");
        assert!(!args.iter().any(|arg| arg.contains("unix_sockets")));
    }
}

#[test]
fn the_check_drops_each_variable_that_the_pane_drops() {
    let pane = launched("app-release-preparer");

    let denied = pane.settings["sandbox"]["credentials"]["envVars"].as_array();

    let denied: Vec<&str> = denied
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert!(denied.contains(&"ASC_KEY_ID"));
    assert_eq!(pane.sandbox.removed_env, denied);
}

#[test]
fn a_setting_without_a_form_for_the_check_is_named() {
    for (sandbox, named) in [
        (json!({"enabled": false}), "sandbox.enabled"),
        (json!({"excludedCommands": ["git"]}), "excludedCommands"),
        (json!({"network": {"httpProxyPort": 1}}), "httpProxyPort"),
        (
            json!({"network": {"strictAllowlist": false}}),
            "strictAllowlist",
        ),
        (
            json!({"network": {"allowedDomains": ["*.a.com"]}}),
            "*.a.com",
        ),
        (json!({"filesystem": {"allowOther": []}}), "allowOther"),
        (
            json!({"filesystem": {"denyRead": ["~/**/key"]}}),
            "~/**/key",
        ),
        (json!({"filesystem": {"allowRead": ["part"]}}), "part"),
        (
            json!({"filesystem": {"denyRead": ["/a"], "allowWrite": ["/a/b"]}}),
            "/a/b",
        ),
        (
            json!({"credentials": {"envVars": [{"name": "K", "mode": "ask"}]}}),
            "envVars",
        ),
        (json!({"credentials": {"files": []}}), "files"),
    ] {
        let why = refusal(sandbox.clone());
        assert!(why.contains(named), "{sandbox}: {why}");
    }
}

#[test]
fn a_deny_of_the_operator_is_named_and_another_setting_passes() {
    for settings in [
        json!({"sandbox": {"filesystem": {"denyRead": ["/a"]}}}),
        json!({"permissions": {"deny": ["Read(~/notes/**)"]}}),
        json!({"permissions": {"deny": ["Edit(/a)"]}}),
    ] {
        let why = PaneSandbox::require_no_operator_deny(&settings, "user settings");
        let why = format!("{:#}", why.unwrap_err());
        assert!(why.contains("user settings"), "{why}");
    }
    for settings in [
        json!({}),
        json!({"permissions": {"deny": ["WebFetch"], "allow": ["Read(/a)"]}}),
    ] {
        PaneSandbox::require_no_operator_deny(&settings, "user settings").unwrap();
    }
}

#[test]
fn the_nearest_rule_decides_and_a_closed_folder_stays_closed() {
    let sandbox = made(json!({"filesystem": {
        "allowRead": ["/a/shut/open", "/links/hor[c]h"],
        "allowWrite": ["/a", "/b/in"],
        "denyRead": ["/a/shut"],
        "denyWrite": ["/a/kept", "/a/shut/kept", "/b", "/c"],
    }}))
    .unwrap();
    let rules = sandbox.rules();

    for (path, expected) in [
        ("/a/x", Access::Write),
        ("/a/kept/x", Access::Read),
        ("/a/shut/x", Access::Closed),
        ("/a/shut/kept/x", Access::Closed),
        ("/a/shut/open/x", Access::Read),
        ("/b/in/x", Access::Read),
        ("/c", Access::Closed),
        ("/links/horch", Access::Read),
        ("/work/x", Access::Write),
        ("/else", Access::Closed),
    ] {
        assert_eq!(access_of(&rules, Path::new(path)), expected, "{path}");
    }
}

#[test]
fn a_recorded_sandbox_is_read_back_and_a_refusal_keeps_its_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let socket = tmp.path().join("horch-broker/r1.sock");
    let sandbox = made(json!({"network": {"allowedDomains": ["a.com"]}})).unwrap();

    record(&socket, Ok(sandbox.clone())).unwrap();
    assert_eq!(recorded(&socket).unwrap(), sandbox);

    record(&socket, made(json!({"other": 1}))).unwrap();
    let why = format!("{:#}", recorded(&socket).unwrap_err());
    assert!(why.contains("sandbox.other"), "{why}");
}
