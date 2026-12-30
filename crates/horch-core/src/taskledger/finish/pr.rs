use std::ops::Range;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use super::group::Part;
use super::prnote::{self, PrNote, PrText};
use super::{land, locks, worktree_of, Ctx, Outcome};
use crate::taskledger::gh::{self, Fault};
use crate::taskledger::git::Git;
use crate::taskledger::model::{Actor, EventKind, TaskStatus};
use crate::taskledger::runs;
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, Task};
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::Worker;

fn gh(git: &Git, bin: &Path, dir: &Path, args: &[&str]) -> Result<String> {
    gh::run(git, bin, dir, args).map_err(|fault| advise(fault, "horch ledger finish"))
}

fn advise(fault: Fault, again: &str) -> anyhow::Error {
    let first = match fault {
        Fault::Missing(_) => ": install GitHub CLI and run gh auth login, then",
        Fault::Failed { .. } => ". Check gh auth status, then",
        Fault::TimedOut { .. } => ". Check the network, then",
        Fault::NotRun(e) => return e.context("running gh"),
    };
    anyhow::anyhow!("{fault}{first} run {again} again")
}

const SAFE_BODY_BYTES: usize = 250_000;
const OPEN_MARKER: &str = "<!-- horch:task ";
const REVIEWS: &str = "reviews";

fn markers(short: &str) -> (String, String) {
    (
        format!("{OPEN_MARKER}{short} -->"),
        format!("<!-- /horch:task {short} -->"),
    )
}

pub fn with_section(body: &str, short: &str, section: &str) -> String {
    let (open, close) = markers(short);
    let block = format!("{open}\n{}\n{close}", section.trim_end());
    if let Some(old) = section_range(body, short) {
        return format!("{}{}{}", &body[..old.start], block, &body[old.end..]);
    }
    if let Some(end) = end_of_sections(body) {
        return format!("{}\n\n{}{}", &body[..end], block, &body[end..]);
    }
    if body.trim().is_empty() {
        block
    } else {
        format!("{}\n\n{}", body.trim_end(), block)
    }
}

fn section_range(body: &str, short: &str) -> Option<Range<usize>> {
    let (open, close) = markers(short);
    let (start, end) = (body.find(&open)?, body.find(&close)?);
    (start < end).then(|| start..end + close.len())
}

fn end_of_sections(body: &str) -> Option<usize> {
    let last = body.rfind("<!-- /horch:task ")?;
    let close = body[last..].find("-->")?;
    Some(last + close + "-->".len())
}

fn within_limit(mut body: String, current: &str, siblings: &[String]) -> String {
    let (siblings, earlier): (Vec<String>, Vec<String>) = section_names(&body)
        .into_iter()
        .filter(|name| name != current && name != REVIEWS)
        .partition(|name| siblings.contains(name));
    for names in [earlier, siblings] {
        for shorten in [to_first_paragraph, to_title] {
            for name in &names {
                if body.len() <= SAFE_BODY_BYTES {
                    return body;
                }
                if let Some(section) = section_in(&body, name) {
                    body = with_section(&body, name, &shorten(section));
                }
            }
        }
    }
    body
}

fn section_names(body: &str) -> Vec<String> {
    body.split(OPEN_MARKER)
        .skip(1)
        .filter_map(|rest| Some(rest.split_once(" -->")?.0.to_string()))
        .collect()
}

fn section_in<'a>(body: &'a str, short: &str) -> Option<&'a str> {
    let (open, close) = markers(short);
    let block = &body[section_range(body, short)?];
    Some(block[open.len()..block.len() - close.len()].trim())
}

fn to_first_paragraph(section: &str) -> String {
    let changes = "#### What changes";
    let mut after = section.lines().skip_while(|line| line.trim() != changes);
    match after.next() {
        Some(_) => {
            let paragraph = first_paragraph(after);
            title_and_issue(section, &format!("\n\n{changes}\n\n{paragraph}"))
        }
        None => to_title(section),
    }
}

fn to_title(section: &str) -> String {
    title_and_issue(section, "")
}

fn title_and_issue(section: &str, between: &str) -> String {
    let title = section.lines().next().unwrap_or_default();
    let issue = section
        .lines()
        .last()
        .filter(|line| line.starts_with("Closes #"))
        .map_or_else(String::new, |line| format!("\n\n{line}"));
    format!("{title}{between}{issue}")
}

fn first_paragraph<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut in_code_block = false;
    let paragraph: Vec<&str> = lines
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| {
            in_code_block ^= line.trim_start().starts_with("```");
            in_code_block || !line.trim().is_empty()
        })
        .collect();
    paragraph.join("\n")
}

#[derive(Deserialize)]
struct PrView {
    body: String,
    #[serde(rename = "headRefOid")]
    head: String,
}

