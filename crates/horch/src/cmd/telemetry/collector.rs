use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use horch_core::clock;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};
use horch_core::execution::legacy::Record;
use horch_core::execution::store::LedgerWatch;
use horch_core::routing::snapshot::QuotaEnv;
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::{assemble, Inputs, SkillGraph, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::model::SkillStepReport;
use horch_core::taskledger::searches::SearchRecord;
use horch_core::telemetry::collect::{Collector, Probing, SharedHandle, Snapshot};
use horch_core::telemetry::journal::{DayRequest, IdleClose, JournalInputs};
use horch_core::telemetry::lock::CollectorLock;
use horch_core::telemetry::query::skill_graph::{
    read_searches, read_step_reports, searches_mark, LoadSource, MeasuredLoad, SearchesMark,
    SkillTelemetry, TranscriptLoads,
};
use horch_core::usage::Locations;

use super::server::{self, Server};
use super::status::InFlight;

pub const SUBSCRIBERS: usize = 16;
const JOIN_WITHOUT_A_PAGE_EVERY_S: i64 = 30;
pub type RefreshResult = Result<String, String>;

#[derive(Debug, Default)]
struct Signals {
    seq: u64,
    closed: bool,
    refreshes: Vec<Sender<RefreshResult>>,
    next_id: u64,
    acked: BTreeMap<u64, u64>,
}

#[derive(Debug, Default)]
pub struct Wake {
    signals: Mutex<Signals>,
    changed: Condvar,
    waker: Mutex<Option<Sender<()>>>,
    quota_env: OnceLock<QuotaEnv>,
    pub skill_graph: SkillGraphCache,
}

#[derive(Debug, Clone, Default)]
pub struct SkillUsage {
    pub telemetry: SkillTelemetry,
    pub steps: Vec<SkillStepReport>,
    pub searches: Vec<SearchRecord>,
}

#[derive(Debug, Default)]
pub struct SkillGraphCache {
    graph: OnceLock<Result<Arc<SkillGraph>, String>>,
    usage: RwLock<Arc<SkillUsage>>,
}

impl SkillGraphCache {
    pub fn graph(&self, ctx: &RuntimeContext) -> Result<Arc<SkillGraph>, String> {
        self.graph
            .get_or_init(|| load_graph(ctx).map(Arc::new).map_err(|e| format!("{e:#}")))
            .clone()
    }

    pub fn usage(&self) -> Arc<SkillUsage> {
        Arc::clone(&self.usage.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn set_usage(&self, usage: SkillUsage) {
        *self.usage.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(usage);
    }
}

fn load_skill_graph_aside(ctx: &RuntimeContext, wake: &Arc<Wake>) {
    let (ctx, wake) = (ctx.clone(), Arc::clone(wake));
    let _ = std::thread::Builder::new()
        .name("skill-graph".into())
        .spawn(move || {
            if let Err(e) = wake.skill_graph.graph(&ctx) {
                eprintln!("horch: warning: could not load the skill graph: {e}");
            }
        });
}

fn load_graph(ctx: &RuntimeContext) -> anyhow::Result<SkillGraph> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let roster = crate::cmd::load_roster_unwarned(ctx, None)?;
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )?;
    Ok(assemble(&inputs))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waited {
    Changed(u64),
    Timeout,
    Closed,
}

impl Wake {
    fn lock(&self) -> MutexGuard<'_, Signals> {
        self.signals.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_until(
        &self,
        timeout: Duration,
        ready: impl Fn(&Signals) -> bool,
    ) -> MutexGuard<'_, Signals> {
        let until = Instant::now() + timeout;
        let mut s = self.lock();
        while !ready(&s) && !s.closed {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            s = self
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        s
    }

    pub fn bump(&self) -> u64 {
        let mut s = self.lock();
        s.seq += 1;
        self.changed.notify_all();
        s.seq
    }

    pub fn close(&self) {
        let mut s = self.lock();
        s.closed = true;
        s.refreshes.clear();
        self.changed.notify_all();
    }

    #[cfg(test)]
    pub fn closed(&self) -> bool {
        self.lock().closed
    }

    pub fn subscribers(&self) -> usize {
        self.lock().acked.len()
    }

    pub fn subscribe(self: &Arc<Self>) -> Option<Subscription> {
        let mut s = self.lock();
        if s.acked.len() >= SUBSCRIBERS {
            return None;
        }
        let id = s.next_id;
        s.next_id += 1;
        let seq = s.seq;
        s.acked.insert(id, seq);
        Some(Subscription {
            wake: Arc::clone(self),
            id,
            seq,
        })
    }

    pub fn wait_acked(&self, seq: u64, timeout: Duration) -> bool {
        let s = self.wait_until(timeout, |s| s.acked.values().all(|&a| a >= seq));
        s.acked.values().all(|&a| a >= seq)
    }

    pub fn set_waker(&self, tx: Sender<()>) {
        *self.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
    }

    pub fn ask_refresh(&self) -> Receiver<RefreshResult> {
        let (result, reply) = mpsc::channel();
        let mut s = self.lock();
        if s.closed {
            return reply;
        }
        s.refreshes.push(result);
        drop(s);
        if let Some(tx) = self
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            let _ = tx.send(());
        }
        reply
    }

    fn take_refreshes(&self) -> Vec<Sender<RefreshResult>> {
        std::mem::take(&mut self.lock().refreshes)
    }

    pub fn set_quota_env(&self, env: QuotaEnv) {
        let _ = self.quota_env.set(env);
    }

    pub fn quota_env(&self) -> Option<&QuotaEnv> {
        self.quota_env.get()
    }
}

#[derive(Debug)]
pub struct Subscription {
    wake: Arc<Wake>,
    id: u64,
    seq: u64,
}

impl Subscription {
    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn wait(&mut self, timeout: Duration) -> Waited {
        let seen = self.seq;
        let s = self.wake.wait_until(timeout, |s| s.seq > seen);
        if s.closed {
            Waited::Closed
        } else if s.seq > seen {
            self.seq = s.seq;
            Waited::Changed(s.seq)
        } else {
            Waited::Timeout
        }
    }

    pub fn ack(&self) {
        let mut s = self.wake.lock();
        s.acked.insert(self.id, self.seq);
        self.wake.changed.notify_all();
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.wake.lock().acked.remove(&self.id);
        self.wake.changed.notify_all();
    }
}

#[derive(Debug, Clone)]
pub struct Live {
    pub shared: SharedHandle,
    pub wake: Arc<Wake>,
}

pub struct Running {
    server: Option<Server>,
    pub collector: Collector,
    live: Live,
    ledger_db: Option<PathBuf>,
    ledger_watch: LedgerWatch,
    searches_mark: SearchesMark,
    pub searches_read: u64,
    ctx: Option<RuntimeContext>,
    transcripts: TranscriptLoads,
    joined: Option<JoinedLoads>,
    _lock: CollectorLock,
}

struct JoinedLoads {
    at: DateTime<Utc>,
    records: Arc<Vec<Record>>,
    transcripts_read: u64,
    cli: Vec<MeasuredLoad>,
}

impl JoinedLoads {
    fn is_same(&self, other: &JoinedLoads) -> bool {
        Arc::ptr_eq(&self.records, &other.records)
            && self.transcripts_read == other.transcripts_read
            && self.cli == other.cli
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.live.wake.close();
    }
}

impl Running {
    pub fn start(ctx: &RuntimeContext, lock: CollectorLock) -> Result<Running> {
        let collector = Collector::open_in(
            ctx,
            Locations::from_context(ctx),
            Probing::Scheduled,
            clock::now(),
        )?;
        let mut running = Running::new(collector, lock);
        let wake = Arc::clone(&running.live.wake);
        running.collector.start_summaries(
            ctx,
            Box::new(move || {
                wake.bump();
            }),
        )?;
        running.ledger_db = Some(ctx.paths.ledger_db.clone());
        running.ctx = Some(ctx.clone());
        load_skill_graph_aside(ctx, &running.live.wake);
        running.server = server::start(ctx, running.live.clone());
        Ok(running)
    }

    pub fn new(collector: Collector, lock: CollectorLock) -> Running {
        let live = Live {
            shared: collector.shared(),
            wake: Arc::default(),
        };
        live.wake.set_quota_env(collector.quota_env.clone());
        Running {
            server: None,
            collector,
            live,
            ledger_db: None,
            ledger_watch: LedgerWatch::default(),
            searches_mark: SearchesMark::default(),
            searches_read: 0,
            ctx: None,
            transcripts: TranscriptLoads::default(),
            joined: None,
            _lock: lock,
        }
    }

    pub fn live(&self) -> &Live {
        &self.live
    }

    pub fn url(&self) -> Option<&str> {
        self.server.as_ref().map(Server::url)
    }

    pub fn tick(&mut self, now: DateTime<Utc>) -> Result<Snapshot> {
        let refreshes = self.live.wake.take_refreshes();
        let ticked = self.collector.tick_with_probe(now, !refreshes.is_empty());
        self.refresh_skill_usage(now);
        self.live.wake.bump();
        if !refreshes.is_empty() {
            reply_to_refreshes(refreshes, &ticked);
        }
        ticked
    }

    pub fn in_flight(&self, now: DateTime<Utc>) -> Option<InFlight> {
        let ctx = self.ctx.as_ref()?;
        let offset = ctx.settings.tz_offset;
        let req = DayRequest {
            date: now.with_timezone(&offset).date_naive(),
            offset,
            project: None,
            now,
            idle: IdleClose::from(&self.collector.policy),
        };
        let day = JournalInputs::load(ctx, &req).ok()?.day(&req);
        let fleet = day
            .runs
            .iter()
            .flat_map(|r| &r.tasks)
            .chain(&day.standalone);
        Some(InFlight {
            tasks: fleet.filter(|t| t.in_flight).count(),
            operator: day.operator.iter().filter(|o| o.in_flight).count(),
        })
    }

    fn refresh_skill_usage(&mut self, now: DateTime<Utc>) {
        let telemetry = (self.is_join_due(now))
            .then(|| self.joined_loads_if_changed(now))
            .flatten();
        let current = self.live.wake.skill_graph.usage();
        let (steps, searches) = self.skill_records_if_changed(&current.steps);
        if telemetry.is_none() && steps.is_none() && searches.is_none() {
            return;
        }
        let mut usage = SkillUsage::clone(&current);
        if let Some(telemetry) = telemetry {
            usage.telemetry = telemetry;
        }
        if let Some(steps) = steps {
            usage.steps = steps;
        }
        if let Some(searches) = searches {
            usage.searches = searches;
        }
        self.live.wake.skill_graph.set_usage(usage);
    }

    fn skill_records_if_changed(
        &mut self,
        known_steps: &[SkillStepReport],
    ) -> (Option<Vec<SkillStepReport>>, Option<Vec<SearchRecord>>) {
        let Some(db) = self.ledger_db.as_deref() else {
            return (None, None);
        };
        let known_mark = &self.searches_mark;
        let read = self.ledger_watch.read_if_changed(db, |conn| {
            let steps = read_step_reports(db)?;
            let mark = searches_mark(conn)?;
            let searches = (mark != *known_mark)
                .then(|| read_searches(db))
                .transpose()?;
            Ok((steps, mark, searches))
        });
        let Some((steps, mark, searches)) = read.ok().flatten() else {
            return (None, None);
        };
        let is_emptied = mark == SearchesMark::default() && self.searches_mark != mark;
        self.searches_mark = mark;
        self.searches_read += searches.as_ref().map_or(0, |rows| rows.len() as u64);
        let steps = (steps != known_steps).then_some(steps);
        (steps, searches.or(is_emptied.then(Vec::new)))
    }

    fn is_join_due(&self, now: DateTime<Utc>) -> bool {
        let every = TimeDelta::seconds(JOIN_WITHOUT_A_PAGE_EVERY_S);
        self.live.wake.subscribers() > 0
            || (self.joined.as_ref()).is_none_or(|joined| now - joined.at >= every)
    }

    fn joined_loads_if_changed(&mut self, now: DateTime<Utc>) -> Option<SkillTelemetry> {
        let records = {
            let shared = self.live.shared.read();
            Arc::clone(&shared.unwrap_or_else(PoisonError::into_inner).records)
        };
        let next = JoinedLoads {
            at: now,
            records,
            transcripts_read: self.collector.transcripts_read,
            cli: self.collector.skill_loads(),
        };
        if (self.joined.as_ref()).is_some_and(|joined| joined.is_same(&next)) {
            self.joined = Some(next);
            return None;
        }
        let transcript = (self.transcripts).refresh(&self.collector.loc, &next.records);
        let loads = next.cli.iter().cloned().chain(transcript);
        let sources = [LoadSource::SkillsRead, LoadSource::Transcript];
        let telemetry = SkillTelemetry::new(&next.records, loads, &sources);
        self.joined = Some(next);
        Some(telemetry)
    }
}

fn reply_to_refreshes(refreshes: Vec<Sender<RefreshResult>>, tick: &Result<Snapshot>) {
    let outcome = tick
        .as_ref()
        .map(|snap| snap.generated_at.clone())
        .map_err(|e| e.to_string());
    for refresh in refreshes {
        let _ = refresh.send(outcome.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_subscription_sees_a_bump_and_a_close() {
        let wake = Arc::new(Wake::default());
        let mut sub = wake.subscribe().unwrap();
        assert_eq!(sub.wait(Duration::from_millis(10)), Waited::Timeout);
        let seq = wake.bump();
        assert_eq!(sub.wait(Duration::from_secs(1)), Waited::Changed(seq));
        wake.close();
        assert_eq!(sub.wait(Duration::from_secs(1)), Waited::Closed);
    }

    #[test]
    fn the_subscriber_limit_frees_a_slot_on_drop() {
        let wake = Arc::new(Wake::default());
        let subs: Vec<_> = (0..SUBSCRIBERS)
            .map(|_| wake.subscribe().unwrap())
            .collect();
        assert!(wake.subscribe().is_none());
        drop(subs);
        assert_eq!(wake.subscribers(), 0);
        assert!(wake.subscribe().is_some());
    }

    #[test]
    fn wait_acked_needs_every_subscriber() {
        let wake = Arc::new(Wake::default());
        let mut sub = wake.subscribe().unwrap();
        let seq = wake.bump();
        assert!(!wake.wait_acked(seq, Duration::from_millis(10)));
        sub.wait(Duration::from_secs(1));
        sub.ack();
        assert!(wake.wait_acked(seq, Duration::from_millis(10)));
    }

    #[test]
    fn a_refresh_wakes_the_tick_loop_and_receives_its_result() {
        let wake = Wake::default();
        let (tx, rx) = mpsc::channel();
        wake.set_waker(tx);
        let reply = wake.ask_refresh();
        assert_eq!(rx.try_recv().ok(), Some(()));
        assert_eq!(reply.try_recv(), Err(mpsc::TryRecvError::Empty));
        let refreshes = wake.take_refreshes();
        reply_to_refreshes(refreshes, &Err(anyhow::anyhow!("tick error")));
        assert_eq!(reply.try_recv(), Ok(Err("tick error".into())));
        assert!(wake.take_refreshes().is_empty());
    }

    const WORKER_RECORD: &str = "rec-joined";
    const WORKER_ROLE: &str = "opus-1";

    fn seed_worker(state: &std::path::Path, home: &std::path::Path) {
        use horch_core::execution::legacy::Record;
        use horch_core::execution::store::{ExecutionStore, STATE_DB};
        use horch_core::telemetry::skill_loads::{append, SkillLoadRecord};

        let session = "77777777-7777-4777-8777-777777777777";
        ExecutionStore::in_db(state, &state.join(STATE_DB), "/work/alpha")
            .start(Record {
                record_id: WORKER_RECORD.into(),
                session_id: Some(session.into()),
                agent: "claude".into(),
                role: WORKER_ROLE.into(),
                ..Record::default()
            })
            .unwrap();
        append(
            state,
            &SkillLoadRecord {
                ts: clock::stamp(clock::now() + TimeDelta::minutes(5)),
                skill: "horch:tdd".into(),
                file: "SKILL.md".into(),
                source: "skills_read".into(),
                role: Some(WORKER_ROLE.into()),
                ..SkillLoadRecord::default()
            },
        )
        .unwrap();
        let dir = home.join(".claude/projects/-alpha");
        std::fs::create_dir_all(&dir).unwrap();
        let call = serde_json::json!({
            "type": "assistant", "timestamp": "2026-12-01T10:10:00Z",
            "message": {
                "id": "m1", "role": "assistant", "model": "claude-opus-5-5",
                "content": [{"type": "tool_use", "id": "tu-m1", "name": "Skill",
                             "input": {"skill": "horch:check"}}],
                "usage": {"input_tokens": 2, "output_tokens": 3},
            },
        });
        std::fs::write(dir.join(format!("{session}.jsonl")), format!("{call}\n")).unwrap();
    }

    fn running_over(state: &std::path::Path, home: &std::path::Path) -> Running {
        use horch_core::runtime::MapEnv;
        use horch_core::telemetry::lock;

        let env = MapEnv::new("/")
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let loc = Locations {
            claude_projects: home.join(".claude/projects"),
            codex_sessions: home.join(".codex/sessions"),
            pi_sessions: home.join(".pi/agent/sessions"),
            opencode_db: home.join("opencode.db"),
            sqlite3: PathBuf::from("sqlite3"),
            home: home.to_path_buf(),
        };
        let collector = Collector::open_in(&ctx, loc, Probing::Never, clock::now()).unwrap();
        let held = lock::acquire(state, &lock::this_process("2026-12-01T18:00:00Z", &ctx))
            .unwrap()
            .unwrap();
        let mut running = Running::new(collector, held);
        running.ctx = Some(ctx);
        running
    }

    #[test]
    fn the_in_flight_line_counts_an_operator_session_of_today() {
        use horch_core::telemetry::hooks::{record, Hints, HookHarness};

        let tmp = tempfile::tempdir().unwrap();
        let (state, home) = (tmp.path().join("state"), tmp.path().join("home"));
        let running = running_over(&state, &home);
        let none = InFlight {
            tasks: 0,
            operator: 0,
        };
        assert_eq!(running.in_flight(clock::now()), Some(none));

        let payload = br#"{"hook_event_name":"UserPromptSubmit","session_id":"s-op"}"#;
        let hints = Hints::default();
        record(
            &state,
            HookHarness::Claude,
            None,
            payload,
            &hints,
            clock::now(),
        )
        .unwrap();

        let one = InFlight {
            tasks: 0,
            operator: 1,
        };
        assert_eq!(running.in_flight(clock::now()), Some(one));
    }

    #[test]
    fn a_tick_joins_the_cli_and_transcript_loads_of_one_worker() {
        let tmp = tempfile::tempdir().unwrap();
        let (state, home) = (tmp.path().join("state"), tmp.path().join("home"));
        seed_worker(&state, &home);
        let mut running = running_over(&state, &home);

        running.tick(clock::now()).unwrap();

        let usage = running.live().wake.skill_graph.usage();
        let mut loads: Vec<_> = usage
            .telemetry
            .loads_of(WORKER_RECORD)
            .map(|l| (l.skill.as_str(), l.source))
            .collect();
        loads.sort();
        assert_eq!(
            loads,
            [
                ("check", LoadSource::Transcript),
                ("tdd", LoadSource::SkillsRead)
            ]
        );
        assert_eq!(usage.telemetry.loads.len(), 2);
    }

    fn record_search(db: &std::path::Path) {
        use horch_core::taskledger::model::{SearchKind, SearchSource};
        use horch_core::taskledger::searches::{self, Caller, NewSearch};
        use horch_core::taskledger::Store;

        let search = NewSearch {
            caller: &Caller::default(),
            kind: SearchKind::Skill,
            source: SearchSource::SkillsSearch,
            query: "a failing test",
            hits: &[],
            at: "2026-12-01T10:00:00Z",
        };
        searches::record_search(&mut Store::open(db).unwrap(), &search).unwrap();
    }

    fn usage_after_a_tick(running: &mut Running) -> Arc<SkillUsage> {
        running.tick(clock::now()).unwrap();
        running.live().wake.skill_graph.usage()
    }

    #[test]
    fn an_idle_tick_keeps_the_skill_usage_and_each_new_input_changes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (state, home) = (tmp.path().join("state"), tmp.path().join("home"));
        let db = tmp.path().join("ledger.sqlite3");
        seed_worker(&state, &home);
        record_search(&db);
        let mut running = running_over(&state, &home);
        running.ledger_db = Some(db.clone());
        let _page = running.live().wake.subscribe().unwrap();
        let first = usage_after_a_tick(&mut running);
        assert!(Arc::ptr_eq(&first, &usage_after_a_tick(&mut running)));

        record_search(&db);
        let searched = usage_after_a_tick(&mut running);
        assert_eq!((first.searches.len(), searched.searches.len()), (1, 2));
        assert_eq!(searched.telemetry.loads.len(), 2);

        let folder = home.join(".claude/projects/-alpha");
        let entry = std::fs::read_dir(folder).unwrap().next().unwrap().unwrap();
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let second = text.replace("m1", "m2").replace("horch:check", "horch:tdd");
        std::fs::write(entry.path(), text + &second).unwrap();
        let loaded = usage_after_a_tick(&mut running);
        assert_eq!(loaded.telemetry.loads.len(), 3);
        assert!(Arc::ptr_eq(&loaded, &usage_after_a_tick(&mut running)));
    }

    fn grow_transcript(home: &std::path::Path, message: &str) {
        let folder = home.join(".claude/projects/-alpha");
        let entry = std::fs::read_dir(folder).unwrap().next().unwrap().unwrap();
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let first = text.lines().next().unwrap();
        let grown = format!("{text}{}\n", first.replace("m1", message));
        std::fs::write(entry.path(), grown).unwrap();
    }

    fn loads_after(running: &mut Running, now: DateTime<Utc>) -> usize {
        running.tick(now).unwrap();
        running
            .live()
            .wake
            .skill_graph
            .usage()
            .telemetry
            .loads
            .len()
    }

    #[test]
    fn a_grown_transcript_is_joined_at_once_for_a_page_and_each_30_s_without_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (state, home) = (tmp.path().join("state"), tmp.path().join("home"));
        seed_worker(&state, &home);
        let mut running = running_over(&state, &home);
        let start = clock::now();
        let at = |seconds| start + TimeDelta::seconds(seconds);
        assert_eq!(loads_after(&mut running, start), 2);

        grow_transcript(&home, "m2");
        assert_eq!(loads_after(&mut running, at(2)), 2, "no page is open");
        assert_eq!(loads_after(&mut running, at(30)), 3);

        grow_transcript(&home, "m3");
        let page = running.live().wake.subscribe().unwrap();
        assert_eq!(loads_after(&mut running, at(32)), 4, "a page is open");
        drop(page);
    }

    #[test]
    fn a_ledger_write_that_adds_no_search_reads_no_search() {
        use horch_core::taskledger::Store;

        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        record_search(&db);
        let mut running = running_over(&tmp.path().join("state"), &tmp.path().join("home"));
        running.ledger_db = Some(db.clone());
        let first = usage_after_a_tick(&mut running);
        assert_eq!((first.searches.len(), running.searches_read), (1, 1));

        let write =
            "INSERT INTO projects (project_id, root, created_at) VALUES ('p1', '/repo', '')";
        Store::open(&db).unwrap().conn().execute(write, []).unwrap();
        assert!(Arc::ptr_eq(&first, &usage_after_a_tick(&mut running)));
        assert_eq!(running.searches_read, 1);
    }

    #[test]
    fn a_tick_reads_the_recorded_searches_and_keeps_them_when_the_ledger_breaks() {
        let tmp = tempfile::tempdir().unwrap();
        record_search(&tmp.path().join("ledger.sqlite3"));
        let mut running = running_over(&tmp.path().join("state"), &tmp.path().join("home"));
        std::fs::write(tmp.path().join("broken.sqlite3"), "not sqlite ".repeat(9)).unwrap();

        for ledger in ["ledger.sqlite3", "broken.sqlite3"] {
            running.ledger_db = Some(tmp.path().join(ledger));
            running.tick(clock::now()).unwrap();
            let usage = running.live().wake.skill_graph.usage();
            assert_eq!(usage.searches.len(), 1, "{ledger}");
        }
    }

    #[test]
    fn a_new_hook_event_reaches_the_live_state_and_wakes_subscribers() {
        use horch_core::telemetry::hooks::{record, Hints, HookHarness};

        let tmp = tempfile::tempdir().unwrap();
        let (state, home) = (tmp.path().join("state"), tmp.path().join("home"));
        let mut running = running_over(&state, &home);
        let live = running.live().clone();
        let mut sub = live.wake.subscribe().unwrap();
        running.tick(clock::now()).unwrap();
        assert!(matches!(
            sub.wait(Duration::from_secs(1)),
            Waited::Changed(_)
        ));
        assert!(live.shared.read().unwrap().hooks.is_empty());

        let payload = br#"{"hook_event_name":"Stop","session_id":"s-live"}"#;
        record(
            &state,
            HookHarness::Codex,
            None,
            payload,
            &Hints::default(),
            clock::now(),
        )
        .unwrap();
        running.tick(clock::now()).unwrap();

        assert!(matches!(
            sub.wait(Duration::from_secs(1)),
            Waited::Changed(_)
        ));
        let sessions: Vec<String> = (live.shared.read().unwrap().hooks.iter())
            .map(|e| e.session_id.clone())
            .collect();
        assert_eq!(sessions, ["s-live"]);
    }
}
