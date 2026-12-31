use std::fmt;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};

use crate::execution::store::{workspace_backend, ExecutionStore};
use crate::runtime::{Backend, RuntimeContext};
use crate::workspace::hc::HcApp;
use crate::workspace::herdr::Herdr;
use crate::workspace::model::{
    Direction, Layout, Move, NewWorkspace, Pane, Resize, Tab, Workspace,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported {
    pub call: &'static str,
    pub backend: Backend,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.call, self.backend) {
            ("pane_send_text", Backend::Hc) => f.write_str("hc cannot type text without Enter"),
            ("release_agent", Backend::Hc) => f.write_str("hc agents report their own status"),
            (call, backend) => write!(f, "{call} is not supported on backend {backend}"),
        }
    }
}

impl std::error::Error for Unsupported {}

#[derive(Debug, Clone)]
pub struct Hosts {
    pub hosts: Vec<PaneHost>,
    pub unreachable: Vec<Backend>,
    pub all_installed_answer: bool,
}

impl Hosts {
    pub fn reachable(ctx: &RuntimeContext) -> Self {
        let mut hosts = Vec::new();
        let mut unreachable = Vec::new();
        for backend in [Backend::Herdr, Backend::Hc] {
            if !is_installed(ctx, backend) {
                continue;
            }
            let host = PaneHost::for_backend(ctx, backend);
            if host.server_reachable() {
                hosts.push(host);
            } else {
                unreachable.push(backend);
            }
        }
        let all_installed_answer = !hosts.is_empty() && unreachable.is_empty();
        Self {
            hosts,
            unreachable,
            all_installed_answer,
        }
    }

    pub fn get(&self, backend: Backend) -> Option<&PaneHost> {
        self.hosts.iter().find(|h| h.backend() == backend)
    }

    pub fn workspace_list_union(&self) -> Option<Vec<Workspace>> {
        let mut any_ok = false;
        let mut out = Vec::new();
        for host in &self.hosts {
            if let Ok(list) = host.workspace_list() {
                any_ok = true;
                out.extend(list);
            }
        }
        any_ok.then_some(out)
    }
}

pub fn is_installed(ctx: &RuntimeContext, backend: Backend) -> bool {
    let bin = match backend {
        Backend::Herdr => &ctx.bins.harness.herdr,
        Backend::Hc => &ctx.bins.harness.hc,
    };
    if bin.components().count() > 1 || bin.is_absolute() {
        return match std::fs::metadata(bin) {
            Ok(m) => m.is_file(),
            Err(e) => e.kind() == std::io::ErrorKind::PermissionDenied,
        };
    }
    let Some(name) = bin.to_str() else {
        return false;
    };
    crate::runtime::process::which(
        ctx.inherited.path.as_deref(),
        ctx.inherited.pathext.as_deref(),
        name,
    )
    .is_some()
}

#[cfg(unix)]
pub fn sandbox_closes_the_socket(ctx: &RuntimeContext) -> bool {
    let socket = match ctx.herdr.backend {
        Backend::Herdr => &ctx.inherited.herdr_socket_path,
        Backend::Hc => &ctx.inherited.hc_terminal_socket,
    };
    socket.as_ref().is_some_and(|socket| {
        std::os::unix::net::UnixStream::connect(socket)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
    })
}

#[cfg(not(unix))]
pub fn sandbox_closes_the_socket(_ctx: &RuntimeContext) -> bool {
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    pub geometry: bool,
}

#[derive(Debug, Clone)]
enum Inner {
    Herdr(Herdr),
    Hc(HcApp),
}

#[derive(Debug, Clone)]
pub struct PaneHost {
    backend: Backend,
    inner: Inner,
}

impl PaneHost {
    pub fn of(ctx: &RuntimeContext) -> Self {
        Self::for_backend(ctx, ctx.herdr.backend)
    }

    pub fn for_backend(ctx: &RuntimeContext, b: Backend) -> Self {
        let inner = match b {
            Backend::Herdr => Inner::Herdr(Herdr::with_bin(&ctx.bins.harness.herdr)),
            Backend::Hc => Inner::Hc(HcApp::from_context(ctx)),
        };
        Self { backend: b, inner }
    }

    pub fn for_workspace(ctx: &RuntimeContext, workspace: &str) -> Self {
        let recorded = ExecutionStore::open_in(ctx)
            .ok()
            .and_then(|s| s.backend_of_workspace(workspace).ok().flatten())
            .or_else(|| workspace_backend(&ctx.paths, workspace));
        Self::for_backend(ctx, recorded.unwrap_or(ctx.herdr.backend))
    }

