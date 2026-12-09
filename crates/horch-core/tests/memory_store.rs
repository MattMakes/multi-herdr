use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::memory::model::{
    render_lesson_statement, AppliesWhen, CausalLesson, Citation, CitationKind, LessonPolarity,
    MemoryContent, MemoryError, MemoryFilter, MemoryKind, MemoryStatus, PrincipleOrigin,
    ProposalInput, BOOK_SEED_MARKER,
};
use horch_core::memory::store::MemoryStore;
use horch_core::memory::{default_path, project_key, schema};
use tempfile::TempDir;

const PINNED: &str = "2026-12-07T10:11:12Z";
const CHILD_DB: &str = "MEMORY_STORE_CHILD_DB";

fn find_git() -> Option<PathBuf> {
    let found = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join("git"))
            .find(|p| p.is_absolute() && p.is_file())
    });
    if found.is_none() {
        assert!(
            std::env::var_os("HORCH_REQUIRE_GIT").is_none_or(|v| v != "1"),
            "HORCH_REQUIRE_GIT=1 is set but git is not on PATH"
        );
    }
    found
}

fn git(git: &Path, dir: &Path, args: &[&str]) {
    let out = Command::new(git)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo(git_bin: &Path, dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(git_bin, dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "hello\n").unwrap();
    git(git_bin, dir, &["add", "README.md"]);
    git(
        git_bin,
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );
}

fn citation(kind: CitationKind, reference: &str) -> Citation {
    Citation {
        kind,
        reference: reference.to_string(),
        cited_at: "2026-12-01".to_string(),
        file_digest: None,
    }
}

fn scope(project: Option<&str>, context: &str) -> AppliesWhen {
    AppliesWhen {
        project_key: project.map(str::to_string),
        languages: vec!["rust".to_string()],
        path_globs: vec!["crates/**/*.rs".to_string()],
        task_kinds: vec!["feature".to_string()],
        context: context.to_string(),
    }
}

fn causal(action: &str, cause: &str) -> CausalLesson {
    CausalLesson {
        context: "a SQLite store opened by many processes".to_string(),
        action: action.to_string(),
        polarity: LessonPolarity::NecessaryTo,
        goal: "avoid lost writes".to_string(),
        cause: cause.to_string(),
    }
}

fn lesson_with(lesson: CausalLesson) -> ProposalInput {
    ProposalInput {
        content: MemoryContent::Lesson(lesson),
        applies_when: scope(Some("p1"), "opening a shared SQLite file"),
        summary: "Open shared SQLite files in WAL mode with a busy timeout".to_string(),
        body: "WAL lets readers run while 1 writer commits.".to_string(),
        citations: vec![citation(CitationKind::Task, "T-3")],
        run_id: Some("run-1".to_string()),
        task_id: Some("T-3".to_string()),
        proposed_by: Some("rust-developer-1".to_string()),
    }
}

fn lesson() -> ProposalInput {
    lesson_with(causal(
        "a busy timeout on every connection",
        "a second writer otherwise fails at once with SQLITE_BUSY",
    ))
}

fn tried_failed() -> ProposalInput {
    ProposalInput {
        content: MemoryContent::TriedFailed {
            approach: "a file lock around every write".to_string(),
            cause: "the lock file stayed behind after a crash".to_string(),
        },
        summary: "A file lock around writes left stale locks".to_string(),
        ..lesson()
    }
}

fn not_tried() -> ProposalInput {
    ProposalInput {
        content: MemoryContent::NotTried {
            option: "a single writer daemon".to_string(),
            reason: "it adds a process to supervise for 1 write per minute".to_string(),
        },
        summary: "A single writer daemon is still open".to_string(),
        ..lesson()
    }
}

fn principle() -> ProposalInput {
    ProposalInput {
        content: MemoryContent::Principle {
            origin: PrincipleOrigin::Abstracted,
        },
        applies_when: scope(None, "designing a module interface"),
        summary: "Deep modules hide more than they expose".to_string(),
        ..lesson()
    }
}

fn store() -> (TempDir, MemoryStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = MemoryStore::open_in_state(dir.path()).unwrap();
    (dir, store)
}

fn validation(result: anyhow::Result<i64>) -> String {
    let err = result.expect_err("the proposal must be refused");
    match err.downcast_ref::<MemoryError>() {
        Some(MemoryError::Validation(reason)) => reason.clone(),
        other => panic!("expected a validation error, got {other:?}: {err:#}"),
    }
}

#[test]
fn store_lives_under_the_state_root_and_schema_v1_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = default_path(dir.path());
    assert_eq!(path, dir.path().join("memory").join("memory.sqlite3"));
    assert_eq!(schema::VERSION, 1);
    {
        let mut store = MemoryStore::open_in_state(dir.path()).unwrap();
        assert_eq!(store.path(), path.as_path());
        store.propose(&lesson(), dir.path()).unwrap();
    }
    assert!(path.is_file());
    let store = MemoryStore::open(&path).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 1);
    let proposed = MemoryFilter {
        status: Some(MemoryStatus::Proposed),
        ..MemoryFilter::default()
    };
    assert_eq!(store.list(&proposed).unwrap().len(), 1);
}

