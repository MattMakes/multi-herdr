use std::path::PathBuf;

use horch_core::memory::lifecycle::{
    abstract_principle, approve_proposal, edit_and_approve_proposal, keep_never_recalled,
    mark_recall, never_recalled_due, pending_review_batch, reconfirm_memory, reject_proposal,
    retire_memory, rewrite_memory, AbstractPrincipleInput, MemoryEdit,
};
use horch_core::memory::model::{
    AppliesWhen, CausalLesson, Citation, CitationKind, LessonPolarity, LinkKind, MemoryContent,
    MemoryError, MemoryRecord, MemoryStatus, PrincipleOrigin, ProposalInput, RecallVerdict,
    RecheckReason,
};
use horch_core::memory::project_key;
use horch_core::memory::query::{detail, overview, MemoryOverviewQuery};
use horch_core::memory::recall::{recall, RecallQuery};
use horch_core::memory::staleness::sweep_project_staleness;
use horch_core::memory::store::MemoryStore;
use rusqlite::{params, Connection};
use tempfile::TempDir;

const RUN: &str = "run-memory";
const OLD: &str = "2000-01-01T00:00:00Z";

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
        std::fs::write(root.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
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

    fn propose(&mut self, input: ProposalInput) -> i64 {
        self.store.propose(&input, &self.root).unwrap()
    }

    fn active(&mut self, input: ProposalInput) -> i64 {
        let id = self.propose(input);
        approve_proposal(&self.store, id, &self.root, &[]).unwrap();
        id
    }

    fn lesson(&mut self, context: &str) -> i64 {
        let input = lesson(&self.key, context);
        self.active(input)
    }

    fn get(&self, id: i64) -> MemoryRecord {
        self.store.get(id).unwrap()
    }

    fn sql(&self, sql: &str, args: impl rusqlite::Params) {
        let conn = Connection::open(self.store.path()).unwrap();
        conn.execute(sql, args).unwrap();
    }

    fn backdate(&self, id: i64) {
        self.sql(
            "UPDATE memories SET never_recalled_since_run_at = ?2, created_at = ?2
             WHERE memory_id = ?1",
            params![id, OLD],
        );
    }

    fn closed_runs(&self, project: &str, enabled: bool, year: u32, count: u32) {
        for n in 0..count {
            self.sql(
                "INSERT INTO memory_runs (run_id, project_key, memory_enabled, started_at, closed_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                params![
                    format!("r-{project}-{enabled}-{year}-{n}"),
                    project,
                    enabled,
                    format!("{year}-01-01T00:00:{n:02}Z")
                ],
            );
        }
    }

    fn recalled(&mut self, id: i64) -> i64 {
        self.store
            .record_recall(RUN, "T-1", "rust-developer-1", id)
            .unwrap()
            .recall_id
    }

    fn mark(&mut self, id: i64, verdicts: &[RecallVerdict]) -> bool {
        let mut moved = false;
        for verdict in verdicts {
            let recall_id = self.recalled(id);
            moved = mark_recall(&self.store, recall_id, *verdict, None)
                .unwrap()
                .moved_to_recheck;
        }
        moved
    }

    fn recalled_ids(&self, title: &str) -> Vec<i64> {
        let query = RecallQuery {
            run_id: RUN.to_string(),
            task_id: "T-9".to_string(),
            attempt: 1,
            project_root: self.root.clone(),
            title: title.to_string(),
            ticket_text: String::new(),
            own_paths: Vec::new(),
            languages: Vec::new(),
            work_kind: "feature".to_string(),
            creative: false,
        };
        recall(&self.store, &query)
            .unwrap()
            .entries
            .iter()
            .map(|e| e.memory_id)
            .collect()
    }

    fn due(&self) -> Vec<i64> {
        never_recalled_due(&self.store, Some(&self.key))
            .unwrap()
            .iter()
            .map(|d| d.memory_id)
            .collect()
    }

    fn digest_now(&self) -> String {
        let bytes = std::fs::read(self.root.join("src/lib.rs")).unwrap();
        horch_core::digest::sha256_bytes(&bytes).to_string()
    }
}

fn citation(kind: CitationKind, reference: &str) -> Citation {
    Citation {
        kind,
        reference: reference.to_string(),
        cited_at: "2026-12-01".to_string(),
        file_digest: None,
    }
}

fn causal(cause: &str) -> MemoryContent {
    MemoryContent::Lesson(CausalLesson {
        context: "the memory store".to_string(),
        action: "a busy timeout on every connection".to_string(),
        polarity: LessonPolarity::NecessaryTo,
        goal: "avoid lost writes".to_string(),
        cause: cause.to_string(),
    })
}

