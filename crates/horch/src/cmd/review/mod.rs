use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use horch_core::execution::lifecycle::ReportStatus;
use horch_core::fsx;
use horch_core::review::resolve::{resolve_slug, resolve_target};
use horch_core::review::{ReviewDecision, ReviewTarget};
use horch_core::runtime::RuntimeContext;

mod answer;
mod assets;
mod check;
mod server;

const NOTES_MODE: u32 = 0o644;
const OPERATOR: &str = "operator";

#[derive(Subcommand)]
pub enum ReviewCommand {
    /// Check the walkthrough sidecar of FILE: its schema, its ids, its
    /// recommended options and its spec_refs. Exits 1 on any problem.
    Check(check::CheckArgs),
    /// Answer a question of the operator in an active review thread.
    Answer(answer::AnswerArgs),
}

#[derive(Args)]
pub struct ReviewArgs {
    #[command(subcommand)]
    command: Option<ReviewCommand>,
    /// The spec or the ticket map to review.
    #[arg(required = true)]
    file: Option<PathBuf>,
    /// The plan slug. Default: from the path of FILE.
    #[arg(long, value_name = "SLUG")]
    slug: Option<String>,
    /// The review target. Default: from the path of FILE.
    #[arg(long, value_name = "spec|map", value_parser = parse_target)]
    target: Option<ReviewTarget>,
    /// Print the page address and do not open a browser.
    #[arg(long)]
    no_open: bool,
    /// The local port of the page. Default: a free port.
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,
}

fn parse_target(text: &str) -> Result<ReviewTarget, String> {
    match text {
        "spec" => Ok(ReviewTarget::Spec),
        "map" => Ok(ReviewTarget::Map),
        _ => Err("the target is spec or map".into()),
    }
}

struct Review {
    file: PathBuf,
    root: PathBuf,
    path: String,
    slug: String,
    target: ReviewTarget,
}

impl Review {
    fn load(cwd: &Path, args: &ReviewArgs) -> Result<Review> {
        let given = args.file.as_deref().context("horch review needs a FILE")?;
        let file = cwd.join(given);
        std::fs::read(&file).with_context(|| format!("reading {}", given.display()))?;
        let root = repo_root(cwd);
        let path = reviewed_path(&root, &file, given);
        Ok(Review {
            slug: resolve_slug(&path, args.slug.as_deref())?,
            target: resolve_target(&path, args.target)?,
            file,
            root,
            path,
        })
    }
}

fn write_notes(file: &Path, text: &str) -> Result<bool> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match fsx::create_immutable(file, text.as_bytes(), NOTES_MODE) {
        Ok(fsx::Created::Written) => Ok(true),
        Ok(fsx::Created::AlreadyIdentical) | Err(fsx::FsxError::Conflict { .. }) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn repo_root(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf()
}

fn reviewed_path(root: &Path, file: &Path, given: &Path) -> String {
    let inside = || -> Option<String> {
        let root = root.canonicalize().ok()?;
        let file = file.canonicalize().ok()?;
        let parts: Vec<String> = file
            .strip_prefix(root)
            .ok()?
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        Some(parts.join("/"))
    };
    inside().unwrap_or_else(|| given.to_string_lossy().into_owned())
}

fn file_names(dir: &Path) -> Result<Vec<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("reading {}", dir.display()))?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

pub fn review(ctx: &RuntimeContext, args: &ReviewArgs) -> Result<ExitCode> {
    match &args.command {
        Some(ReviewCommand::Check(check)) => check::check(ctx, check),
        Some(ReviewCommand::Answer(answer)) => answer::answer(ctx, answer),
        None => serve(ctx, args),
    }
}

fn serve(ctx: &RuntimeContext, args: &ReviewArgs) -> Result<ExitCode> {
    let review = Review::load(&ctx.paths.current_dir()?, args)?;
    let doc = server::Doc {
        file: review.file,
        root: review.root,
        path: review.path,
        slug: review.slug,
        target: review.target,
    };
    let mail = ctx.clone();
    let send: server::Notify = Box::new(move |line: &str| notify(&mail, line));
    let running = server::start(doc, &ctx.paths.state_root, args.port.unwrap_or(0), send)?;
    let url = running.url();
    println!("{url}");
    std::io::Write::flush(&mut std::io::stdout())?;
    if !args.no_open {
        if let Err(error) = super::telemetry::open_in_browser(ctx, &url) {
            eprintln!("horch review: the browser did not open ({error:#}); open {url}");
        }
    }
    running.wait();
    Ok(ExitCode::SUCCESS)
}

fn notice(target: ReviewTarget, round: u32, decision: ReviewDecision, path: &str) -> String {
    format!("[{OPERATOR}] NOTE: Review {target} round {round} is {decision}: {path}")
}

fn notify(ctx: &RuntimeContext, line: &str) -> bool {
    match super::messaging::tell_as(ctx, Some(OPERATOR.into()), "orchestrator", line) {
        Ok(ReportStatus::Delivered) => true,
        Ok(ReportStatus::Queued(cause)) => {
            eprintln!("horch review: mail queued ({cause})");
            true
        }
        Err(error) => {
            eprintln!("horch review: no mail was sent ({error:#})");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(file: &str, slug: Option<&str>, target: Option<ReviewTarget>) -> ReviewArgs {
        ReviewArgs {
            command: None,
            file: Some(file.into()),
            slug: slug.map(Into::into),
            target,
            no_open: true,
            port: None,
        }
    }

    fn repo() -> tempfile::TempDir {
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join(".git")).unwrap();
        std::fs::create_dir_all(repo.path().join("docs/specs")).unwrap();
        std::fs::write(repo.path().join("docs/specs/retry.md"), "a\nb\n").unwrap();
        repo
    }

    #[test]
    fn story_2_the_repo_relative_path_is_found_from_a_subfolder() {
        let repo = repo();
        let sub = repo.path().join("docs/specs");
        let review = Review::load(&sub, &args("retry.md", None, None)).unwrap();
        assert_eq!(review.path, "docs/specs/retry.md");
        assert_eq!(review.slug, "retry");
        assert_eq!(review.root, repo.path());
        let absolute = repo.path().join("docs/specs/retry.md");
        let review = Review::load(&sub, &args(absolute.to_str().unwrap(), None, None)).unwrap();
        assert_eq!(review.path, "docs/specs/retry.md");
    }

    #[test]
    fn story_4_a_file_outside_the_repo_keeps_the_given_path() {
        let repo = repo();
        let other = tempfile::tempdir().unwrap();
        let file = other.path().join("x.md");
        std::fs::write(&file, "x\n").unwrap();
        let given = file.to_str().unwrap();
        let args = args(given, Some("x"), Some(ReviewTarget::Map));
        let review = Review::load(repo.path(), &args).unwrap();
        assert_eq!(review.path, given);
        assert_eq!(review.slug, "x");
    }

    #[test]
    fn story_5_an_absent_file_and_an_unknown_path_are_errors() {
        let repo = repo();
        let error = |file: &str| {
            let loaded = Review::load(repo.path(), &args(file, None, None));
            format!("{:#}", loaded.err().expect("the load fails"))
        };
        assert!(error("docs/specs/none.md").contains("reading docs/specs/none.md"));
        std::fs::write(repo.path().join("README.md"), "x").unwrap();
        assert!(error("README.md").contains("--slug <slug>"));
    }

    #[test]
    fn story_29_the_notice_is_one_line_from_the_operator() {
        assert_eq!(
            notice(ReviewTarget::Map, 2, ReviewDecision::Approved, "p.md"),
            "[operator] NOTE: Review map round 2 is approved: p.md"
        );
    }
}
