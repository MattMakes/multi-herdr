use std::io::{BufRead, IsTerminal};

use anyhow::{bail, Context, Result};
use clap::Args;
use horch_core::memory::lifecycle::{self, ReviewBatch};
use horch_core::memory::model::{
    MemoryError, MemoryFilter, MemoryRecord, MemoryStatus, RecallVerdict,
};
use horch_core::memory::store::MemoryStore;
use horch_core::runtime::RuntimeContext;

use super::format::{self, BatchView};
use super::{edit_of, ensure_run, open_store, print_json, scope, EditArgs, Scope};
use crate::cmd::taskledger::RunArg;
use crate::output;

#[derive(Args)]
pub struct ReviewArgs {
    #[command(flatten)]
    run: RunArg,
    /// Also review the book seed principles that wait for approval.
    #[arg(long)]
    seed: bool,
    /// Print the batch as JSON.
    #[arg(long)]
    json: bool,
    /// Mark a recall: --mark 12=helpful, harmless or harmful.
    #[arg(long, value_name = "RECALL=VERDICT")]
    mark: Vec<String>,
    /// Approve a proposal or a seed principle.
    #[arg(long, value_name = "ID")]
    approve: Vec<i64>,
    /// The older memory that the 1 approved or edited memory replaces.
    #[arg(long, value_name = "ID")]
    supersedes: Vec<i64>,
    /// Edit a proposal with --summary, --body or --context, then approve it.
    #[arg(long, value_name = "ID")]
    edit: Option<i64>,
    #[command(flatten)]
    fields: EditArgs,
    /// Reject a proposal: --reject 7="duplicate of 3".
    #[arg(long, value_name = "ID=REASON")]
    reject: Vec<String>,
    /// Retire a memory: --retire 7="the code moved".
    #[arg(long, value_name = "ID=REASON")]
    retire: Vec<String>,
    /// Keep a never-recalled memory for 10 more runs.
    #[arg(long, value_name = "ID")]
    keep: Vec<i64>,
    /// Confirm that a flagged memory still holds.
    #[arg(long, value_name = "ID")]
    reconfirm: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Mark(i64, RecallVerdict),
    Approve(i64),
    Edit(i64),
    Reject(i64, String),
    Retire(i64, String),
    Keep(i64),
    Reconfirm(i64),
}

pub(super) fn review(ctx: &RuntimeContext, args: &ReviewArgs) -> Result<()> {
    let scope = scope(ctx, &args.run)?;
    if scope.run.is_none() {
        bail!("horch memory review needs a run; name one with --run <slug>");
    }
    let actions = actions(args)?;
    let mut store = open_store(ctx)?;
    ensure_run(&mut store, &scope)?;
    if !actions.is_empty() {
        return apply_all(&store, &scope, args, &actions);
    }
    let pending = Pending::load(&store, &scope, args.seed)?;
    if args.json {
        return print_json(&format::batch_json(&pending.view()));
    }
    if std::io::stdin().is_terminal() {
        return interactive(&store, &scope, args, &pending);
    }
    output::print(&format::batch_text(&pending.view()));
    Ok(())
}

fn actions(args: &ReviewArgs) -> Result<Vec<Action>> {
    let mut out = Vec::new();
    for raw in &args.mark {
        let (id, verdict) = pair(raw, "--mark")?;
        out.push(Action::Mark(id, RecallVerdict::parse(&verdict)?));
    }
    out.extend(args.approve.iter().map(|&id| Action::Approve(id)));
    out.extend(args.edit.map(Action::Edit));
    for raw in &args.reject {
        let (id, reason) = pair(raw, "--reject")?;
        out.push(Action::Reject(id, reason));
    }
    for raw in &args.retire {
        let (id, reason) = pair(raw, "--retire")?;
        out.push(Action::Retire(id, reason));
    }
    out.extend(args.keep.iter().map(|&id| Action::Keep(id)));
    out.extend(args.reconfirm.iter().map(|&id| Action::Reconfirm(id)));
    check_supersedes(args)?;
    Ok(out)
}

