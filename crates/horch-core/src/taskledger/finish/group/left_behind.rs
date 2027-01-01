use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use rusqlite::Connection;

use super::{branch_commits, group_members, run_branch, BranchCommit, GroupMember, GroupStopped};
use crate::taskledger::git::{is_covered, Git};
use crate::taskledger::model::{Actor, EventKind, StepName, TaskStatus};
use crate::taskledger::runs::Run;
use crate::taskledger::tasks::Task;
use crate::taskledger::util::{self, About};
use crate::workspace::paneshell::shell_word;

const SHA_CHARS: usize = 12;

#[derive(Debug, Clone, Default)]
pub struct WithCancelled {
    pub names: Vec<String>,
    pub reason: String,
}

impl WithCancelled {
    pub(super) fn require_reason(&self) -> Result<()> {
        if !self.names.is_empty() && self.reason.trim().is_empty() {
            bail!("work of a cancelled task lands only with a reason");
        }
        Ok(())
    }

    fn accepts(&self, commit: &LeftCommit) -> bool {
        self.names.iter().any(|name| match &commit.by {
            Some(task) => task.short().eq_ignore_ascii_case(name),
            None => name.len() >= SHA_CHARS && commit.sha.starts_with(name.as_str()),
        })
    }
}

struct LeftCommit {
    by: Option<Task>,
    sha: String,
    files: Vec<String>,
}

impl LeftCommit {
    fn short_sha(&self) -> &str {
        &self.sha[..SHA_CHARS.min(self.sha.len())]
    }

    fn name(&self) -> String {
        match &self.by {
            Some(task) => task.short(),
            None => self.short_sha().to_string(),
        }
    }
}

#[derive(Default)]
pub(crate) struct LeftBehind {
    group: String,
    worktree: PathBuf,
    commits: Vec<LeftCommit>,
    uncommitted: Vec<(Option<Task>, String)>,
}