fn landed_commit(cx: &Ctx<'_>, run_branch: &str) -> Result<String> {
    match cx.worktree.clone() {
        Some(w) => w.landed_commit.context("the task has not landed"),
        None => cx.tools.git.rev(&cx.root, run_branch),
    }
}

struct Section<'a> {
    task: &'a Task,
    note: PrNote,
}

struct RunText<'a> {
    sections: Vec<Section<'a>>,
    missed_reviews: Option<String>,
}

impl RunText<'_> {
    fn written_into(&self, body: &str, cx: &Ctx<'_>) -> String {
        let body = self.sections.iter().fold(body.to_string(), |body, s| {
            with_section(&body, &s.task.short(), &section_text(cx, s))
        });
        let body = match &self.missed_reviews {
            Some(notice) => with_section(&body, REVIEWS, notice),
            None => body,
        };
        let landed: Vec<String> = self.sections.iter().map(|s| s.task.short()).collect();
        within_limit(body, &cx.task.short(), &landed)
    }
}

fn missed_reviews(store: &Store, run: &runs::Run, landed: &[&Task]) -> Result<Option<String>> {
    if run.reviews_code() {
        return Ok(None);
    }
    let missed = tasks::of_run(store.conn(), &run.run_id)?
        .iter()
        .filter(|t| t.asks_for_review())
        .filter(|t| {
            t.status == TaskStatus::Done.as_str() || landed.iter().any(|l| l.task_id == t.task_id)
        })
        .count();
    let noun = match missed {
        0 => return Ok(None),
        1 => "task",
        _ => "tasks",
    };
    Ok(Some(format!(
        "{missed} {noun} of this run asked for a code review and got none, because the run has no `code-sweep` step."
    )))
}

fn shorts<'a>(tasks: impl IntoIterator<Item = &'a Task>) -> String {
    let shorts: Vec<String> = tasks.into_iter().map(Task::short).collect();
    shorts.join(", ")
}

struct Branches {
    run: String,
    base: String,
}

impl Branches {
    fn of(run: &runs::Run) -> Result<Branches> {
        Ok(Branches {
            run: run
                .run_branch
                .clone()
                .context("the run has no run branch")?,
            base: run
                .base_branch
                .clone()
                .context("the run has no main branch")?,
        })
    }
}

fn body_file(cx: &Ctx<'_>, body: &str) -> Result<String> {
    let file = cx.evidence_dir.join(format!("{}-pr-body.md", cx.seq));
    std::fs::write(&file, body).with_context(|| format!("writing {}", file.display()))?;
    Ok(file.to_string_lossy().into_owned())
}

fn create_pr(
    store: &Store,
    cx: &Ctx<'_>,
    run: &runs::Run,
    branches: &Branches,
    text: &RunText<'_>,
) -> Result<i64> {
    let first = text.sections.first();
    let summary = first.map_or_else(String::new, |s| s.note.markdown("##"));
    let body = text.written_into(&summary, cx);
    let title = prnote::public_title(run.title.as_deref().unwrap_or(&cx.task.title));
    let file = body_file(cx, &body)?;
    let url = gh::create_pr(
        &cx.tools.git,
        &cx.tools.gh,
        &cx.root,
        &branches.run,
        Some(&branches.base),
        &[&format!("--title={title}"), "--body-file", &file],
    )
    .map_err(|fault| advise(fault, "horch ledger finish"))?;
    let url = url.lines().last().unwrap_or_default().trim().to_string();
    let n: i64 = url
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .parse()
        .ok()
        .with_context(|| format!("gh pr create printed no PR URL: {url}"))?;
    runs::set_pr(store.conn(), &run.run_id, n, &url)?;
    Ok(n)
}

fn pr_number(store: &Store, cx: &Ctx<'_>, branches: &Branches, text: &RunText<'_>) -> Result<i64> {
    let run = runs::get(store.conn(), &cx.run.run_id)?;
    match run.pr_number {
        Some(n) => Ok(n),
        None => create_pr(store, cx, &run, branches, text),
    }
}

fn sync_pr_body(
    store: &Store,
    cx: &Ctx<'_>,
    branches: &Branches,
    text: &RunText<'_>,
) -> Result<(String, PrView)> {
    let n = pr_number(store, cx, branches, text)?.to_string();
    let n = n.as_str();
    let view: PrView = serde_json::from_str(&gh(
        &cx.tools.git,
        &cx.tools.gh,
        &cx.root,
        &["pr", "view", n, "--json", "body,headRefOid"],
    )?)
    .context("reading gh pr view --json body,headRefOid")?;
    let body = text.written_into(&view.body, cx);
    if body != view.body {
        let file = body_file(cx, &body)?;
        gh(
            &cx.tools.git,
            &cx.tools.gh,
            &cx.root,
            &["pr", "edit", n, "--body-file", &file],
        )?;
    }
    for section in &text.sections {
        util::event(
            store.conn(),
            &About {
                run: Some(&cx.run.run_id),
                task: Some(&section.task.task_id),
                worker: Some(&cx.worker.worker_id),
            },
            Actor::Worker,
            EventKind::PrUpdated,
            &format!("PR #{n} has the section of {}.", section.task.short()),
        )?;
    }
    Ok((n.to_string(), view))
}

