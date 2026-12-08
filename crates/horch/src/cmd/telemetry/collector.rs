use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::{DateTime, Utc};
use horch_core::clock;
use horch_core::routing::snapshot::QuotaEnv;
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::{assemble, Inputs, SkillGraph, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::model::SkillStepReport;
use horch_core::telemetry::collect::{Collector, Probing, SharedHandle, Snapshot};
use horch_core::telemetry::lock::CollectorLock;
use horch_core::telemetry::query::skill_graph::{
    read_step_reports, LoadSource, SkillTelemetry, TranscriptLoads,
};
use horch_core::usage::Locations;

use super::server::{self, Server};

pub const SUBSCRIBERS: usize = 16;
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

    #[cfg(test)]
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
    transcripts: TranscriptLoads,
    _lock: CollectorLock,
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
        running.ledger_db = Some(ctx.paths.ledger_db.clone());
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
            transcripts: TranscriptLoads::default(),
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
        self.refresh_skill_usage();
        self.live.wake.bump();
        if !refreshes.is_empty() {
            reply_to_refreshes(refreshes, &ticked);
        }
        ticked
    }

    fn refresh_skill_usage(&mut self) {
        let cache = &self.live.wake.skill_graph;
        let shared = self
            .live
            .shared
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let transcript = self
            .transcripts
            .refresh(&self.collector.loc, &shared.records);
        let loads = self.collector.skill_loads().into_iter().chain(transcript);
        let sources = [LoadSource::SkillsRead, LoadSource::Transcript];
        let telemetry = SkillTelemetry::new(&shared.records, loads, &sources);
        drop(shared);
        let steps = match self.ledger_db.as_deref().map(read_step_reports) {
            None => Vec::new(),
            Some(Ok(steps)) => steps,
            Some(Err(_)) => cache.usage().steps.clone(),
        };
        cache.set_usage(SkillUsage { telemetry, steps });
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
}
