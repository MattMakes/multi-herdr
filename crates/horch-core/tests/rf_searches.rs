use std::path::{Path, PathBuf};

use horch_core::clock;
use horch_core::execution::legacy::Record;
use horch_core::taskledger::model::{
    Actor, SearchFollowVia, SearchHitClass, SearchKind, SearchSource,
};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::searches::{
    attribute_skill_follow_up, attribute_teammate_follow_up, list_searches, record_search, Caller,
    NewHit, NewSearch, SearchRecord, SkillFollowUp, TeammateFollowUp,
};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;
use horch_core::telemetry::invocations::{
    Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::telemetry::query::skill_graph::{
    enrich_follow_ups, read_searches, search_offers, LoadSource, MeasuredLoad, SearchOffers,
    SkillTelemetry,
};
use horch_core::telemetry::query::TimeWindow;
use horch_core::usage::SkillLoad;

const TEN: &str = "2026-12-01T10:00:00Z";
const WORKSPACE: &str = "w1";

struct Ledger {
    dir: tempfile::TempDir,
    store: Store,
}

struct Claimed {
    worker_id: String,
    run_id: String,
    task_id: String,
}

impl Ledger {
    fn new() -> Ledger {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        Ledger { dir, store }
    }

    fn db(&self) -> PathBuf {
        self.dir.path().join("ledger.sqlite3")
    }

    fn project(&self) -> String {
        runs::root_key(self.dir.path())
    }

    fn run(&self, slug: &str, workspace: Option<&str>) -> String {
        let new = NewRun {
            slug: slug.into(),
            workspace_id: workspace.map(str::to_owned),
            ..NewRun::default()
        };
        runs::create(self.store.conn(), self.dir.path(), &new)
            .unwrap()
            .run_id
    }

    fn claimed_worker(&mut self, slug: &str, role: &str) -> Claimed {
        let run_id = self.run(slug, Some(slug));
        let run = runs::get(self.store.conn(), &run_id).unwrap();
        let task = NewTask::work("t", "tickets/t.md", "sonnet");
        let worker = NewWorker {
            run_id: run_id.clone(),
            persona: "sonnet".into(),
            role: Some(role.into()),
            ..NewWorker::default()
        };
        self.store
            .immediate(|tx| {
                tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                let worker_id = workers::insert(tx, &worker)?;
                tasks::claim(tx, &worker_id)?;
                let task_id = workers::get(tx, &worker_id)?.task_id.unwrap();
                Ok(Claimed {
                    worker_id,
                    run_id,
                    task_id,
                })
            })
            .unwrap()
    }

    fn search(&mut self, caller: &Caller, offer: &Offer<'_>) -> i64 {
        let hits: Vec<NewHit> = offer.results.iter().map(|id| hit(id)).collect();
        let source = match offer.kind {
            SearchKind::Skill => SearchSource::SkillsSearch,
            SearchKind::Teammate => SearchSource::TeammatesSearch,
        };
        let search = NewSearch {
            caller,
            kind: offer.kind,
            source,
            query: "fix the parser",
            hits: &hits,
            at: offer.at,
        };
        record_search(&mut self.store, &search).unwrap()
    }

    fn read_skill(&mut self, caller: &Caller, skill_id: &str, at: &str) -> bool {
        let follow = SkillFollowUp {
            caller,
            skill_id,
            via: SearchFollowVia::SkillsRead,
            at,
        };
        attribute_skill_follow_up(&mut self.store, &follow).unwrap()
    }

    fn spawn(&mut self, run: Option<&str>, workspace: Option<&str>, name: &str, at: &str) -> bool {
        let follow = TeammateFollowUp {
            run_id: run,
            workspace,
            persona: name,
            via: SearchFollowVia::WorkerSpawned,
            at,
        };
        attribute_teammate_follow_up(&mut self.store, &follow).unwrap()
    }

    fn all(&self) -> Vec<SearchRecord> {
        list_searches(self.store.conn(), None).unwrap()
    }

    fn followed(&self) -> Vec<(i64, String)> {
        followed(&self.all())
    }
}

struct Offer<'a> {
    kind: SearchKind,
    at: &'a str,
    results: &'a [&'a str],
}

fn skills<'a>(at: &'a str, results: &'a [&'a str]) -> Offer<'a> {
    Offer {
        kind: SearchKind::Skill,
        at,
        results,
    }
}