#[derive(Clone, Copy)]
struct HeadWait {
    tries: u32,
    pause: std::time::Duration,
    sleep: fn(std::time::Duration),
}

impl HeadWait {
    const GITHUB: HeadWait = HeadWait {
        tries: 6,
        pause: std::time::Duration::from_secs(5),
        sleep: std::thread::sleep,
    };
}

struct Heads<'a> {
    git: &'a crate::taskledger::git::Git,
    gh: &'a Path,
    root: &'a Path,
    remote: &'a str,
    run_branch: &'a str,
    landed: &'a str,
}

impl Heads<'_> {
    fn holds(&self, head: &str) -> bool {
        head == self.landed || self.git.is_ancestor(self.root, self.landed, head)
    }

    fn remote_tip(&self) -> Result<String> {
        let rf = format!("refs/heads/{}", self.run_branch);
        let out = self
            .git
            .try_network(self.root, &["ls-remote", self.remote, &rf])?;
        if !out.ok {
            bail!("git ls-remote {} {rf} failed: {}", self.remote, out.stderr);
        }
        Ok(out
            .stdout
            .lines()
            .find(|l| l.ends_with(&rf))
            .and_then(|l| l.split_whitespace().next())
            .unwrap_or_default()
            .to_string())
    }

    fn tip_holds(&self, tip: &str) -> bool {
        if tip.is_empty() {
            return false;
        }
        let obj = format!("{tip}^{{commit}}");
        let here = |g: &Self| {
            g.git
                .try_run(g.root, &["cat-file", "-e", &obj])
                .map(|o| o.ok)
                .unwrap_or(false)
        };
        if !here(self) {
            let _ = self
                .git
                .try_network(self.root, &["fetch", self.remote, self.run_branch]);
        }
        self.holds(tip)
    }

    fn pr_head(&self, n: &str) -> Result<String> {
        #[derive(Deserialize)]
        struct Head {
            #[serde(rename = "headRefOid")]
            head: String,
        }
        let out = gh(
            self.git,
            self.gh,
            self.root,
            &["pr", "view", n, "--json", "headRefOid"],
        )?;
        Ok(serde_json::from_str::<Head>(&out)
            .context("reading gh pr view --json headRefOid")?
            .head)
    }
}

fn verdict(h: &Heads<'_>, head: &str, n: &str, short: &str, wait: &HeadWait) -> Result<Outcome> {
    let pass = |extra: &str| {
        Outcome::pass(
            &format!("PR #{n}"),
            None,
            &format!("PR #{n} holds {short}{extra}"),
        )
    };
    if h.holds(head) {
        return Ok(pass(""));
    }
    let tip = h.remote_tip()?;
    if !h.tip_holds(&tip) {
        let tip = if tip.is_empty() {
            "(none)"
        } else {
            tip.as_str()
        };
        return Ok(Outcome::fail(
            "PR head behind",
            None,
            &format!(
                "the remote run branch {}/{} is at {tip}, which does not hold {}; PR #{n} head is {head}; run horch ledger finish to retry the push",
                h.remote, h.run_branch, h.landed
            ),
        ));
    }
    let mut last = head.to_string();
    for _ in 0..wait.tries {
        (wait.sleep)(wait.pause);
        last = h.pr_head(n)?;
        if h.holds(&last) {
            return Ok(pass(""));
        }
    }
    Ok(pass(&format!(
        ". NOTE: GitHub still shows PR #{n} head {last}, but the remote run branch {}/{} is at {tip}, which holds {}; GitHub catches up later",
        h.remote, h.run_branch, h.landed
    )))
}

