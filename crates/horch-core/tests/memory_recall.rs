use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::memory::model::{
    AppliesWhen, CausalLesson, Citation, CitationKind, LessonPolarity, MemoryContent, MemoryFilter,
    MemoryKind, MemoryStatus, PrincipleOrigin, ProposalInput, RecheckReason,
};
use horch_core::memory::project_key;
use horch_core::memory::recall::{
    recall, render_claim_index, ClaimRecallResult, RecallQuery, MAX_CLAIM_INDEX,
};
use horch_core::memory::store::MemoryStore;
use rusqlite::{params, Connection};
use tempfile::TempDir;

const RUN: &str = "run-1";
const EMPTY_INDEX: &str =
    "Memory: on (0 matching memories for this task). Propose a lesson with: horch memory propose ...";
const OUTRANK: &str = "The ticket and current instructions always outrank a memory. Read a full memory only with: horch memory recall <id>.";
const CONSTRAINTS: &str = "These are constraints, not examples to copy.";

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
    std::fs::create_dir_all(dir.join("src")).unwrap();
    git(git_bin, dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
    std::fs::write(dir.join("src/gone.rs"), "pub fn b() {}\n").unwrap();
    std::fs::write(dir.join("src/kept.rs"), "pub fn c() {}\n").unwrap();
    git(git_bin, dir, &["add", "."]);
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

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    key: String,
    store: MemoryStore,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join("src")).unwrap();
        Fixture::at(dir, root)
    }

    fn at(dir: TempDir, root: PathBuf) -> Fixture {
        let key = project_key(&root).unwrap();
        let mut store = MemoryStore::open_in_state(&dir.path().join("state")).unwrap();
        store.record_run_start(RUN, &key, true).unwrap();
        Fixture {
            _dir: dir,
            root,
            key,
            store,
        }
    }

    fn add(&mut self, input: ProposalInput) -> i64 {
        let id = self.store.propose(&input, &self.root).unwrap();
        self.sql(
            "UPDATE memories SET status = 'active' WHERE memory_id = ?1",
            params![id],
        );
        id
    }

    fn sql(&self, sql: &str, args: impl rusqlite::Params) {
        let conn = Connection::open(self.store.path()).unwrap();
        conn.execute(sql, args).unwrap();
    }

    fn count(&self, sql: &str) -> i64 {
        let conn = Connection::open(self.store.path()).unwrap();
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn link(&self, from: i64, to: i64) {
        self.sql(
            "INSERT INTO memory_links (from_memory_id, to_memory_id, kind, created_at)
             VALUES (?1, ?2, 'related', '2026-12-01')",
            params![from, to],
        );
    }

    fn rank_fields(&self, id: i64, confirmed_runs: i64, updated_at: &str) {
        self.sql(
            "UPDATE memories SET confirmed_runs = ?2, updated_at = ?3 WHERE memory_id = ?1",
            params![id, confirmed_runs, updated_at],
        );
    }

    fn query(&self, title: &str) -> RecallQuery {
        query_at(&self.root, title)
    }

    fn recall(&self, title: &str) -> ClaimRecallResult {
        recall(&self.store, &self.query(title)).unwrap()
    }
}

fn query_at(root: &Path, title: &str) -> RecallQuery {
    RecallQuery {
        run_id: RUN.to_string(),
        task_id: "T-9".to_string(),
        attempt: 1,
        project_root: root.to_path_buf(),
        title: title.to_string(),
        ticket_text: String::new(),
        own_paths: vec!["crates/horch-core/src/memory/recall.rs".to_string()],
        languages: vec!["Rust".to_string()],
        work_kind: "feature".to_string(),
        creative: false,
    }
}

fn ids(result: &ClaimRecallResult) -> Vec<i64> {
    result.entries.iter().map(|e| e.memory_id).collect()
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
        languages: Vec::new(),
        path_globs: Vec::new(),
        task_kinds: Vec::new(),
        context: context.to_string(),
    }
}

fn lesson(project: &str, context: &str) -> ProposalInput {
    ProposalInput {
        content: MemoryContent::Lesson(CausalLesson {
            context: context.to_string(),
            action: "a busy timeout on every connection".to_string(),
            polarity: LessonPolarity::NecessaryTo,
            goal: "avoid lost writes".to_string(),
            cause: "a second writer otherwise fails at once".to_string(),
        }),
        applies_when: scope(Some(project), context),
        summary: format!("Lesson about {context}"),
        body: String::new(),
        citations: vec![citation(CitationKind::Task, "T-3")],
        run_id: Some(RUN.to_string()),
        task_id: Some("T-3".to_string()),
        proposed_by: Some("rust-developer-1".to_string()),
    }
}

fn tried_failed(project: &str, context: &str) -> ProposalInput {
    ProposalInput {
        content: MemoryContent::TriedFailed {
            approach: "a file lock around every write".to_string(),
            cause: "the lock file stayed behind after a crash".to_string(),
        },
        summary: format!("Tried and failed: {context}"),
        ..lesson(project, context)
    }
}

