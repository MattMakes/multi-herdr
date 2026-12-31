use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result};
use sha2::{Digest as _, Sha256};

use super::capabilities::Capabilities;
use super::launch::model_for;
use super::{CommandSpec, Harness, HarnessKind, LaunchEnv, PrepareRequest, Prepared, Session};
use crate::hooks::adapter::native_commands;
use crate::roster::Teammate;
use crate::runtime::RuntimeContext;
use crate::skills::Bundle;

const COMPACT_EXTENSION: Extension<'static> = Extension {
    name: "horch-compact",
    text: include_str!("../../assets/pi/horch-compact.ts"),
};
const HOOKS_EXTENSION: Extension<'static> = Extension {
    name: "horch-hooks",
    text: include_str!("../../assets/pi/horch-hooks.ts"),
};
const HOOKS_ENV: &str = "HORCH_PI_HOOKS";

struct Extension<'a> {
    name: &'static str,
    text: &'a str,
}

impl Extension<'_> {
    fn install(&self, state_root: &Path) -> Result<PathBuf> {
        let path = self.path(state_root);
        let dir = path.parent().expect("the path has a parent");
        crate::fsx::ensure_private_dir(&state_root.join("pi"))?;
        crate::fsx::ensure_private_dir(dir)?;
        if !self.is_intact(&path) {
            crate::fsx::write_atomic(&path, self.text.as_bytes(), 0o600)
                .with_context(|| format!("write {}", path.display()))?;
        }
        Ok(path)
    }

    fn path(&self, state_root: &Path) -> PathBuf {
        let digest = Sha256::digest(self.text.as_bytes());
        let hex: String = digest[..6].iter().map(|b| format!("{b:02x}")).collect();
        state_root
            .join("pi")
            .join("extensions")
            .join(format!("{}-{hex}.ts", self.name))
    }

    fn is_intact(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && private_mode(&m))
            && std::fs::read(path).is_ok_and(|bytes| bytes == self.text.as_bytes())
    }
}

#[cfg(unix)]
fn private_mode(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o777 == 0o600
}

#[cfg(not(unix))]
fn private_mode(_meta: &std::fs::Metadata) -> bool {
    true
}

pub(crate) struct Pi;

impl Harness for Pi {
    fn kind(&self) -> HarnessKind {
        HarnessKind::Pi
    }

