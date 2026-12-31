use std::path::{Path, PathBuf};
use std::time::Duration;

use horch_core::execution::legacy::Record;
use horch_core::execution::ExecutionStatus;
use horch_core::harness::launch::FORBIDDEN_ENV;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::runtime::{RuntimeContext, WorkerEnv};
use horch_core::workspace::PaneHost;

fn herdr_config_path(ctx: &RuntimeContext) -> PathBuf {
    if let Some(path) = &ctx.inherited.herdr_config_path {
        return path.clone();
    }
    if cfg!(windows) {
        if let Some(app) = &ctx.inherited.app_data {
            return app.join("herdr").join("config.toml");
        }
    }
    ctx.paths
        .home
        .join(".config")
        .join("herdr")
        .join("config.toml")
}

fn resumes_on_restore(config: &str) -> bool {
    let mut table = String::new();
    let mut on = true;
    for raw in config.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            table = name.trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let ours = (table == "session" && key == "resume_agents_on_restore")
            || (table.is_empty() && key == "session.resume_agents_on_restore");
        if ours {
            on = value.trim() != "false";
        }
    }
    on
}

fn resume_warning(path: &Path, config: Option<&str>) -> Option<String> {
    if config.is_some_and(|c| !resumes_on_restore(c)) {
        return None;
    }
    Some(format!(
        "warning: herdr resumes agent panes by itself after a herdr server restart: [session] resume_agents_on_restore is not false in {}. \
         A resumed fleet agent runs without its horch worker supervisor, so it loses its role, its reports and its relay. \
         It also starts from the herdr server's environment, which horch does not scrub, so it can bill {} instead of the claude.ai login. \
         Update herdr with `herdr update --handoff`, and do not restart the herdr server while a fleet runs. \
         To turn the restore off, set resume_agents_on_restore = false under [session] in that file.",
        path.display(),
        FORBIDDEN_ENV.join(", ")
    ))
}

pub fn warn_if_resume_on(ctx: &RuntimeContext) {
    let path = herdr_config_path(ctx);
    let config = std::fs::read_to_string(&path).ok();
    if let Some(w) = resume_warning(&path, config.as_deref()) {
        eprintln!("{w}");
    }
}

pub fn resume_warning_item(ctx: &RuntimeContext) -> Option<(String, String)> {
    let path = herdr_config_path(ctx);
    let config = std::fs::read_to_string(&path).ok();
    if config
        .as_deref()
        .is_some_and(|text| !resumes_on_restore(text))
    {
        return None;
    }
    Some((
        "Herdr resumes agent panes after a server restart. A restored fleet agent loses its horch supervisor, reports and relay.".into(),
        format!(
            "Set resume_agents_on_restore = false under [session] in {}. Update Herdr with herdr update --handoff.",
            path.display()
        ),
    ))
}

pub fn adopt_restored_identity(ctx: &mut RuntimeContext) {
    if ctx.worker.as_ref().is_some_and(|w| w.role.is_some()) {
        return;
    }
    let Some(pane_env) = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string()) else {
        return;
    };
    if let Some(ws) = ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string()) {
        if worker_of_pane(ctx, &ws, &pane_env).is_none() {
            return;
        }
    }
    let herdr = PaneHost::of(ctx).with_timeout(Duration::from_secs(2));
    let Ok(pane) = herdr.pane_get(&pane_env) else {
        return;
    };
    if pane.agent.is_none() {
        return;
    }
    let Some(ws) = pane
        .workspace_id
        .clone()
        .or_else(|| ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string()))
    else {
        return;
    };
    let Some(record) = worker_of_pane(ctx, &ws, &pane.pane_id) else {
        return;
    };
    let role = &record.role;
    eprintln!(
        "horch: warning: pane {} runs {role} outside its horch worker supervisor: herdr resumed it after a server restart. \
         This command uses the recorded identity of {role}. Close the pane, and spawn the worker again with \
         horch spawn --resume {}.",
        pane.pane_id, record.record_id
    );
    ctx.worker = Some(WorkerEnv {
        worker_id: worker_id_of(ctx, &record.record_id),
        role: Some(record.role),
        teammate: Some(record.tier),
        agent: Some(record.agent),
        model: Some(record.model),
        record_id: Some(record.record_id),
        ..Default::default()
    });
    if let Ok(id) = horch_core::ids::WorkspaceId::new(&ws) {
        ctx.herdr.workspace = Some(id);
    }
}

fn worker_of_pane(ctx: &RuntimeContext, workspace: &str, pane: &str) -> Option<Record> {
    let records = Mailbox::in_context(ctx, workspace).records().ok()?;
    records
        .into_iter()
        .rfind(|r| r.pane_id.as_deref() == Some(pane))
        .filter(|r| !r.is_orchestrator() && r.execution_status() != ExecutionStatus::Done)
}

fn worker_id_of(ctx: &RuntimeContext, record_id: &str) -> Option<String> {
    let store = horch_core::taskledger::open_existing_read_only(ctx).ok()??;
    store
        .conn()
        .query_row(
            "SELECT worker_id FROM workers WHERE legacy_record_id = ?1
             ORDER BY rowid DESC LIMIT 1",
            [record_id],
            |row| row.get(0),
        )
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_restore_is_on_unless_the_session_table_turns_it_off() {
        assert!(resumes_on_restore(""));
        assert!(resumes_on_restore(
            "[session]\nresume_agents_on_restore = true\n"
        ));
        assert!(!resumes_on_restore(
            "[session]\nresume_agents_on_restore = false\n"
        ));
        assert!(!resumes_on_restore(
            "[ui]\ntheme = \"x\"\n[session]\n  resume_agents_on_restore=false  # fleet\n"
        ));
        assert!(!resumes_on_restore(
            "session.resume_agents_on_restore = false\n"
        ));
        assert!(resumes_on_restore(
            "[other]\nresume_agents_on_restore = false\n"
        ));
        assert!(resumes_on_restore(
            "[session]\n# resume_agents_on_restore = false\n"
        ));
        assert!(resumes_on_restore(
            "[session]\nresume_agents_on_restore = false\nresume_agents_on_restore = true\n"
        ));
    }

    #[test]
    fn the_warning_names_the_setting_the_key_risk_and_the_safe_update() {
        let path = Path::new("/h/.config/herdr/config.toml");
        let w = resume_warning(path, None).expect("a missing config is herdr's default: on");
        assert!(
            w.contains("resume_agents_on_restore is not false in /h/.config/herdr/config.toml"),
            "{w}"
        );
        assert!(w.contains("without its horch worker supervisor"), "{w}");
        assert!(
            w.contains(&format!("it can bill {}", FORBIDDEN_ENV[0])),
            "{w}"
        );
        assert!(w.contains("`herdr update --handoff`"), "{w}");
        assert_eq!(
            resume_warning(path, Some("[session]\nresume_agents_on_restore = false\n")),
            None
        );
    }
}
