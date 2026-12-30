use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

use crate::sitemap::{is_plain_slug, DocPage};

pub struct Repo {
    pub dir: &'static str,
    pub slug: &'static str,
}

pub const REPOS: [Repo; 2] = [
    Repo {
        dir: "core",
        slug: "herdrdev/herdr-core",
    },
    Repo {
        dir: "app",
        slug: "herdrdev/herdr-app",
    },
];

const SYMBOLIC_LINK_MODE: &str = "120000";

impl Repo {
    pub fn tags_url(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/tags?per_page=100",
            self.slug
        )
    }

    pub fn tree_url(&self, tag: &str) -> String {
        format!(
            "https://api.github.com/repos/{}/git/trees/{tag}?recursive=1",
            self.slug
        )
    }

    pub fn doc_pages(&self, tag: &str, tree_json: &str) -> Result<Vec<DocPage>> {
        let tree: Value = serde_json::from_str(tree_json).context("parsing the file tree")?;
        if tree["truncated"].as_bool() != Some(false) {
            bail!("the file tree of {} at {tag} is not complete", self.slug);
        }
        let entries = tree["tree"]
            .as_array()
            .ok_or_else(|| anyhow!("the file tree of {} has no entries", self.slug))?;
        let mut pages: Vec<DocPage> = entries
            .iter()
            .filter(|entry| entry["type"] == "blob" && entry["mode"] != SYMBOLIC_LINK_MODE)
            .filter_map(|entry| entry["path"].as_str())
            .filter(|path| is_doc(path))
            .map(|path| DocPage {
                url: format!(
                    "https://raw.githubusercontent.com/{}/{tag}/{path}",
                    self.slug
                ),
                file_name: format!("{}/{path}", self.dir),
                raw: true,
            })
            .collect();
        pages.sort();
        Ok(pages)
    }
}

pub fn latest_tag(tags_json: &str) -> Result<String> {
    let tags: Value = serde_json::from_str(tags_json).context("parsing the tag list")?;
    tags.as_array()
        .into_iter()
        .flatten()
        .filter_map(|tag| tag["name"].as_str())
        .filter_map(|name| Some((version(name)?, name)))
        .max()
        .map(|(_, name)| name.to_string())
        .ok_or_else(|| anyhow!("the tag list has no release tag of the form v1.2.3"))
}

fn version(tag: &str) -> Option<[u64; 3]> {
    let mut parts = tag.strip_prefix('v')?.split('.');
    let version = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(version)
}

const INSTRUCTION_FILES: [&str; 5] = [
    "agents.md",
    "agents.override.md",
    "claude.md",
    "claude.local.md",
    "gemini.md",
];