    fn prepare(&self, ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<Prepared> {
        let mut prepared = Prepared::default();
        match COMPACT_EXTENSION.install(&ctx.paths.state_root) {
            Ok(path) => load_extension(&mut prepared, &path),
            Err(e) => eprintln!(
                "horch[{}]: pi compaction extension not installed, pi summarizes with its model: {e:#}",
                req.role
            ),
        }
        if let Some(spec) = req.hook_spec.filter(|_| cfg!(unix)) {
            install_hooks(&mut prepared, ctx, spec).unwrap_or_else(|e| {
                eprintln!(
                    "horch[{}]: NOTE: the native hooks of horch are off in this pane: {e:#}",
                    req.role
                )
            });
        }
        match install_journal_extension(ctx, req) {
            Ok(path) => load_extension(&mut prepared, &path),
            Err(e) => eprintln!(
                "horch[{}]: pi journal extension not installed, the journal reads the task ledger only: {e:#}",
                req.role
            ),
        }
        Ok(prepared)
    }

    fn expose_skills(
        &self,
        teammate: &Teammate,
        skills: &Bundle,
        _home: Option<&Path>,
    ) -> Result<Teammate> {
        Ok(with_skill_flag(teammate, skills))
    }

    fn command(&self, env: &LaunchEnv, spec: &CommandSpec<'_>) -> Result<Command> {
        pi_family_command(
            env.bins.pi.clone(),
            spec.teammate,
            spec.session,
            spec.prompt,
            spec.model_override,
        )
    }
}

fn install_hooks(prepared: &mut Prepared, ctx: &RuntimeContext, spec: &Path) -> Result<()> {
    let commands: BTreeMap<&str, String> = native_commands(&ctx.bins.horch_exe, spec)?
        .into_iter()
        .map(|(event, command)| (event.as_str(), command))
        .collect();
    if commands.is_empty() {
        return Ok(());
    }
    let commands = serde_json::to_string(&commands)?;
    load_extension(prepared, &HOOKS_EXTENSION.install(&ctx.paths.state_root)?);
    prepared.env.push((HOOKS_ENV.to_owned(), commands.into()));
    Ok(())
}

fn install_journal_extension(ctx: &RuntimeContext, req: &PrepareRequest<'_>) -> Result<PathBuf> {
    let state_root = &ctx.paths.state_root;
    let identity = super::claude::hook_identity(req.role, req.shell_env);
    let extra = super::claude::hook_args(&identity, Some(state_root));
    let text = super::hooks::pi_extension(&super::hooks::HookCall {
        horch: &ctx.bins.horch_exe,
        extra: &extra,
    });
    let extension = Extension {
        name: "horch-journal",
        text: &text,
    };
    extension.install(state_root)
}

fn load_extension(prepared: &mut Prepared, path: &Path) {
    prepared.extra_args.extend([
        "--extension".to_owned(),
        path.to_string_lossy().into_owned(),
    ]);
}

pub(super) fn with_skill_flag(teammate: &Teammate, skills: &Bundle) -> Teammate {
    let mut adjusted = teammate.clone();
    adjusted.args.extend([
        "--skill".to_owned(),
        skills.skills_dir().to_string_lossy().into_owned(),
    ]);
    adjusted
}

pub(super) fn pi_family_command(
    bin: std::path::PathBuf,
    teammate: &Teammate,
    session: Session<'_>,
    prompt: &str,
    model_override: Option<&str>,
) -> Result<Command> {
    let mut cmd = Command::new(bin);
    cmd.arg("--model").arg(model_for(teammate, model_override)?);

    if let Some(effort) = &teammate.effort {
        cmd.arg("--thinking").arg(effort);
    }
    let caps = teammate.agent.capabilities();
    push_tool_args(&mut cmd, teammate, caps);
    push_isolation_args(&mut cmd, teammate, caps);
    if teammate.agent == HarnessKind::Pi {
        cmd.arg("--no-approve");
    }
    push_session_args(&mut cmd, session, caps);
    cmd.args(&teammate.args);
    cmd.arg("--").arg(prompt);
    Ok(cmd)
}

fn push_tool_args(cmd: &mut Command, teammate: &Teammate, caps: &Capabilities) {
    if !caps.tool_selection {
        return;
    }
    if let Some(tools) = &teammate.tools {
        if tools.is_empty() {
            cmd.arg("--no-tools");
        } else {
            cmd.arg("--tools").arg(tools.join(","));
        }
    }
    if !teammate.disallowed_tools.is_empty() && caps.tool_denylist {
        cmd.arg("--exclude-tools")
            .arg(teammate.disallowed_tools.join(","));
    }
}

fn push_isolation_args(cmd: &mut Command, teammate: &Teammate, caps: &Capabilities) {
    if teammate.inherit_plugins {
        return;
    }
    if caps.extensions_flag {
        cmd.arg("--no-extensions");
    }
    cmd.arg("--no-skills")
        .arg("--no-prompt-templates")
        .arg("--no-themes");
}

fn push_session_args(cmd: &mut Command, session: Session<'_>, caps: &Capabilities) {
    let (flag, id) = match (session, caps.caller_minted_session) {
        (Session::Fresh(id) | Session::Resume(id), true) => ("--session-id", id),
        (Session::Resume(id), false) => ("--resume", id),
        _ => return,
    };
    cmd.arg(flag).arg(id);
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    use serde_json::{json, Value};

    use super::*;
    use crate::runtime::MapEnv;

    fn prepare_in(tmp: &Path) -> (RuntimeContext, Prepared) {
        prepare_with_hooks(tmp, None)
    }

    fn prepare_with_hooks(tmp: &Path, hook_spec: Option<&Path>) -> (RuntimeContext, Prepared) {
        let home = tmp.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env = MapEnv::new(tmp)
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_STATE_DIR", &tmp.join("state").to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let teammate = Teammate::default();
        let prepared = Pi
            .prepare(
                &ctx,
                &PrepareRequest {
                    role: "pi-1",
                    exec_rules: &[],
                    skills: None,
                    compact_window: None,
                    teammate: &teammate,
                    model: "ollama/qwen3.8",
                    workdir: tmp,
                    shell_env: &[],
                    hook_spec,
                },
            )
            .unwrap();
        (ctx, prepared)
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn x3_each_launch_loads_the_compaction_extension_from_the_state_root() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, prepared) = prepare_in(tmp.path());
        let path = COMPACT_EXTENSION.path(&ctx.paths.state_root);
        assert!(path.starts_with(tmp.path().join("state/pi/extensions")));
        assert_eq!(prepared.extra_args.len(), 4, "{:?}", prepared.extra_args);
        assert_eq!(
            prepared.extra_args[..2],
            [
                "--extension".to_string(),
                path.to_string_lossy().into_owned()
            ]
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            COMPACT_EXTENSION.text
        );
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(mode(&tmp.path().join("state/pi")), 0o700);

        let mut teammate = Teammate {
            agent: HarnessKind::Pi,
            model: Some("ollama/qwen3.8".into()),
            inherit_plugins: false,
            ..Teammate::default()
        };
        teammate.args.extend(prepared.extra_args.iter().cloned());
        let cmd =
            pi_family_command("pi".into(), &teammate, Session::Fresh("s"), "PROMPT", None).unwrap();
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let at = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert!(at("--no-extensions") < at("--extension"));
        assert!(at("--extension") < at("--"));
        assert_eq!(args[at("--extension") + 1], path.to_string_lossy());
    }