fn teammates<'a>(at: &'a str, results: &'a [&'a str]) -> Offer<'a> {
    Offer {
        kind: SearchKind::Teammate,
        at,
        results,
    }
}

fn hit(id: &str) -> NewHit {
    NewHit {
        result_id: id.into(),
        score: 1.5,
        hit_class: None,
        in_start_together: false,
    }
}

fn worker(id: &str) -> Caller {
    Caller {
        worker_id: Some(id.into()),
        ..Caller::default()
    }
}

fn orchestrator(project: &str, workspace: &str) -> Caller {
    Caller {
        role: Some("orchestrator".into()),
        project: Some(project.into()),
        workspace: Some(workspace.into()),
        ..Caller::default()
    }
}

fn followed(searches: &[SearchRecord]) -> Vec<(i64, String)> {
    let mut found = Vec::new();
    for search in searches {
        for hit in search.hits.iter().filter(|h| h.followed_at.is_some()) {
            found.push((search.search_id, hit.result_id.clone()));
        }
    }
    found
}

fn window(from: &str, to: &str) -> TimeWindow {
    TimeWindow {
        from: clock::parse(from).unwrap(),
        to: clock::parse(to).unwrap(),
    }
}

fn files_holding(dir: &Path, needle: &str) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .filter(|path| {
            let bytes = std::fs::read(path).unwrap();
            bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
        })
        .collect()
}