#[test]
fn linked_worktrees_share_a_project_key_and_other_repos_do_not() {
    let Some(git_bin) = find_git() else { return };
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main");
    let other = dir.path().join("other");
    repo(&git_bin, &main);
    repo(&git_bin, &other);
    let linked = dir.path().join("linked");
    git(
        &git_bin,
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            linked.to_str().unwrap(),
        ],
    );
    std::fs::create_dir_all(linked.join("src")).unwrap();

    let key = project_key(&main).unwrap();
    assert_eq!(key.len(), 64);
    assert_eq!(project_key(&linked).unwrap(), key);
    assert_eq!(project_key(&linked.join("src")).unwrap(), key);
    assert_ne!(project_key(&other).unwrap(), key);
}

#[test]
fn valid_lesson_tried_failed_not_tried_and_principle_proposals_are_accepted() {
    let (dir, mut store) = store();
    for input in [lesson(), tried_failed(), not_tried(), principle()] {
        let kind = input.content.kind();
        let id = store.propose(&input, dir.path()).unwrap();
        let record = store.get(id).unwrap();
        assert_eq!(record.content.kind(), kind);
        assert_eq!(record.status, MemoryStatus::Proposed);
        assert_eq!(record.content, input.content);
        assert_eq!(record.applies_when, input.applies_when);
        assert_eq!(record.citations.len(), 1);
    }
}