    #[test]
    fn each_launch_loads_the_journal_extension_after_the_compaction_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, prepared) = prepare_in(tmp.path());
        let state = tmp.path().join("state");
        let extensions: Vec<&str> = prepared
            .extra_args
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair[0], "--extension");
                pair[1].as_str()
            })
            .collect();
        assert_eq!(extensions.len(), 2, "{:?}", prepared.extra_args);
        assert_eq!(
            Path::new(extensions[0]),
            COMPACT_EXTENSION.path(&ctx.paths.state_root)
        );
        let journal = Path::new(extensions[1]);
        assert_eq!(journal.parent().unwrap(), state.join("pi/extensions"));
        let name = journal.file_name().unwrap().to_string_lossy();
        assert!(
            name.starts_with("horch-journal-") && name.ends_with(".ts"),
            "{name}"
        );
        assert_eq!(mode(journal), 0o600);
        let extra = vec![
            "--role".to_string(),
            "pi-1".to_string(),
            "--state-dir".to_string(),
            state.to_string_lossy().into_owned(),
        ];
        let expected = super::super::hooks::pi_extension(&super::super::hooks::HookCall {
            horch: &ctx.bins.horch_exe,
            extra: &extra,
        });
        assert_eq!(std::fs::read_to_string(journal).unwrap(), expected);

        let (_, again) = prepare_in(tmp.path());
        assert_eq!(again.extra_args, prepared.extra_args);
    }

    fn command_args(teammate: &Teammate) -> Vec<String> {
        pi_family_command("bin".into(), teammate, Session::Fresh("s"), "PROMPT", None)
            .unwrap()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    const PRIME_REFUSED: [&str; 6] = [
        "--no-extensions",
        "-e",
        "--extension",
        "--tools",
        "--no-tools",
        "--exclude-tools",
    ];

    #[test]
    fn arc_10_a_prime_command_has_no_flag_prime_refuses() {
        for tools in [Some(vec![]), Some(vec!["read".to_string()])] {
            let prime = Teammate {
                agent: HarnessKind::Prime,
                model: Some("anthropic/claude-opus-5-5".into()),
                inherit_plugins: false,
                tools: tools.clone(),
                disallowed_tools: vec!["bash".into()],
                ..Teammate::default()
            };
            let args = command_args(&prime);
            for flag in PRIME_REFUSED {
                assert!(!args.iter().any(|a| a == flag), "{flag} in {args:?}");
            }
            for flag in ["--no-skills", "--no-prompt-templates", "--no-themes"] {
                assert!(args.iter().any(|a| a == flag), "{flag} missing: {args:?}");
            }

            let pi = Teammate {
                agent: HarnessKind::Pi,
                ..prime.clone()
            };
            let args = command_args(&pi);
            let tool_flag = if tools.as_ref().is_some_and(Vec::is_empty) {
                "--no-tools"
            } else {
                "--tools"
            };
            for flag in ["--no-extensions", tool_flag, "--exclude-tools"] {
                assert!(args.iter().any(|a| a == flag), "{flag} missing: {args:?}");
            }
        }
    }

    fn full_args(teammate: &Teammate, session: Session<'_>) -> Vec<String> {
        pi_family_command("bin".into(), teammate, session, "PROMPT", None)
            .unwrap()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn pi_with(f: impl FnOnce(&mut Teammate)) -> Teammate {
        let mut t = Teammate {
            agent: HarnessKind::Pi,
            model: Some("ollama/qwen3.8".into()),
            inherit_plugins: true,
            args: vec!["--skill".into(), "/s".into()],
            ..Teammate::default()
        };
        f(&mut t);
        t
    }

    #[test]
    fn pi_flags_per_tool_capability() {
        let session = Session::Unmanaged;
        let none = full_args(&pi_with(|_| {}), session);
        assert_eq!(
            none,
            [
                "--model",
                "ollama/qwen3.8",
                "--no-approve",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );

        let empty = full_args(&pi_with(|t| t.tools = Some(vec![])), session);
        assert_eq!(empty[2], "--no-tools");
        assert!(!empty.iter().any(|a| a == "--tools"), "{empty:?}");

        let some = full_args(
            &pi_with(|t| t.tools = Some(vec!["read".into(), "grep".into()])),
            session,
        );
        assert_eq!(some[2..4], ["--tools", "read,grep"]);

        let deny = full_args(
            &pi_with(|t| t.disallowed_tools = vec!["bash".into(), "edit".into()]),
            session,
        );
        assert_eq!(deny[2..4], ["--exclude-tools", "bash,edit"]);

        let all = full_args(
            &pi_with(|t| {
                t.effort = Some("high".into());
                t.tools = Some(vec!["read".into()]);
                t.disallowed_tools = vec!["bash".into()];
                t.inherit_plugins = false;
            }),
            session,
        );
        assert_eq!(
            all,
            [
                "--model",
                "ollama/qwen3.8",
                "--thinking",
                "high",
                "--tools",
                "read",
                "--exclude-tools",
                "bash",
                "--no-extensions",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--no-approve",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );
    }

    #[test]
    fn prime_flags_skip_tool_and_extension_flags() {
        let prime = Teammate {
            agent: HarnessKind::Prime,
            model: Some("anthropic/claude-opus-5-5".into()),
            inherit_plugins: false,
            tools: Some(vec![]),
            disallowed_tools: vec!["bash".into()],
            ..Teammate::default()
        };
        assert_eq!(
            full_args(&prime, Session::Unmanaged),
            [
                "--model",
                "anthropic/claude-opus-5-5",
                "--no-skills",
                "--no-prompt-templates",
                "--no-themes",
                "--",
                "PROMPT"
            ]
        );
    }

    #[test]
    fn session_flag_follows_who_mints_the_id() {
        let pi = pi_with(|_| {});
        let tail = |t: &Teammate, s| full_args(t, s)[2..].to_vec();
        assert_eq!(
            tail(&pi, Session::Fresh("s1")),
            [
                "--no-approve",
                "--session-id",
                "s1",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );
        assert_eq!(
            tail(&pi, Session::Resume("s1")),
            [
                "--no-approve",
                "--session-id",
                "s1",
                "--skill",
                "/s",
                "--",
                "PROMPT"
            ]
        );
        assert_eq!(
            tail(&pi, Session::Unmanaged),
            ["--no-approve", "--skill", "/s", "--", "PROMPT"]
        );

        let prime = Teammate {
            agent: HarnessKind::Prime,
            model: Some("m".into()),
            inherit_plugins: true,
            ..Teammate::default()
        };
        assert_eq!(tail(&prime, Session::Fresh("s1")), ["--", "PROMPT"]);
        assert_eq!(
            tail(&prime, Session::Resume("s1")),
            ["--resume", "s1", "--", "PROMPT"]
        );
        assert_eq!(tail(&prime, Session::Unmanaged), ["--", "PROMPT"]);
    }

    #[test]
    fn is_intact_rejects_missing_dir_link_and_wrong_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("ext.ts");
        assert!(!COMPACT_EXTENSION.is_intact(&file), "missing file");
        std::fs::create_dir(&file).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&file), "directory");
        std::fs::remove_dir(&file).unwrap();

        std::fs::write(&file, COMPACT_EXTENSION.text).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&file), "wrong mode");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(COMPACT_EXTENSION.is_intact(&file));

        std::fs::write(&file, "other").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&file), "other bytes");

        let link = tmp.path().join("link.ts");
        std::fs::write(&file, COMPACT_EXTENSION.text).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(!COMPACT_EXTENSION.is_intact(&link), "symlink");
    }

    #[test]
    fn x3_an_intact_file_is_left_as_it_is() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, _) = prepare_in(tmp.path());
        let path = COMPACT_EXTENSION.path(&ctx.paths.state_root);
        let before = std::fs::metadata(&path).unwrap().ino();
        prepare_in(tmp.path());
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), before);
    }

    #[test]
    fn x3_a_changed_extension_file_is_written_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (ctx, _) = prepare_in(tmp.path());
        let path = COMPACT_EXTENSION.path(&ctx.paths.state_root);

        std::fs::write(&path, "export default (pi) => { /* changed */ };").unwrap();
        prepare_in(tmp.path());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            COMPACT_EXTENSION.text
        );
        assert_eq!(mode(&path), 0o600);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        prepare_in(tmp.path());
        assert_eq!(mode(&path), 0o600);

        let elsewhere = tmp.path().join("elsewhere.ts");
        std::fs::write(&elsewhere, COMPACT_EXTENSION.text).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        prepare_in(tmp.path());
        assert!(!std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            COMPACT_EXTENSION.text
        );
        assert_eq!(
            std::fs::read_to_string(&elsewhere).unwrap(),
            COMPACT_EXTENSION.text
        );
    }

    #[test]
    fn x3_the_operators_pi_agent_dir_is_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let agent = tmp.path().join("home/.pi/agent");
        std::fs::create_dir_all(agent.join("extensions")).unwrap();
        std::fs::write(agent.join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
        let listing = |dir: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let before = (listing(&agent), listing(&agent.join("extensions")));
        let (_, prepared) = prepare_in(tmp.path());
        assert!(
            prepared.env.is_empty(),
            "no PI_CODING_AGENT_DIR: {:?}",
            prepared.env
        );
        assert_eq!(
            (listing(&agent), listing(&agent.join("extensions"))),
            before
        );
        assert_eq!(
            std::fs::read_to_string(agent.join("settings.json")).unwrap(),
            r#"{"theme":"dark"}"#
        );
        assert!(!tmp
            .path()
            .join("home/.pi/agent/pi-vcc-config.json")
            .exists());
    }

    #[test]
    fn project_hooks_of_a_pi_extension_stay_off_without_inherit_plugins() {
        let off = full_args(&pi_with(|t| t.inherit_plugins = false), Session::Unmanaged);
        assert!(off.iter().any(|a| a == "--no-extensions"), "{off:?}");
    }

    fn hook_spec(dir: &Path, teammate_hooks: Value) -> PathBuf {
        let spec = json!({
            "version": 1, "harness": "pi", "persona": "p", "role": "pi-1",
            "record_id": "r", "worker_id": null, "ledger": "/l", "workdir": dir,
            "run_limit": "unlimited",
            "levels": {"base": {}, "teammate": teammate_hooks},
        });
        let path = dir.join("spec.json");
        std::fs::write(&path, spec.to_string()).unwrap();
        path
    }

    fn hook_commands(prepared: &Prepared) -> Value {
        let [(name, commands)] = prepared.env.as_slice() else {
            panic!("{:?}", prepared.env);
        };
        assert_eq!(name, "HORCH_PI_HOOKS");
        serde_json::from_str(commands.to_str().unwrap()).unwrap()
    }

    #[test]
    fn a_pane_with_native_hooks_loads_the_hook_extension_with_1_command_per_event() {
        let tmp = tempfile::tempdir().unwrap();
        let guard = json!([{"id": "guard", "run": ["/bin/true"]}]);
        let hooks = json!({"pre_tool": guard, "turn_end": [{"use": "turn-gate"}]});
        let spec = hook_spec(tmp.path(), hooks);
        let (ctx, prepared) = prepare_with_hooks(tmp.path(), Some(&spec));
        let path = HOOKS_EXTENSION.path(&ctx.paths.state_root);
        assert_eq!(
            prepared.extra_args[2..4],
            ["--extension".to_string(), path.to_string_lossy().into()]
        );
        let installed = std::fs::read_to_string(&path).unwrap();
        assert_eq!(installed, HOOKS_EXTENSION.text);
        assert_eq!(mode(&path), 0o600);
        let commands = hook_commands(&prepared);
        let events: Vec<&String> = commands.as_object().unwrap().keys().collect();
        assert_eq!(events, ["pre_tool", "turn_end"]);
        for event in events {
            let command = commands[event].as_str().unwrap();
            let run = format!("hook run --spec '{}' --event {event} ", spec.display());
            assert!(command.contains(&run), "{command}");
        }
    }

    #[test]
    fn a_pane_without_a_usable_native_hook_starts_without_the_hook_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let ledger_only = json!({"pre_finish": [{"use": "rust-format"}]});
        let ledger_only = hook_spec(tmp.path(), ledger_only);
        for spec in [ledger_only.as_path(), Path::new("/no/such/spec.json")] {
            let (_, prepared) = prepare_with_hooks(tmp.path(), Some(spec));
            let hooks = |arg: &String| arg.contains("/horch-hooks-");
            assert!(
                !prepared.extra_args.iter().any(hooks),
                "{:?}",
                prepared.extra_args
            );
            assert!(prepared.env.is_empty(), "{:?}", prepared.env);
        }
    }

    const HOOK_DRIVER: &str = r#"