fn not_tried(project: &str, context: &str) -> ProposalInput {
    ProposalInput {
        content: MemoryContent::NotTried {
            option: "a single writer daemon".to_string(),
            reason: "it adds a process to supervise".to_string(),
        },
        summary: format!("Not tried: {context}"),
        ..lesson(project, context)
    }
}

fn principle(context: &str) -> ProposalInput {
    ProposalInput {
        content: MemoryContent::Principle {
            origin: PrincipleOrigin::Abstracted,
        },
        applies_when: scope(None, context),
        summary: format!("Principle about {context}"),
        ..lesson("unused", context)
    }
}

fn with_scope(mut input: ProposalInput, edit: impl FnOnce(&mut AppliesWhen)) -> ProposalInput {
    edit(&mut input.applies_when);
    input
}

fn add_every_kind(fx: &mut Fixture, context: &str) -> [i64; 4] {
    let key = fx.key.clone();
    [
        fx.add(lesson(&key, context)),
        fx.add(tried_failed(&key, context)),
        fx.add(not_tried(&key, context)),
        fx.add(principle(context)),
    ]
}

fn sorted(mut v: Vec<i64>) -> Vec<i64> {
    v.sort_unstable();
    v
}

#[test]
fn project_wall_keeps_project_kinds_in_their_project_and_principles_everywhere() {
    let Some(git_bin) = find_git() else { return };
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    let linked = dir.path().join("a-linked");
    repo(&git_bin, &a);
    repo(&git_bin, &b);
    git(
        &git_bin,
        &a,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            linked.to_str().unwrap(),
        ],
    );
    let mut fx = Fixture::at(dir, a);
    let [lesson_id, failed_id, not_tried_id, principle_id] =
        add_every_kind(&mut fx, "sqlite writer contention");

    let all = vec![lesson_id, failed_id, not_tried_id, principle_id];
    assert_eq!(sorted(ids(&fx.recall("sqlite writer contention"))), all);
    let in_b = recall(&fx.store, &query_at(&b, "sqlite writer contention")).unwrap();
    assert_eq!(ids(&in_b), vec![principle_id]);
    let in_linked = recall(&fx.store, &query_at(&linked, "sqlite writer contention")).unwrap();
    assert_eq!(sorted(ids(&in_linked)), all);
}

#[test]
fn only_active_memories_are_recalled() {
    let mut fx = Fixture::new();
    let key = fx.key.clone();
    let active = fx.add(lesson(&key, "sqlite writer contention"));
    for status in [
        "proposed",
        "seed_pending",
        "rejected",
        "needs_recheck",
        "retired",
    ] {
        let id = fx
            .store
            .propose(&lesson(&key, "sqlite writer contention"), &fx.root)
            .unwrap();
        fx.sql(
            "UPDATE memories SET status = ?2 WHERE memory_id = ?1",
            params![id, status],
        );
    }
    let result = fx.recall("sqlite writer contention");
    assert_eq!(ids(&result), vec![active]);
    assert_eq!(result.total_matches, 1);
}

#[test]
fn hard_applies_when_fields_exclude_memories_with_the_same_context_words() {
    let mut fx = Fixture::new();
    let key = fx.key.clone();
    let context = "sqlite writer contention";
    let excluded = [
        with_scope(lesson(&key, context), |s| {
            s.languages = vec!["python".into()]
        }),
        with_scope(lesson(&key, context), |s| {
            s.path_globs = vec!["docs/**".into()]
        }),
        with_scope(lesson(&key, context), |s| {
            s.task_kinds = vec!["bugfix".into()]
        }),
    ];
    for input in excluded {
        fx.add(input);
    }
    let included = fx.add(with_scope(lesson(&key, context), |s| {
        s.languages = vec!["RUST".into(), "go".into()];
        s.path_globs = vec!["crates/**/memory/*.rs".into()];
        s.task_kinds = vec!["bugfix".into(), "feature".into()];
    }));
    assert_eq!(ids(&fx.recall(context)), vec![included]);
}

#[test]
fn a_matching_phrase_ranks_above_scattered_words_and_unmatched_memories_drop() {
    let mut fx = Fixture::new();
    let key = fx.key.clone();
    let scattered = fx.add(lesson(&key, "push before retry of git"));
    let phrase = fx.add(lesson(&key, "git push retry"));
    fx.add(lesson(&key, "rotate telemetry logs"));
    let result = fx.recall("retry the failed git push");
    assert_eq!(ids(&result), vec![phrase, scattered]);
}

#[test]
fn a_linked_memory_gets_a_bounded_one_hop_boost() {
    let mut fx = Fixture::new();
    let key = fx.key.clone();
    let direct = fx.add(lesson(&key, "git push retry"));
    let linked = fx.add(lesson(&key, "rotate telemetry logs"));
    let weak = fx.add(lesson(&key, "a git checkout"));
    fx.add(lesson(&key, "compile shaders"));
    fx.link(linked, direct);
    let result = fx.recall("retry the git push");
    assert_eq!(ids(&result), vec![direct, linked, weak]);
    assert_eq!(result.total_matches, 3);
}

