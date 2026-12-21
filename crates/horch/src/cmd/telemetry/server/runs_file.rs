use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use horch_core::clock;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger;
use horch_core::telemetry::query::run_board::types::{
    AllowedFile, AllowedFileKind, BoardParams, Fact,
};
use horch_core::telemetry::query::run_board::{query_run_board, RunBoardMiss};
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;

use super::Reply;

const CONTENT_LIMIT: usize = 256 * 1024;
const SNIFF_BYTES: usize = 8 * 1024;
const TRANSCRIPT_DIRS: [&str; 4] = [
    ".claude/projects",
    ".codex/sessions",
    ".local/share/opencode",
    ".gemini",
];
const DENIED_DIRS: [&str; 3] = ["briefs", "bundles", "screens"];
const SPAWN_BRIEF: &str = "spawn-brief.json";
const NOT_ALLOWED: &str = "file kind is not allowed on the run board";

enum Refusal {
    BadQuery(String),
    NoRun(String),
    NotReferenced(String),
    NotAllowed,
    Gone,
    NoSnapshot,
    Internal(anyhow::Error),
}

impl Refusal {
    fn reply(self) -> Reply {
        match self {
            Refusal::BadQuery(message) => Reply::error(400, &message),
            Refusal::NoRun(slug) => Reply::error(404, &format!("no run `{slug}`")),
            Refusal::NotReferenced(slug) => {
                Reply::error(403, &format!("file is not referenced by run `{slug}`"))
            }
            Refusal::NotAllowed => Reply::error(403, NOT_ALLOWED),
            Refusal::Gone => Reply::error(404, "recorded file is no longer on disk"),
            Refusal::NoSnapshot => {
                Reply::error(404, "no ticket snapshot is recorded for this file")
            }
            Refusal::Internal(e) => Reply::error(500, &format!("{e:#}")),
        }
    }
}

impl From<anyhow::Error> for Refusal {
    fn from(e: anyhow::Error) -> Refusal {
        Refusal::Internal(e)
    }
}

struct Request<'a> {
    path: &'a str,
    task: Option<&'a str>,
    snapshot: bool,
}