fn lesson(project: &str, context: &str) -> ProposalInput {
    ProposalInput {
        content: causal("a second writer otherwise fails at once"),
        applies_when: AppliesWhen {
            project_key: Some(project.to_string()),
            context: context.to_string(),
            ..AppliesWhen::default()
        },
        summary: format!("Lesson about {context}"),
        body: "first body".to_string(),
        citations: vec![
            citation(CitationKind::Task, "T-3"),
            citation(CitationKind::File, "src/lib.rs"),
        ],
        run_id: Some(RUN.to_string()),
        task_id: Some("T-3".to_string()),
        proposed_by: Some("rust-developer-1".to_string()),
    }
}

fn principle(context: &str) -> ProposalInput {
    ProposalInput {
        content: MemoryContent::Principle {
            origin: PrincipleOrigin::Abstracted,
        },
        applies_when: AppliesWhen {
            context: context.to_string(),
            ..AppliesWhen::default()
        },
        summary: format!("Principle about {context}"),
        ..lesson("unused", context)
    }
}

fn memory_error(err: &anyhow::Error) -> &MemoryError {
    err.downcast_ref::<MemoryError>()
        .unwrap_or_else(|| panic!("expected a MemoryError, got {err:#}"))
}

fn file_digest(record: &MemoryRecord) -> Option<String> {
    record
        .citations
        .iter()
        .find(|c| c.kind == CitationKind::File)
        .and_then(|c| c.file_digest.clone())
}

fn edit_summary(summary: &str) -> MemoryEdit {
    MemoryEdit {
        summary: Some(summary.to_string()),
        ..MemoryEdit::default()
    }
}

fn assert_recheck(record: &MemoryRecord, reason: RecheckReason) {
    assert_eq!(record.status, MemoryStatus::NeedsRecheck);
    assert_eq!(record.recheck_reason, Some(reason));
    assert!(record.recheck_at.is_some());
}

#[test]
fn approve_activates_a_proposal_with_one_confirmed_run_and_a_fresh_digest() {
    let mut fx = Fixture::new();
    let id = fx.propose(lesson(&fx.key.clone(), "sqlite writers"));
    std::fs::write(fx.root.join("src/lib.rs"), "pub fn edited() {}\n").unwrap();
    let record = approve_proposal(&fx.store, id, &fx.root, &[]).unwrap();
    assert_eq!(record.status, MemoryStatus::Active);
    assert_eq!(record.confirmed_runs, 1);
    assert_eq!(file_digest(&record), Some(fx.digest_now()));
}

#[test]
fn approving_an_active_memory_is_an_invalid_transition() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    let err = approve_proposal(&fx.store, id, &fx.root, &[]).unwrap_err();
    assert!(matches!(
        memory_error(&err),
        MemoryError::InvalidTransition {
            from: MemoryStatus::Active,
            to: MemoryStatus::Active
        }
    ));
}

#[test]
fn edit_and_approve_keeps_the_prior_text_as_revision_1() {
    let mut fx = Fixture::new();
    let id = fx.propose(lesson(&fx.key.clone(), "sqlite writers"));
    let edit = edit_summary("Busy timeouts stop lost writes");
    let record = edit_and_approve_proposal(&fx.store, id, &edit, &fx.root, &[]).unwrap();
    assert_eq!(record.status, MemoryStatus::Active);
    assert_eq!(record.summary, "Busy timeouts stop lost writes");
    assert_eq!(record.revisions.len(), 1);
    assert_eq!(record.revisions[0].revision_no, 1);
    assert_eq!(
        record.revisions[0].prior_summary,
        "Lesson about sqlite writers"
    );
}

#[test]
fn an_invalid_edit_is_refused_and_writes_nothing() {
    let mut fx = Fixture::new();
    let id = fx.propose(lesson(&fx.key.clone(), "sqlite writers"));
    let edit = MemoryEdit {
        content: Some(causal(" ")),
        ..MemoryEdit::default()
    };
    let err = edit_and_approve_proposal(&fx.store, id, &edit, &fx.root, &[]).unwrap_err();
    assert!(matches!(memory_error(&err), MemoryError::Validation(_)));
    let record = fx.get(id);
    assert_eq!(record.status, MemoryStatus::Proposed);
    assert!(record.revisions.is_empty());
}