#[test]
fn equal_scores_break_ties_by_confirmed_runs_then_updated_at_then_id() {
    let mut fx = Fixture::new();
    let key = fx.key.clone();
    let [a, b, c, d] = [0; 4].map(|_| fx.add(lesson(&key, "git push retry")));
    fx.rank_fields(a, 0, "2026-12-01T00:00:00Z");
    fx.rank_fields(b, 2, "2026-12-01T00:00:00Z");
    fx.rank_fields(c, 0, "2026-12-05T00:00:00Z");
    fx.rank_fields(d, 0, "2026-12-01T00:00:00Z");
    assert_eq!(ids(&fx.recall("git push retry")), vec![b, c, a, d]);
}

#[test]
fn twenty_matches_show_five_lines_record_five_impressions_and_name_the_rest() {
    let mut fx = Fixture::new();
    let key = fx.key.clone();
    for _ in 0..20 {
        fx.add(lesson(&key, "git push retry"));
    }
    let result = fx.recall("git push retry");
    assert_eq!(result.entries.len(), MAX_CLAIM_INDEX);
    assert_eq!(result.total_matches, 20);
    assert_eq!(
        fx.count("SELECT count(*) FROM memory_impressions WHERE run_id = 'run-1' AND task_id = 'T-9' AND attempt = 1"),
        5
    );
    let text = render_claim_index(&result);
    let footer = text.lines().last().unwrap();
    assert!(footer.contains("15"), "{text}");
    assert!(
        footer.contains("horch memory list --status active"),
        "{text}"
    );
}

#[test]
fn a_creative_task_gets_no_lessons_and_the_constraints_line() {
    let mut fx = Fixture::new();
    let [_, failed_id, not_tried_id, principle_id] =
        add_every_kind(&mut fx, "naming the dashboard");
    let mut query = fx.query("naming the dashboard");
    query.creative = true;
    let result = recall(&fx.store, &query).unwrap();
    assert_eq!(
        sorted(ids(&result)),
        vec![failed_id, not_tried_id, principle_id]
    );
    assert!(result.entries.iter().all(|e| e.kind != MemoryKind::Lesson));
    assert!(result.creative);
    let text = render_claim_index(&result);
    assert!(text.contains(CONSTRAINTS), "{text}");
    assert!(text.contains(OUTRANK), "{text}");
}

#[test]
fn the_index_renders_one_line_per_entry_and_a_compact_empty_line() {
    let mut fx = Fixture::new();
    assert_eq!(render_claim_index(&fx.recall("anything")), EMPTY_INDEX);
    let key = fx.key.clone();
    let id = fx.add(lesson(&key, "git push retry"));
    let text = render_claim_index(&fx.recall("git push retry"));
    assert!(text.contains(OUTRANK), "{text}");
    assert!(!text.contains(CONSTRAINTS), "{text}");
    let line = text
        .lines()
        .find(|l| l.contains(&format!("#{id}")))
        .unwrap();
    assert!(line.contains("lesson"), "{line}");
    assert!(line.contains("Lesson about git push retry"), "{line}");
    assert!(line.contains("task T-3"), "{line}");
}

fn file_lesson(key: &str, file: &str) -> ProposalInput {
    ProposalInput {
        citations: vec![citation(CitationKind::File, file)],
        ..lesson(key, "git push retry")
    }
}

#[test]
fn an_edited_or_deleted_cited_file_hides_the_memory_at_once() {
    let Some(git_bin) = find_git() else { return };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    repo(&git_bin, &root);
    let mut fx = Fixture::at(dir, root);
    let key = fx.key.clone();
    let changed = fx.add(file_lesson(&key, "src/lib.rs"));
    let missing = fx.add(file_lesson(&key, "src/gone.rs"));
    let kept = fx.add(file_lesson(&key, "src/kept.rs"));
    assert_eq!(
        sorted(ids(&fx.recall("git push retry"))),
        vec![changed, missing, kept]
    );

    std::fs::write(fx.root.join("src/lib.rs"), "pub fn edited() {}\n").unwrap();
    std::fs::remove_file(fx.root.join("src/gone.rs")).unwrap();
    let result = fx.recall("git push retry");
    assert_eq!(ids(&result), vec![kept]);
    assert_eq!(result.swept_stale.len(), 2);
    assert_rechecked(&fx, changed, RecheckReason::CitedFileChanged);
    assert_rechecked(&fx, missing, RecheckReason::CitedFileMissing);
    let lessons = MemoryFilter {
        kind: Some(MemoryKind::Lesson),
        ..MemoryFilter::default()
    };
    assert_eq!(fx.store.list(&lessons).unwrap().len(), 3);
    assert!(fx.recall("git push retry").swept_stale.is_empty());
}

fn assert_rechecked(fx: &Fixture, id: i64, reason: RecheckReason) {
    let record = fx.store.get(id).unwrap();
    assert_eq!(record.status, MemoryStatus::NeedsRecheck);
    assert_eq!(record.recheck_reason, Some(reason));
    assert!(record.recheck_at.is_some());
    assert_eq!(record.citations.len(), 1);
}