impl<'a> Request<'a> {
    fn parse(query: &'a BTreeMap<String, String>) -> Result<Request<'a>, Refusal> {
        let one = |name: &str| {
            query
                .get(name)
                .map(String::as_str)
                .filter(|v| !v.is_empty())
        };
        let path = one("path").ok_or_else(|| {
            Refusal::BadQuery("missing path: give the recorded file path in `path`".into())
        })?;
        let snapshot = match one("source") {
            None | Some("disk") => false,
            Some("snapshot") => true,
            Some(raw) => {
                return Err(Refusal::BadQuery(format!(
                    "invalid source `{raw}`: give disk or snapshot"
                )))
            }
        };
        Ok(Request {
            path,
            task: one("task"),
            snapshot,
        })
    }
}

struct Text {
    content: String,
    truncated: bool,
    total_bytes: u64,
}

struct Served {
    source: &'static str,
    text: Text,
}

pub fn serve(runtime: &RuntimeContext, slug: &str, query: &BTreeMap<String, String>) -> Reply {
    match view(runtime, slug, query) {
        Ok((file, served)) => Reply::json(
            200,
            &json!({
                "path": file.path,
                "kind": file.kind,
                "source": served.source,
                "content": served.text.content,
                "truncated": served.text.truncated,
                "total_bytes": served.text.total_bytes,
            }),
        ),
        Err(refusal) => refusal.reply(),
    }
}

fn view(
    runtime: &RuntimeContext,
    slug: &str,
    query: &BTreeMap<String, String>,
) -> Result<(AllowedFile, Served), Refusal> {
    let request = Request::parse(query)?;
    let store = taskledger::open_existing_read_only(runtime)?
        .ok_or_else(|| Refusal::NoRun(slug.to_string()))?;
    let conn = store.conn();
    let (run_id, file) = referenced(conn, slug, &request)?;
    let guard = Guard::new(runtime, conn, &run_id)?;
    let resolved = guard.resolve(&file.path);
    if guard.denied(&resolved) {
        return Err(Refusal::NotAllowed);
    }
    if request.snapshot {
        return snapshot(conn, &file)?.ok_or(Refusal::NoSnapshot);
    }
    match guard.read(&resolved)? {
        Some(text) => Ok((
            file,
            Served {
                source: "disk",
                text,
            },
        )),
        None => snapshot(conn, &file)?.ok_or(Refusal::Gone),
    }
}

fn referenced(
    conn: &Connection,
    slug: &str,
    request: &Request<'_>,
) -> Result<(String, AllowedFile), Refusal> {
    let params = BoardParams {
        project_runs: 0,
        ..BoardParams::live(clock::now())
    };
    let board = query_run_board(conn, slug, &params).map_err(|e| match e.downcast_ref() {
        Some(RunBoardMiss::NoRun { run }) => Refusal::NoRun(run.clone()),
        _ => Refusal::Internal(e),
    })?;
    let task = match request.task {
        Some(key) => Some(task_id(conn, &board.run.run_id, key)?),
        None => None,
    };
    let files = match board.run_files {
        Fact::Recorded { value } => value,
        Fact::NotRecorded { .. } => Vec::new(),
    };
    files
        .into_iter()
        .filter(|f| f.path == request.path)
        .find(|f| task.as_ref().is_none_or(|t| f.task.as_ref() == t.as_ref()))
        .map(|f| (board.run.run_id, f))
        .ok_or_else(|| Refusal::NotReferenced(slug.to_string()))
}

fn task_id(conn: &Connection, run_id: &str, key: &str) -> Result<Option<String>> {
    conn.query_row(
        "SELECT task_id FROM tasks WHERE run_id = ?1 AND (task_id = ?2 OR 'T-' || seq = ?2)",
        rusqlite::params![run_id, key],
        |r| r.get(0),
    )
    .optional()
    .context("reading the task of the file")
}

fn snapshot(conn: &Connection, file: &AllowedFile) -> Result<Option<(AllowedFile, Served)>> {
    let Some(task) = file.task.as_deref().filter(|_| is_snapshot_ticket(file)) else {
        return Ok(None);
    };
    let text: Option<String> = conn
        .query_row(
            "SELECT ticket_snapshot FROM tasks WHERE task_id = ?1",
            [task],
            |r| r.get(0),
        )
        .optional()
        .context("reading the ticket snapshot")?
        .flatten();
    Ok(text.map(|text| {
        let served = Served {
            source: "snapshot",
            text: cut_text(text),
        };
        (file.clone(), served)
    }))
}

fn is_snapshot_ticket(file: &AllowedFile) -> bool {
    file.kind == AllowedFileKind::Ticket && file.has_snapshot
}

fn cut_text(mut text: String) -> Text {
    let total_bytes = text.len() as u64;
    let mut end = text.len().min(CONTENT_LIMIT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = end < text.len();
    text.truncate(end);
    Text {
        content: text,
        truncated,
        total_bytes,
    }
}

struct Guard {
    root: PathBuf,
    roots: Vec<PathBuf>,
    evidence_dir: Vec<PathBuf>,
    evidence: Vec<PathBuf>,
    transcripts: Vec<PathBuf>,
    transcript_dirs: Vec<PathBuf>,
}

impl Guard {
    fn new(runtime: &RuntimeContext, conn: &Connection, run_id: &str) -> Result<Guard> {
        let root: String = conn
            .query_row(
                "SELECT p.root FROM runs r JOIN projects p ON p.project_id = r.project_id
                 WHERE r.run_id = ?1",
                [run_id],
                |r| r.get(0),
            )
            .context("reading the project root of the run")?;
        let root = PathBuf::from(root);
        let paths = &runtime.paths;
        let ledger_dir = paths.ledger_db.parent().unwrap_or(Path::new("/"));
        let roots = [root.clone(), paths.state_root.join("handoffs")];
        let dirs = TRANSCRIPT_DIRS.iter().map(|d| paths.home.join(d));
        Ok(Guard {
            roots: roots.iter().filter_map(|r| r.canonicalize().ok()).collect(),
            evidence_dir: both(&ledger_dir.join("evidence")),
            evidence: evidence(conn, run_id)?,
            transcripts: transcripts(conn, run_id)?
                .iter()
                .flat_map(|p| both(p))
                .collect(),
            transcript_dirs: dirs.flat_map(|d| both(&d)).collect(),
            root,
        })
    }

    fn resolve(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn denied(&self, path: &Path) -> bool {
        let below = std::iter::once(&self.root)
            .chain(&self.roots)
            .chain(&self.evidence_dir)
            .find_map(|root| path.strip_prefix(root).ok())
            .unwrap_or(path);
        denied_name(below)
            || self.transcripts.iter().any(|t| t == path)
            || self.transcript_dirs.iter().any(|d| path.starts_with(d))
    }

    fn read(&self, resolved: &Path) -> Result<Option<Text>, Refusal> {
        let canonical = match resolved.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Refusal::NotAllowed),
        };
        let allowed = self.is_recorded_evidence(resolved) || self.inside_roots(&canonical);
        if !allowed || self.denied(&canonical) {
            return Err(Refusal::NotAllowed);
        }
        read_text(&canonical).map(Some)
    }

    fn is_recorded_evidence(&self, resolved: &Path) -> bool {
        let plain = std::fs::symlink_metadata(resolved).is_ok_and(|m| !m.is_symlink());
        plain && self.evidence.iter().any(|e| e == resolved)
    }

    fn inside_roots(&self, canonical: &Path) -> bool {
        let in_evidence = self.evidence_dir.iter().any(|d| canonical.starts_with(d));
        !in_evidence && self.roots.iter().any(|r| canonical.starts_with(r))
    }
}

fn evidence(conn: &Connection, run_id: &str) -> Result<Vec<PathBuf>> {
    let mut stmt = conn.prepare(
        "SELECT s.evidence_path FROM task_steps s JOIN tasks t ON t.task_id = s.task_id
         WHERE t.run_id = ?1 AND s.evidence_path IS NOT NULL
         UNION
         SELECT log_path FROM run_gates WHERE run_id = ?1 AND log_path IS NOT NULL
         UNION
         SELECT evidence_path FROM run_files
         WHERE run_id = ?1 AND kind = 'handoff' AND evidence_path IS NOT NULL",
    )?;
    let rows = stmt.query_map([run_id], |r| r.get::<_, String>(0))?;
    rows.map(|r| r.map(PathBuf::from))
        .collect::<rusqlite::Result<_>>()
        .context("reading the step evidence, gate log and handoff paths of the run")
}

fn transcripts(conn: &Connection, run_id: &str) -> Result<Vec<PathBuf>> {
    let mut stmt = conn.prepare(
        "SELECT transcript_path FROM workers WHERE run_id = ?1 AND transcript_path IS NOT NULL",
    )?;
    let rows = stmt.query_map([run_id], |r| r.get::<_, String>(0))?;
    rows.map(|r| r.map(PathBuf::from))
        .collect::<rusqlite::Result<_>>()
        .context("reading the transcript paths of the run")
}

fn both(path: &Path) -> Vec<PathBuf> {
    let mut forms = vec![path.to_path_buf()];
    forms.extend(path.canonicalize().ok());
    forms
}

fn denied_name(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let pane = name.starts_with("pane-") && name.ends_with(".txt");
    let jsonl = path.extension().is_some_and(|e| e == "jsonl");
    pane || jsonl || name == SPAWN_BRIEF || path.components().any(denied_component)
}

fn denied_component(component: Component<'_>) -> bool {
    match component {
        Component::ParentDir => true,
        Component::Normal(part) => DENIED_DIRS.iter().any(|d| part == *d),
        _ => false,
    }
}

fn read_text(path: &Path) -> Result<Text, Refusal> {
    let regular = std::fs::metadata(path)
        .map(|m| m.is_file())
        .unwrap_or(false);
    if !regular {
        return Err(Refusal::NotAllowed);
    }
    let file = open_nonblocking(path).map_err(|_| Refusal::NotAllowed)?;
    let meta = file.metadata().map_err(|_| Refusal::NotAllowed)?;
    if !meta.is_file() {
        return Err(Refusal::NotAllowed);
    }
    let mut bytes = Vec::new();
    file.take(CONTENT_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Refusal::NotAllowed)?;
    if bytes.iter().take(SNIFF_BYTES).any(|b| *b == 0) {
        return Err(Refusal::NotAllowed);
    }
    let truncated = bytes.len() > CONTENT_LIMIT;
    bytes.truncate(CONTENT_LIMIT);
    let content = decode(bytes, truncated).ok_or(Refusal::NotAllowed)?;
    Ok(Text {
        content,
        truncated,
        total_bytes: meta.len(),
    })
}

fn decode(bytes: Vec<u8>, truncated: bool) -> Option<String> {
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(e) if truncated && e.utf8_error().error_len().is_none() => {
            let end = e.utf8_error().valid_up_to();
            let mut bytes = e.into_bytes();
            bytes.truncate(end);
            String::from_utf8(bytes).ok()
        }
        Err(_) => None,
    }
}