#[test]
fn reject_keeps_the_row_with_an_end_date_and_reason() {
    let mut fx = Fixture::new();
    let id = fx.propose(lesson(&fx.key.clone(), "sqlite writers"));
    let record = reject_proposal(&fx.store, id, "duplicate of 4").unwrap();
    assert_eq!(record.status, MemoryStatus::Rejected);
    assert!(record.ended_at.is_some());
    assert_eq!(record.end_reason.as_deref(), Some("duplicate of 4"));
}

#[test]
fn approving_a_superseding_memory_flags_the_old_one_and_hides_it_from_recall() {
    let mut fx = Fixture::new();
    let old = fx.lesson("sqlite writers");
    assert_eq!(fx.recalled_ids("sqlite writers"), vec![old]);
    let new = fx.propose(lesson(&fx.key.clone(), "sqlite writers"));
    approve_proposal(&fx.store, new, &fx.root, &[old]).unwrap();
    assert_recheck(&fx.get(old), RecheckReason::Superseded);
    assert_eq!(fx.recalled_ids("sqlite writers"), vec![new]);
}

#[test]
fn two_harmful_recalls_keep_the_memory_active() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    let moved = fx.mark(id, &[RecallVerdict::Harmful, RecallVerdict::Harmful]);
    assert!(!moved);
    assert_eq!(fx.get(id).status, MemoryStatus::Active);
}

#[test]
fn three_recalls_with_harmful_equal_to_helpful_keep_the_memory_active() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    let verdicts = [
        RecallVerdict::Helpful,
        RecallVerdict::Harmless,
        RecallVerdict::Harmful,
    ];
    assert!(!fx.mark(id, &verdicts));
    assert_eq!(fx.get(id).status, MemoryStatus::Active);
}

#[test]
fn three_recalls_with_more_harmful_than_helpful_flag_the_memory_and_hide_it() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    let verdicts = [
        RecallVerdict::Helpful,
        RecallVerdict::Harmful,
        RecallVerdict::Harmful,
    ];
    assert!(fx.mark(id, &verdicts));
    assert_recheck(&fx.get(id), RecheckReason::HarmThreshold);
    assert!(fx.recalled_ids("sqlite writers").is_empty());
}

#[test]
fn memory_off_runs_never_count_toward_never_recalled() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    fx.backdate(id);
    fx.closed_runs(&fx.key, false, 2001, 10);
    assert!(fx.due().is_empty());
}

#[test]
fn the_tenth_memory_enabled_closed_run_of_the_project_makes_a_lesson_due() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    fx.backdate(id);
    fx.closed_runs("other-project", true, 2001, 10);
    fx.closed_runs(&fx.key, true, 2002, 9);
    assert!(fx.due().is_empty());
    fx.closed_runs(&fx.key, true, 2003, 1);
    let due = never_recalled_due(&fx.store, Some(&fx.key)).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!((due[0].memory_id, due[0].unmatched_runs), (id, 10));
}

#[test]
fn a_principle_counts_memory_enabled_closed_runs_of_every_project() {
    let mut fx = Fixture::new();
    let id = fx.active(principle("error handling"));
    fx.backdate(id);
    fx.closed_runs("project-a", true, 2001, 5);
    fx.closed_runs("project-b", true, 2002, 4);
    assert!(fx.due().is_empty());
    fx.closed_runs("project-c", true, 2003, 1);
    assert_eq!(fx.due(), vec![id]);
}

#[test]
fn a_claim_match_restarts_the_never_recalled_count() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    fx.backdate(id);
    fx.closed_runs(&fx.key, true, 2001, 9);
    fx.sql(
        "INSERT INTO memory_runs (run_id, project_key, memory_enabled, started_at, closed_at)
         VALUES ('r-x', ?1, 1, '2002-01-01T00:00:00Z', '2002-01-02T00:00:00Z')",
        params![fx.key],
    );
    fx.sql(
        "INSERT INTO memory_impressions (run_id, task_id, attempt, memory_id, shown_at)
         VALUES ('r-x', 'T-1', 1, ?1, '2002-01-01T00:00:01Z')",
        params![id],
    );
    fx.closed_runs(&fx.key, true, 2003, 9);
    assert!(fx.due().is_empty());
}

#[test]
fn keep_starts_another_ten_run_cycle() {
    let mut fx = Fixture::new();
    let id = fx.lesson("sqlite writers");
    fx.backdate(id);
    fx.closed_runs(&fx.key, true, 2001, 10);
    assert_eq!(fx.due(), vec![id]);
    keep_never_recalled(&fx.store, id).unwrap();
    assert!(fx.due().is_empty());
    fx.closed_runs(&fx.key, true, 2100, 9);
    assert!(fx.due().is_empty());
    fx.closed_runs(&fx.key, true, 2101, 1);
    assert_eq!(fx.due(), vec![id]);
}