pub fn step(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    if let Some(o) = cx.without_worktree() {
        return Ok(o);
    }
    if let Some(wt) = cx.worktree.as_ref() {
        if land::has_nothing_to_land(&cx.tools.git, wt, cx.run.run_branch.as_deref())? {
            return Ok(Outcome::not_applicable("no commits")
                .judged(cx.tools.git.tree(Path::new(&wt.path)).ok()));
        }
    }
    let Some(remote) = &cx.run.remote else {
        return Ok(Outcome::not_applicable(
            "the run has no remote, so it has no pull request",
        ));
    };
    let branches = Branches::of(cx.run)?;
    let landed = landed_commit(cx, &branches.run)?;
    if cx.tools.git.is_ancestor(&cx.root, &landed, &branches.base) {
        return Ok(Outcome::not_applicable(&format!(
            "the task landed no commit that {} lacks, so it needs no pull request",
            branches.base
        )));
    }
    let landed_tasks = landed_tasks(store, cx, &branches.base, &landed)?;
    if landed_tasks.is_empty() {
        return Ok(Outcome::not_applicable(
            "the task landed no commit of its own, so the PR has no section for it",
        ));
    }
    let heads = Heads {
        git: &cx.tools.git,
        gh: &cx.tools.gh,
        root: &cx.root,
        remote,
        run_branch: &branches.run,
        landed: &landed,
    };
    let mut sections = Vec::new();
    for task in &landed_tasks {
        match section_note(store, &cx.tools.evidence_root, cx.worker, task)? {
            Ok(Some(note)) => sections.push(Section { task, note }),
            Ok(None) => {}
            Err(refused) => return Ok(refused),
        }
    }
    let short = shorts(landed_tasks.iter().copied());
    if sections.is_empty() && runs::get(store.conn(), &cx.run.run_id)?.pr_number.is_none() {
        let why = "the run has no pull request yet, so no earlier task describes the change";
        return Ok(no_section_refused(&short, why));
    }
    let text = RunText {
        sections,
        missed_reviews: missed_reviews(store, cx.run, &landed_tasks)?,
    };
    let lock = locks::pr_lock(cx)?;
    let (n, view) = sync_pr_body(store, cx, &branches, &text)?;
    drop(lock);
    verdict(&heads, &view.head, &n, &short, &HeadWait::GITHUB)
}

fn landed_tasks<'a>(
    store: &Store,
    cx: &'a Ctx<'_>,
    base: &str,
    landed: &str,
) -> Result<Vec<&'a Task>> {
    let Part::Close(members) = &cx.part else {
        let has_commit = has_own_commit(store, cx, base, landed)?;
        return Ok(has_commit.then_some(cx.task).into_iter().collect());
    };
    let mut changed = store.conn().prepare(
        "SELECT EXISTS (SELECT 1 FROM task_changed_files WHERE task_id = ?1 AND worker_id = ?2)",
    )?;
    let mut tasks = Vec::new();
    for member in members {
        if changed.query_row([&member.task.task_id, &member.worker_id], |r| r.get(0))? {
            tasks.push(&member.task);
        }
    }
    Ok(tasks)
}

pub(super) fn section_note(
    store: &Store,
    evidence_root: &Path,
    worker: &Worker,
    task: &Task,
) -> Result<std::result::Result<Option<PrNote>, Outcome>> {
    let short = task.short();
    Ok(match prnote::load(evidence_root, &task.task_id)? {
        None => Err(no_note(&short)),
        Some(PrText::NoSection(_)) => {
            if super::codesweep::waivers(evidence_root, &task.task_id).is_empty() {
                Ok(None)
            } else {
                let why = "a review finding of it is waived, and a reviewer must see that";
                Err(no_section_refused(&short, why))
            }
        }
        Some(PrText::Note(note)) => match note.check(store.conn(), worker) {
            Ok(()) => Ok(Some(note)),
            Err(e) => Err(Outcome::fail(
                "PR note refused",
                None,
                &format!(
                    "{e:#}. Fix the file, run horch ledger pr-note <file>, then horch ledger finish"
                ),
            )),
        },
    })
}

fn no_section_refused(short: &str, why: &str) -> Outcome {
    Outcome::fail(
        "no section refused",
        None,
        &format!("{short} needs a PR section: {why}. Write a note, run horch ledger pr-note <file>, then horch ledger finish"),
    )
}

fn no_note(short: &str) -> Outcome {
    Outcome::fail(
        "no PR note",
        None,
        &format!(
            "{short} has no PR note. Write a file with 3 parts: ## What changes (the final state, in the present tense), ## Why, and ## Gotchas (or none). \
             Run horch ledger pr-note <file>, then horch ledger finish. \
             If {short} only repairs an earlier task of this run, run horch ledger pr-note --no-section \"<reason>\" instead"
        ),
    )
}

