use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{params, Connection, Row};
use serde::Serialize;
use serde_json::Value;

use super::git::{dir_bytes, Git};
use super::model::SourceKind;
use super::model::{
    FindingKind, FindingStatus, RunStatus, TaskStatus, WorkerStatus, WorktreeStatus,
};
use super::runs;
use super::sql_words::{self, word};
use super::store::{begin_write, optional, Store};
use super::util;
use crate::vcs::outside_root;

pub const HEAVY_BYTES: u64 = 1 << 30;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ImportReport {
    pub dry_run: bool,
    pub files: Vec<String>,
    pub raw_added: i64,
    pub raw_skipped: i64,
    pub sessions: i64,
    pub workers: i64,
    pub tasks: i64,
    pub worktrees: i64,
    pub map_errors: i64,
    pub findings: BTreeMap<String, i64>,
}

pub fn sources(state_root: &Path) -> Vec<(SourceKind, PathBuf)> {
    let mut out = Vec::new();
    let json_in = |dir: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "json"))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    for p in json_in(state_root) {
        let is_ledger = std::fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|v| {
                v.as_array()
                    .is_some_and(|a| a.first().is_some_and(|r| r.get("record_id").is_some()))
            });
        if is_ledger {
            out.push((SourceKind::SessionLedger, p));
        }
    }
    for p in json_in(&state_root.join("worktrees")) {
        out.push((SourceKind::WorktreeClaims, p));
    }
    if let Ok(rd) = std::fs::read_dir(state_root.join("mail")) {
        let mut ws: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        ws.sort();
        for w in ws {
            for p in json_in(&w.join("pending")) {
                out.push((SourceKind::PendingMail, p));
            }
        }
    }
    out
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
}

fn record_key(kind: SourceKind, path: &Path, r: &Value) -> Option<String> {
    match kind {
        SourceKind::SessionLedger => str_of(r, "record_id").map(str::to_string),
        SourceKind::WorktreeClaims => str_of(r, "id").map(str::to_string),
        SourceKind::PendingMail => str_of(r, "id")
            .map(str::to_string)
            .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned())),
    }
}

fn read_records(path: &Path) -> Result<Vec<Value>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let v: Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(match v {
        Value::Array(a) => a,
        other => vec![other],
    })
}

fn stage1(
    conn: &Connection,
    kind: SourceKind,
    path: &Path,
    report: &mut ImportReport,
) -> Result<()> {
    let records = read_records(path)?;
    for (key, r) in records
        .iter()
        .filter_map(|r| record_key(kind, path, r).map(|k| (k, r)))
    {
        let n = conn.execute(
            "INSERT OR IGNORE INTO import_raw (source_kind, source_path, source_key, raw_json, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![kind.as_str(), path.to_string_lossy(), key, r.to_string(), util::now()],
        )?;
        if n > 0 {
            report.raw_added += 1;
        } else {
            report.raw_skipped += 1;
        }
        if kind == SourceKind::SessionLedger {
            report.sessions += copy_session(conn, path, &key, r)?;
        }
    }
    Ok(())
}

fn copy_session(conn: &Connection, path: &Path, record_id: &str, r: &Value) -> Result<i64> {
    let slug = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let project = str_of(r, "project").unwrap_or(&slug).to_string();
    let updated = str_of(r, "updated_at")
        .map(str::to_string)
        .unwrap_or_else(util::now);
    let n = conn.execute(
        "INSERT OR IGNORE INTO session_records
             (record_id, worker_id, project_root, slug, record_json, updated_at)
         VALUES (?1, (SELECT worker_id FROM workers
                      WHERE worker_id = ?1 OR legacy_record_id = ?1
                      ORDER BY rowid DESC LIMIT 1),
                 ?2, ?3, ?4, ?5)",
        params![record_id, project, slug, r.to_string(), updated],
    )?;
    Ok(n as i64)
}

fn finding(
    conn: &Connection,
    report: &mut ImportReport,
    kind: FindingKind,
    project: Option<&str>,
    run: Option<&str>,
    ids: (Option<&str>, Option<&str>, Option<&str>),
    detail: &str,
) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO import_findings (project_id, run_id, kind, task_id, worker_id, worktree_id,
                detail, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {open}, ?8)",
            open = word(FindingStatus::Open)
        ),
        params![
            project,
            run,
            kind.as_str(),
            ids.0,
            ids.1,
            ids.2,
            detail,
            util::now()
        ],
    )?;
    *report
        .findings
        .entry(kind.as_str().to_string())
        .or_default() += 1;
    Ok(())
}

fn import_run(
    conn: &Connection,
    project: &Path,
    workspace: Option<&str>,
) -> Result<(String, String)> {
    let project_id = runs::ensure_project(conn, project)?;
    let slug = format!("imported-{}", workspace.unwrap_or("no-workspace"));
    if let Some(id) = optional(conn.query_row(
        "SELECT run_id FROM runs WHERE project_id = ?1 AND slug = ?2 AND origin = 'import'",
        params![project_id, slug],
        |r| r.get::<_, String>(0),
    ))? {
        return Ok((project_id, id));
    }
    let id = util::new_id();
    conn.execute(
        &format!(
            "INSERT INTO runs (run_id, project_id, slug, workspace_id, finish_steps, status, origin,
                started_at, ended_at)
             VALUES (?1, ?2, ?3, ?4, '[]', {done}, 'import', ?5, ?5)",
            done = word(RunStatus::Done)
        ),
        params![id, project_id, slug, workspace, util::now()],
    )?;
    Ok((project_id, id))
}