fn open_nonblocking(path: &Path) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::Actor;
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::taskledger::Store;
    use serde_json::Value;

    use super::*;

    const TICKET: &str = "ai_docs/plans/board/tickets/01.md";
    const MOVED: &str = "ai_docs/plans/board/tickets/02.md";
    const SPEC: &str = "ai_docs/plans/board/spec.md";
    const NOT_REFERENCED: &str = "file is not referenced by run `board`";
    const NOT_ALLOWED: &str = "file kind is not allowed on the run board";
    const GONE: &str = "recorded file is no longer on disk";

    struct Fixture {
        tmp: tempfile::TempDir,
        root: PathBuf,
        db: PathBuf,
        run_id: String,
        runtime: RuntimeContext,
    }

    impl Fixture {
        fn path(&self, rel: &str) -> PathBuf {
            self.tmp.path().join(rel)
        }

        fn write(&self, path: &Path, bytes: &[u8]) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        fn reference(&self, path: &str) {
            let mut store = Store::open(&self.db).unwrap();
            store
                .immediate(|tx| {
                    tx.execute(
                        "INSERT INTO events (at, run_id, actor, kind, text)
                         VALUES ('2026-12-19T00:00:00Z', ?1, 'worker', 'progress', ?2)",
                        rusqlite::params![self.run_id, format!("handoff: {path}")],
                    )?;
                    Ok(())
                })
                .unwrap();
        }

        fn step_evidence(&self, path: &Path) {
            let mut store = Store::open(&self.db).unwrap();
            store
                .immediate(|tx| {
                    tx.execute(
                        "INSERT INTO task_steps (task_id, worker_id, seq, name, status, evidence_path)
                         SELECT task_id, 'w1', 2, 'land', 'passed', ?2 FROM tasks
                         WHERE run_id = ?1 AND seq = 1",
                        rusqlite::params![self.run_id, path.to_string_lossy()],
                    )?;
                    Ok(())
                })
                .unwrap();
        }

        fn gate_log(&self, run_id: &str, path: &Path) {
            let mut store = Store::open(&self.db).unwrap();
            store
                .immediate(|tx| {
                    tx.execute(
                        "INSERT INTO run_gates (run_id, tip_sha, command, exit_code, log_path,
                         started_at, ended_at)
                         VALUES (?1, 'abc', 'just gate', 0, ?2, '2026-12-19T00:00:00Z',
                         '2026-12-19T00:01:00Z')",
                        rusqlite::params![run_id, path.to_string_lossy()],
                    )?;
                    Ok(())
                })
                .unwrap();
        }

        fn other_run(&self) -> String {
            let mut store = Store::open(&self.db).unwrap();
            store
                .immediate(|tx| {
                    let run = runs::create(
                        tx,
                        &self.tmp.path().join("other"),
                        &NewRun {
                            slug: "other".into(),
                            ..Default::default()
                        },
                    )?;
                    Ok(run.run_id)
                })
                .unwrap()
        }

        fn get(&self, slug: &str, pairs: &[(&str, &str)]) -> (u16, Value) {
            let query: BTreeMap<String, String> = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let reply = serve(&self.runtime, slug, &query);
            (reply.status, serde_json::from_slice(&reply.body).unwrap())
        }

        fn file(&self, path: &str) -> (u16, Value) {
            self.get("board", &[("path", path)])
        }
    }

    fn fixture() -> Fixture {
        fixture_at("project")
    }

    fn fixture_at(project: &str) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join(project);
        std::fs::create_dir_all(&root).unwrap();
        let db = tmp.path().join("ledger/ledger.sqlite3");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let env = MapEnv::new("/")
            .with("HOME", &tmp.path().join("home").to_string_lossy())
            .with("HORCH_LEDGER_DB", &db.to_string_lossy())
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            );
        let runtime = RuntimeContext::from_env(&env).unwrap();
        let run_id = seed(&db, &root, tmp.path());
        Fixture {
            tmp,
            root,
            db,
            run_id,
            runtime,
        }
    }

    fn seed(db: &Path, root: &Path, top: &Path) -> String {
        let mut store = Store::open(db).unwrap();
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    root,
                    &NewRun {
                        slug: "board".into(),
                        ..Default::default()
                    },
                )?;
                let mut first = NewTask::work("alpha", TICKET, "dev");
                first.spec_ref = Some(SPEC.into());
                let first = tasks::add(tx, &run, &first, Actor::Orchestrator)?;
                let mut moved = NewTask::work("beta", MOVED, "dev");
                moved.ticket_snapshot = Some("# beta from the snapshot\n".into());
                tasks::add(tx, &run, &moved, Actor::Orchestrator)?;
                tx.execute(
                    "INSERT INTO workers (worker_id, run_id, persona, host, status, task_id,
                     handoff_path, transcript_path)
                     VALUES ('w1', ?1, 'dev', 'h', 'working', ?2, ?3, ?4)",
                    rusqlite::params![
                        run.run_id,
                        first.task_id,
                        top.join("state/handoffs/w1.md").to_string_lossy(),
                        top.join("home/.claude/projects/p/s1.jsonl")
                            .to_string_lossy(),
                    ],
                )?;
                tx.execute(
                    "INSERT INTO task_steps (task_id, worker_id, seq, name, status, evidence_path)
                     VALUES (?1, 'w1', 1, 'check', 'passed', ?2)",
                    rusqlite::params![
                        first.task_id,
                        top.join("ledger/evidence/check.log").to_string_lossy()
                    ],
                )?;
                Ok(run.run_id)
            })
            .unwrap()
    }

    fn error(body: &Value) -> &str {
        body["error"].as_str().unwrap_or_default()
    }

    #[test]
    fn a_referenced_ticket_on_disk_is_served_as_disk_text() {
        let f = fixture();
        f.write(&f.root.join(TICKET), "# alpha ticket\n".as_bytes());
        let (status, body) = f.file(TICKET);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["path"], TICKET);
        assert_eq!(body["kind"], "ticket");
        assert_eq!(body["source"], "disk");
        assert_eq!(body["content"], "# alpha ticket\n");
        assert_eq!(body["truncated"], false);
        assert_eq!(body["total_bytes"], 15);
    }

    #[test]
    fn spec_handoff_and_report_files_are_served_with_their_kind() {
        let f = fixture();
        let handoff = f.path("state/handoffs/w1.md");
        let report = f.path("ledger/evidence/check.log");
        let noted = f.path("state/handoffs/noted.md");
        f.write(&f.root.join(SPEC), b"spec text");
        f.write(&handoff, b"handoff text");
        f.write(&report, b"report text");
        f.write(&noted, b"noted handoff");
        f.reference(&noted.to_string_lossy());
        let cases = [
            (SPEC.to_string(), "spec", "spec text"),
            (
                handoff.to_string_lossy().into_owned(),
                "handoff",
                "handoff text",
            ),
            (
                report.to_string_lossy().into_owned(),
                "report",
                "report text",
            ),
            (
                noted.to_string_lossy().into_owned(),
                "handoff",
                "noted handoff",
            ),
        ];
        for (path, kind, content) in cases {
            let (status, body) = f.file(&path);
            assert_eq!(status, 200, "{path}: {body}");
            assert_eq!(
                (body["kind"].as_str(), body["content"].as_str()),
                (Some(kind), Some(content)),
                "{path}"
            );
        }
    }

    #[test]
    fn a_ticket_absent_on_disk_falls_back_to_its_ticket_snapshot() {
        let f = fixture();
        let (status, body) = f.file(MOVED);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["kind"], "ticket");
        assert_eq!(body["source"], "snapshot");
        assert_eq!(body["content"], "# beta from the snapshot\n");
    }

    #[test]
    fn source_snapshot_serves_the_snapshot_even_when_the_disk_file_exists() {
        let f = fixture();
        f.write(&f.root.join(MOVED), b"# beta edited on disk\n");
        let (status, body) = f.get("board", &[("path", MOVED), ("source", "snapshot")]);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["source"], "snapshot");
        assert_eq!(body["content"], "# beta from the snapshot\n");
        let (_, disk) = f.file(MOVED);
        assert_eq!(disk["content"], "# beta edited on disk\n");
    }

    #[test]
    fn a_file_over_256_kib_is_cut_on_a_utf8_char_boundary() {
        let f = fixture();
        let limit = 256 * 1024;
        let mut text = "a".repeat(limit - 1);
        text.push('é');
        text.push_str("tail");
        f.write(&f.root.join(TICKET), text.as_bytes());
        let (status, body) = f.file(TICKET);
        assert_eq!(status, 200, "{}", error(&body));
        let content = body["content"].as_str().unwrap();
        assert_eq!(content.len(), limit - 1);
        assert!(content.bytes().all(|b| b == b'a'));
        assert_eq!(body["truncated"], true);
        assert_eq!(body["total_bytes"], text.len());
    }

    #[test]
    fn a_project_file_no_ledger_row_names_is_not_referenced() {
        let f = fixture();
        let idea = "ai_docs/plans/idea/brief.md";
        f.write(&f.root.join(idea), b"pre-run idea");
        f.write(&f.root.join("README.md"), b"readme");
        for path in [idea, "README.md"] {
            let (status, body) = f.file(path);
            assert_eq!((status, error(&body)), (403, NOT_REFERENCED), "{path}");
        }
    }

    #[test]
    fn a_task_filter_that_does_not_own_the_file_is_not_referenced() {
        let f = fixture();
        f.write(&f.root.join(TICKET), b"alpha");
        let (status, body) = f.get("board", &[("path", TICKET), ("task", "T-2")]);
        assert_eq!((status, error(&body)), (403, NOT_REFERENCED));
        let (status, _) = f.get("board", &[("path", TICKET), ("task", "T-1")]);
        assert_eq!(status, 200);
    }

    #[test]
    fn every_denylist_class_is_refused_even_when_a_ledger_row_names_it() {
        let f = fixture();
        let transcript = f.path("home/.claude/projects/p/s1.jsonl");
        let codex = f.path("home/.codex/sessions/s2.md");
        let outside = f.path("outside/secret.md");
        f.write(&transcript, b"{}");
        f.write(&codex, b"session");
        f.write(&outside, b"secret");
        f.write(&f.root.join(SPEC), b"spec");
        let link = f.root.join("ai_docs/link.md");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        std::fs::create_dir_all(f.root.join("ai_docs/folder")).unwrap();
        let mut binary = b"text".to_vec();
        binary.push(0);
        let cases: Vec<(String, Option<Vec<u8>>)> = vec![
            (transcript.to_string_lossy().into_owned(), None),
            (codex.to_string_lossy().into_owned(), None),
            ("ai_docs/events.jsonl".into(), Some(b"{}".to_vec())),
            ("ai_docs/spawn-brief.json".into(), Some(b"{}".to_vec())),
            ("ai_docs/briefs/w1.md".into(), Some(b"brief".to_vec())),
            ("ai_docs/bundles/w1.md".into(), Some(b"bundle".to_vec())),
            ("ai_docs/screens/w1.txt".into(), Some(b"screen".to_vec())),
            ("ai_docs/pane-1.txt".into(), Some(b"screen".to_vec())),
            (format!("ai_docs/../{SPEC}"), None),
            ("ai_docs/link.md".into(), None),
            ("ai_docs/folder".into(), None),
            ("ai_docs/binary.md".into(), Some(binary)),
        ];
        for (path, bytes) in cases {
            if let Some(bytes) = bytes {
                f.write(&f.root.join(&path), &bytes);
            }
            f.reference(&path);
            let (status, body) = f.file(&path);
            assert_eq!((status, error(&body)), (403, NOT_ALLOWED), "{path}");
        }
    }

    #[test]
    fn a_step_evidence_path_outside_every_root_is_served_as_a_report() {
        let f = fixture();
        let report = f.path("elsewhere/evidence/run/task/1-check.log");
        f.write(&report, b"check passed");
        f.step_evidence(&report);
        let (status, body) = f.file(&report.to_string_lossy());
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            (body["kind"].as_str(), body["content"].as_str()),
            (Some("report"), Some("check passed"))
        );
    }

    #[test]
    fn a_file_under_the_evidence_folder_that_no_step_names_is_refused() {
        let f = fixture();
        let other = f.path("ledger/evidence/other/secret.log");
        f.write(&other, b"not a step report");
        f.reference(&other.to_string_lossy());
        let (status, body) = f.file(&other.to_string_lossy());
        assert_eq!((status, error(&body)), (403, NOT_ALLOWED));
    }

    #[test]
    fn the_gate_log_of_the_shown_run_is_served_as_a_report() {
        let f = fixture();
        let log = f.path(&format!(
            "ledger/evidence/gates/{}/gate-board-abc.log",
            f.run_id
        ));
        f.write(&log, b"# exit: Some(0)\n");
        f.gate_log(&f.run_id, &log);
        let (status, body) = f.file(&log.to_string_lossy());
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            (body["kind"].as_str(), body["content"].as_str()),
            (Some("report"), Some("# exit: Some(0)\n"))
        );
    }

    #[test]
    fn the_gate_log_of_another_run_is_refused() {
        let f = fixture();
        let other = f.other_run();
        let log = f.path(&format!("ledger/evidence/gates/{other}/gate-other-abc.log"));
        f.write(&log, b"# exit: Some(0)\n");
        f.gate_log(&other, &log);
        f.reference(&log.to_string_lossy());
        let (status, body) = f.file(&log.to_string_lossy());
        assert_eq!((status, error(&body)), (403, NOT_ALLOWED));
    }

    #[test]
    fn a_denied_folder_name_above_the_project_root_does_not_refuse_its_files() {
        let f = fixture_at("screens/briefs/project");
        f.write(&f.root.join(TICKET), b"alpha");
        let (status, body) = f.file(TICKET);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["content"], "alpha");
    }

    #[test]
    fn a_referenced_file_gone_from_disk_without_a_snapshot_is_404() {
        let f = fixture();
        let (status, body) = f.file(SPEC);
        assert_eq!((status, error(&body)), (404, GONE));
    }

    #[test]
    fn an_unknown_run_is_404_and_a_missing_path_is_400() {
        let f = fixture();
        let (status, body) = f.get("nope", &[("path", TICKET)]);
        assert_eq!((status, error(&body)), (404, "no run `nope`"));
        let (status, body) = f.get("board", &[]);
        assert_eq!(status, 400);
        assert!(error(&body).contains("path"), "{body}");
        let (status, body) = f.get("board", &[("path", TICKET), ("source", "web")]);
        assert_eq!(status, 400);
        assert!(error(&body).contains("source"), "{body}");
    }
}
