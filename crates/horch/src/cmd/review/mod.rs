use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use horch_core::digest;
use horch_core::execution::lifecycle::ReportStatus;
use horch_core::fsx;
use horch_core::messaging::post::{self, EventBy, Line, Sender};
use horch_core::review::resolve::{resolve_slug, resolve_target};
use horch_core::review::{ReviewDecision, ReviewTarget};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::evidence::{self, NewRunFile};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, EventKind, RunFileKind, RunStatus};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::{self, util};
use rusqlite::Connection;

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
    /// Print the link that opens the page for writing 1 time, and do not open a browser.
    #[arg(long)]
    no_open: bool,
    /// The local port of the page. Default: a free port.
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,
}

impl ReviewArgs {
    pub fn only_checks(&self) -> bool {
        matches!(self.command, Some(ReviewCommand::Check(_)))
    }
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
    let outlets = outlets(ctx, &doc);
    let running = server::start(doc, &ctx.paths.state_root, args.port.unwrap_or(0), outlets)?;
    let link = running.write_link();
    let shown = if args.no_open { link } else { &running.url() };
    println!("{shown}");
    std::io::Write::flush(&mut std::io::stdout())?;
    if !args.no_open {
        if let Err(error) = super::telemetry::open_in_browser(ctx, link) {
            eprintln!("horch review: the browser did not open ({error:#}); open {link}");
        }
    }
    running.wait();
    Ok(ExitCode::SUCCESS)
}

fn outlets(ctx: &RuntimeContext, doc: &server::Doc) -> server::Outlets {
    let (question, verdict, ledger) = (ctx.clone(), ctx.clone(), ctx.clone());
    let (root, slug) = (doc.root.clone(), doc.slug.clone());
    server::Outlets {
        question: Box::new(move |line: &str| {
            sent(post::send(&question, &from_operator(line, EventBy::Post)))
        }),
        verdict: Box::new(move |line: &str| {
            sent(post::send(&verdict, &from_operator(line, EventBy::Caller)))
        }),
        record_verdict: Box::new(move |notes: &Path, line: &str| {
            warn_unrecorded(record_verdict(&ledger, &root, &slug, notes, line));
        }),
    }
}

fn warn_unrecorded(recorded: Result<()>) {
    if let Err(error) = recorded {
        eprintln!("horch review: the task ledger has no record of this ({error:#})");
    }
}

fn record_verdict(
    ctx: &RuntimeContext,
    root: &Path,
    slug: &str,
    notes: &Path,
    line: &str,
) -> Result<()> {
    let bytes = std::fs::read(notes).with_context(|| format!("reading {}", notes.display()))?;
    let notes = notes.canonicalize()?;
    record_on_run(ctx, root, slug, |conn, run| {
        conn.execute(
            "INSERT INTO events (at, run_id, actor, kind, text, ref_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                util::now(),
                run.run_id,
                Actor::Operator.as_str(),
                EventKind::Note.as_str(),
                line,
                notes.to_string_lossy()
            ],
        )?;
        evidence::record_run_file(
            conn,
            &NewRunFile {
                run_id: &run.run_id,
                task_id: None,
                worker_id: None,
                kind: RunFileKind::ReviewNotes,
                original_path: &notes,
                evidence_path: None,
                sha256: &digest::sha256_bytes(&bytes).hex(),
            },
        )?;
        Ok(())
    })
}

fn record_on_run(
    ctx: &RuntimeContext,
    root: &Path,
    slug: &str,
    write: impl FnOnce(&Connection, &Run) -> Result<()>,
) -> Result<()> {
    let Some(mut store) = taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    let root = Git::new(&ctx.bins.harness.git)
        .main_root(root)
        .unwrap_or_else(|| root.to_path_buf());
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str());
    store.immediate(|tx| match matching_run(tx, &root, slug, workspace)? {
        Some(run) => write(tx, &run),
        None => Ok(()),
    })
}

fn matching_run(
    conn: &Connection,
    root: &Path,
    slug: &str,
    workspace: Option<&str>,
) -> Result<Option<Run>> {
    let mut active = runs::of_project(conn, root)?;
    active.retain(|run| run.status == RunStatus::Active.as_str());
    let of_workspace = || {
        let own = active
            .iter()
            .filter(|run| workspace.is_some() && run.workspace_id.as_deref() == workspace)
            .collect();
        runs::planned_first(own).first().copied()
    };
    let run = active.iter().find(|run| run.slug == slug);
    Ok(run.or_else(of_workspace).cloned())
}