fn stale_lesson(fx: &mut Fixture) -> i64 {
    let id = fx.lesson("sqlite writers");
    std::fs::write(fx.root.join("src/lib.rs"), "pub fn edited() {}\n").unwrap();
    sweep_project_staleness(&fx.store, &fx.key, &fx.root).unwrap();
    assert_recheck(&fx.get(id), RecheckReason::CitedFileChanged);
    id
}

#[test]
fn reconfirm_rehashes_the_cited_file_and_restores_active() {
    let mut fx = Fixture::new();
    let id = stale_lesson(&mut fx);
    let record = reconfirm_memory(&fx.store, id, &fx.root).unwrap();
    assert_eq!(record.status, MemoryStatus::Active);
    assert_eq!(record.recheck_reason, None);
    assert_eq!(record.confirmed_runs, 2);
    assert_eq!(file_digest(&record), Some(fx.digest_now()));
}

#[test]
fn reconfirm_refuses_while_the_cited_file_is_missing() {
    let mut fx = Fixture::new();
    let id = stale_lesson(&mut fx);
    std::fs::remove_file(fx.root.join("src/lib.rs")).unwrap();
    let err = reconfirm_memory(&fx.store, id, &fx.root).unwrap_err();
    assert!(matches!(memory_error(&err), MemoryError::Validation(_)));
    assert_eq!(fx.get(id).status, MemoryStatus::NeedsRecheck);
}

#[test]
fn rewrite_records_a_revision_and_restores_active() {
    let mut fx = Fixture::new();
    let id = stale_lesson(&mut fx);
    let edit = edit_summary("Rewritten lesson");
    let record = rewrite_memory(&fx.store, id, &edit, &fx.root, Some("file moved")).unwrap();
    assert_eq!(record.status, MemoryStatus::Active);
    assert_eq!(record.summary, "Rewritten lesson");
    assert_eq!(record.revisions.len(), 1);
    assert_eq!(record.revisions[0].note.as_deref(), Some("file moved"));
    assert_eq!(file_digest(&record), Some(fx.digest_now()));
}

#[test]
fn retire_ends_the_memory_and_keeps_it_in_history() {
    let mut fx = Fixture::new();
    let id = stale_lesson(&mut fx);
    let record = retire_memory(&fx.store, id, "the module is gone").unwrap();
    assert_eq!(record.status, MemoryStatus::Retired);
    assert!(record.ended_at.is_some());
    assert_eq!(record.end_reason.as_deref(), Some("the module is gone"));
    let history = overview(&fx.store, &MemoryOverviewQuery::default()).unwrap();
    assert_eq!(history.retired.len(), 1);
}

fn abstraction(sources: Vec<i64>) -> AbstractPrincipleInput {
    AbstractPrincipleInput {
        source_ids: sources,
        context: "every store with more than 1 writer".to_string(),
        summary: "Concurrent writers need a wait, not a failure".to_string(),
        body: String::new(),
        evidence_worked: Vec::new(),
        evidence_failed: Vec::new(),
        evidence_not_tried: Vec::new(),
        proposed_by: None,
        operator_approved: true,
    }
}

#[test]
fn one_approved_lesson_cannot_become_a_principle() {
    let mut fx = Fixture::new();
    let a = fx.lesson("sqlite writers");
    let pending = fx.propose(lesson(&fx.key.clone(), "ledger writers"));
    let err = abstract_principle(&fx.store, &abstraction(vec![a, a, pending])).unwrap_err();
    assert!(matches!(
        memory_error(&err),
        MemoryError::InsufficientLessons {
            needed: 2,
            found: 1
        }
    ));
}

#[test]
fn two_approved_cited_lessons_become_an_advisory_principle() {
    let mut fx = Fixture::new();
    let a = fx.lesson("sqlite writers");
    let b = fx.lesson("ledger writers");
    let record = abstract_principle(&fx.store, &abstraction(vec![a, b])).unwrap();
    assert_eq!(record.status, MemoryStatus::Active);
    assert_eq!(
        record.content,
        MemoryContent::Principle {
            origin: PrincipleOrigin::Abstracted
        }
    );
    assert_eq!(record.applies_when.project_key, None);
    assert!(record.provenance_label.unwrap().starts_with("advisory"));
    let mut sources: Vec<i64> = record
        .links
        .iter()
        .filter(|l| l.kind == LinkKind::AbstractedFrom && l.from_memory_id == record.memory_id)
        .map(|l| l.to_memory_id)
        .collect();
    sources.sort_unstable();
    assert_eq!(sources, vec![a, b]);
}

