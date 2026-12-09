use std::collections::BTreeSet;
use std::path::PathBuf;

use horch_core::memory::lifecycle::{approve_proposal, reject_proposal};
use horch_core::memory::model::{
    CitationKind, MemoryContent, MemoryFilter, MemoryKind, MemoryRecord, MemoryStatus,
    PrincipleOrigin, BOOK_SEED_MARKER,
};
use horch_core::memory::project_key;
use horch_core::memory::recall::{recall, render_claim_index, ClaimRecallResult, RecallQuery};
use horch_core::memory::seed::{bundled_seeds, SeedPrinciple};
use horch_core::memory::store::MemoryStore;
use tempfile::TempDir;

const RUN: &str = "run-1";
const APPROVED: &str = "seed-dp-composition-over-inheritance";
const REJECTED: &str = "seed-cc-intention-revealing-names";
const BOOKS: [&str; 5] = [
    "Design Patterns",
    "The Pragmatic Programmer",
    "A Philosophy of Software Design",
    "Clean Code",
    "Clean Architecture",
];

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    path: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let path = dir.path().join("state/memory/memory.sqlite3");
        Fixture {
            _dir: dir,
            root,
            path,
        }
    }

    fn open(&self) -> MemoryStore {
        let mut store = MemoryStore::open(&self.path).unwrap();
        let key = project_key(&self.root).unwrap();
        store.record_run_start(RUN, &key, true).unwrap();
        store
    }

    fn recall(&self, store: &MemoryStore, title: &str) -> ClaimRecallResult {
        let query = RecallQuery {
            run_id: RUN.to_string(),
            task_id: "T-1".to_string(),
            attempt: 1,
            project_root: self.root.clone(),
            title: title.to_string(),
            ticket_text: String::new(),
            own_paths: Vec::new(),
            languages: vec!["Rust".to_string()],
            work_kind: "feature".to_string(),
            creative: false,
        };
        recall(store, &query).unwrap()
    }
}

fn seed(id: &str) -> &'static SeedPrinciple {
    bundled_seeds().iter().find(|s| s.id == id).unwrap()
}

fn principles(store: &MemoryStore) -> Vec<MemoryRecord> {
    store
        .list(&MemoryFilter {
            kind: Some(MemoryKind::Principle),
            ..MemoryFilter::default()
        })
        .unwrap()
}

fn row(store: &MemoryStore, id: &str) -> MemoryRecord {
    principles(store)
        .into_iter()
        .find(|m| m.proposed_by.as_deref() == Some(id))
        .unwrap()
}

fn all_seed_text(seeds: &[SeedPrinciple]) -> Vec<&'static str> {
    seeds
        .iter()
        .flat_map(|s| [s.id, s.summary, s.body, s.applies_context, s.book_topic])
        .collect()
}

fn assert_seed_pending(record: &MemoryRecord) {
    assert_eq!(record.status, MemoryStatus::SeedPending);
    assert_eq!(
        record.content,
        MemoryContent::Principle {
            origin: PrincipleOrigin::BookSeed
        }
    );
    assert_eq!(record.provenance_label.as_deref(), Some(BOOK_SEED_MARKER));
    assert_eq!(record.applies_when.project_key, None);
    assert_eq!(record.confirmed_runs, 0);
    assert_eq!(record.citations.len(), 1);
    assert_eq!(record.citations[0].kind, CitationKind::Decision);
}

#[test]
fn the_dataset_holds_20_to_40_seeds_from_all_5_books() {
    let seeds = bundled_seeds();
    assert!((20..=40).contains(&seeds.len()), "{} seeds", seeds.len());
    let ids: BTreeSet<&str> = seeds.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), seeds.len(), "seed ids are not unique");
    let books: BTreeSet<&str> = seeds.iter().map(|s| s.book_title).collect();
    assert_eq!(books, BOOKS.into_iter().collect());
    for text in all_seed_text(seeds) {
        assert!(!text.trim().is_empty(), "a seed has an empty field");
    }
    assert!(seeds.iter().all(|s| s.id.starts_with("seed-")));
}

#[test]
fn a_fresh_store_loads_every_seed_as_seed_pending() {
    let fixture = Fixture::new();
    let store = fixture.open();
    let rows = principles(&store);
    assert_eq!(rows.len(), bundled_seeds().len());
    for seed in bundled_seeds() {
        let record = row(&store, seed.id);
        assert_seed_pending(&record);
        assert_eq!(record.summary, seed.summary);
        assert_eq!(record.applies_when.context, seed.applies_context);
        assert!(record.citations[0].reference.contains(seed.book_title));
    }
}

fn assert_not_recalled(result: &ClaimRecallResult, seed: &SeedPrinciple) {
    assert_eq!(result.total_matches, 0, "{} was recalled", seed.id);
    assert!(result.entries.is_empty(), "{} is in the result", seed.id);
    let index = render_claim_index(result);
    assert!(!index.contains(seed.summary), "{} is in the index", seed.id);
}

#[test]
fn no_seed_pending_principle_is_in_a_claim_index_or_a_recall_result() {
    let fixture = Fixture::new();
    let store = fixture.open();
    for seed in bundled_seeds() {
        let title = format!("{} {}", seed.applies_context, seed.summary);
        assert_not_recalled(&fixture.recall(&store, &title), seed);
    }
}

fn review_one_of_each(fixture: &Fixture) {
    let store = fixture.open();
    let approve_id = row(&store, APPROVED).memory_id;
    let reject_id = row(&store, REJECTED).memory_id;
    approve_proposal(&store, approve_id, &fixture.root, &[]).unwrap();
    reject_proposal(&store, reject_id, "not for this fleet").unwrap();
}

#[test]
fn reopening_keeps_reviewed_seeds_and_adds_no_duplicates() {
    let fixture = Fixture::new();
    review_one_of_each(&fixture);
    let store = fixture.open();
    assert_eq!(principles(&store).len(), bundled_seeds().len());
    let approved = row(&store, APPROVED);
    assert_eq!(approved.status, MemoryStatus::Active);
    assert_eq!(approved.provenance_label.as_deref(), Some(BOOK_SEED_MARKER));
    assert_eq!(row(&store, REJECTED).status, MemoryStatus::Rejected);
    assert_seed_pending(&row(&store, "seed-pp-orthogonality"));
}

#[test]
fn an_approved_seed_is_recalled_with_the_book_seed_marker() {
    let fixture = Fixture::new();
    review_one_of_each(&fixture);
    let store = fixture.open();
    let result = fixture.recall(&store, seed(APPROVED).summary);
    let approved = row(&store, APPROVED);
    assert_eq!(result.total_matches, 1);
    assert_eq!(result.entries[0].memory_id, approved.memory_id);
    assert_eq!(
        result.entries[0].provenance_label.as_deref(),
        Some(BOOK_SEED_MARKER)
    );
}