pub fn pr_check(
    gh_bin: &Path,
    git: &crate::taskledger::git::Git,
    run: &runs::Run,
) -> Result<runs::PrCheck> {
    use runs::PrCheck;
    if run.remote.is_none() {
        return Ok(PrCheck::NotApplicable("the run has no remote".into()));
    }
    let root = Path::new(&run.project_root);
    let (Some(branch), Some(base)) = (&run.run_branch, &run.base_branch) else {
        return Ok(PrCheck::NotApplicable(
            "the run has no run branch or main branch".into(),
        ));
    };
    let Some(n) = run.pr_number else {
        if git.is_ancestor(root, branch, base) {
            return Ok(PrCheck::NotApplicable(format!(
                "{branch} has no commit that {base} lacks"
            )));
        }
        return Ok(PrCheck::Missing);
    };
    let n_text = n.to_string();
    let args = ["pr", "view", n_text.as_str(), "--json", "state"];
    let text = match gh::run(git, gh_bin, root, &args) {
        Ok(text) => text,
        Err(missing @ Fault::Missing(_)) => {
            return Ok(PrCheck::NotApplicable(missing.to_string()));
        }
        Err(fault) => return Err(advise(fault, "horch ledger run close")),
    };
    #[derive(Deserialize)]
    struct State {
        state: String,
    }
    let st: State = serde_json::from_str(&text).context("reading gh pr view --json state")?;
    Ok(if st.state.eq_ignore_ascii_case("MERGED") {
        PrCheck::Merged(n)
    } else {
        PrCheck::Unmerged {
            number: n,
            state: st.state.to_lowercase(),
        }
    })
}