#[test]
fn the_review_batch_blocks_until_proposals_and_recalls_are_reviewed() {
    let mut fx = Fixture::new();
    let active = fx.lesson("sqlite writers");
    let proposal = fx.propose(lesson(&fx.key.clone(), "ledger writers"));
    let recall_id = fx.recalled(active);
    let batch = pending_review_batch(&fx.store, RUN, &fx.key).unwrap();
    assert!(batch.has_blocking_items());
    assert_eq!(batch.proposals[0].memory_id, proposal);
    assert_eq!(batch.unmarked_recalls[0].recall_id, recall_id);
    approve_proposal(&fx.store, proposal, &fx.root, &[]).unwrap();
    mark_recall(
        &fx.store,
        recall_id,
        RecallVerdict::Helpful,
        Some("saved time"),
    )
    .unwrap();
    let batch = pending_review_batch(&fx.store, RUN, &fx.key).unwrap();
    assert!(!batch.has_blocking_items());
}

#[test]
fn the_review_batch_refuses_an_unknown_run() {
    let fx = Fixture::new();
    let err = pending_review_batch(&fx.store, "no-such-run", &fx.key).unwrap_err();
    assert!(matches!(memory_error(&err), MemoryError::RunNotFound(_)));
}

fn store_with_history(fx: &mut Fixture) -> (i64, i64) {
    let helpful = fx.lesson("sqlite writers");
    fx.mark(helpful, &[RecallVerdict::Helpful, RecallVerdict::Harmless]);
    let edit = edit_summary("Rewritten lesson");
    rewrite_memory(&fx.store, helpful, &edit, &fx.root, None).unwrap();
    let idle = fx.lesson("ledger writers");
    fx.backdate(idle);
    fx.closed_runs(&fx.key, true, 2001, 10);
    fx.closed_runs(&fx.key, false, 2002, 2);
    fx.propose(lesson(&fx.key.clone(), "queue writers"));
    (helpful, idle)
}

#[test]
fn overview_reports_proof_totals_and_every_list() {
    let mut fx = Fixture::new();
    let (helpful, idle) = store_with_history(&mut fx);
    let view = overview(&fx.store, &MemoryOverviewQuery::default()).unwrap();
    let stats = &view.stats;
    assert_eq!((stats.memory_on_runs, stats.memory_off_runs), (11, 2));
    assert_eq!(
        (
            stats.total_recalled,
            stats.helpful_count,
            stats.harmless_count
        ),
        (2, 1, 1)
    );
    assert_eq!((stats.active_count, stats.proposed_count), (2, 1));
    assert_eq!(stats.never_recalled_count, 1);
    assert_eq!(view.projects, vec![fx.key.clone()]);
    let item = view.active.iter().find(|i| i.memory_id == helpful).unwrap();
    assert_eq!((item.verdicts.recall_count, item.verdicts.helpful), (2, 1));
    assert_eq!(item.citations.len(), 2);
    assert_eq!(item.marker, "confirmed in 1 run");
    assert_eq!(view.never_recalled[0].memory.memory_id, idle);
    assert_eq!(view.never_recalled[0].runs_since_match, 10);
    assert!(view.never_recalled[0].memory.age_days > 9000);
    assert_eq!(view.pending_proposals.len(), 1);
}

#[test]
fn detail_returns_links_recalls_and_revisions() {
    let mut fx = Fixture::new();
    let (helpful, idle) = store_with_history(&mut fx);
    let principle = abstract_principle(&fx.store, &abstraction(vec![helpful, idle])).unwrap();
    let view = detail(&fx.store, helpful).unwrap();
    assert_eq!(view.revisions.len(), 1);
    assert_eq!(
        view.revisions[0].prior_summary,
        "Lesson about sqlite writers"
    );
    let verdicts: Vec<_> = view.recalls.iter().map(|r| r.verdict).collect();
    assert_eq!(
        verdicts,
        vec![Some(RecallVerdict::Helpful), Some(RecallVerdict::Harmless)]
    );
    assert_eq!(view.links.len(), 1);
    assert_eq!(view.links[0].memory_id, principle.memory_id);
    assert_eq!(view.links[0].kind, LinkKind::AbstractedFrom);
    assert!(!view.links[0].outgoing);
}