fn is_doc(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    path.ends_with(".md")
        && path.split('/').all(is_plain_slug)
        && !INSTRUCTION_FILES.contains(&name.to_ascii_lowercase().as_str())
        && (matches!(path, "README.md" | "CHANGELOG.md")
            || path.starts_with("docs/")
            || path.starts_with("schema/")
            || name == "SKILL.md")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORE: &Repo = &REPOS[0];

    fn tree(paths: &[&str]) -> String {
        let entries: Vec<Value> = paths
            .iter()
            .map(|path| serde_json::json!({"path": path, "type": "blob"}))
            .collect();
        serde_json::json!({"truncated": false, "tree": entries}).to_string()
    }

    fn names(pages: &[DocPage]) -> Vec<&str> {
        pages.iter().map(|p| p.file_name.as_str()).collect()
    }

    #[test]
    fn latest_tag_compares_numbers_and_not_text() {
        let json = r#"[{"name":"v0.1.9"},{"name":"v0.1.23"},{"name":"v0.1.10"}]"#;
        assert_eq!(latest_tag(json).unwrap(), "v0.1.23");
        let json = r#"[{"name":"v0.9.9"},{"name":"v1.0.0"},{"name":"v0.10.0"}]"#;
        assert_eq!(latest_tag(json).unwrap(), "v1.0.0");
    }

    #[test]
    fn latest_tag_skips_tags_that_are_not_a_release() {
        let json = r#"[{"name":"nightly"},{"name":"v2.0.0-rc1"},{"name":"v9"},
                       {"name":"v1.2.3.4"},{"name":"v0.1.2"}]"#;
        assert_eq!(latest_tag(json).unwrap(), "v0.1.2");
    }

    #[test]
    fn latest_tag_fails_without_a_release_tag() {
        for json in [
            "[]",
            r#"[{"name":"nightly"}]"#,
            r#"{"message":"rate limit"}"#,
        ] {
            let err = latest_tag(json).unwrap_err().to_string();
            assert!(err.contains("no release tag"), "{err}");
        }
        assert!(latest_tag("<html>").is_err());
    }

    #[test]
    fn doc_pages_keeps_the_readme_the_changelog_the_docs_the_schema_and_the_skill() {
        let pages = CORE
            .doc_pages(
                "v0.1.23",
                &tree(&[
                    "README.md",
                    "CHANGELOG.md",
                    "docs/commands.md",
                    "schema/README.md",
                    "crates/herdr-core/src/SKILL.md",
                    "CONTRIBUTING.md",
                    "SECURITY.md",
                    "docs/via/vercel-sandbox.py",
                    "schema/hc.openrpc.json",
                    "distribution/macos-signing.md",
                    "vendor/gpui-pre/docs/contexts.md",
                    "crates/herdr-shell/README.md",
                ]),
            )
            .unwrap();
        assert_eq!(
            names(&pages),
            vec![
                "core/CHANGELOG.md",
                "core/README.md",
                "core/crates/herdr-core/src/SKILL.md",
                "core/docs/commands.md",
                "core/schema/README.md",
            ]
        );
        assert_eq!(
            pages[3].url,
            "https://raw.githubusercontent.com/herdrdev/herdr-core/v0.1.23/docs/commands.md"
        );
        assert!(pages.iter().all(|p| p.raw));
    }

    #[test]
    fn doc_pages_never_mirrors_an_agent_instruction_file() {
        let pages = CORE
            .doc_pages(
                "v1.0.0",
                &tree(&[
                    "AGENTS.md",
                    "docs/AGENTS.md",
                    "docs/agents.md",
                    "docs/CLAUDE.md",
                    "docs/Claude.local.md",
                    "docs/GEMINI.md",
                    "docs/AGENTS.override.md",
                    "docs/agents-guide.md",
                    "docs/a.md",
                ]),
            )
            .unwrap();
        assert_eq!(
            names(&pages),
            vec!["core/docs/a.md", "core/docs/agents-guide.md"]
        );
    }

    #[test]
    fn doc_pages_skips_paths_that_could_leave_the_folder() {
        let pages = CORE
            .doc_pages(
                "v1.0.0",
                &tree(&[
                    "docs/../../escape.md",
                    "docs/.hidden.md",
                    "docs/with space.md",
                    "docs//double.md",
                    "docs/ok.md",
                ]),
            )
            .unwrap();
        assert_eq!(names(&pages), vec!["core/docs/ok.md"]);
    }

    #[test]
    fn doc_pages_skips_folders_named_like_a_doc() {
        let json = serde_json::json!({"truncated": false, "tree": [
            {"path": "docs/folder.md", "type": "tree"},
            {"path": "docs/file.md", "type": "blob"},
        ]})
        .to_string();
        let pages = CORE.doc_pages("v1.0.0", &json).unwrap();
        assert_eq!(names(&pages), vec!["core/docs/file.md"]);
    }

    #[test]
    fn doc_pages_skips_a_symbolic_link() {
        let json = serde_json::json!({"truncated": false, "tree": [
            {"path": "docs/link.md", "type": "blob", "mode": "120000"},
            {"path": "docs/file.md", "type": "blob", "mode": "100644"},
            {"path": "docs/script.md", "type": "blob", "mode": "100755"},
        ]})
        .to_string();
        let pages = CORE.doc_pages("v1.0.0", &json).unwrap();
        assert_eq!(
            names(&pages),
            vec!["core/docs/file.md", "core/docs/script.md"]
        );
    }

    #[test]
    fn doc_pages_refuses_a_tree_that_is_not_complete() {
        let truncated = r#"{"truncated": true, "tree": []}"#;
        let err = CORE.doc_pages("v1.0.0", truncated).unwrap_err().to_string();
        assert!(err.contains("not complete"), "{err}");
        let rate_limited = r#"{"message": "API rate limit exceeded"}"#;
        assert!(CORE.doc_pages("v1.0.0", rate_limited).is_err());
        assert!(CORE.doc_pages("v1.0.0", "not json").is_err());
    }

    #[test]
    fn urls_name_the_repository_and_the_tag() {
        assert_eq!(
            CORE.tags_url(),
            "https://api.github.com/repos/herdrdev/herdr-core/tags?per_page=100"
        );
        assert_eq!(
            REPOS[1].tree_url("v0.1.21"),
            "https://api.github.com/repos/herdrdev/herdr-app/git/trees/v0.1.21?recursive=1"
        );
    }
}
