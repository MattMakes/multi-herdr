use super::{Reply, ServerInfo};

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

const INDEX: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/index.html"));

macro_rules! asset {
    ($path:literal, $kind:expr) => {
        (
            $path,
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/", $path)).as_slice(),
            $kind,
        )
    };
}

const ASSETS: &[(&str, &[u8], &str)] = &[
    asset!("styles.css", CSS),
    asset!("app.js", JS),
    asset!("api.js", JS),
    asset!("state.js", JS),
    asset!("dialogs.js", JS),
    asset!("live.js", JS),
    asset!("charts.js", JS),
    asset!("tables.js", JS),
    asset!("format.js", JS),
    asset!("views/overview.js", JS),
    asset!("views/journal.js", JS),
    asset!("views/pools.js", JS),
    asset!("views/teammates.js", JS),
    asset!("views/sessions.js", JS),
    asset!("views/explore.js", JS),
    asset!("views/system.js", JS),
    asset!("views/skill-graph.js", JS),
    asset!("views/agents.js", JS),
    asset!("runs.css", CSS),
    asset!("views/runs.js", JS),
    asset!("views/runs/format.js", JS),
    asset!("views/runs/checkin.js", JS),
    asset!("views/runs/triage.js", JS),
    asset!("views/runs/plan.js", JS),
    asset!("views/runs/strip.js", JS),
    asset!("views/runs/lanes.js", JS),
    asset!("views/runs/treemap.js", JS),
    asset!("views/runs/dives.js", JS),
    asset!("views/runs/file-viewer.js", JS),
    asset!("views/runs/team-phases.js", JS),
    asset!("views/runs/workflow-graph.js", JS),
    asset!("canvas.css", CSS),
    asset!("workflows.css", CSS),
    asset!("canvas/canvas.js", JS),
    asset!("canvas/gestures.js", JS),
    asset!("canvas/layout.js", JS),
    asset!("canvas/markup.js", JS),
    asset!("canvas/spread.js", JS),
    asset!("canvas/viewport.js", JS),
    asset!("workflow-uses.js", JS),
    asset!("views/workflows.js", JS),
    asset!("views/workflows/cards.js", JS),
    asset!("views/workflows/editor.js", JS),
    asset!("views/workflows/graph.js", JS),
    asset!("views/workflows/history.js", JS),
    asset!("views/workflows/kinds.js", JS),
    asset!("views/workflows/links.js", JS),
    asset!("views/workflows/make-team.js", JS),
    asset!("views/workflows/panel-parts.js", JS),
    asset!("views/workflows/panels.js", JS),
    asset!("views/workflows/parts.js", JS),
    asset!("views/workflows/picker.js", JS),
    asset!("views/workflows/runs-on.js", JS),
    asset!("views/workflows/runs-panel.js", JS),
    asset!("views/workflows/share-panels.js", JS),
    asset!("views/workflows/share.js", JS),
    asset!("views/workflows/store.js", JS),
    asset!("views/workflows/team-cards.js", JS),
    asset!("views/workflows/team-panels.js", JS),
    asset!("views/workflows/team.js", JS),
    asset!("views/workflows/workers.js", JS),
    asset!("drawers/session.js", JS),
    asset!("drawers/teammate.js", JS),
];

pub fn find(path: &str) -> Option<(&'static [u8], &'static str)> {
    if path.contains("..") {
        return None;
    }
    ASSETS
        .iter()
        .find(|(name, _, _)| *name == path)
        .map(|&(_, bytes, kind)| (bytes, kind))
}

pub fn reply(path: &str) -> Reply {
    match find(path) {
        Some((bytes, kind)) => Reply {
            status: 200,
            content_type: kind,
            body: bytes.to_vec(),
            page: false,
            download: None,
        },
        None => Reply::not_found(),
    }
}

pub fn page_html(info: &ServerInfo) -> String {
    let meta = format!(
        "<meta name=\"horch-url\" content=\"http://127.0.0.1:{}\">\n",
        info.port
    );
    match INDEX.find("<head>") {
        Some(at) => {
            let split = at + "<head>".len();
            format!(
                "{}\n{meta}{}",
                &INDEX[..split],
                INDEX[split..].trim_start_matches('\n')
            )
        }
        None => format!("{meta}{INDEX}"),
    }
}

pub fn page(info: &ServerInfo) -> Reply {
    Reply {
        status: 200,
        content_type: HTML,
        body: page_html(info).into_bytes(),
        page: true,
        download: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn files(dir: &Path, base: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, base, out);
            } else {
                let rel = path.strip_prefix(base).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    fn kind_of(name: &str) -> &'static str {
        match name.rsplit_once('.').map(|(_, ext)| ext) {
            Some("css") => CSS,
            Some("js") => JS,
            _ => panic!("{name} has no known content type"),
        }
    }

    #[test]
    fn ui_assets_serve_every_file() {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        let mut names = Vec::new();
        files(&ui, &ui, &mut names);
        names.retain(|n| n != "index.html");
        assert!(!names.is_empty());
        for name in &names {
            let (bytes, kind) =
                find(name).unwrap_or_else(|| panic!("{name} is not in the asset table"));
            assert_eq!(kind, kind_of(name), "{name}");
            assert_eq!(bytes, std::fs::read(ui.join(name)).unwrap(), "{name}");
        }
        assert_eq!(
            ASSETS.len(),
            names.len(),
            "the table names a file that is gone"
        );
    }

    #[test]
    fn ui_assets_reject_a_parent_path() {
        assert!(find("../Cargo.toml").is_none());
        assert!(find("views/../app.js").is_none());
        assert_eq!(reply("nope.js").status, 404);
    }

    #[test]
    fn ui_assets_page_carries_the_url_in_the_head() {
        let info = super::super::tests::info(4691);
        let html = page_html(&info);
        let url = "<meta name=\"horch-url\" content=\"http://127.0.0.1:4691\">";
        assert!(html.find(url).unwrap() > html.find("<head>").unwrap());
    }
}