#[test]
fn a_search_keeps_the_term_count_and_the_hash_and_never_the_query_text() {
    let mut l = Ledger::new();
    let hits = [NewHit {
        hit_class: Some(SearchHitClass::Related),
        in_start_together: true,
        ..hit("tdd")
    }];
    for query in [
        "  Fix the\n SENTINELQUERY\tparser ",
        "Fix the SENTINELQUERY parser",
    ] {
        let search = NewSearch {
            caller: &Caller::default(),
            kind: SearchKind::Teammate,
            source: SearchSource::MapSelector,
            query,
            hits: &hits,
            at: TEN,
        };
        record_search(&mut l.store, &search).unwrap();
    }

    let rows = l.all();
    assert_eq!(rows[0].query_terms, 3, "'the' is a stop word");
    assert_eq!(
        rows[0].query_sha256,
        "5ce2bda8069bb2f36399dd52c94f0f574476ce30af5931eb0f745583a50ede11"
    );
    assert_eq!(rows[0].query_sha256, rows[1].query_sha256);
    assert_eq!(
        (rows[0].kind.as_str(), rows[0].source.as_str()),
        ("teammate", "map_selector")
    );
    let stored = &rows[0].hits[0];
    assert_eq!(
        (
            stored.rank,
            stored.score,
            stored.hit_class.as_deref(),
            stored.in_start_together
        ),
        (1, 1.5, Some("related"), true)
    );
    assert_eq!(
        files_holding(l.dir.path(), "SENTINELQUERY"),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn a_worker_search_takes_its_run_task_role_and_persona_from_the_worker_row() {
    let mut l = Ledger::new();
    let w = l.claimed_worker("r1", "sonnet-1");
    l.run("r2", Some(WORKSPACE));
    let caller = Caller {
        run_key: Some("r2".into()),
        ..worker(&w.worker_id)
    };
    l.search(&caller, &skills(TEN, &["tdd"]));

    let row = l.all().remove(0);
    assert_eq!(row.worker_id, Some(w.worker_id));
    assert_eq!((row.run_id, row.task_id), (Some(w.run_id), Some(w.task_id)));
    assert_eq!(row.run_slug.as_deref(), Some("r1"));
    assert_eq!(row.role.as_deref(), Some("sonnet-1"));
    assert_eq!(row.persona.as_deref(), Some("sonnet"));
}

#[test]
fn a_search_without_a_worker_finds_its_run_by_name_then_workspace_then_project() {
    let mut l = Ledger::new();
    let project = l.project();
    let named = l.run("named", Some("w-named"));
    let own = l.run("own", Some(WORKSPACE));
    let by_name = Caller {
        run_key: Some("named".into()),
        ..orchestrator(&project, WORKSPACE)
    };
    let unknown_worker = Caller {
        worker_id: Some("gone".into()),
        ..orchestrator(&project, WORKSPACE)
    };
    for caller in [
        by_name,
        orchestrator(&project, WORKSPACE),
        unknown_worker,
        orchestrator(&project, "w-other"),
        Caller::default(),
    ] {
        l.search(&caller, &skills(TEN, &["tdd"]));
    }
    let unbound = l.run("unbound", None);
    l.search(&orchestrator(&project, "w-other"), &skills(TEN, &["tdd"]));

    let runs: Vec<_> = l.all().into_iter().map(|s| s.run_id).collect();
    assert_eq!(
        runs,
        [
            Some(named),
            Some(own.clone()),
            Some(own),
            None,
            None,
            Some(unbound)
        ],
        "a run of another workspace is never taken"
    );
}

#[test]
fn a_skill_read_follows_the_newest_search_of_the_same_worker_at_any_later_time() {
    let mut l = Ledger::new();
    let a = worker(&l.claimed_worker("r1", "sonnet-1").worker_id);
    let b = worker(&l.claimed_worker("r2", "sonnet-1").worker_id);
    l.search(&a, &skills(TEN, &["tdd", "check"]));
    let newest = l.search(&a, &skills("2026-12-01T10:05:00Z", &["check", "tdd"]));
    l.search(&a, &skills("2026-12-01T16:00:00Z", &["tdd"]));
    l.search(&b, &skills("2026-12-01T10:06:00Z", &["tdd", "check"]));

    let next_day = "2026-12-01T15:00:00Z";
    assert!(l.read_skill(&a, "tdd", next_day));
    assert!(l.read_skill(&a, "check", next_day));
    assert!(!l.read_skill(&a, "debug", next_day), "no search offered it");

    assert_eq!(
        l.followed(),
        [(newest, "check".to_owned()), (newest, "tdd".to_owned())]
    );
    let hit = &l.all()[1].hits[0];
    assert_eq!(hit.followed_at.as_deref(), Some(next_day));
    assert_eq!(hit.followed_via.as_deref(), Some("skills_read"));
}

#[test]
fn a_skill_read_without_a_worker_follows_its_role_for_30_minutes() {
    let mut l = Ledger::new();
    let project = l.project();
    let me = orchestrator(&project, WORKSPACE);
    let id = l.search(&me, &skills(TEN, &["tdd", "check"]));

    assert!(!l.read_skill(&me, "tdd", "2026-12-01T10:30:01Z"));
    let other_role = Caller {
        role: Some("reviewer".into()),
        ..me.clone()
    };
    for stranger in [other_role, orchestrator(&project, "w2"), Caller::default()] {
        assert!(!l.read_skill(&stranger, "tdd", TEN), "{stranger:?}");
    }
    assert!(l.read_skill(&me, "tdd", "2026-12-01T10:30:00Z"));
    assert_eq!(l.followed(), [(id, "tdd".to_owned())]);
}

#[test]
fn each_teammate_spawned_in_the_run_within_30_minutes_follows_its_own_hit() {
    let mut l = Ledger::new();
    let run = l.run("r1", Some(WORKSPACE));
    let other = l.run("r2", Some("w2"));
    let me = orchestrator(&l.project(), WORKSPACE);
    let id = l.search(&me, &teammates(TEN, &["opus", "sonnet", "codex"]));
    l.search(&me, &skills(TEN, &["opus"]));

    assert!(!l.spawn(Some(&other), Some("w2"), "opus", TEN));
    assert!(!l.spawn(Some(&run), None, "opus", "2026-12-01T10:30:01Z"));
    assert!(!l.spawn(Some(&run), None, "opus", "2026-12-01T09:59:59Z"));
    assert!(l.spawn(Some(&run), None, "opus", "2026-12-01T10:30:00Z"));
    assert!(l.spawn(Some(&run), None, "sonnet", TEN));

    assert_eq!(
        l.followed(),
        [(id, "opus".to_owned()), (id, "sonnet".to_owned())]
    );
}

#[test]
fn a_spawn_in_a_new_run_follows_the_search_the_workspace_made_before_the_run() {
    let mut l = Ledger::new();
    let me = orchestrator(&l.project(), WORKSPACE);
    let id = l.search(&me, &teammates(TEN, &["opus", "sonnet"]));
    let run = l.run("r1", Some(WORKSPACE));

    assert!(!l.spawn(Some(&run), Some("w2"), "opus", TEN));
    assert!(l.spawn(Some(&run), Some(WORKSPACE), "opus", TEN));
    assert!(l.spawn(None, Some(WORKSPACE), "sonnet", TEN));
    assert_eq!(
        l.followed(),
        [(id, "opus".to_owned()), (id, "sonnet".to_owned())]
    );
}

#[test]
fn a_follow_up_time_that_is_not_a_time_is_an_error() {
    let mut l = Ledger::new();
    let follow = TeammateFollowUp {
        run_id: None,
        workspace: Some(WORKSPACE),
        persona: "opus",
        via: SearchFollowVia::TaskQueued,
        at: "soon",
    };
    let error = attribute_teammate_follow_up(&mut l.store, &follow).unwrap_err();
    assert!(error.to_string().contains("soon"), "{error}");
}

#[test]
fn searches_list_by_time_then_id_inside_the_window_with_hits_by_rank() {
    let mut l = Ledger::new();
    let w = worker(&l.claimed_worker("r1", "sonnet-1").worker_id);
    let late = l.search(&w, &skills("2026-12-01T12:00:00Z", &["z", "a", "m"]));
    let first = l.search(&Caller::default(), &skills(TEN, &[]));
    let second = l.search(&w, &skills(TEN, &["b"]));

    let ids = |rows: &[SearchRecord]| rows.iter().map(|s| s.search_id).collect::<Vec<_>>();
    let all = l.all();
    assert_eq!(ids(&all), [first, second, late]);
    assert_eq!(all[0].run_id, None, "a standalone search is listed");
    let ranked: Vec<_> = all[2]
        .hits
        .iter()
        .map(|h| (h.rank, h.result_id.as_str()))
        .collect();
    assert_eq!(ranked, [(1, "z"), (2, "a"), (3, "m")]);

    let inside = window(TEN, "2026-12-01T12:00:00Z");
    let listed = list_searches(l.store.conn(), Some(&inside)).unwrap();
    assert_eq!(
        ids(&listed),
        [first, second],
        "the end is not in the window"
    );
}

#[test]
fn the_reader_changes_no_ledger_and_reads_an_absent_or_old_one_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("ledger.sqlite3");
    assert!(read_searches(&db).unwrap().is_empty());
    assert!(!db.exists(), "the read creates no ledger");
    let old = rusqlite::Connection::open(&db).unwrap();
    old.execute_batch("CREATE TABLE other (id INTEGER)")
        .unwrap();
    drop(old);
    assert!(read_searches(&db).unwrap().is_empty());
    std::fs::write(&db, "not sqlite at all, not sqlite at all, not sqlite").unwrap();
    assert!(read_searches(&db).is_err());

    let mut l = Ledger::new();
    l.search(&Caller::default(), &skills(TEN, &["tdd"]));
    assert_eq!(read_searches(&l.db()).unwrap(), l.all());
}

fn transcript_load(role: &str, task: &str, skill: &str, ts: &str) -> MeasuredLoad {
    let record = Record {
        record_id: format!("{role}-{task}-{skill}-{ts}"),
        role: role.into(),
        task_id: Some(task.into()),
        ..Record::default()
    };
    let load = SkillLoad {
        ts: ts.into(),
        skill: skill.into(),
    };
    MeasuredLoad::from_transcript(&record, 0, &load)
}

#[test]
fn a_transcript_load_of_the_same_task_follows_the_hit_in_memory_only() {
    let mut l = Ledger::new();
    let w = l.claimed_worker("r1", "sonnet-1");
    let caller = worker(&w.worker_id);
    l.search(&caller, &skills("2026-12-01T09:00:00Z", &["tdd", "check"]));
    let newest = l.search(&caller, &skills(TEN, &["tdd", "check", "debug"]));
    l.read_skill(&caller, "check", "2026-12-01T10:01:00Z");
    let loads = [
        transcript_load(
            "sonnet-1",
            &w.task_id,
            "horch:tdd",
            "2026-12-01T10:02:03.500Z",
        ),
        transcript_load("sonnet-1", &w.task_id, "check", "2026-12-01T10:03:00Z"),
        transcript_load("sonnet-1", "other-task", "debug", "2026-12-01T10:04:00Z"),
        transcript_load("sonnet-2", &w.task_id, "debug", "2026-12-01T10:04:00Z"),
        transcript_load("sonnet-1", &w.task_id, "debug", "2026-12-01T08:00:00Z"),
    ];
    let telemetry = SkillTelemetry::new(&[], loads, &[LoadSource::Transcript]);

    let mut rows = read_searches(&l.db()).unwrap();
    enrich_follow_ups(&mut rows, &telemetry, &[]);

    assert_eq!(
        followed(&rows),
        [(newest, "tdd".to_owned()), (newest, "check".to_owned())]
    );
    let hits = &rows[1].hits;
    assert_eq!(hits[0].followed_at.as_deref(), Some("2026-12-01T10:02:03Z"));
    assert_eq!(hits[0].followed_via, None, "no horch command loaded it");
    assert_eq!(hits[1].followed_at.as_deref(), Some("2026-12-01T10:01:00Z"));
    assert_eq!(l.followed(), [(newest, "check".to_owned())]);
}

fn invocation(name: &str, outcome: InvocationOutcome, ts: &str) -> Invocation {
    let mut row = Invocation::new(name.into(), InvocationMode::Fresh, InvokedBy::Orchestrator);
    row.ts = ts.into();
    row.outcome = outcome;
    row.workspace = Some(WORKSPACE.into());
    row
}

#[test]
fn a_spawn_of_the_run_or_the_workspace_follows_the_teammate_hit_in_memory() {
    use InvocationOutcome::{LaunchFailed, Refused, Spawned, Substituted};
    let mut l = Ledger::new();
    let me = orchestrator(&l.project(), WORKSPACE);
    let before = l.search(&me, &teammates("2026-12-01T09:00:00Z", &["opus"]));
    l.run("r1", Some(WORKSPACE));
    let names = ["opus", "sonnet", "codex", "pi", "gemini"];
    let in_run = l.search(&me, &teammates(TEN, &names));
    let in_r1 = |mut row: Invocation| {
        row.run = Some("r1".into());
        row
    };
    let mut substituted = in_r1(invocation("grok", Substituted, "2026-12-01T10:02:00Z"));
    substituted.ran_as = Some("sonnet".into());
    let invocations = [
        invocation("opus", Spawned, "2026-12-01T09:10:00Z"),
        in_r1(invocation("opus", Spawned, "2026-12-01T10:01:00Z")),
        substituted,
        in_r1(invocation("codex", Refused, "2026-12-01T10:03:00Z")),
        in_r1(invocation("codex", LaunchFailed, "2026-12-01T10:03:00Z")),
        in_r1(invocation("pi", Spawned, "2026-12-01T10:30:01Z")),
        invocation("gemini", Spawned, "2026-12-01T10:04:00Z"),
    ];

    let mut rows = read_searches(&l.db()).unwrap();
    enrich_follow_ups(&mut rows, &SkillTelemetry::default(), &invocations);

    assert_eq!(
        followed(&rows),
        [
            (before, "opus".to_owned()),
            (in_run, "opus".to_owned()),
            (in_run, "sonnet".to_owned()),
        ]
    );
    let via = rows[1].hits[0].followed_via.as_deref();
    assert_eq!(via, Some("worker_spawned"));
    assert_eq!(l.followed(), []);
}

#[test]
fn offers_count_the_searches_of_the_window_and_the_offers_that_were_followed() {
    let mut l = Ledger::new();
    let w = l.claimed_worker("r1", "sonnet-1");
    let caller = worker(&w.worker_id);
    l.search(&caller, &skills("2026-11-30T10:00:00Z", &["tdd"]));
    l.search(&caller, &skills("2026-12-01T09:00:00Z", &["check", "tdd"]));
    l.search(&caller, &skills(TEN, &["tdd"]));
    l.search(&caller, &teammates(TEN, &["tdd"]));
    let load = transcript_load("sonnet-1", &w.task_id, "tdd", "2026-12-01T10:02:00Z");
    let telemetry = SkillTelemetry::new(&[], [load], &[LoadSource::Transcript]);
    let day = window("2026-12-01T00:00:00Z", "2026-12-02T00:00:00Z");
    let rows = read_searches(&l.db()).unwrap();
    let offers = |id| search_offers(&rows, &telemetry, &[], (SearchKind::Skill, id), &day);

    let counts = |offered, followed| SearchOffers { offered, followed };
    assert_eq!(offers("tdd"), counts(2, 1));
    assert_eq!(offers("check"), counts(1, 0));
    assert_eq!(offers("debug"), counts(0, 0));
}