fn notice(target: ReviewTarget, round: u32, decision: ReviewDecision, path: &str) -> String {
    format!("[{OPERATOR}] NOTE: Review {target} round {round} is {decision}: {path}")
}

fn from_operator(text: &str, event: EventBy) -> Line<'_> {
    Line {
        from: Sender::Role(OPERATOR),
        to: "orchestrator",
        text,
        event,
    }
}

fn sent(told: Result<ReportStatus>) -> bool {
    match told {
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
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::Store;

    pub(super) type EventRow = (String, String, String, Option<String>);

    pub(super) struct LedgerWorld {
        pub(super) ctx: RuntimeContext,
        pub(super) root: PathBuf,
        store: Store,
        _home: tempfile::TempDir,
    }

    impl LedgerWorld {
        pub(super) fn new(workspace: Option<&str>) -> LedgerWorld {
            let home = tempfile::tempdir().unwrap();
            let root = home.path().canonicalize().unwrap().join("repo");
            std::fs::create_dir_all(root.join("docs/specs")).unwrap();
            let ledger = home.path().join("ledger.sqlite3");
            let mut env = MapEnv {
                exe: Some("/usr/bin/true".into()),
                ..MapEnv::new(&root)
                    .with("HORCH_HERDR_BIN", "/usr/bin/false")
                    .with("HOME", home.path().to_str().unwrap())
                    .with(
                        "HORCH_STATE_DIR",
                        home.path().join("state").to_str().unwrap(),
                    )
                    .with("HORCH_LEDGER_DB", ledger.to_str().unwrap())
            };
            if let Some(workspace) = workspace {
                env = env.with("HORCH_WORKSPACE_ID", workspace);
            }
            LedgerWorld {
                ctx: RuntimeContext::from_env(&env).unwrap(),
                root,
                store: Store::open(&ledger).unwrap(),
                _home: home,
            }
        }

        pub(super) fn run(&self, slug: &str, workspace: Option<&str>) -> Run {
            let new = NewRun {
                slug: slug.into(),
                workspace_id: workspace.map(Into::into),
                ..Default::default()
            };
            runs::create(self.store.conn(), &self.root, &new).unwrap()
        }

        pub(super) fn events(&self, run: &Run) -> Vec<EventRow> {
            let mut stmt = self
                .store
                .conn()
                .prepare(
                    "SELECT actor, kind, text, ref_path FROM events
                     WHERE run_id = ?1 AND kind <> 'run_created' ORDER BY event_id",
                )
                .unwrap();
            stmt.query_map([&run.run_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
        }

        pub(super) fn run_files(&self, run: &Run) -> Vec<(String, String, String)> {
            let mut stmt = self
                .store
                .conn()
                .prepare("SELECT kind, original_path, sha256 FROM run_files WHERE run_id = ?1")
                .unwrap();
            stmt.query_map([&run.run_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        }

        fn matching(&self, slug: &str, workspace: Option<&str>) -> Option<String> {
            matching_run(self.store.conn(), &self.root, slug, workspace)
                .unwrap()
                .map(|run| run.slug)
        }
    }

    #[test]
    fn rf_g8_a_review_matches_the_run_of_its_slug_then_the_run_of_the_workspace() {
        let w = LedgerWorld::new(None);
        w.run("retry", Some("w1"));
        w.run("solo-typo", Some("w2"));
        w.run("board", Some("w2"));
        let matches = [
            (("retry", Some("w2")), Some("retry")),
            (("other", Some("w2")), Some("board")),
            (("other", Some("w3")), None),
            (("other", None), None),
        ];
        for ((slug, workspace), want) in matches {
            assert_eq!(
                w.matching(slug, workspace).as_deref(),
                want,
                "{slug} in {workspace:?}"
            );
        }
    }

    #[test]
    fn rf_g8_a_review_never_matches_a_closed_run() {
        let w = LedgerWorld::new(None);
        let run = w.run("retry", Some("w1"));
        runs::close(w.store.conn(), &run.run_id, RunStatus::Done).unwrap();
        assert_eq!(w.matching("retry", Some("w1")), None);
    }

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