fn check_supersedes(args: &ReviewArgs) -> Result<(), MemoryError> {
    let approvals = args.approve.len() + usize::from(args.edit.is_some());
    if !args.supersedes.is_empty() && approvals != 1 {
        return Err(MemoryError::Validation(format!(
            "--supersedes needs exactly 1 --approve or --edit, not {approvals}"
        )));
    }
    Ok(())
}

fn pair(raw: &str, flag: &str) -> Result<(i64, String), MemoryError> {
    let refused = || MemoryError::Validation(format!("{flag} '{raw}' is not <id>=<text>"));
    let (id, rest) = raw.split_once('=').ok_or_else(refused)?;
    let id = id.trim().parse().map_err(|_| refused())?;
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(refused());
    }
    Ok((id, rest.to_string()))
}

fn apply_all(
    store: &MemoryStore,
    scope: &Scope,
    args: &ReviewArgs,
    actions: &[Action],
) -> Result<()> {
    for action in actions {
        output::println(&apply(store, scope, args, action)?);
    }
    Ok(())
}

fn apply(store: &MemoryStore, scope: &Scope, args: &ReviewArgs, action: &Action) -> Result<String> {
    let root = &scope.root;
    let record = match action {
        Action::Mark(id, verdict) => {
            return Ok(format::mark_line(&lifecycle::mark_recall(
                store, *id, *verdict, None,
            )?))
        }
        Action::Approve(id) => lifecycle::approve_proposal(store, *id, root, &args.supersedes)?,
        Action::Edit(id) => {
            let edit = edit_of(store, *id, &args.fields)?;
            lifecycle::edit_and_approve_proposal(store, *id, &edit, root, &args.supersedes)?
        }
        Action::Reject(id, reason) => lifecycle::reject_proposal(store, *id, reason)?,
        Action::Retire(id, reason) => lifecycle::retire_memory(store, *id, reason)?,
        Action::Keep(id) => lifecycle::keep_never_recalled(store, *id)?,
        Action::Reconfirm(id) => lifecycle::reconfirm_memory(store, *id, root)?,
    };
    Ok(changed_line(&record))
}

fn changed_line(record: &MemoryRecord) -> String {
    format!(
        "Memory {} is now {}: {}",
        record.memory_id,
        record.status.as_str(),
        record.summary
    )
}

struct Pending {
    batch: ReviewBatch,
    needs_recheck: Vec<MemoryRecord>,
    seed: Option<Vec<MemoryRecord>>,
}

impl Pending {
    fn load(store: &MemoryStore, scope: &Scope, seed: bool) -> Result<Pending> {
        let run = scope.run.as_ref().context("the review has no run")?;
        let batch = lifecycle::pending_review_batch(store, &run.run_id, &scope.project_key)?;
        let needs_recheck = store.list(&MemoryFilter {
            status: Some(MemoryStatus::NeedsRecheck),
            project_key: Some(scope.project_key.clone()),
            kind: None,
        })?;
        let seed = match seed {
            true => Some(store.list(&MemoryFilter {
                status: Some(MemoryStatus::SeedPending),
                ..MemoryFilter::default()
            })?),
            false => None,
        };
        Ok(Pending {
            batch,
            needs_recheck,
            seed,
        })
    }

    fn view(&self) -> BatchView<'_> {
        BatchView {
            batch: &self.batch,
            needs_recheck: &self.needs_recheck,
            seed: self.seed.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Recall,
    Proposal,
    NeverRecalled,
    Recheck,
    Seed,
}

impl Item {
    fn choices(self) -> &'static str {
        match self {
            Item::Recall => "helpful | harmless | harmful | skip",
            Item::Proposal | Item::Seed => "approve | reject <reason> | skip",
            Item::NeverRecalled => "keep | retire <reason> | skip",
            Item::Recheck => "reconfirm | retire <reason> | skip",
        }
    }
}

struct Question {
    item: Item,
    id: i64,
    text: String,
}

