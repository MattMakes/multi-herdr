mod clean;
mod page;
mod repo;
mod sitemap;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Parser;

use repo::{Repo, REPOS};
use sitemap::{DocPage, Sitemap};

const SITEMAP_URL: &str = "https://herdr.dev/sitemap.xml";
const INDEX_FILE: &str = "README.md";

#[derive(Parser)]
#[command(
    name = "herdr-docs-sync",
    version,
    about = "Mirror the Herdr documentation as local markdown",
    long_about = "Mirror the Herdr documentation as local markdown: the TUI pages of\n\
                  https://herdr.dev/tui/docs/ into tui/, and the docs of the latest release of\n\
                  herdr-core and herdr-app on GitHub into core/ and app/.\n\n\
                  Re-run any time to refresh."
)]
struct Cli {
    /// Where to write the markdown files.
    #[arg(long, short = 'o', default_value = "herdr-docs", value_name = "DIR")]
    out: PathBuf,

    /// Report what would change without writing anything.
    #[arg(long)]
    dry_run: bool,

    /// Leave local files whose pages are gone from the site.
    #[arg(long)]
    keep_stale: bool,

    /// Where to discover the TUI pages from.
    #[arg(long, default_value = SITEMAP_URL, value_name = "URL")]
    sitemap: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Added,
    Updated,
    Unchanged,
    Removed,
    Failed,
}