struct Session<'a> {
    done_text: Option<String>,
    w_status: &'static str,
    t_status: &'static str,
    ended_without_done: bool,
    summary: Option<String>,
    tier: Option<&'a str>,
    title: String,
    task_file: Option<String>,
    created: String,
    updated: String,
    finished: Option<String>,
}

fn last_event_text(history: &[Value], ev: &str) -> Option<String> {
    history
        .iter()
        .rev()
        .find(|e| e.get("event").and_then(|x| x.as_str()) == Some(ev))
        .and_then(|e| e.get("text").and_then(|x| x.as_str()))
        .map(str::to_string)
}

fn session_statuses(
    typed: Option<&str>,
    legacy: &str,
    done: &Option<String>,
) -> (&'static str, &'static str, bool) {
    match (typed, legacy, done) {
        (Some("launch_failed"), _, _) => ("launch_failed", "cancelled", false),
        (_, "done", Some(_)) => ("done", "done", false),
        _ => ("incomplete", "cancelled", true),
    }
}

impl<'a> Session<'a> {
    fn read(r: &'a Value, project: &str) -> Session<'a> {
        let history: Vec<Value> = r
            .get("history")
            .and_then(|h| h.as_array())
            .cloned()
            .unwrap_or_default();
        let done_text = last_event_text(&history, "done");
        let typed = r
            .get("state")
            .and_then(|s| s.get("state"))
            .and_then(|s| s.as_str());
        let legacy = str_of(r, "status").unwrap_or("working");
        let (w_status, t_status, ended_without_done) = session_statuses(typed, legacy, &done_text);
        let summary = done_text.clone().or_else(|| {
            ended_without_done.then(|| "imported: ended without horch done".to_string())
        });
        let task_text = str_of(r, "task").unwrap_or("(no task)");
        let task_file = str_of(r, "plan").and_then(|p| {
            let rel = format!("ai_docs/plans/{p}.md");
            Path::new(project).join(&rel).is_file().then_some(rel)
        });
        let created = str_of(r, "created_at")
            .map(str::to_string)
            .unwrap_or_else(util::now);
        let updated = str_of(r, "updated_at")
            .map(str::to_string)
            .unwrap_or_else(|| created.clone());
        Session {
            done_text,
            w_status,
            t_status,
            ended_without_done,
            summary,
            tier: str_of(r, "tier"),
            title: task_text.chars().take(200).collect(),
            task_file,
            created,
            updated,
            finished: str_of(r, "finished_at").map(str::to_string),
        }
    }
}

fn map_session(
    conn: &Connection,
    raw_id: i64,
    r: &Value,
    report: &mut ImportReport,
) -> Result<String> {
    if str_of(r, "kind") == Some("orchestrator") {
        return Ok("skipped:orchestrator".into());
    }
    let project = str_of(r, "project").context("the record names no project")?;
    let (project_id, run_id) = import_run(conn, Path::new(project), str_of(r, "workspace_id"))?;
    let session = Session::read(r, project);
    let task_id = insert_task(conn, r, &run_id, raw_id, &session)?;
    report.tasks += 1;
    let worker_id = insert_worker(conn, r, (&run_id, &task_id), raw_id, &session)?;
    report.workers += 1;
    let ids = Mapped {
        project: &project_id,
        run: &run_id,
        task: &task_id,
        worker: &worker_id,
    };
    session_findings(conn, report, r, &ids, &session)?;
    Ok(format!("workers:{worker_id}"))
}

struct Mapped<'a> {
    project: &'a str,
    run: &'a str,
    task: &'a str,
    worker: &'a str,
}

fn insert_task(
    conn: &Connection,
    r: &Value,
    run_id: &str,
    raw_id: i64,
    s: &Session<'_>,
) -> Result<String> {
    let seq: i64 = conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) + 1 FROM tasks WHERE run_id = ?1",
        [run_id],
        |x| x.get(0),
    )?;
    let task_id = util::new_id();
    conn.execute(
        "INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by,
            phase, status, attempts, summary, origin, import_raw_id, created_at, updated_at, finished_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7, ?8, 1, ?9, 'import', ?10, ?11, ?12, ?13)",
        params![
            task_id,
            run_id,
            seq,
            s.title,
            s.task_file,
            s.tier,
            str_of(r, "phase"),
            s.t_status,
            s.summary,
            raw_id,
            s.created,
            s.updated,
            s.finished.clone().or(Some(s.updated.clone()))
        ],
    )?;
    Ok(task_id)
}

