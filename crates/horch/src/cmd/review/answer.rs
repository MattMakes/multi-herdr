use std::path::Path;
use std::process::ExitCode;

use anyhow::{bail, Result};
use clap::Args;
use horch_core::review::store::{active_reviews, ReviewStore, ThreadItem};
use horch_core::review::ReviewTarget;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::model::{Actor, EventKind};
use horch_core::taskledger::util::{self, About};

use super::{parse_target, record_on_run, repo_root, warn_unrecorded};

#[derive(Args)]
pub struct AnswerArgs {
    /// The question id, for example q1.
    id: String,
    /// The answer text.
    text: String,
    /// The plan slug. Default: the only active review of this repository.
    #[arg(long, value_name = "SLUG")]
    slug: Option<String>,
    /// The review target. Default: the only active review of this repository.
    #[arg(long, value_name = "spec|map", value_parser = parse_target)]
    target: Option<ReviewTarget>,
}

pub fn answer(ctx: &RuntimeContext, args: &AnswerArgs) -> Result<ExitCode> {
    let root = repo_root(&ctx.paths.current_dir()?);
    let at = u64::try_from(horch_core::clock::now().timestamp()).unwrap_or(0);
    let (store, item) = answer_in(&ctx.paths.state_root, &root, args, at)?;
    let line = format!(
        "Answered {} of review {}-{}: {}",
        item.id,
        store.slug,
        store.target,
        item.answer.unwrap_or_default()
    );
    println!("{line}");
    warn_unrecorded(record_answer(ctx, &root, &store.slug, &line));
    Ok(ExitCode::SUCCESS)
}

fn record_answer(ctx: &RuntimeContext, root: &Path, slug: &str, line: &str) -> Result<()> {
    record_on_run(ctx, root, slug, |conn, run| {
        let about = About {
            run: Some(&run.run_id),
            ..Default::default()
        };
        util::event(conn, &about, Actor::Orchestrator, EventKind::Answered, line)
    })
}

fn answer_in(
    state_root: &Path,
    repo: &Path,
    args: &AnswerArgs,
    at: u64,
) -> Result<(ReviewStore, ThreadItem)> {
    let store = pick(state_root, repo, args.slug.as_deref(), args.target)?;
    let item = store.answer(&args.id, &args.text, at)?;
    Ok((store, item))
}

fn pick(
    state_root: &Path,
    repo: &Path,
    slug: Option<&str>,
    target: Option<ReviewTarget>,
) -> Result<ReviewStore> {
    let mut matches: Vec<ReviewStore> = active_reviews(state_root, repo)?
        .into_iter()
        .filter(|store| slug.is_none_or(|slug| store.slug == slug))
        .filter(|store| target.is_none_or(|target| store.target == target))
        .collect();
    match matches.len() {
        0 => bail!(
            "no active review matches in {}; open one with horch review <FILE>, or check --slug and --target",
            repo.display()
        ),
        1 => Ok(matches.remove(0)),
        _ => bail!(
            "{} active reviews match: {}; give --slug and --target",
            matches.len(),
            names(&matches)
        ),
    }
}