impl Outcome {
    fn label(self, dry_run: bool) -> &'static str {
        const LABELS: [(&str, &str); 5] = [
            ("added", "would add"),
            ("updated", "would update"),
            ("unchanged", "unchanged"),
            ("removed", "would remove"),
            ("FAILED", "FAILED"),
        ];
        let (done, would) = LABELS[self as usize];
        if dry_run {
            would
        } else {
            done
        }
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::FAILURE,
        Err(e) => {
            eprintln!("herdr-docs-sync: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<bool> {
    let cli = Cli::parse();

    println!("Discovering pages from {}...", cli.sitemap);
    let mut pages = discover(&cli.sitemap)?;
    if pages.is_empty() {
        bail!(
            "the sitemap listed no pages under {}. Has the docs site moved?",
            sitemap::DOCS_PREFIX
        );
    }
    let mut sources = vec![format!(
        "| `tui/` | <{}> | the live site |",
        sitemap::DOCS_PREFIX
    )];
    for repo in &REPOS {
        let (tag, found) = discover_repo(repo)?;
        sources.push(format!(
            "| `{}/` | <https://github.com/{}> | {tag} |",
            repo.dir, repo.slug
        ));
        pages.extend(found);
    }
    println!("Found {} documentation pages.\n", pages.len());

    let mut counts = [0usize; 5];
    for doc in &pages {
        counts[sync_page(doc, &cli.out, cli.dry_run) as usize] += 1;
    }
    counts[sync_index(&sources, &cli.out, cli.dry_run) as usize] += 1;

    prune_stale(&cli, &pages, &mut counts)?;
    Ok(print_summary(&counts, cli.dry_run) == 0)
}

fn prune_stale(cli: &Cli, pages: &[DocPage], counts: &mut [usize; 5]) -> Result<()> {
    if cli.keep_stale {
        Ok(())
    } else if counts[Outcome::Failed as usize] > 0 {
        eprintln!("\n  skipping cleanup of stale files: some pages failed this run");
        Ok(())
    } else {
        remove_stale(cli, pages, counts)
    }
}

fn remove_stale(cli: &Cli, pages: &[DocPage], counts: &mut [usize; 5]) -> Result<()> {
    for removed in stale_files(&cli.out, pages)? {
        println!(
            "  {:<14} {}",
            Outcome::Removed.label(cli.dry_run),
            relative_name(&cli.out, &removed)
        );
        if !cli.dry_run {
            std::fs::remove_file(&removed)
                .with_context(|| format!("removing {}", removed.display()))?;
        }
        counts[Outcome::Removed as usize] += 1;
    }
    Ok(())
}

fn print_summary(counts: &[usize; 5], dry_run: bool) -> usize {
    let failed = counts[Outcome::Failed as usize];
    let suffix = if dry_run {
        "  (dry run: nothing written)"
    } else {
        ""
    };
    println!(
        "\n{} added, {} updated, {} unchanged, {} removed, {} failed{suffix}",
        counts[Outcome::Added as usize],
        counts[Outcome::Updated as usize],
        counts[Outcome::Unchanged as usize],
        counts[Outcome::Removed as usize],
        failed,
    );
    if failed > 0 {
        eprintln!("\n{failed} page(s) failed; everything else was written.");
    }
    failed
}

fn discover(sitemap_url: &str) -> Result<Vec<DocPage>> {
    let mut urls = Vec::new();
    match sitemap::parse(&fetch(sitemap_url)?)? {
        Sitemap::Urls(found) => urls.extend(found),
        Sitemap::Index(children) => child_urls(children, &mut urls)?,
    }
    Ok(sitemap::doc_pages(&urls))
}

fn child_urls(children: Vec<String>, urls: &mut Vec<String>) -> Result<()> {
    for child in children {
        match sitemap::parse(&fetch(&child)?)? {
            Sitemap::Urls(found) => urls.extend(found),
            Sitemap::Index(_) => {
                eprintln!("  note: skipping nested sitemap index at {child}")
            }
        }
    }
    Ok(())
}

fn discover_repo(repo: &Repo) -> Result<(String, Vec<DocPage>)> {
    println!("Discovering pages from https://github.com/{}...", repo.slug);
    let tag = repo::latest_tag(&fetch(&repo.tags_url())?)
        .with_context(|| format!("finding the latest release of {}", repo.slug))?;
    let pages = repo.doc_pages(&tag, &fetch(&repo.tree_url(&tag))?)?;
    if pages.is_empty() {
        bail!(
            "{} at {tag} has no documentation. Has the repository changed its layout?",
            repo.slug
        );
    }
    Ok((tag, pages))
}

fn sync_page(doc: &DocPage, out_dir: &Path, dry_run: bool) -> Outcome {
    report(
        &doc.file_name,
        fetch_and_write(doc, &out_dir.join(&doc.file_name), dry_run),
        dry_run,
    )
}

fn sync_index(sources: &[String], out_dir: &Path, dry_run: bool) -> Outcome {
    report(
        INDEX_FILE,
        write_page(&out_dir.join(INDEX_FILE), &index_markdown(sources), dry_run),
        dry_run,
    )
}

fn report(name: &str, result: Result<Outcome>, dry_run: bool) -> Outcome {
    match result {
        Ok(outcome) => {
            println!("  {:<14} {name}", outcome.label(dry_run));
            outcome
        }
        Err(e) => {
            eprintln!("  {:<14} {name} - {e:#}", Outcome::Failed.label(dry_run));
            Outcome::Failed
        }
    }
}

fn index_markdown(sources: &[String]) -> String {
    format!(
        "# Herdr documentation mirror\n\n\
         `herdr-docs-sync` writes this folder. A hand edit is lost on the next sync.\n\n\
         | Folder | Source | Version |\n|---|---|---|\n{}\n",
        sources.join("\n")
    )
}

fn fetch_and_write(doc: &DocPage, target: &Path, dry_run: bool) -> Result<Outcome> {
    let body = fetch(&doc.url)?;
    let markdown = if doc.raw {
        body
    } else {
        page::to_markdown(&body)?
    };
    write_page(target, &markdown, dry_run)
}

fn write_page(target: &Path, markdown: &str, dry_run: bool) -> Result<Outcome> {
    let outcome = match std::fs::read_to_string(target).ok() {
        Some(current) if current == markdown => Outcome::Unchanged,
        Some(_) => Outcome::Updated,
        None => Outcome::Added,
    };
    if outcome != Outcome::Unchanged && !dry_run {
        write_file(target, markdown).context("writing failed")?;
    }
    Ok(outcome)
}

fn write_file(target: &Path, markdown: &str) -> std::io::Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(target, markdown)
}

fn stale_files(out_dir: &Path, pages: &[DocPage]) -> Result<Vec<PathBuf>> {
    let mut expected: BTreeSet<&str> = pages.iter().map(|p| p.file_name.as_str()).collect();
    expected.insert(INDEX_FILE);
    let mut found = Vec::new();
    markdown_files(out_dir, &mut found);
    found.retain(|path| {
        let name = relative_name(out_dir, path);
        belongs_to_mirror(&name) && !expected.contains(name.as_str())
    });
    found.sort();
    Ok(found)
}

fn belongs_to_mirror(name: &str) -> bool {
    name.split_once('/')
        .is_none_or(|(folder, _)| folder == "tui" || REPOS.iter().any(|repo| repo.dir == folder))
}

fn markdown_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            markdown_files(&path, found);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }
}