fn insert_worker(
    conn: &Connection,
    r: &Value,
    (run_id, task_id): (&str, &str),
    raw_id: i64,
    s: &Session<'_>,
) -> Result<String> {
    let worker_id = util::new_id();
    conn.execute(
        "INSERT INTO workers (worker_id, run_id, kind, persona, role, harness, model, effort,
            workspace_id, pane_id, session_id, legacy_record_id, task_id, attempt, status, exit_code,
            summary, end_reason, origin, import_raw_id, spawned_at, claimed_at, ended_at)
         VALUES (?1, ?2, 'worker', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?14, ?15, ?16,
            'import', ?17, ?18, ?18, ?19)",
        params![
            worker_id,
            run_id,
            s.tier,
            str_of(r, "role"),
            str_of(r, "agent"),
            str_of(r, "model"),
            str_of(r, "effort"),
            str_of(r, "workspace_id"),
            str_of(r, "pane_id"),
            str_of(r, "session_id"),
            str_of(r, "record_id"),
            task_id,
            s.w_status,
            r.get("exit_code").and_then(|x| x.as_i64()),
            s.summary,
            if s.ended_without_done { Some("ended without horch done") } else { None },
            raw_id,
            s.created,
            s.finished.clone().or(Some(s.updated.clone()))
        ],
    )?;
    Ok(worker_id)
}

fn session_findings(
    conn: &Connection,
    report: &mut ImportReport,
    r: &Value,
    ids: &Mapped<'_>,
    s: &Session<'_>,
) -> Result<()> {
    let about = (Some(ids.task), Some(ids.worker), None);
    if s.ended_without_done {
        finding(
            conn,
            report,
            FindingKind::EndedWithoutDone,
            Some(ids.project),
            Some(ids.run),
            about,
            &format!(
                "{} ({}) ended without horch done. Task: {}. Session: {}.",
                str_of(r, "role").unwrap_or("?"),
                s.tier.unwrap_or("?"),
                s.title,
                str_of(r, "session_id").unwrap_or("(unknown)")
            ),
        )?;
    }
    let unlanded = s.done_text.as_deref().filter(|t| t.contains("UNLANDED:"));
    if let Some(text) = unlanded {
        finding(
            conn,
            report,
            FindingKind::DoneNotLanded,
            Some(ids.project),
            Some(ids.run),
            about,
            &format!(
                "{} reported done, but its work did not land: {text}",
                str_of(r, "role").unwrap_or("?"),
            ),
        )?;
    }
    Ok(())
}

type MappedRecord = (String, String, String, Option<String>);

fn mapped_record(conn: &Connection, record_id: &str) -> Result<Option<MappedRecord>> {
    optional(conn.query_row(
        "SELECT w.worker_id, w.task_id, w.run_id, w.status FROM workers w
         WHERE w.legacy_record_id = ?1 AND w.task_id IS NOT NULL AND w.run_id IS NOT NULL",
        [record_id],
        |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?)),
    ))
}

fn claim_repo(git: &Git, dir: &Path) -> Option<PathBuf> {
    git.main_root(dir).or_else(|| {
        dir.ancestors()
            .find(|a| a.file_name().is_some_and(|n| n == ".worktrees"))
            .and_then(|w| w.parent())
            .map(Path::to_path_buf)
    })
}