fn earlier_lands(store: &Store, cx: &Ctx<'_>) -> Result<Vec<String>> {
    let Some(mine) = worktree_of(store.conn(), &cx.task.task_id)? else {
        return Ok(Vec::new());
    };
    let mut stmt = store.conn().prepare(
        "SELECT DISTINCT w.landed_commit FROM worktrees w
         JOIN tasks t ON t.task_id = w.task_id
         JOIN worktrees m ON m.worktree_id = ?2
         WHERE t.run_id = ?1 AND w.task_id <> m.task_id AND w.landed_commit IS NOT NULL
           AND (w.landed_commit <> m.landed_commit
                OR (w.landed_at, w.rowid) < (m.landed_at, m.rowid))",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![cx.run.run_id, mine.worktree_id], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn has_own_commit(store: &Store, cx: &Ctx<'_>, base: &str, landed: &str) -> Result<bool> {
    let git = &cx.tools.git;
    let mut not = vec![format!("^{base}")];
    if cx.task.uses_worktree() {
        not.extend(
            earlier_lands(store, cx)?
                .into_iter()
                .filter(|c| git.is_ancestor(&cx.root, c, landed))
                .map(|c| format!("^{c}")),
        );
    } else {
        match super::shared_start(&cx.tools.evidence_root, &cx.task.task_id) {
            Some(start) => not.push(format!("^{start}")),
            None => return Ok(true),
        }
    }
    let mut args = vec!["rev-list", "--max-count=1", landed];
    args.extend(not.iter().map(String::as_str));
    Ok(!git.run(&cx.root, &args)?.trim().is_empty())
}

fn with_waivers(cx: &Ctx<'_>, Section { task, note }: &Section<'_>) -> PrNote {
    let mut lines: Vec<String> = super::codesweep::waivers(&cx.tools.evidence_root, &task.task_id)
        .iter()
        .map(|w| format!("- Review finding {} is waived: {}", w.id, w.reason))
        .collect();
    if lines.is_empty() {
        return note.clone();
    }
    if !note.has_no_gotcha() {
        lines.insert(0, format!("{}\n", note.gotchas));
    }
    PrNote {
        gotchas: lines.join("\n"),
        ..note.clone()
    }
}

fn section_text(cx: &Ctx<'_>, section: &Section<'_>) -> String {
    let mut s = format!(
        "### {}\n\n{}\n",
        prnote::public_title(&section.task.title),
        with_waivers(cx, section).markdown("####")
    );
    if let Some(url) = &section.task.issue_url {
        if let Some(n) = url
            .rsplit('/')
            .next()
            .filter(|n| n.chars().all(|c| c.is_ascii_digit()))
        {
            s.push_str(&format!("\nCloses #{n}\n"));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::StepStatus;

    #[test]
    fn a_section_is_replaced_in_place_and_others_are_kept() {
        let body =
            "Intro.\n\n<!-- horch:task T-1 -->\nold\n<!-- /horch:task T-1 -->\n\nOperator note.";
        let b = with_section(body, "T-1", "new");
        assert_eq!(
            b,
            "Intro.\n\n<!-- horch:task T-1 -->\nnew\n<!-- /horch:task T-1 -->\n\nOperator note."
        );
        let b2 = with_section(&b, "T-2", "two");
        assert!(b2.contains("<!-- horch:task T-1 -->\nnew"));
        assert!(b2.ends_with(
            "<!-- /horch:task T-1 -->\n\n<!-- horch:task T-2 -->\ntwo\n<!-- /horch:task T-2 -->\n\nOperator note."
        ));
        assert_eq!(with_section(&b2, "T-2", "two"), b2, "idempotent");
    }

    const FAKE_GH: &str = r#"#!/bin/sh
[ "$1" = warm ] && exit 0
d="$(dirname "$0")"
n=$(cat "$d/n" 2>/dev/null || echo 0)
n=$((n + 1))
echo "$n" > "$d/n"
h=$(sed -n "${n}p" "$d/heads")
[ -z "$h" ] && h=$(tail -n 1 "$d/heads")
printf '{"headRefOid":"%s"}' "$h"
"#;

    fn no_sleep(_: std::time::Duration) {}

    const NO_WAIT: HeadWait = HeadWait {
        tries: 6,
        pause: std::time::Duration::from_secs(5),
        sleep: no_sleep,
    };

    struct World {
        _tmp: tempfile::TempDir,
        root: std::path::PathBuf,
        gh: std::path::PathBuf,
        git: crate::taskledger::git::Git,
        old: String,
        new: String,
    }

    impl World {
        fn new(push_new: bool) -> World {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path().canonicalize().unwrap();
            let root = top.join("repo");
            std::fs::create_dir_all(&root).unwrap();
            let git = crate::taskledger::git::Git::new("git");
            let g = |args: &[&str]| git.run(&root, args).unwrap();
            g(&["init", "--quiet", "-b", "run"]);
            g(&["config", "user.name", "t"]);
            g(&["config", "user.email", "t@example.com"]);
            g(&["config", "commit.gpgsign", "false"]);
            g(&["commit", "--quiet", "--allow-empty", "-m", "old"]);
            let old = g(&["rev-parse", "HEAD"]);
            let bare = top.join("remote.git");
            g(&["init", "--quiet", "--bare", &bare.to_string_lossy()]);
            g(&["remote", "add", "origin", &bare.to_string_lossy()]);
            g(&["push", "--quiet", "origin", "run:run"]);
            g(&["commit", "--quiet", "--allow-empty", "-m", "new"]);
            let new = g(&["rev-parse", "HEAD"]);
            if push_new {
                g(&["push", "--quiet", "origin", "run:run"]);
            }
            let ghdir = top.join("gh");
            std::fs::create_dir_all(&ghdir).unwrap();
            let gh = ghdir.join("gh");
            let warm = crate::test_support::write_warmed(&gh, FAKE_GH, &["warm"]);
            assert!(warm.status.success());
            World {
                _tmp: tmp,
                root,
                gh,
                git,
                old,
                new,
            }
        }

        fn gh_heads(&self, heads: &[&str]) {
            let dir = self.gh.parent().unwrap();
            std::fs::write(dir.join("heads"), heads.join("\n") + "\n").unwrap();
        }

        fn gh_reads(&self) -> u32 {
            std::fs::read_to_string(self.gh.parent().unwrap().join("n"))
                .map(|s| s.trim().parse().unwrap())
                .unwrap_or(0)
        }

        fn verdict(&self) -> Outcome {
            let h = Heads {
                git: &self.git,
                gh: &self.gh,
                root: &self.root,
                remote: "origin",
                run_branch: "run",
                landed: &self.new,
            };
            verdict(&h, &self.old, "7", "T-1", &NO_WAIT).unwrap()
        }
    }

    #[test]
    fn trf_50_lagging_pr_head_passes_when_the_remote_branch_holds_the_commit() {
        let w = World::new(true);
        w.gh_heads(&[&w.old]);
        let o = w.verdict();
        assert_eq!(o.status, StepStatus::Passed, "{o:?}");
        let note = &o.note;
        assert!(
            note.contains("NOTE: GitHub still shows PR #7 head"),
            "{note}"
        );
        assert!(note.contains(&w.old) && note.contains(&w.new), "{note}");
        assert_eq!(o.verdict.as_deref(), Some("PR #7"));
        assert_eq!(w.gh_reads(), 6, "6 re-reads, then pass");
    }

    #[test]
    fn trf_50_pr_head_catches_up_on_a_later_read() {
        let w = World::new(true);
        w.gh_heads(&[&w.old, &w.new]);
        let o = w.verdict();
        assert_eq!(o.status, StepStatus::Passed, "{o:?}");
        assert_eq!(o.note, "PR #7 holds T-1");
        assert_eq!(w.gh_reads(), 2, "pass at the read that holds it");
    }

    #[test]
    fn trf_50_unpushed_commit_still_fails_and_names_the_remote_tip() {
        let w = World::new(false);
        w.gh_heads(&[&w.new]);
        let o = w.verdict();
        assert_eq!(o.status, StepStatus::Failed, "{o:?}");
        assert_eq!(o.verdict.as_deref(), Some("PR head behind"));
        let text = &o.note;
        assert!(
            text.contains(&format!(
                "the remote run branch origin/run is at {}, which does not hold {}",
                w.old, w.new
            )),
            "{text}"
        );
        assert_eq!(w.gh_reads(), 0, "no wait when the push is missing");
    }

    fn world_with_a_hung_gh() -> land::tests::World {
        let mut w = land::tests::World::new("true");
        w.run.remote = Some("origin".into());
        w.run.pr_number = Some(7);
        let hung = "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nexec sleep 20\n";
        let warm = crate::test_support::write_warmed(&w.tools.gh, hung, &["warm"]);
        assert!(warm.status.success());
        crate::vcs::network::set_test_bound(std::time::Duration::from_secs(3));
        w
    }

    #[test]
    fn a_hung_gh_fails_the_read_of_the_pull_request() {
        let w = world_with_a_hung_gh();
        let heads = Heads {
            git: &w.tools.git,
            gh: &w.tools.gh,
            root: &w.root,
            remote: "origin",
            run_branch: "fleet/r1",
            landed: "HEAD",
        };
        let e = format!("{:#}", heads.pr_head("7").unwrap_err());
        assert!(e.contains("gh pr view 7 ran past its limit of 3 s"), "{e}");
        assert!(e.contains("run horch ledger finish again"), "{e}");
    }

    #[test]
    fn a_hung_gh_does_not_count_as_a_run_without_a_pull_request() {
        let w = world_with_a_hung_gh();
        let e = pr_check(&w.tools.gh, &w.tools.git, &w.run).unwrap_err();
        let e = format!("{e:#}");
        assert!(e.contains("gh pr view 7 ran past its limit of 3 s"), "{e}");
        assert!(e.contains("run horch ledger run close again"), "{e}");
    }

    const SAFE_BYTES: usize = 250_000;

    const RECORDING_GH: &str = r#"#!/bin/sh
[ "$1" = warm ] && exit 0
d="$(dirname "$0")"
for last; do :; done
case "$2" in
create) cat "$last" > "$d/created"; echo https://github.com/o/r/pull/7;;
view) cat "$d/view.json";;
edit) cat "$last" > "$d/edited";;
esac
"#;

    struct LongRun {
        w: land::tests::World,
        current: Task,
        sibling: Task,
        worker: Worker,
        passed_check: crate::taskledger::finish::reuse::PassedCheck,
    }

    impl LongRun {
        fn new() -> LongRun {
            let mut w = land::tests::World::new("true");
            let warm = crate::test_support::write_warmed(&w.tools.gh, RECORDING_GH, &["warm"]);
            assert!(warm.status.success());
            std::fs::create_dir_all(&w.tools.evidence_root).unwrap();
            let sibling = tasks::NewTask::work("sibling", "s.md", "opus");
            let run = &w.run;
            w.store
                .immediate(|tx| tasks::add(tx, run, &sibling, Actor::Orchestrator))
                .unwrap();
            let all = tasks::of_run(w.store.conn(), &w.run.run_id).unwrap();
            let titled = |title: &str| all.iter().find(|t| t.title == title).unwrap().clone();
            let worker = crate::taskledger::workers::get(w.store.conn(), &w.worker).unwrap();
            LongRun {
                current: titled("feature"),
                sibling: titled("sibling"),
                worker,
                passed_check: Default::default(),
                w,
            }
        }

        fn cx(&self) -> Ctx<'_> {
            Ctx {
                tools: &self.w.tools,
                run: &self.w.run,
                task: &self.current,
                worker: &self.worker,
                worktree: None,
                dir: self.w.wt.clone(),
                root: self.w.root.clone(),
                evidence_dir: self.w.tools.evidence_root.clone(),
                seq: 1,
                default_check: None,
                part: Part::Alone,
                passed_check: &self.passed_check,
            }
        }

        fn sent(&self, name: &str) -> Option<String> {
            let file = self.w.tools.gh.with_file_name(name);
            let text = std::fs::read_to_string(&file).ok()?;
            std::fs::remove_file(file).unwrap();
            Some(text)
        }

        fn synced(&self, body: &str, text: &RunText<'_>) -> Option<String> {
            runs::set_pr(self.w.store.conn(), &self.w.run.run_id, 7, "u").unwrap();
            let view = serde_json::json!({"body": body, "headRefOid": "h"}).to_string();
            std::fs::write(self.w.tools.gh.with_file_name("view.json"), view).unwrap();
            let branches = Branches::of(&self.w.run).unwrap();
            sync_pr_body(&self.w.store, &self.cx(), &branches, text).unwrap();
            self.sent("edited")
        }

        fn created(&self, text: &RunText<'_>) -> String {
            let branches = Branches::of(&self.w.run).unwrap();
            create_pr(&self.w.store, &self.cx(), &self.w.run, &branches, text).unwrap();
            self.sent("created").unwrap()
        }
    }

    fn landed(task: &Task, why_bytes: usize) -> Section<'_> {
        Section {
            task,
            note: PrNote {
                changes: format!("New {}.\n\nMore of {}.", task.title, task.title),
                why: "y".repeat(why_bytes),
                gotchas: "none".into(),
            },
        }
    }

    fn only(section: Section<'_>) -> RunText<'_> {
        RunText {
            sections: vec![section],
            missed_reviews: None,
        }
    }

    fn block(n: u32, text: &str) -> String {
        format!("<!-- horch:task T-{n} -->\n{text}\n<!-- /horch:task T-{n} -->")
    }

    fn earlier(n: u32, first_paragraph: &str, why_bytes: usize) -> String {
        let why = "x".repeat(why_bytes);
        block(n, &format!(
            "### Task {n}\n\n#### What changes\n\n{first_paragraph}\n\nDetail.\n\n#### Why\n\n{why}\n\n#### Gotchas\n\nnone\n\nCloses #{n}"
        ))
    }

    fn first_paragraph_only(n: u32, first_paragraph: &str) -> String {
        block(
            n,
            &format!("### Task {n}\n\n#### What changes\n\n{first_paragraph}\n\nCloses #{n}"),
        )
    }

    #[test]
    fn a_text_over_the_limit_shortens_only_the_oldest_sections_it_must() {
        let run = LongRun::new();
        let reviews = "<!-- horch:task reviews -->\n1 task got none.\n<!-- /horch:task reviews -->";
        let newer = earlier(92, "Second.", 120_000);
        let body =
            |oldest: &str| format!("Intro.\n\n{reviews}\n\n{oldest}\n\n{newer}\n\nOperator note.");
        let before = body(&earlier(91, "First,\nin 2 lines.", 120_000));
        assert!(before.len() < SAFE_BYTES);
        let text = only(landed(&run.current, 20_000));

        let sent = run.synced(&before, &text).unwrap();

        let short = run.current.short();
        let section = section_text(&run.cx(), &text.sections[0]);
        let shortened = body(&first_paragraph_only(91, "First,\nin 2 lines."));
        assert_eq!(sent, with_section(&shortened, &short, &section));
        assert!(sent.len() <= SAFE_BYTES, "{}", sent.len());
    }

    #[test]
    fn sections_keep_only_their_title_when_first_paragraphs_are_too_long() {
        let run = LongRun::new();
        let long = "p".repeat(90_000);
        let sections = [91, 92, 93].map(|n| earlier(n, &long, 10)).join("\n\n");
        let text = only(landed(&run.current, 10));

        let sent = run.synced(&sections, &text).unwrap();

        let title_only = block(91, "### Task 91\n\nCloses #91");
        let kept = [92, 93]
            .map(|n| first_paragraph_only(n, &long))
            .join("\n\n");
        assert!(sent.starts_with(&format!("{title_only}\n\n{kept}\n\n")));
        assert!(sent.len() <= SAFE_BYTES, "{}", sent.len());
    }

    #[test]
    fn a_second_sync_of_a_shortened_text_changes_nothing() {
        let run = LongRun::new();
        let long = "p".repeat(130_000);
        let sections = [91, 92].map(|n| earlier(n, &long, 10)).join("\n\n");
        let text = RunText {
            sections: vec![landed(&run.sibling, 100_000), landed(&run.current, 200_000)],
            missed_reviews: None,
        };

        let sent = run.synced(&sections, &text).unwrap();

        assert!(sent.len() <= SAFE_BYTES, "{}", sent.len());
        assert_eq!(run.synced(&sent, &text), None);
    }

    #[test]
    fn a_new_pull_request_shortens_the_other_tasks_and_not_the_current_one() {
        let run = LongRun::new();
        let text = RunText {
            sections: vec![landed(&run.sibling, 80_000), landed(&run.current, 100_000)],
            missed_reviews: None,
        };

        let created = run.created(&text);

        let current = section_text(&run.cx(), &text.sections[1]);
        assert!(created.contains(current.trim_end()));
        assert!(created.contains(&format!(
            "{}\n### sibling\n\n#### What changes\n\nNew sibling.\n{}",
            markers(&run.sibling.short()).0,
            markers(&run.sibling.short()).1
        )));
        assert!(created.len() <= SAFE_BYTES, "{}", created.len());
    }

    #[test]
    fn a_shortened_section_keeps_a_code_block_whole() {
        let run = LongRun::new();
        let code = "Run:\n```\na\n\nb\n```";
        let text = only(landed(&run.current, 10));

        let sent = run.synced(&earlier(91, code, SAFE_BYTES), &text).unwrap();

        assert!(sent.starts_with(&first_paragraph_only(91, code)));
    }
}
