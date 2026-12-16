use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use horch_core::execution::lifecycle::ReportStatus;
use horch_core::fsx;
use horch_core::review::blob::blob_sha;
use horch_core::review::resolve::{next_round, notes_path, resolve_slug, resolve_target};
use horch_core::review::session::{ReviewAction, ReviewState};
use horch_core::review::{
    format_notes_file, ReviewDecision, ReviewDocument, ReviewNote, ReviewTarget,
};
use horch_core::runtime::RuntimeContext;

mod answer;
mod assets;
mod check;
mod console;
mod server;
mod terminal;
mod view;

use console::{run_loop, Console, ScriptConsole};
use terminal::LiveConsole;
use view::Header;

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
    #[arg(long, hide = true)]
    scripted_stdin: bool,
    #[arg(long, hide = true, value_name = "PORT")]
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
    root: PathBuf,
    path: String,
    slug: String,
    target: ReviewTarget,
    content: Vec<u8>,
}

impl Review {
    fn load(cwd: &Path, args: &ReviewArgs) -> Result<Review> {
        let given = args.file.as_deref().context("horch review needs a FILE")?;
        let file = cwd.join(given);
        let content =
            std::fs::read(&file).with_context(|| format!("reading {}", given.display()))?;
        let root = repo_root(cwd);
        let path = reviewed_path(&root, &file, given);
        Ok(Review {
            slug: resolve_slug(&path, args.slug.as_deref())?,
            target: resolve_target(&path, args.target)?,
            root,
            path,
            content,
        })
    }

    fn round(&self) -> Result<u32> {
        let dir = self.root.join("ai_docs/plans").join(&self.slug);
        Ok(next_round(&file_names(&dir)?, self.target))
    }

    fn header(&self) -> Result<Header> {
        Ok(Header {
            path: self.path.clone(),
            slug: self.slug.clone(),
            target: self.target,
            round: self.round()?,
        })
    }

    fn write(&self, decision: ReviewDecision, notes: Vec<ReviewNote>) -> Result<(u32, String)> {
        self.write_from(self.round()?, decision, notes)
    }

    fn write_from(
        &self,
        mut round: u32,
        decision: ReviewDecision,
        notes: Vec<ReviewNote>,
    ) -> Result<(u32, String)> {
        loop {
            let path = notes_path(&self.slug, self.target, round);
            let text = format_notes_file(&ReviewDocument {
                target: self.target,
                round,
                reviewed_path: self.path.clone(),
                blob_sha: blob_sha(&self.content),
                decision,
                notes: notes.clone(),
                verdict: None,
                directions: Vec::new(),
                steps_read: Vec::new(),
            });
            match write_notes(&self.root.join(&path), &text) {
                Ok(true) => return Ok((round, path)),
                Ok(false) => round += 1,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("writing {path}. The notes are:\n{text}"))
                }
            }
        }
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

fn open_console(scripted: bool) -> Result<Box<dyn Console>> {
    if scripted {
        return Ok(Box::new(ScriptConsole::new(std::io::stdin().lock())));
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        bail!("horch review needs a terminal; run it in a herdr pane");
    }
    Ok(Box::new(LiveConsole::open()?))
}

pub fn review(ctx: &RuntimeContext, args: &ReviewArgs) -> Result<ExitCode> {
    match &args.command {
        Some(ReviewCommand::Check(check)) => check::check(ctx, check),
        Some(ReviewCommand::Answer(answer)) => answer::answer(ctx, answer),
        None => match args.port {
            Some(port) => serve(ctx, args, port),
            None => annotate(ctx, args),
        },
    }
}

fn annotate(ctx: &RuntimeContext, args: &ReviewArgs) -> Result<ExitCode> {
    let review = Review::load(&ctx.paths.current_dir()?, args)?;
    let header = review.header()?;
    let mut state = ReviewState::new(&String::from_utf8_lossy(&review.content));
    let mut console = open_console(args.scripted_stdin)?;
    let action = run_loop(console.as_mut(), &header, &mut state);
    drop(console);
    let ReviewAction::Finish(decision) = action? else {
        eprintln!("horch review: aborted; no notes file was written");
        return Ok(ExitCode::FAILURE);
    };
    let (round, path) = review.write(decision, state.notes)?;
    println!("{path}");
    notify(ctx, &notice(review.target, round, decision, &path));
    Ok(ExitCode::SUCCESS)
}

fn serve(ctx: &RuntimeContext, args: &ReviewArgs, port: u16) -> Result<ExitCode> {
    let cwd = ctx.paths.current_dir()?;
    let review = Review::load(&cwd, args)?;
    let given = args.file.as_deref().context("horch review needs a FILE")?;
    let doc = server::Doc {
        file: cwd.join(given),
        root: review.root,
        path: review.path,
        slug: review.slug,
        target: review.target,
    };
    let mail = ctx.clone();
    let send: server::Notify = Box::new(move |line: &str| notify(&mail, line));
    let running = server::start(doc, &ctx.paths.state_root, port, send)?;
    println!("{}", running.url());
    std::io::Write::flush(&mut std::io::stdout())?;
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
            scripted_stdin: true,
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
    fn story_6_a_later_round_does_not_replace_an_earlier_one() {
        let repo = repo();
        let review = Review::load(repo.path(), &args("docs/specs/retry.md", None, None)).unwrap();
        for round in 1..=2 {
            let (got, path) = review.write(ReviewDecision::Dismissed, vec![]).unwrap();
            assert_eq!(got, round);
            assert_eq!(path, format!("ai_docs/plans/retry/review-spec-{round}.md"));
            assert!(repo.path().join(path).is_file());
        }
        assert_eq!(review.header().unwrap().round, 3);
    }

    #[test]
    fn overlapping_writers_do_not_replace_review_notes() {
        let repo = repo();
        let review = Review::load(repo.path(), &args("docs/specs/retry.md", None, None)).unwrap();
        let first_round = review.round().unwrap();
        let second_round = review.round().unwrap();
        assert_eq!(first_round, second_round);
        let (_, first_path) = review
            .write_from(first_round, ReviewDecision::Approved, vec![])
            .unwrap();
        let first = std::fs::read_to_string(repo.path().join(&first_path)).unwrap();
        let (round, path) = review
            .write_from(second_round, ReviewDecision::Dismissed, vec![])
            .unwrap();
        assert_eq!(round, second_round + 1);
        assert!(repo.path().join(path).is_file());
        assert_eq!(
            std::fs::read_to_string(repo.path().join(first_path)).unwrap(),
            first
        );
    }

    #[test]
    fn story_29_the_notice_is_one_line_from_the_operator() {
        assert_eq!(
            notice(ReviewTarget::Map, 2, ReviewDecision::Approved, "p.md"),
            "[operator] NOTE: Review map round 2 is approved: p.md"
        );
    }
}