fn claim_status(state: &str, exists: bool) -> &'static str {
    match (state, exists) {
        ("landed", false) => "cleaned",
        ("landed", true) => "landed",
        ("unlanded", _) => "unlanded",
        (_, false) => "abandoned",
        _ => "open",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Checkout {
    path: String,
    branch: String,
    base: String,
}

#[derive(Debug, Clone, Default)]
struct Measures {
    repo: Option<PathBuf>,
    bytes: Option<u64>,
    ahead: usize,
    dirty: usize,
}

impl Measures {
    fn of(git: &Git, checkout: &Checkout) -> Measures {
        let Checkout { path, branch, base } = checkout;
        let dir = Path::new(path);
        let Some(repo) = claim_repo(git, dir) else {
            return Measures::default();
        };
        let bytes = dir.exists().then(|| dir_bytes(dir));
        let can_compare =
            !branch.is_empty() && !base.is_empty() && git.branch_exists(&repo, branch);
        let ahead = can_compare
            .then(|| git.commits_missing_from(&repo, branch, base).ok())
            .flatten();
        let dirty = bytes.and_then(|_| git.dirty(dir).ok());
        Measures {
            repo: Some(repo),
            bytes,
            ahead: ahead.map_or(0, |commits| commits.len()),
            dirty: dirty.map_or(0, |files| files.len()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Question {
    Claim(Checkout),
    Worktrees(String),
    Size(String),
}

#[derive(Default)]
struct DiskFacts {
    claims: BTreeMap<Checkout, Measures>,
    worktrees: BTreeMap<String, Vec<String>>,
    sizes: BTreeMap<String, u64>,
    unanswered: RefCell<BTreeSet<Question>>,
}

impl DiskFacts {
    fn claim(&self, checkout: Checkout) -> Measures {
        self.known(self.claims.get(&checkout), || Question::Claim(checkout))
    }

    fn worktrees(&self, root: &str) -> Vec<String> {
        self.known(self.worktrees.get(root), || {
            Question::Worktrees(root.to_string())
        })
    }

    fn size(&self, path: &str) -> u64 {
        self.known(self.sizes.get(path), || Question::Size(path.to_string()))
    }

    fn known<T: Clone + Default>(
        &self,
        fact: Option<&T>,
        question: impl FnOnce() -> Question,
    ) -> T {
        fact.cloned().unwrap_or_else(|| {
            self.unanswered.borrow_mut().insert(question());
            T::default()
        })
    }

    fn has_unanswered(&self) -> bool {
        !self.unanswered.borrow().is_empty()
    }

    fn answer(&mut self, git: &Git) {
        for question in self.unanswered.take() {
            match question {
                Question::Claim(checkout) => {
                    let measures = Measures::of(git, &checkout);
                    self.claims.insert(checkout, measures);
                }
                Question::Worktrees(root) => {
                    let found = fleet_worktrees(git, Path::new(&root));
                    self.worktrees.insert(root, found);
                }
                Question::Size(path) => {
                    let bytes = dir_bytes(Path::new(&path));
                    self.sizes.insert(path, bytes);
                }
            }
        }
    }
}

struct ClaimFacts<'a> {
    status: &'static str,
    ahead: usize,
    dirty: usize,
    bytes: Option<u64>,
    project_id: String,
    run_id: Option<String>,
    ids: (Option<&'a str>, Option<&'a str>, Option<&'a str>),
    record_done: bool,
    text: String,
}

fn claim_kinds(f: &ClaimFacts<'_>) -> Vec<FindingKind> {
    let mut kinds = Vec::new();
    if matches!(f.status, "open" | "unlanded" | "abandoned") && f.ahead > 0 {
        kinds.push(FindingKind::WorktreeUnlanded);
        if f.record_done {
            kinds.push(FindingKind::DoneNotLanded);
        }
    }
    if f.dirty > 0 {
        kinds.push(FindingKind::DirtyWorktree);
    }
    if f.bytes.is_some_and(|b| b > HEAVY_BYTES) && f.status != "cleaned" {
        kinds.push(FindingKind::DiskHeavy);
    }
    kinds
}

fn claim_findings(conn: &Connection, report: &mut ImportReport, f: &ClaimFacts<'_>) -> Result<()> {
    for kind in claim_kinds(f) {
        finding(
            conn,
            report,
            kind,
            Some(&f.project_id),
            f.run_id.as_deref(),
            f.ids,
            &f.text,
        )?;
    }
    Ok(())
}

fn insert_worktree(
    conn: &Connection,
    c: &Value,
    (id, raw_id): (&str, i64),
    record: Option<&MappedRecord>,
    (repo, path): (&Path, &str),
    (status, bytes): (&str, Option<u64>),
) -> Result<()> {
    conn.execute(
        "INSERT INTO worktrees (worktree_id, task_id, worker_id, repo_root, path, branch, base,
            base_commit, status, landed_commit, bytes_on_disk, origin, import_raw_id, created_at, reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'import', ?12, ?13, ?14)
         ON CONFLICT(path) DO NOTHING",
        params![
            id,
            record.map(|(_, t, _, _)| t),
            record.map(|(w, _, _, _)| w),
            repo.to_string_lossy(),
            path,
            str_of(c, "branch").unwrap_or(""),
            str_of(c, "base").unwrap_or(""),
            str_of(c, "base_commit"),
            status,
            str_of(c, "landed_commit"),
            bytes.map(|b| b as i64),
            raw_id,
            str_of(c, "created_at").map(str::to_string).unwrap_or_else(util::now),
            str_of(c, "reason")
        ],
    )?;
    Ok(())
}

fn map_claim(
    conn: &Connection,
    disk: &DiskFacts,
    raw_id: i64,
    c: &Value,
    report: &mut ImportReport,
) -> Result<String> {
    let checkout = Checkout {
        path: str_of(c, "path")
            .context("the claim has no path")?
            .to_string(),
        branch: str_of(c, "branch").unwrap_or("").to_string(),
        base: str_of(c, "base").unwrap_or("").to_string(),
    };
    let measures = disk.claim(checkout.clone());
    let repo = measures
        .repo
        .as_deref()
        .context("cannot tell which repository the claim belongs to")?;
    let record = str_of(c, "record_id")
        .map(|r| mapped_record(conn, r))
        .transpose()?
        .flatten();
    let status = claim_status(
        str_of(c, "state").unwrap_or("open"),
        measures.bytes.is_some(),
    );
    let id = util::new_id();
    insert_worktree(
        conn,
        c,
        (&id, raw_id),
        record.as_ref(),
        (repo, &checkout.path),
        (status, measures.bytes),
    )?;
    report.worktrees += 1;
    let project_id = runs::ensure_project(conn, repo)?;
    let facts = claim_facts(
        project_id,
        &checkout,
        &measures,
        record.as_ref(),
        (&id, status),
    );
    claim_findings(conn, report, &facts)?;
    Ok(format!("worktrees:{id}"))
}

fn claim_facts<'a>(
    project_id: String,
    Checkout { path, branch, base }: &Checkout,
    measures: &Measures,
    record: Option<&'a MappedRecord>,
    (id, status): (&'a str, &'static str),
) -> ClaimFacts<'a> {
    let Measures {
        bytes,
        ahead,
        dirty,
        ..
    } = *measures;
    let text = format!(
        "{path} (branch {branch}, base {base}): {}, {ahead} commits not on {base}, {dirty} uncommitted files, {} bytes",
        if bytes.is_some() { "on disk" } else { "gone from disk" },
        bytes.unwrap_or(0)
    );
    ClaimFacts {
        status,
        ahead,
        dirty,
        bytes,
        project_id,
        run_id: record.map(|(_, _, r, _)| r.clone()),
        ids: (
            record.map(|(_, t, _, _)| t.as_str()),
            record.map(|(w, _, _, _)| w.as_str()),
            Some(id),
        ),
        record_done: record.is_some_and(|(_, _, _, s)| s.as_deref() == Some("done")),
        text,
    }
}

fn fleet_worktrees(git: &Git, root: &Path) -> Vec<String> {
    git.try_run(root, &["worktree", "list", "--porcelain"])
        .ok()
        .filter(|out| out.ok)
        .map(|out| {
            out.stdout
                .lines()
                .filter_map(|l| l.strip_prefix("worktree "))
                .filter(|p| {
                    p.contains("/.worktrees/") || outside_root::name(Path::new(p)).is_some()
                })
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn orphan_reported(conn: &Connection, p: &str) -> Result<bool> {
    let reported: i64 = conn.query_row(
        "SELECT count(*) FROM import_findings WHERE kind = 'worktree_orphan' AND detail LIKE ?1",
        [format!("{p} %")],
        |r| r.get(0),
    )?;
    Ok(reported > 0)
}

fn project_roots(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare("SELECT project_id, root FROM projects")?;
    let roots = stmt
        .query_map([], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(roots)
}

fn known_worktrees(conn: &Connection) -> Result<HashSet<PathBuf>> {
    let mut stmt = conn.prepare("SELECT path FROM worktrees")?;
    let paths = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(paths.iter().map(|p| canonical(p)).collect())
}

fn canonical(p: &str) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| PathBuf::from(p))
}

fn orphans(conn: &Connection, disk: &DiskFacts, report: &mut ImportReport) -> Result<()> {
    let known = known_worktrees(conn)?;
    for (pid, root) in project_roots(conn)? {
        for p in disk.worktrees(&root) {
            if known.contains(&canonical(&p)) || orphan_reported(conn, &p)? {
                continue;
            }
            let bytes = disk.size(&p);
            finding(
                conn,
                report,
                FindingKind::WorktreeOrphan,
                Some(&pid),
                None,
                (None, None, None),
                &format!("{p} is a git worktree no claim names ({bytes} bytes). It is reported, never removed by the import."),
            )?;
        }
    }
    Ok(())
}

fn map_staged(
    tx: &Connection,
    disk: &DiskFacts,
    kind: SourceKind,
    report: &mut ImportReport,
) -> Result<()> {
    let mut stmt = tx.prepare(
        "SELECT raw_id, raw_json FROM import_raw
         WHERE source_kind = ?1 AND mapped_to IS NULL AND map_error IS NULL ORDER BY raw_id",
    )?;
    let rows = stmt
        .query_map([kind.as_str()], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<(i64, String)>>>()?;
    for (raw_id, json) in rows {
        map_one(tx, disk, kind, (raw_id, &json), report)?;
    }
    Ok(())
}

fn map_one(
    tx: &Connection,
    disk: &DiskFacts,
    kind: SourceKind,
    (raw_id, json): (i64, &str),
    report: &mut ImportReport,
) -> Result<()> {
    let v: Value = serde_json::from_str(json)?;
    let mapped = match kind {
        SourceKind::SessionLedger => map_session(tx, raw_id, &v, report),
        _ => map_claim(tx, disk, raw_id, &v, report),
    };
    match mapped {
        Ok(to) => tx.execute(
            "UPDATE import_raw SET mapped_to = ?2 WHERE raw_id = ?1",
            params![raw_id, to],
        )?,
        Err(e) => {
            report.map_errors += 1;
            tx.execute(
                "UPDATE import_raw SET map_error = ?2 WHERE raw_id = ?1",
                params![raw_id, format!("{e:#}")],
            )?
        }
    };
    Ok(())
}

fn stage1_all(tx: &Connection, state_root: &Path, report: &mut ImportReport) -> Result<()> {
    for (kind, path) in sources(state_root) {
        report.files.push(path.to_string_lossy().into_owned());
        stage1(tx, kind, &path, report)?;
    }
    Ok(())
}

pub fn import(
    store: &mut Store,
    git: &Git,
    state_root: &Path,
    dry_run: bool,
) -> Result<ImportReport> {
    let mut disk = DiskFacts::default();
    loop {
        let report = import_with(store.conn(), &disk, state_root, dry_run)?;
        if !disk.has_unanswered() {
            return Ok(report);
        }
        disk.answer(git);
    }
}

fn import_with(
    conn: &Connection,
    disk: &DiskFacts,
    state_root: &Path,
    dry_run: bool,
) -> Result<ImportReport> {
    let mut report = ImportReport {
        dry_run,
        ..Default::default()
    };
    let tx = begin_write(conn).context("starting the import")?;
    stage1_all(&tx, state_root, &mut report)?;
    for kind in [SourceKind::SessionLedger, SourceKind::WorktreeClaims] {
        map_staged(&tx, disk, kind, &mut report)?;
    }
    orphans(&tx, disk, &mut report)?;
    if dry_run || disk.has_unanswered() {
        drop(tx);
    } else {
        tx.commit()?;
    }
    Ok(report)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unfinished {
    pub finding_id: i64,
    pub kind: String,
    pub run: Option<String>,
    pub project: Option<String>,
    pub task_id: Option<String>,
    pub worktree_id: Option<String>,
    pub detail: String,
    pub created_at: String,
}

impl Unfinished {
    fn from_row(r: &Row<'_>) -> rusqlite::Result<Unfinished> {
        let (finding_id, kind, run, project, task_id, worktree_id, detail, created_at) =
            r.try_into()?;
        Ok(Unfinished {
            finding_id,
            kind,
            run,
            project,
            task_id,
            worktree_id,
            detail,
            created_at,
        })
    }
}

pub fn sync_native(conn: &Connection) -> Result<()> {
    sync_worktrees(conn)?;
    sync_tasks(conn)
}

fn sync_worktrees(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.task_id, t.run_id, r.project_id, w.worktree_id, w.path, t.seq
         FROM tasks t JOIN runs r ON r.run_id = t.run_id JOIN worktrees w ON w.task_id = t.task_id
         WHERE t.origin = 'native' AND t.status = {cancelled}
           AND (w.status IN ({unfinished})
                -- The cancel keeps the folder of the worktree it abandons (#136).
                OR (w.status = {abandoned} AND w.cleaned_at IS NULL))
           AND NOT EXISTS (SELECT 1 FROM import_findings f WHERE f.worktree_id = w.worktree_id
                           AND f.kind = 'task_cancelled_open_worktree')",
        cancelled = word(TaskStatus::Cancelled),
        unfinished = sql_words::list(&[
            WorktreeStatus::Open,
            WorktreeStatus::Unlanded,
            WorktreeStatus::CleanupFailed
        ]),
        abandoned = word(WorktreeStatus::Abandoned)
    ))?;
    let rows = stmt
        .query_map([], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<(String, String, String, String, String, i64)>>>()?;
    for (task, run, project, wt, path, seq) in rows {
        conn.execute(
            &format!(
                "INSERT INTO import_findings (project_id, run_id, kind, task_id, worktree_id, detail, status, created_at)
                 VALUES (?1, ?2, 'task_cancelled_open_worktree', ?3, ?4, ?5, {open}, ?6)",
                open = word(FindingStatus::Open)
            ),
            params![project, run, task, wt, format!("T-{seq} was cancelled with its worktree {path} still open"), util::now()],
        )?;
    }
    Ok(())
}

fn sync_tasks(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.task_id, t.run_id, r.project_id, t.seq, t.status
         FROM tasks t JOIN runs r ON r.run_id = t.run_id
         WHERE t.origin = 'native' AND r.status <> {active} AND t.status NOT IN ({ended})
           AND EXISTS (SELECT 1 FROM workers w WHERE w.task_id = t.task_id AND w.status = {incomplete})
           AND NOT EXISTS (SELECT 1 FROM import_findings f WHERE f.task_id = t.task_id
                           AND f.kind = 'reaped_never_finished')",
        active = word(RunStatus::Active),
        ended = sql_words::list(sql_words::TASKS_ENDED),
        incomplete = word(WorkerStatus::Incomplete)
    ))?;
    let rows = stmt
        .query_map([], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<(String, String, String, i64, String)>>>()?;
    for (task, run, project, seq, status) in rows {
        conn.execute(
            &format!(
                "INSERT INTO import_findings (project_id, run_id, kind, task_id, detail, status, created_at)
                 VALUES (?1, ?2, 'reaped_never_finished', ?3, ?4, {open}, ?5)",
                open = word(FindingStatus::Open)
            ),
            params![project, run, task, format!("T-{seq} ({status}): a worker died on it and the run ended before another finished it"), util::now()],
        )?;
    }
    Ok(())
}

pub fn unfinished(conn: &Connection, root: Option<&Path>) -> Result<Vec<Unfinished>> {
    sync_native(conn)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT f.finding_id, f.kind, r.slug, p.root, f.task_id, f.worktree_id, f.detail, f.created_at
         FROM import_findings f
         LEFT JOIN runs r ON r.run_id = f.run_id
         LEFT JOIN projects p ON p.project_id = f.project_id
         WHERE f.status = {open} AND (?1 IS NULL OR p.root = ?1)
         ORDER BY r.started_at DESC, f.finding_id DESC",
        open = word(FindingStatus::Open)
    ))?;
    let rows = stmt
        .query_map([root.map(runs::root_key)], Unfinished::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn get_finding(conn: &Connection, id: i64) -> Result<Unfinished> {
    conn.query_row(
        "SELECT f.finding_id, f.kind, r.slug, p.root, f.task_id, f.worktree_id, f.detail, f.created_at
         FROM import_findings f LEFT JOIN runs r ON r.run_id = f.run_id
         LEFT JOIN projects p ON p.project_id = f.project_id WHERE f.finding_id = ?1",
        [id],
        Unfinished::from_row,
    )
    .with_context(|| format!("no finding {id}"))
}

pub fn decide(
    conn: &Connection,
    id: i64,
    status: FindingStatus,
    by: &str,
    note: &str,
) -> Result<()> {
    let n = conn.execute(
        &format!(
            "UPDATE import_findings SET status = ?2, decided_by = ?3, decided_at = ?4, decision_note = ?5
             WHERE finding_id = ?1 AND status = {open}",
            open = word(FindingStatus::Open)
        ),
        params![id, status.as_str(), by, util::now(), note],
    )?;
    if n == 0 {
        anyhow::bail!("finding {id} is not open");
    }
    Ok(())
}

fn earlier_sessions(conn: &Connection, task_id: &str) -> Result<String> {
    let mut stmt = conn.prepare(
        "SELECT transcript_path, session_id, summary FROM workers WHERE task_id = ?1 ORDER BY attempt",
    )?;
    let rows = stmt
        .query_map([task_id], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<(Option<String>, Option<String>, Option<String>)>>>()?;
    Ok(rows
        .iter()
        .map(|(tr, sid, summary)| {
            format!(
                "\n    Earlier session {}: transcript {}. Summary: {}",
                sid.as_deref().unwrap_or("(unknown)"),
                tr.as_deref().unwrap_or("(unknown)"),
                summary.as_deref().unwrap_or("(none)")
            )
        })
        .collect())
}

pub fn reopened_from(conn: &Connection, task_id: &str) -> Result<Option<String>> {
    let f: Option<(String, Option<String>)> = optional(conn.query_row(
        &format!(
            "SELECT detail, task_id FROM import_findings WHERE status = {requeued} AND decision_note = ?1",
            requeued = word(FindingStatus::Requeued)
        ),
        [task_id],
        |r| r.try_into(),
    ))?;
    let Some((mut out, old_task)) = f else {
        return Ok(None);
    };
    if let Some(t) = old_task {
        out.push_str(&earlier_sessions(conn, &t)?);
    }
    Ok(Some(out))
}

#[cfg(test)]
mod trf_45_tests {
    use super::*;
    use crate::execution::store::ExecutionStore;

    #[test]
    fn a_claim_from_an_orchestrator_without_a_run_maps_as_a_standalone_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let claims = dir.path().join("worktrees");
        std::fs::create_dir_all(&claims).unwrap();
        let claim = serde_json::json!({
            "id": "standalone-claim",
            "record_id": "orch-record",
            "path": dir.path().join("repo/.worktrees/standalone"),
        });
        std::fs::write(claims.join("claim.json"), claim.to_string()).unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        store
            .conn()
            .execute(
                "INSERT INTO workers (worker_id, kind, persona, host, legacy_record_id, status)
             VALUES ('orch', 'orchestrator', 'orchestrator', 'host', 'orch-record', 'done')",
                [],
            )
            .unwrap();

        let report = import(&mut store, &Git::new("git"), dir.path(), false).unwrap();

        assert_eq!((report.worktrees, report.map_errors), (1, 0), "{report:?}");
    }

    #[test]
    fn trf_45_ledger_import_copies_old_json_once() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let file = state.join("-repo.json");
        let text = serde_json::json!([
            {"record_id": "a", "session_id": null, "agent": "claude", "tier": "opus",
             "model": "opus", "role": "opus-1", "status": "done", "task": "t1",
             "history": [], "created_at": "2026-01-01T00:00:00Z",
             "updated_at": "2026-01-01T00:00:00Z", "project": "/repo"},
            {"record_id": "b", "session_id": "s-b", "agent": "codex", "tier": "codex-sol",
             "model": "gpt", "role": "codex-sol-1", "status": "working", "task": "t2",
             "history": [], "created_at": "2026-01-02T00:00:00Z",
             "updated_at": "2026-01-02T00:00:00Z"}
        ])
        .to_string();
        std::fs::write(&file, &text).unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        let mut store = Store::open(&db).unwrap();
        let git = Git::new("git");

        let dry = import(&mut store, &git, &state, true).unwrap();
        assert_eq!(dry.sessions, 2);
        let first = import(&mut store, &git, &state, false).unwrap();
        assert_eq!(first.sessions, 2);
        let again = import(&mut store, &git, &state, false).unwrap();
        assert_eq!(again.sessions, 0);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

        let rows: Vec<(String, String, String)> = store
            .conn()
            .prepare("SELECT record_id, project_root, slug FROM session_records ORDER BY record_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                ("a".into(), "/repo".into(), "-repo".into()),
                ("b".into(), "-repo".into(), "-repo".into())
            ]
        );
        std::fs::remove_file(&file).unwrap();
        let records = ExecutionStore::in_db(&state, &db, "/repo").read().unwrap();
        let ids: Vec<&str> = records.iter().map(|r| r.record_id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
    }

    #[test]
    fn trf_45_import_keeps_a_non_empty_history() {
        use crate::execution::legacy::HistoryEntry;
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let file = state.join("-repo.json");
        let entry = |at: &str, event: &str, text: &str| serde_json::json!({"at": at, "event": event, "text": text});
        let text = serde_json::json!([
            {"record_id": "a", "session_id": null, "agent": "claude", "tier": "opus",
             "model": "opus", "role": "opus-1", "status": "working", "task": "t1",
             "history": [
                 entry("2026-01-01T00:00:00Z", "spawn", "spawned"),
                 entry("2026-01-01T00:01:00Z", "note", "first note"),
                 entry("2026-01-01T00:02:00Z", "note", "second note")
             ],
             "created_at": "2026-01-01T00:00:00Z",
             "updated_at": "2026-01-01T00:02:00Z", "project": "/repo"}
        ])
        .to_string();
        std::fs::write(&file, &text).unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        let mut store = Store::open(&db).unwrap();
        let report = import(&mut store, &Git::new("git"), &state, false).unwrap();
        assert_eq!(report.sessions, 1);
        std::fs::remove_file(&file).unwrap();

        let records = ExecutionStore::in_db(&state, &db, "/repo");
        let events = |records: &ExecutionStore| -> Vec<(String, String)> {
            records
                .get("a")
                .unwrap()
                .history
                .into_iter()
                .map(|h| (h.event, h.text))
                .collect()
        };
        assert_eq!(events(&records).len(), 3, "{:?}", events(&records));
        records
            .update(|rs| {
                let r = rs.iter_mut().find(|r| r.record_id == "a").unwrap();
                r.history.push(HistoryEntry {
                    at: "2026-01-01T00:03:00Z".into(),
                    event: "note".into(),
                    text: "third note".into(),
                });
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events(&records),
            [
                ("spawn".to_string(), "spawned".to_string()),
                ("note".into(), "first note".into()),
                ("note".into(), "second note".into()),
                ("note".into(), "third note".into()),
            ]
        );
    }
}

#[cfg(all(test, unix))]
mod slow_git_tests {
    use super::*;
    use crate::test_support::{another_writer, while_git_waits};

    struct World {
        _dir: tempfile::TempDir,
        top: PathBuf,
        state: PathBuf,
        ledger: PathBuf,
    }

    fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let root = top.join("repo");
        std::fs::create_dir(&root).unwrap();
        let git = Git::new("git");
        let run = |args: &[&str]| git.run(&root, args).unwrap();
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.name", "t"]);
        run(&["config", "user.email", "t@example.com"]);
        run(&["commit", "-q", "--allow-empty", "-m", "base"]);
        run(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "claimed",
            ".worktrees/claimed",
        ]);
        run(&["worktree", "add", "-q", "-b", "orphan", ".worktrees/orphan"]);
        let claimed = root.join(".worktrees/claimed");
        std::fs::write(claimed.join("work.txt"), "x").unwrap();
        let state = top.join("state");
        std::fs::create_dir_all(state.join("worktrees")).unwrap();
        let claims = serde_json::json!([{
            "id": "c1", "path": claimed, "branch": "claimed", "base": "main", "state": "open"
        }]);
        std::fs::write(state.join("worktrees/ws.json"), claims.to_string()).unwrap();
        let ledger = top.join("ledger.sqlite3");
        drop(Store::open(&ledger).unwrap());
        World {
            _dir: dir,
            top,
            state,
            ledger,
        }
    }

    fn found(ledger: &Path) -> Vec<String> {
        let store = Store::open(ledger).unwrap();
        let mut stmt = store
            .conn()
            .prepare("SELECT kind FROM import_findings ORDER BY kind")
            .unwrap();
        let kinds = stmt.query_map([], |r| r.get(0)).unwrap();
        kinds.collect::<rusqlite::Result<_>>().unwrap()
    }

    fn assert_another_writer_does_not_wait(on: &str, dry_run: bool) {
        let w = world();
        let command = |slow: &Git| {
            let mut store = Store::open(&w.ledger).unwrap();
            import(&mut store, slow, &w.state, dry_run).unwrap()
        };

        let (written, report) = while_git_waits(&w.top, on, command, || another_writer(&w.ledger));

        assert!(written.is_ok(), "{on}: {:#}", written.unwrap_err());
        assert_eq!((report.worktrees, report.map_errors), (1, 0), "{on}");
        let kinds = ["dirty_worktree", "worktree_orphan"];
        let reported: Vec<&str> = report.findings.keys().map(String::as_str).collect();
        assert_eq!(reported, kinds, "{on}");
        let kept: &[&str] = if dry_run { &[] } else { &kinds };
        assert_eq!(found(&w.ledger), kept, "{on}");
    }

    #[test]
    fn a_slow_git_command_of_an_import_does_not_block_another_writer() {
        std::thread::scope(|scope| {
            for (on, dry_run) in [
                ("*' rev-parse '*", false),
                ("*' rev-list '*", false),
                ("*' status '*", false),
                ("*' worktree list '*", false),
                ("*' worktree list '*", true),
            ] {
                scope.spawn(move || assert_another_writer_does_not_wait(on, dry_run));
            }
        });
    }
}