const handlers = {}, told = [];
const pi = { on: (name, fn) => { handlers[name] = fn; }, sendMessage: (m) => told.push(m.content) };
(await import(process.argv[2])).default(pi);
const out = [];
for (const [name, event] of JSON.parse(process.argv[3])) {
  out.push((await handlers[name](event, { cwd: "/work" })) ?? null);
}
console.log(JSON.stringify({ out, told }));
"#;

    fn drive_extension(commands: Value, events: Value) -> Value {
        let tmp = tempfile::tempdir().unwrap();
        let extension = tmp.path().join("horch-hooks.mts");
        std::fs::write(&extension, HOOKS_EXTENSION.text).unwrap();
        let driver = tmp.path().join("driver.mjs");
        std::fs::write(&driver, HOOK_DRIVER).unwrap();
        let ran = Command::new("node")
            .arg("--no-warnings")
            .args([&driver, &extension])
            .arg(events.to_string())
            .env(HOOKS_ENV, commands.to_string())
            .output()
            .expect("this test needs node on PATH");
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{errors}");
        serde_json::from_slice(&ran.stdout).unwrap()
    }

    #[test]
    fn the_extension_refuses_1_stop_for_each_prompt() {
        let refuse = r#"grep -q 'Active":false' && echo '{"continue":true,"entries":["no"]}'"#;
        let stop = json!(["agent_before_settle", {"entries": ["old"], "continue": false}]);
        let events = json!([stop, stop, ["input", {}], stop]);
        let ran = drive_extension(json!({"turn_end": refuse}), events);
        let refused = json!({"continue": true, "entries": ["old", "no"]});
        let passed = json!({"continue": false, "entries": ["old"]});
        assert_eq!(ran["out"], json!([refused, passed, null, refused]));
    }

    #[test]
    fn the_extension_sends_no_file_content_and_an_absolute_path() {
        let echo = r#"printf '{"block":true,"reason":%s}' "$(sed 's/"/\\"/g; s/.*/"&"/')""#;
        let input = json!({"path": "src/a.rs", "content": "SECRET"});
        let events = json!([["tool_call", {"toolName": "write", "input": input}]]);
        let ran = drive_extension(json!({"pre_tool": echo}), events);
        let sent = r#"{"toolName":"write","input":{"path":"/work/src/a.rs"}}"#;
        assert_eq!(ran["out"], json!([{"block": true, "reason": sent}]));
    }

    #[test]
    fn a_runner_that_fails_or_answers_no_json_lets_the_tool_run() {
        let events = json!([["tool_call", {"toolName": "bash", "input": {"command": "ls"}}]]);
        for broken in ["exit 3", "echo no json", "kill -9 $$"] {
            let ran = drive_extension(json!({"pre_tool": broken}), events.clone());
            assert_eq!(ran, json!({"out": [null], "told": []}), "{broken}");
        }
    }

    #[test]
    fn a_hook_that_only_tells_sends_its_text_to_the_model() {
        let tell = r#"echo '{"entries":[{"content":"a note"}]}'"#;
        let event = json!({"toolName": "bash", "input": {"command": "ls"}});
        let events = json!([["tool_call", event], ["tool_result", event]]);
        let commands = json!({"pre_tool": tell, "post_tool": tell});
        let ran = drive_extension(commands, events);
        let expected = json!({"out": [null, null], "told": ["a note", "a note"]});
        assert_eq!(ran, expected);
    }
}