#[test]
fn proposals_without_cause_or_with_bare_stubs_are_refused() {
    let (dir, mut store) = store();
    let missing_cause = lesson_with(causal("a busy timeout on every connection", "  "));
    assert!(validation(store.propose(&missing_cause, dir.path())).contains("cause"));

    let bare_task = lesson_with(causal("T-5", "it worked in T-5"));
    assert!(validation(store.propose(&bare_task, dir.path())).contains("task ID"));

    let bare_role = lesson_with(causal("sonnet-1", "sonnet-1 knows the store"));
    assert!(validation(store.propose(&bare_role, dir.path())).contains("worker role"));

    let bare_file = lesson_with(causal(
        "a busy timeout on every connection",
        "crates/horch-core/src/memory/store.rs",
    ));
    assert!(validation(store.propose(&bare_file, dir.path())).contains("file path"));

    let no_citation = ProposalInput {
        citations: Vec::new(),
        ..lesson()
    };
    assert!(validation(store.propose(&no_citation, dir.path())).contains("citation"));

    let bad_date = ProposalInput {
        citations: vec![Citation {
            cited_at: "last week".to_string(),
            ..citation(CitationKind::Task, "T-3")
        }],
        ..lesson()
    };
    assert!(validation(store.propose(&bad_date, dir.path())).contains("date"));

    let no_context = ProposalInput {
        applies_when: scope(Some("p1"), " "),
        ..lesson()
    };
    assert!(validation(store.propose(&no_context, dir.path())).contains("applies_when"));

    let two_lines = ProposalInput {
        applies_when: scope(Some("p1"), "line 1\nline 2"),
        ..lesson()
    };
    assert!(validation(store.propose(&two_lines, dir.path())).contains("1 line"));

    let unscoped = ProposalInput {
        applies_when: scope(None, "opening a shared SQLite file"),
        ..tried_failed()
    };
    assert!(validation(store.propose(&unscoped, dir.path())).contains("project"));

    let scoped_principle = ProposalInput {
        applies_when: scope(Some("p1"), "designing a module interface"),
        ..principle()
    };
    assert!(validation(store.propose(&scoped_principle, dir.path())).contains("project"));

    let no_approach = ProposalInput {
        content: MemoryContent::TriedFailed {
            approach: String::new(),
            cause: "the lock file stayed".to_string(),
        },
        ..tried_failed()
    };
    assert!(validation(store.propose(&no_approach, dir.path())).contains("approach"));

    let no_reason = ProposalInput {
        content: MemoryContent::NotTried {
            option: "a single writer daemon".to_string(),
            reason: String::new(),
        },
        ..not_tried()
    };
    assert!(validation(store.propose(&no_reason, dir.path())).contains("reason"));

    let proposed = MemoryFilter {
        status: Some(MemoryStatus::Proposed),
        ..MemoryFilter::default()
    };
    assert!(store.list(&proposed).unwrap().is_empty());
}

#[test]
fn lesson_statement_says_may_after_1_run_and_should_after_2() {
    let mut lesson = causal("WAL mode", "readers do not block the writer");
    assert_eq!(
        render_lesson_statement(&lesson, 1),
        "In a SQLite store opened by many processes, WAL mode may be necessary to avoid lost writes, because readers do not block the writer"
    );
    assert_eq!(
        render_lesson_statement(&lesson, 2),
        "In a SQLite store opened by many processes, WAL mode should be necessary to avoid lost writes, because readers do not block the writer"
    );
    lesson.polarity = LessonPolarity::DoesNotHelp;
    assert_eq!(
        render_lesson_statement(&lesson, 0),
        "In a SQLite store opened by many processes, WAL mode may not help avoid lost writes, because readers do not block the writer"
    );
    assert_eq!(
        render_lesson_statement(&lesson, 3),
        "In a SQLite store opened by many processes, WAL mode should not help avoid lost writes, because readers do not block the writer"
    );
    assert_eq!(BOOK_SEED_MARKER, "from a book, no evidence from us yet");
}

#[test]
fn file_citations_store_sha256_digests_and_proposals_stay_out_of_active_lists() {
    let (dir, mut store) = store();
    let repo_root = dir.path().join("repo");
    std::fs::create_dir_all(repo_root.join("src")).unwrap();
    std::fs::write(repo_root.join("src/lib.rs"), b"fn main() {}\n").unwrap();
    let input = ProposalInput {
        citations: vec![
            citation(CitationKind::File, "src/lib.rs"),
            citation(CitationKind::Commit, "abc1234"),
        ],
        ..lesson()
    };
    let id = store.propose(&input, &repo_root).unwrap();
    let record = store.get(id).unwrap();
    let expected = horch_core::digest::sha256_bytes(b"fn main() {}\n").to_string();
    assert_eq!(
        record.citations[0].file_digest.as_deref(),
        Some(expected.as_str())
    );
    assert_eq!(record.citations[1].file_digest, None);

    let missing = ProposalInput {
        citations: vec![citation(CitationKind::File, "src/gone.rs")],
        ..lesson()
    };
    assert!(validation(store.propose(&missing, &repo_root)).contains("src/gone.rs"));

    let active = MemoryFilter {
        status: Some(MemoryStatus::Active),
        ..MemoryFilter::default()
    };
    assert!(store.list(&active).unwrap().is_empty());
    let proposed = MemoryFilter {
        status: Some(MemoryStatus::Proposed),
        project_key: Some("p1".to_string()),
        kind: Some(MemoryKind::Lesson),
    };
    let listed = store.list(&proposed).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].memory_id, id);
}