    #[cfg(test)]
    pub(crate) fn hc_app(hc: HcApp) -> Self {
        Self {
            backend: Backend::Hc,
            inner: Inner::Hc(hc),
        }
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    pub fn caps(&self) -> Caps {
        match &self.inner {
            Inner::Herdr(_) => Caps { geometry: true },
            Inner::Hc(_) => Caps { geometry: false },
        }
    }

    pub(crate) fn app(&self) -> Option<&HcApp> {
        match &self.inner {
            Inner::Herdr(_) => None,
            Inner::Hc(h) => Some(h),
        }
    }

    pub fn with_timeout(mut self, t: Duration) -> Self {
        self.inner = match self.inner {
            Inner::Herdr(h) => Inner::Herdr(h.with_timeout(t)),
            Inner::Hc(h) => Inner::Hc(h.with_timeout(t)),
        };
        self
    }

    pub fn until(mut self, deadline: Option<Instant>) -> Self {
        self.inner = match self.inner {
            Inner::Herdr(h) => Inner::Herdr(h.until(deadline)),
            Inner::Hc(h) => Inner::Hc(h.until(deadline)),
        };
        self
    }

    pub fn server_reachable(&self) -> bool {
        match &self.inner {
            Inner::Herdr(h) => h.server_reachable(),
            Inner::Hc(h) => h.server_reachable(),
        }
    }

    pub fn pane_get(&self, id: &str) -> Result<Pane> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_get(id),
            Inner::Hc(h) => h.pane_get(id),
        }
    }

    pub fn pane_list(&self, workspace_id: &str) -> Result<Vec<Pane>> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_list(workspace_id),
            Inner::Hc(h) => h.pane_list(workspace_id),
        }
    }

    pub fn pane_split(&self, from: &str, direction: Direction) -> Result<String> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_split(from, direction),
            Inner::Hc(h) => h.pane_split(from, direction),
        }
    }

    pub fn pane_run(&self, pane: &str, command: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_run(pane, command),
            Inner::Hc(h) => h.pane_run(pane, command),
        }
    }

    pub fn pane_send_text(&self, pane: &str, text: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_send_text(pane, text),
            Inner::Hc(h) => h.pane_send_text(pane, text),
        }
    }

    pub fn pane_send_keys(&self, pane: &str, keys: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_send_keys(pane, keys),
            Inner::Hc(h) => h.pane_send_keys(pane, keys),
        }
    }

    pub fn pane_close(&self, pane: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_close(pane),
            Inner::Hc(h) => h.pane_close(pane),
        }
    }

    pub fn pane_exists(&self, pane: &str) -> bool {
        match &self.inner {
            Inner::Herdr(h) => h.pane_exists(pane),
            Inner::Hc(h) => h.pane_exists(pane),
        }
    }

    pub fn pane_ended(&self, pane: &str) -> bool {
        match &self.inner {
            Inner::Herdr(h) => h.pane_ended(pane),
            Inner::Hc(h) => h.pane_ended(pane),
        }
    }

    pub fn pane_read(&self, pane: &str, source: &str) -> Result<String> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_read(pane, source),
            Inner::Hc(h) => h.pane_read(pane, source),
        }
    }

    pub fn pane_layout(&self, pane: Option<&str>) -> Result<Layout> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_layout(pane),
            Inner::Hc(h) => h.pane_layout(pane),
        }
    }

    pub fn tab_list(&self, workspace_id: &str) -> Result<Vec<Tab>> {
        match &self.inner {
            Inner::Herdr(h) => h.tab_list(workspace_id),
            Inner::Hc(h) => h.tab_list(workspace_id),
        }
    }

    pub fn tab_new(&self, workspace_id: &str, label: &str, cwd: &str) -> Result<String> {
        match &self.inner {
            Inner::Herdr(h) => h.tab_new(workspace_id, label, cwd),
            Inner::Hc(h) => h.tab_new(workspace_id, label, cwd),
        }
    }

    pub fn workspace_list(&self) -> Result<Vec<Workspace>> {
        match &self.inner {
            Inner::Herdr(h) => h.workspace_list(),
            Inner::Hc(h) => h.workspace_list(),
        }
    }

    pub fn tab_focus(&self, tab_id: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.tab_focus(tab_id),
            Inner::Hc(h) => h.tab_focus(tab_id),
        }
    }

    pub fn pane_focus_walk(&self, tab: &str, target: &str) -> Result<bool> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_focus_walk(tab, target),
            Inner::Hc(h) => h.pane_focus_walk(tab, target),
        }
    }

    pub fn agent_focus(&self, pane: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.agent_focus(pane),
            Inner::Hc(h) => h.agent_focus(pane),
        }
    }

    pub fn focus_pane(&self, workspace_id: &str, pane_id: &str) -> Result<()> {
        if pane_id.trim().is_empty() {
            bail!("pane id must not be empty");
        }
        match &self.inner {
            Inner::Herdr(h) => h.focus_pane(workspace_id, pane_id),
            Inner::Hc(h) => h.focus_pane(workspace_id, pane_id),
        }
    }

    pub(crate) fn pane_move(
        &self,
        pane: &str,
        tab: &str,
        direction: Direction,
        target: Option<&str>,
        ratio: Option<f64>,
    ) -> Result<Move> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_move(pane, tab, direction, target, ratio),
            Inner::Hc(h) => h.pane_move(pane, tab, direction, target, ratio),
        }
    }

    pub(crate) fn pane_move_new_tab(&self, pane: &str, label: &str) -> Result<Move> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_move_new_tab(pane, label),
            Inner::Hc(h) => h.pane_move_new_tab(pane, label),
        }
    }

    pub(crate) fn pane_resize(&self, pane: &str, direction: &str, amount: f64) -> Result<Resize> {
        match &self.inner {
            Inner::Herdr(h) => h.pane_resize(pane, direction, amount),
            Inner::Hc(h) => h.pane_resize(pane, direction, amount),
        }
    }

    pub fn workspace_create(
        &self,
        label: &str,
        cwd: Option<&str>,
        focus: bool,
    ) -> Result<NewWorkspace> {
        match &self.inner {
            Inner::Herdr(h) => h.workspace_create(label, cwd, focus),
            Inner::Hc(h) => h.workspace_create(label, cwd, focus),
        }
    }

    pub fn workspace_close(&self, workspace_id: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.workspace_close(workspace_id),
            Inner::Hc(h) => h.workspace_close(workspace_id),
        }
    }

    pub fn window_open(&self) -> Option<bool> {
        match &self.inner {
            Inner::Herdr(_) => None,
            Inner::Hc(h) => Some(h.window_open()),
        }
    }

    pub fn notification_show(&self, title: &str, body: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.notification_show(title, body),
            Inner::Hc(h) => h.notification_show(title, body),
        }
    }

    pub fn wait_output(&self, pane: &str, needle: &str, timeout_ms: u64) -> Result<bool> {
        match &self.inner {
            Inner::Herdr(h) => h.wait_output(pane, needle, timeout_ms),
            Inner::Hc(h) => h.wait_output(pane, needle, timeout_ms),
        }
    }

    pub fn integration_status(&self) -> Option<String> {
        match &self.inner {
            Inner::Herdr(h) => h.integration_status(),
            Inner::Hc(h) => h.integration_status(),
        }
    }

    pub fn agent_prompt(&self, pane: &str, text: &str) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.agent_prompt(pane, text),
            Inner::Hc(h) => h.agent_prompt(pane, text),
        }
    }

    pub fn release_agent(&self, pane: &str, source: &str, agent: &str, seq: u64) -> Result<()> {
        match &self.inner {
            Inner::Herdr(h) => h.release_agent(pane, source, agent, seq),
            Inner::Hc(h) => h.release_agent(pane, source, agent, seq),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::execution::legacy::{LedgerRecordV1, STATUS_WORKING};
    use crate::runtime::MapEnv;

    fn walk_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_rs_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    #[test]
    fn hcb_04_no_herdr_construction_outside_workspace() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest.parent().unwrap().parent().unwrap();
        let workspace_dir = manifest.join("src").join("workspace");
        let mut files = Vec::new();
        walk_rs_files(&manifest.join("src"), &mut files);
        walk_rs_files(
            &repo_root.join("crates").join("horch").join("src"),
            &mut files,
        );
        files.sort();

        let mut violations = Vec::new();
        for path in files {
            if path.starts_with(&workspace_dir) {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (idx, line) in src.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                if line.contains("Herdr::with_bin") || line.contains("workspace::herdr::Herdr") {
                    let rel = path.strip_prefix(repo_root).unwrap_or(&path);
                    violations.push(format!("{}:{}: {}", rel.display(), idx + 1, line.trim()));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "direct Herdr references outside workspace/:\n{}",
            violations.join("\n")
        );
    }

    #[test]
    fn hcb_04_for_workspace_uses_the_recorded_backend() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(&proj).unwrap();

        let env = MapEnv::new(&proj)
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HORCH_PROJECT_DIR", &proj.to_string_lossy())
            .with("HERDR_PANE_ID", "p_1");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        assert_eq!(ctx.herdr.backend, Backend::Herdr);

        let store = ExecutionStore::open_in(&ctx).unwrap();
        store
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "r-hc".into(),
                    role: "orchestrator".into(),
                    status: STATUS_WORKING.into(),
                    workspace_id: Some("sp-hc".into()),
                    backend: Backend::Hc,
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();
        store
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "r-herdr".into(),
                    role: "orchestrator".into(),
                    status: STATUS_WORKING.into(),
                    workspace_id: Some("ws-herdr".into()),
                    backend: Backend::Herdr,
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();

        assert_eq!(
            PaneHost::for_workspace(&ctx, "sp-hc").backend(),
            Backend::Hc
        );
        assert_eq!(
            PaneHost::for_workspace(&ctx, "ws-herdr").backend(),
            Backend::Herdr
        );

        let detached_env = MapEnv::new("/")
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy());
        let detached_ctx = RuntimeContext::from_env(&detached_env).unwrap();
        assert_eq!(
            PaneHost::for_workspace(&detached_ctx, "sp-hc").backend(),
            Backend::Hc
        );
    }

    #[test]
    fn hcb_04_for_workspace_without_a_record_uses_the_context() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let hc_env = MapEnv::new("/")
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HC_TERMINAL_ID", "t2");
        let hc_ctx = RuntimeContext::from_env(&hc_env).unwrap();
        assert_eq!(
            PaneHost::for_workspace(&hc_ctx, "unrecorded").backend(),
            Backend::Hc
        );

        let herdr_env = MapEnv::new("/")
            .with("HOME", &tmp.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy());
        let herdr_ctx = RuntimeContext::from_env(&herdr_env).unwrap();
        assert_eq!(
            PaneHost::for_workspace(&herdr_ctx, "unrecorded").backend(),
            Backend::Herdr
        );
    }

    #[cfg(unix)]
    #[test]
    fn focus_pane_rejects_empty_pane_id() {
        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("herdr");
        let marker = tmp.path().join("called");
        let body = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then\n  exit 0\nfi\nprintf '%s\\n' \"$*\" >> \"{}\"\nexit 0\n",
            marker.display()
        );
        let warm = crate::test_support::write_warmed(&script, &body, &["warm"]);
        assert!(warm.status.success());
        let env = MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            )
            .with("HORCH_HERDR_BIN", &script.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let host = PaneHost::for_backend(&ctx, Backend::Herdr);
        let err = host.focus_pane("ws-1", "   ").unwrap_err();
        assert!(
            err.to_string().contains("pane id must not be empty"),
            "{err}"
        );
        assert!(!marker.exists(), "the fake binary must not be invoked");
    }

    #[cfg(unix)]
    #[test]
    fn focus_pane_dispatches_hc_to_tab_and_pane_focus() {
        let tmp = tempfile::tempdir().unwrap();
        let hc_script = tmp.path().join("hc");
        let app_script = tmp.path().join("herdr-app");
        let sock = tmp.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();
        let hc_body = r#"#!/bin/sh
if [ "$1" = warm ]; then
  exit 0
fi
printf '{"address":"term-7","state":"live","labels":{"herdr.space":"ws-1","herdr.tab":"tb-7"},"status":null,"status_ms":null}\n'
"#;
        let app_body = r#"#!/bin/sh
if [ "$1" = warm ]; then
  exit 0
fi
d=$(dirname "$0")
printf '%s\n' "$*" >> "$d/app_calls"
printf '{"ok":true}\n'
"#;
        let warm_hc = crate::test_support::write_warmed(&hc_script, hc_body, &["warm"]);
        assert!(warm_hc.status.success());
        let warm_app = crate::test_support::write_warmed(&app_script, app_body, &["warm"]);
        assert!(warm_app.status.success());
        let env = MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            )
            .with("HORCH_HC_BIN", &hc_script.to_string_lossy())
            .with("HORCH_HERDR_APP_BIN", &app_script.to_string_lossy())
            .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let host = PaneHost::for_backend(&ctx, Backend::Hc);
        host.focus_pane("ws-1", "term-7").unwrap();
        let calls = std::fs::read_to_string(tmp.path().join("app_calls")).unwrap();
        assert!(calls.contains(r#"do tab.select {"id":"tb-7"}"#), "{calls}");
        assert!(
            calls.contains(r#"do pane.focus {"terminal":"term-7"}"#),
            "{calls}"
        );
    }
}