fn questions(pending: &Pending) -> Vec<Question> {
    let b = &pending.batch;
    let ask = |item, id, text: String| Question { item, id, text };
    let mut out: Vec<Question> = b
        .unmarked_recalls
        .iter()
        .map(|r| {
            let text = format!(
                "Recall {}: memory {} in task {}",
                r.recall_id, r.memory_id, r.task_id
            );
            ask(Item::Recall, r.recall_id, text)
        })
        .collect();
    out.extend(records(Item::Proposal, &b.proposals));
    out.extend(b.never_recalled.iter().map(|n| {
        let text = format!("Never recalled in 10 runs: {} {}", n.memory_id, n.summary);
        ask(Item::NeverRecalled, n.memory_id, text)
    }));
    out.extend(records(Item::Recheck, &pending.needs_recheck));
    out.extend(records(
        Item::Seed,
        pending.seed.as_deref().unwrap_or_default(),
    ));
    out
}

fn records(item: Item, records: &[MemoryRecord]) -> impl Iterator<Item = Question> + '_ {
    records.iter().map(move |m| Question {
        item,
        id: m.memory_id,
        text: format::record_line(m),
    })
}

fn answer(item: Item, id: i64, line: &str) -> Option<Option<Action>> {
    let line = line.trim();
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim().to_string();
    let action = match (item, word) {
        (_, "" | "skip") => return Some(None),
        (Item::Recall, verdict) => Action::Mark(id, RecallVerdict::parse(verdict).ok()?),
        (Item::Proposal | Item::Seed, "approve") => Action::Approve(id),
        (Item::Proposal | Item::Seed, "reject") if !rest.is_empty() => Action::Reject(id, rest),
        (Item::NeverRecalled, "keep") => Action::Keep(id),
        (Item::NeverRecalled | Item::Recheck, "retire") if !rest.is_empty() => {
            Action::Retire(id, rest)
        }
        (Item::Recheck, "reconfirm") => Action::Reconfirm(id),
        _ => return None,
    };
    Some(Some(action))
}

fn interactive(
    store: &MemoryStore,
    scope: &Scope,
    args: &ReviewArgs,
    pending: &Pending,
) -> Result<()> {
    let questions = questions(pending);
    if questions.is_empty() {
        output::println("Nothing to review.");
        return Ok(());
    }
    let mut lines = std::io::stdin().lock().lines();
    for q in &questions {
        let Some(action) = ask(q, &mut lines)? else {
            continue;
        };
        output::println(&apply(store, scope, args, &action)?);
    }
    Ok(())
}

fn ask(
    q: &Question,
    lines: &mut impl Iterator<Item = std::io::Result<String>>,
) -> Result<Option<Action>> {
    loop {
        output::print(&format!("{}\n  {}? ", q.text, q.item.choices()));
        let Some(line) = lines.next() else {
            return Ok(None);
        };
        match answer(q.item, q.id, &line?) {
            Some(action) => return Ok(action),
            None => output::println(&format!("Answer with 1 of: {}", q.item.choices())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, pair, Action, Item};
    use horch_core::memory::model::RecallVerdict;

    #[test]
    fn answers_map_to_actions_for_their_item() {
        assert_eq!(
            answer(Item::Recall, 4, "harmful"),
            Some(Some(Action::Mark(4, RecallVerdict::Harmful)))
        );
        assert_eq!(answer(Item::Recall, 4, "approve"), None);
        assert_eq!(
            answer(Item::Proposal, 2, "approve"),
            Some(Some(Action::Approve(2)))
        );
        assert_eq!(answer(Item::Proposal, 2, "reject"), None);
        assert_eq!(
            answer(Item::Seed, 2, "reject  not ours "),
            Some(Some(Action::Reject(2, "not ours".into())))
        );
        assert_eq!(
            answer(Item::NeverRecalled, 3, "keep"),
            Some(Some(Action::Keep(3)))
        );
        assert_eq!(
            answer(Item::Recheck, 3, "reconfirm"),
            Some(Some(Action::Reconfirm(3)))
        );
        assert_eq!(answer(Item::Recheck, 3, ""), Some(None));
        assert_eq!(answer(Item::Recheck, 3, "skip"), Some(None));
    }

    #[test]
    fn pairs_need_an_id_and_text() {
        assert_eq!(
            pair("7=dup of 3", "--reject").unwrap(),
            (7, "dup of 3".into())
        );
        assert!(pair("7", "--reject").is_err());
        assert!(pair("x=y", "--reject").is_err());
        assert!(pair("7=", "--reject").is_err());
    }
}