fn relative_name(out_dir: &Path, path: &Path) -> String {
    path.strip_prefix(out_dir)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn fetch(url: &str) -> Result<String> {
    ureq::get(url)
        .call()
        .with_context(|| format!("fetching {url}"))?
        .body_mut()
        .read_to_string()
        .with_context(|| format!("reading {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn defaults_write_to_herdr_docs_and_prune() {
        let cli = Cli::try_parse_from(["herdr-docs-sync"]).unwrap();
        assert_eq!(cli.out, PathBuf::from("herdr-docs"));
        assert!(!cli.dry_run);
        assert!(
            !cli.keep_stale,
            "pruning is the default so the mirror stays faithful"
        );
        assert_eq!(cli.sitemap, SITEMAP_URL);
    }

    fn pages(names: &[&str]) -> Vec<DocPage> {
        names
            .iter()
            .map(|n| DocPage {
                url: format!("https://herdr.dev/tui/docs/{n}/"),
                file_name: format!("{n}.md"),
                raw: false,
            })
            .collect()
    }

    #[test]
    fn stale_files_finds_only_unexpected_markdown() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["install.md", "agent-guide.md", "notes.txt", "README.md"] {
            std::fs::write(tmp.path().join(name), "x").unwrap();
        }
        std::fs::create_dir(tmp.path().join("subdir.md")).unwrap();

        let stale: Vec<String> = stale_files(tmp.path(), &pages(&["install"]))
            .unwrap()
            .iter()
            .map(|p| relative_name(tmp.path(), p))
            .collect();

        assert_eq!(stale, vec!["agent-guide.md"]);
    }

    #[test]
    fn stale_files_looks_inside_folders_and_compares_the_whole_path() {
        let tmp = tempfile::tempdir().unwrap();
        for name in [
            "tui/install.md",
            "tui/gone.md",
            "core/docs/commands.md",
            "core/docs/gone.md",
            "core/install.md",
            "install.md",
            "core/docs/notes.txt",
        ] {
            write_file(&tmp.path().join(name), "x").unwrap();
        }

        let stale: Vec<String> =
            stale_files(tmp.path(), &pages(&["tui/install", "core/docs/commands"]))
                .unwrap()
                .iter()
                .map(|p| relative_name(tmp.path(), p))
                .collect();

        assert_eq!(
            stale,
            vec![
                "core/docs/gone.md",
                "core/install.md",
                "install.md",
                "tui/gone.md"
            ]
        );
    }

    #[test]
    fn stale_files_leaves_the_notes_in_a_folder_that_is_no_source() {
        let tmp = tempfile::tempdir().unwrap();
        for name in [
            "notes/plan.md",
            "notes/tui/idea.md",
            "tui/gone.md",
            "core/docs/gone.md",
            "app/gone.md",
        ] {
            write_file(&tmp.path().join(name), "x").unwrap();
        }

        let stale: Vec<String> = stale_files(tmp.path(), &pages(&["tui/install"]))
            .unwrap()
            .iter()
            .map(|p| relative_name(tmp.path(), p))
            .collect();

        assert_eq!(
            stale,
            vec!["app/gone.md", "core/docs/gone.md", "tui/gone.md"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn stale_files_never_follows_a_link_out_of_the_folder() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("notes.md"), "keep").unwrap();
        let tmp = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("linked")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("notes.md"),
            tmp.path().join("linked.md"),
        )
        .unwrap();
        std::fs::write(tmp.path().join("old.md"), "stale").unwrap();

        let stale = stale_files(tmp.path(), &[]).unwrap();
        assert_eq!(stale, vec![tmp.path().join("old.md")]);
    }

    #[test]
    fn write_page_creates_the_folders_of_a_nested_page() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("core").join("docs").join("commands.md");
        assert_eq!(write_page(&target, "v1", false).unwrap(), Outcome::Added);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "v1");

        let dry = tmp.path().join("app").join("README.md");
        assert_eq!(write_page(&dry, "v1", true).unwrap(), Outcome::Added);
        assert!(!tmp.path().join("app").exists());
    }

    #[test]
    fn sync_index_writes_a_row_per_source_and_survives_the_prune() {
        let tmp = tempfile::tempdir().unwrap();
        let sources = [
            "| `tui/` | <https://herdr.dev/tui/docs/> | the live site |".to_string(),
            "| `core/` | <https://github.com/herdrdev/herdr-core> | v0.1.23 |".to_string(),
        ];
        assert_eq!(sync_index(&sources, tmp.path(), false), Outcome::Added);
        assert_eq!(sync_index(&sources, tmp.path(), false), Outcome::Unchanged);
        let index = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
        assert!(
            index.ends_with(
                "| Folder | Source | Version |\n|---|---|---|\n\
                 | `tui/` | <https://herdr.dev/tui/docs/> | the live site |\n\
                 | `core/` | <https://github.com/herdrdev/herdr-core> | v0.1.23 |\n"
            ),
            "{index}"
        );
        assert!(stale_files(tmp.path(), &[]).unwrap().is_empty());
    }

    #[test]
    fn stale_files_wants_the_extension_md_and_gives_the_path() {
        let tmp = tempfile::tempdir().unwrap();
        for name in [
            "old.md",
            "UPPER.MD",
            "old.md.bak",
            "old.markdown",
            "old",
            "md",
            ".md",
        ] {
            std::fs::write(tmp.path().join(name), "x").unwrap();
        }
        let stale = stale_files(tmp.path(), &pages(&["install"])).unwrap();
        assert_eq!(stale, vec![tmp.path().join("old.md")]);
        assert!(stale_files(tmp.path(), &pages(&["old"]))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn stale_files_is_empty_for_a_fresh_directory() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(
            stale_files(&tmp.path().join("absent"), &pages(&["install"]))
                .unwrap()
                .is_empty()
        );
        assert!(stale_files(tmp.path(), &pages(&["install"]))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn labels_say_what_would_happen_in_a_dry_run() {
        assert_eq!(Outcome::Added.label(false), "added");
        assert_eq!(Outcome::Added.label(true), "would add");
        assert_eq!(Outcome::Updated.label(false), "updated");
        assert_eq!(Outcome::Updated.label(true), "would update");
        assert_eq!(Outcome::Removed.label(false), "removed");
        assert_eq!(Outcome::Removed.label(true), "would remove");
        assert_eq!(Outcome::Unchanged.label(true), "unchanged");
        assert_eq!(Outcome::Unchanged.label(false), "unchanged");
        assert_eq!(Outcome::Failed.label(true), "FAILED");
        assert_eq!(Outcome::Failed.label(false), "FAILED");
    }

    #[test]
    fn write_page_adds_updates_and_leaves_unchanged_files() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("install.md");

        assert_eq!(write_page(&target, "v1", false).unwrap(), Outcome::Added);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "v1");
        assert_eq!(
            write_page(&target, "v1", false).unwrap(),
            Outcome::Unchanged
        );
        assert_eq!(write_page(&target, "v2", false).unwrap(), Outcome::Updated);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "v2");
    }

    #[test]
    fn write_page_writes_nothing_in_a_dry_run() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("install.md");
        assert_eq!(write_page(&target, "v1", true).unwrap(), Outcome::Added);
        assert!(!target.exists());

        std::fs::write(&target, "old").unwrap();
        assert_eq!(write_page(&target, "new", true).unwrap(), Outcome::Updated);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
    }

    #[test]
    fn write_page_reports_a_write_failure() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a-file"), "x").unwrap();
        let target = tmp.path().join("a-file").join("install.md");
        let err = format!("{:#}", write_page(&target, "x", false).unwrap_err());
        assert!(err.starts_with("writing failed: "), "{err}");
    }

    fn stale_fixture(args: &[&str]) -> (tempfile::TempDir, Cli) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("install.md"), "keep").unwrap();
        std::fs::write(tmp.path().join("old.md"), "stale").unwrap();
        let out = tmp.path().to_str().unwrap().to_string();
        let mut argv = vec!["herdr-docs-sync", "--out", out.as_str()];
        argv.extend_from_slice(args);
        let cli = Cli::try_parse_from(argv).unwrap();
        (tmp, cli)
    }

    #[test]
    fn prune_stale_removes_files_whose_pages_are_gone() {
        let (tmp, cli) = stale_fixture(&[]);
        let mut counts = [0usize; 5];
        prune_stale(&cli, &pages(&["install"]), &mut counts).unwrap();
        assert!(!tmp.path().join("old.md").exists());
        assert!(tmp.path().join("install.md").exists());
        assert_eq!(counts[Outcome::Removed as usize], 1);
    }

    #[test]
    fn prune_stale_deletes_nothing_when_a_page_failed() {
        let (tmp, cli) = stale_fixture(&[]);
        let mut counts = [0usize; 5];
        counts[Outcome::Failed as usize] = 1;
        prune_stale(&cli, &pages(&["install"]), &mut counts).unwrap();
        assert!(tmp.path().join("old.md").exists());
        assert_eq!(counts[Outcome::Removed as usize], 0);
    }

    #[test]
    fn prune_stale_honours_keep_stale_and_dry_run() {
        let (tmp, keep) = stale_fixture(&["--keep-stale"]);
        let mut counts = [0usize; 5];
        prune_stale(&keep, &pages(&["install"]), &mut counts).unwrap();
        assert!(tmp.path().join("old.md").exists());
        assert_eq!(counts[Outcome::Removed as usize], 0);

        let (tmp, dry) = stale_fixture(&["--dry-run"]);
        let mut counts = [0usize; 5];
        prune_stale(&dry, &pages(&["install"]), &mut counts).unwrap();
        assert!(
            tmp.path().join("old.md").exists(),
            "dry run must not delete"
        );
        assert_eq!(counts[Outcome::Removed as usize], 1, "but it still counts");
    }

    #[test]
    fn print_summary_returns_the_failure_count() {
        assert_eq!(print_summary(&[1, 2, 3, 4, 0], false), 0);
        assert_eq!(print_summary(&[0, 0, 0, 0, 3], true), 3);
    }
}