impl LeftBehind {
    pub(crate) fn of(conn: &Connection, git: &Git, run: &Run, group: &str) -> Result<LeftBehind> {
        let members = group_members(conn, &run.run_id, group)?;
        let open = members.iter().filter(|m| !is_ended(m));
        let worktree = open.filter_map(|m| m.membership.as_ref()).next();
        let worktree = worktree.map(|m| PathBuf::from(&m.worktree.path));
        let has_dropped = members.iter().any(is_dropped);
        let Some(dir) = worktree.filter(|dir| has_dropped && dir.exists()) else {
            return Ok(LeftBehind::default());
        };
        let run_branch = run_branch(run)?;
        Ok(LeftBehind {
            group: group.to_string(),
            commits: commits_left(git, &dir, run_branch, &members)?,
            uncommitted: uncommitted_left(git, &dir, &members)?,
            worktree: dir,
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.commits.is_empty() && self.uncommitted.is_empty()
    }

    pub(super) fn require_consent(
        self,
        conn: &Connection,
        closer: &Task,
        consent: &WithCancelled,
    ) -> Result<()> {
        let is_accepted = |c: &LeftCommit| consent.accepts(c);
        if self.uncommitted.is_empty() && self.commits.iter().all(is_accepted) {
            return self.record(conn, closer, consent.reason.trim());
        }
        let left = LeftBehind {
            commits: self
                .commits
                .into_iter()
                .filter(|c| !is_accepted(c))
                .collect(),
            ..self
        };
        Err(GroupStopped {
            step: StepName::Land.as_str().to_string(),
            message: left.text(usize::MAX),
            hooks: Vec::new(),
        }
        .into())
    }

    fn record(&self, conn: &Connection, closer: &Task, reason: &str) -> Result<()> {
        for commit in &self.commits {
            let task = commit.by.as_ref().unwrap_or(closer);
            let about = About {
                run: Some(&task.run_id),
                task: Some(&task.task_id),
                worker: None,
            };
            let text = format!(
                "the orchestrator lets group {} land commit {} ({}): {reason}",
                self.group,
                commit.short_sha(),
                commit.files.join(", ")
            );
            util::event(conn, &about, Actor::Orchestrator, EventKind::Note, &text)?;
        }
        Ok(())
    }

    pub(crate) fn text(&self, most: usize) -> String {
        let mut left: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for commit in &self.commits {
            let files = first(&commit.files, most);
            let what = format!("commit {} ({files})", commit.short_sha());
            left.entry(owner(commit.by.as_ref()))
                .or_default()
                .push(what);
        }
        for (by, file) in &self.uncommitted {
            let what = format!("{file} (not committed)");
            left.entry(owner(by.as_ref())).or_default().push(what);
        }
        let left: Vec<String> = left
            .iter()
            .map(|(by, what)| format!("{by}: {}", first(what, most)))
            .collect();
        format!(
            "Group {} holds work of no finished member, so nothing lands. {}. \
             The orchestrator decides, and a worker sends this text in a QUESTION:. {}",
            self.group,
            left.join(". "),
            self.ways()
        )
    }

    fn ways(&self) -> String {
        let dir = self.worktree.display();
        let mut ways = Vec::new();
        if !self.uncommitted.is_empty() {
            ways.push(format!(
                "Files that are not committed: a member of the group commits them, or moves them out of {dir}. horch deletes none."
            ));
        }
        if !self.commits.is_empty() {
            let names: BTreeSet<String> = self.commits.iter().map(LeftCommit::name).collect();
            let flags: Vec<String> = names
                .iter()
                .map(|name| format!("--with-cancelled {name}"))
                .collect();
            ways.push(format!(
                "Commits: a member of the group reverts them in {dir}, or the orchestrator lands them too with horch ledger group land {} {} --reason \"<why>\".",
                shell_word(&self.group),
                flags.join(" ")
            ));
        }
        ways.join(" ")
    }
}

fn owner(task: Option<&Task>) -> String {
    match task {
        Some(task) => format!("{} ({})", task.short(), task.status),
        None => "unknown author".to_string(),
    }
}

fn first(items: &[String], most: usize) -> String {
    let shown = items[..most.min(items.len())].join(", ");
    match items.len().saturating_sub(most) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

fn is_ended(member: &GroupMember) -> bool {
    member.is_settled() && !member.is_ready()
}

fn is_dropped(member: &GroupMember) -> bool {
    member.membership.is_some() && member.task.status == TaskStatus::Cancelled.as_str()
}

fn commits_left(
    git: &Git,
    dir: &Path,
    run_branch: &str,
    members: &[GroupMember],
) -> Result<Vec<LeftCommit>> {
    let base = git.run(dir, &["merge-base", run_branch, "HEAD"])?;
    let lands = paths(
        git,
        dir,
        &["diff", "--name-only", "--no-renames", "-z", &base, "HEAD"],
    )?;
    let mut left = Vec::new();
    for commit in branch_commits(git, dir, run_branch)? {
        let by = match author(&commit, members) {
            Some(member) if !is_dropped(member) => continue,
            by => by.map(|m| m.task.clone()),
        };
        let mut files = commit.paths;
        files.retain(|path| lands.contains(path));
        if !files.is_empty() {
            let sha = commit.sha;
            left.push(LeftCommit { by, sha, files });
        }
    }
    Ok(left)
}

fn author<'m>(commit: &BranchCommit, members: &'m [GroupMember]) -> Option<&'m GroupMember> {
    let recorded = members.iter().find(|m| m.recorded.contains(&commit.sha));
    recorded.or_else(|| only_kind(members.iter().filter(|m| m.covers(commit))))
}

fn only_kind<'m>(members: impl Iterator<Item = &'m GroupMember>) -> Option<&'m GroupMember> {
    let members: Vec<&GroupMember> = members.collect();
    let last = members.last()?;
    let is_same_kind = |m: &&GroupMember| is_dropped(m) == is_dropped(last);
    members.iter().all(is_same_kind).then_some(*last)
}

fn uncommitted_left(
    git: &Git,
    dir: &Path,
    members: &[GroupMember],
) -> Result<Vec<(Option<Task>, String)>> {
    let mut files = paths(
        git,
        dir,
        &["diff", "--name-only", "--no-renames", "-z", "HEAD"],
    )?;
    let untracked = ["ls-files", "--others", "--exclude-standard", "-z"];
    files.extend(paths(git, dir, &untracked)?);
    let owns = |m: &&GroupMember, file: &str| m.membership.is_some() && is_covered(file, &m.own);
    let is_of_a_finished_member =
        |file: &String| members.iter().any(|m| !is_ended(m) && owns(&m, file));
    Ok(files
        .into_iter()
        .filter(|file| !is_of_a_finished_member(file))
        .map(|file| {
            let by = members.iter().rfind(|m| is_dropped(m) && owns(m, &file));
            (by.map(|m| m.task.clone()), file)
        })
        .collect())
}

fn paths(git: &Git, dir: &Path, args: &[&str]) -> Result<BTreeSet<String>> {
    let listed = git.run(dir, args)?;
    Ok(listed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}