#[test]
fn get_of_an_unknown_memory_is_not_found() {
    let (_dir, store) = store();
    let err = store.get(42).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<MemoryError>(),
        Some(MemoryError::NotFound(42))
    ));
}

#[test]
fn session_opt_in_defaults_off_and_runs_record_the_flag() {
    let (_dir, mut store) = store();
    assert!(!store.session_enabled("ws-1").unwrap());
    store.set_session_enabled("ws-1", "p1", true).unwrap();
    assert!(store.session_enabled("ws-1").unwrap());
    assert!(!store.session_enabled("ws-2").unwrap());
    store.set_session_enabled("ws-1", "p1", false).unwrap();
    assert!(!store.session_enabled("ws-1").unwrap());

    store.record_run_start("run-1", "p1", false).unwrap();
    store.set_run_memory_enabled("run-1", true).unwrap();
    store.record_run_close("run-1").unwrap();
    let conn = rusqlite::Connection::open(store.path()).unwrap();
    let (enabled, closed): (bool, Option<String>) = conn
        .query_row(
            "SELECT memory_enabled, closed_at FROM memory_runs WHERE run_id = 'run-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(enabled);
    assert!(closed.is_some());
    let err = store.record_run_close("run-9").unwrap_err();
    assert!(matches!(
        err.downcast_ref::<MemoryError>(),
        Some(MemoryError::RunNotFound(run)) if run == "run-9"
    ));
}

#[test]
fn record_recall_child_writes_with_the_pinned_clock() {
    let Some(db) = std::env::var_os(CHILD_DB) else {
        return;
    };
    let now = std::env::var("HORCH_NOW").unwrap();
    horch_core::clock::install(horch_core::clock::parse(&now), None);
    let mut store = MemoryStore::open(Path::new(&db)).unwrap();
    store.record_run_start("run-1", "p1", true).unwrap();
    let id = store.propose(&lesson(), Path::new(".")).unwrap();
    let recall = store
        .record_recall("run-1", "T-3", "rust-developer-1", id)
        .unwrap();
    assert_eq!(recall.recalled_at, now);
}

#[test]
fn record_recall_stores_run_task_worker_memory_and_pinned_time() {
    let dir = tempfile::tempdir().unwrap();
    let db = default_path(dir.path());
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "memory_store::record_recall_child_writes_with_the_pinned_clock",
            "--test-threads=1",
        ])
        .env(CHILD_DB, &db)
        .env("HORCH_NOW", PINNED)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "child failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));

    let store = MemoryStore::open(&db).unwrap();
    let proposed = MemoryFilter {
        status: Some(MemoryStatus::Proposed),
        ..MemoryFilter::default()
    };
    let id = store.list(&proposed).unwrap()[0].memory_id;
    let conn = rusqlite::Connection::open(&db).unwrap();
    let row: (String, String, String, i64, String, Option<String>) = conn
        .query_row(
            "SELECT run_id, task_id, worker_id, memory_id, recalled_at, verdict FROM memory_recalls",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            "run-1".to_string(),
            "T-3".to_string(),
            "rust-developer-1".to_string(),
            id,
            PINNED.to_string(),
            None
        )
    );

    let (_d, mut other) = store_with_run();
    let err = other.record_recall("run-1", "T-3", "w", 77).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<MemoryError>(),
        Some(MemoryError::NotFound(77))
    ));
}

fn store_with_run() -> (TempDir, MemoryStore) {
    let (dir, mut store) = store();
    store.record_run_start("run-1", "p1", true).unwrap();
    (dir, store)
}
