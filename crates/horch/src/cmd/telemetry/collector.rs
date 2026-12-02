use std::sync::{Arc, Condvar, Mutex, PoisonError};

use anyhow::Result;
use chrono::{DateTime, Utc};
use horch_core::clock;
use horch_core::runtime::RuntimeContext;
use horch_core::telemetry::collect::{Collector, Probing, SharedHandle, Snapshot};
use horch_core::telemetry::lock::CollectorLock;
use horch_core::usage::Locations;

use super::server::{self, Server};

#[derive(Debug, Default)]
pub struct Wake {
    seq: Mutex<u64>,
    ticked: Condvar,
}

impl Wake {
    fn bump(&self) {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        *seq += 1;
        self.ticked.notify_all();
    }
}

#[derive(Debug, Clone)]
pub struct Live {
    pub shared: SharedHandle,
    pub wake: Arc<Wake>,
}

pub fn tick(collector: &mut Collector, live: &Live, now: DateTime<Utc>) -> Result<Snapshot> {
    let ticked = collector.tick(now);
    live.wake.bump();
    ticked
}

pub struct Running {
    _server: Option<Server>,
    pub collector: Collector,
    live: Live,
    _lock: CollectorLock,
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
        running._server = server::start(ctx, running.live.clone());
        Ok(running)
    }

    pub fn new(collector: Collector, lock: CollectorLock) -> Running {
        let live = Live {
            shared: collector.shared(),
            wake: Arc::default(),
        };
        Running {
            _server: None,
            collector,
            live,
            _lock: lock,
        }
    }

    pub fn tick(&mut self, now: DateTime<Utc>) -> Result<Snapshot> {
        tick(&mut self.collector, &self.live, now)
    }
}