fn names(stores: &[ReviewStore]) -> String {
    stores
        .iter()
        .map(|store| format!("{}-{}", store.slug, store.target))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::super::tests::LedgerWorld;
    use super::*;

    struct Fixture {
        state: tempfile::TempDir,
        repo: tempfile::TempDir,
    }

    fn fixture_with(reviews: &[(&str, ReviewTarget)]) -> Fixture {
        let f = Fixture {
            state: tempfile::tempdir().unwrap(),
            repo: tempfile::tempdir().unwrap(),
        };
        for (slug, target) in reviews {
            f.store(slug, *target).ask("overview", "Why?", 5).unwrap();
        }
        f
    }

    impl Fixture {
        fn store(&self, slug: &str, target: ReviewTarget) -> ReviewStore {
            ReviewStore::new(self.state.path(), self.repo.path(), slug, target)
        }

        fn answer(
            &self,
            id: &str,
            slug: Option<&str>,
            target: Option<ReviewTarget>,
        ) -> Result<(ReviewStore, ThreadItem)> {
            let args = AnswerArgs {
                id: id.into(),
                text: "Because.".into(),
                slug: slug.map(Into::into),
                target,
            };
            answer_in(self.state.path(), self.repo.path(), &args, 42)
        }
    }

    #[test]
    fn the_only_active_review_is_inferred_and_updated() {
        let f = fixture_with(&[("retry", ReviewTarget::Spec)]);
        let (store, item) = f.answer("q1", None, None).unwrap();
        assert_eq!(store.slug, "retry");
        assert_eq!(item.answer.as_deref(), Some("Because."));
        let thread = f.store("retry", ReviewTarget::Spec).thread().unwrap();
        assert_eq!(thread[0].answer.as_deref(), Some("Because."));
        assert_eq!(thread[0].answered_at, Some(42));
    }

    fn answer_retry(w: &LedgerWorld) {
        ReviewStore::new(
            &w.ctx.paths.state_root,
            &w.root,
            "retry",
            ReviewTarget::Spec,
        )
        .ask("overview", "Why?", 5)
        .unwrap();
        let args = AnswerArgs {
            id: "q1".into(),
            text: "Because.".into(),
            slug: None,
            target: None,
        };
        assert_eq!(answer(&w.ctx, &args).unwrap(), ExitCode::SUCCESS);
    }

    #[test]
    fn rf_g8_an_answer_is_an_event_of_the_matching_run() {
        let w = LedgerWorld::new(None);
        let run = w.run("retry", None);
        answer_retry(&w);
        assert_eq!(
            w.events(&run),
            [(
                "orchestrator".to_string(),
                "answered".to_string(),
                "Answered q1 of review retry-spec: Because.".to_string(),
                None
            )]
        );
    }

    #[test]
    fn rf_g8_an_answer_outside_a_run_writes_no_event() {
        let w = LedgerWorld::new(None);
        let other = w.run("other", None);
        answer_retry(&w);
        assert!(w.events(&other).is_empty());
    }

    #[test]
    fn no_active_review_is_an_actionable_error() {
        let f = fixture_with(&[]);
        let error = format!("{:#}", f.answer("q1", None, None).unwrap_err());
        assert!(error.contains("no active review"), "{error}");
        assert!(error.contains("horch review <FILE>"), "{error}");
    }

    #[test]
    fn a_sent_review_is_not_active() {
        let f = fixture_with(&[("retry", ReviewTarget::Spec)]);
        f.store("retry", ReviewTarget::Spec)
            .save_sent(&serde_json::json!({}))
            .unwrap();
        assert!(f.answer("q1", None, None).is_err());
    }

    #[test]
    fn two_active_reviews_need_the_slug_and_target() {
        let f = fixture_with(&[("retry", ReviewTarget::Spec), ("retry", ReviewTarget::Map)]);
        let error = format!("{:#}", f.answer("q1", None, None).unwrap_err());
        assert!(
            error.contains("2 active reviews match: retry-map, retry-spec"),
            "{error}"
        );
        assert!(error.contains("--slug and --target"), "{error}");
        let (store, _) = f.answer("q1", None, Some(ReviewTarget::Map)).unwrap();
        assert_eq!(store.target, ReviewTarget::Map);
        let spec = f.store("retry", ReviewTarget::Spec).thread().unwrap();
        assert_eq!(spec[0].answer, None);
    }

    #[test]
    fn a_slug_that_matches_nothing_is_an_error() {
        let f = fixture_with(&[("retry", ReviewTarget::Spec)]);
        assert!(f.answer("q1", Some("other"), None).is_err());
        assert!(f
            .answer("q1", Some("retry"), Some(ReviewTarget::Spec))
            .is_ok());
    }

    #[test]
    fn an_unknown_question_id_names_the_known_ids() {
        let f = fixture_with(&[("retry", ReviewTarget::Spec)]);
        let error = format!("{:#}", f.answer("q7", None, None).unwrap_err());
        assert!(
            error.contains("question 'q7' does not exist; the thread has q1"),
            "{error}"
        );
    }
}
