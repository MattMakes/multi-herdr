use crate::cmd::telemetry::server::Reply;

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

const INDEX: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/review-ui/index.html"));

macro_rules! asset {
    ($path:literal, $kind:expr) => {
        (
            $path,
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/review-ui/", $path)).as_slice(),
            $kind,
        )
    };
}

const ASSETS: &[(&str, &[u8], &str)] = &[
    asset!("styles.css", CSS),
    asset!("app.js", JS),
    asset!("api.js", JS),
    asset!("doc.js", JS),
    asset!("escape.js", JS),
    asset!("render.js", JS),
    asset!("state.js", JS),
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
        },
        None => Reply::not_found(),
    }
}

pub fn page_html(token: &str, port: u16) -> String {
    let meta = format!(
        "<meta name=\"horch-token\" content=\"{token}\">\n<meta name=\"horch-url\" content=\"http://127.0.0.1:{port}\">\n"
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

pub fn page(token: &str, port: u16) -> Reply {
    Reply {
        status: 200,
        content_type: HTML,
        body: page_html(token, port).into_bytes(),
        page: true,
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
    fn rev_ui_assets_serve_every_file() {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("review-ui");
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
    fn rev_ui_assets_reject_a_parent_path() {
        assert!(find("../Cargo.toml").is_none());
        assert!(find("../ui/app.js").is_none());
        assert_eq!(reply("nope.js").status, 404);
        assert_eq!(reply("../review-ui/app.js").status, 404);
    }

    #[test]
    fn rev_ui_page_carries_the_token_and_the_url_in_the_head() {
        let html = page_html("abc123", 4791);
        let head = html.find("<head>").unwrap();
        let close = html.find("</head>").unwrap();
        let token = html
            .find("<meta name=\"horch-token\" content=\"abc123\">")
            .unwrap();
        let url = html
            .find("<meta name=\"horch-url\" content=\"http://127.0.0.1:4791\">")
            .unwrap();
        assert!(head < token && token < close);
        assert!(head < url && url < close);
        assert!(page("abc123", 4791).page);
    }
}
