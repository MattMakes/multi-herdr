use std::collections::{BTreeMap, HashMap, HashSet};

use super::JournalInputs;
use crate::clock;
use crate::telemetry::hooks::HookEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Worker(usize),
    Record(usize),
}

struct Index<'a> {
    worker_by_id: HashMap<&'a str, usize>,
    worker_by_record: HashMap<&'a str, usize>,
    worker_by_session: HashMap<&'a str, usize>,
    record_by_id: HashMap<&'a str, usize>,
    record_by_session: HashMap<&'a str, usize>,
    record_worker: Vec<Option<usize>>,
}

fn first_index<'a>(
    keys: impl Iterator<Item = (usize, Option<&'a str>)>,
) -> HashMap<&'a str, usize> {
    let mut map = HashMap::new();
    for (i, key) in keys {
        if let Some(key) = key.filter(|k| !k.is_empty()) {
            map.entry(key).or_insert(i);
        }
    }
    map
}

impl<'a> Index<'a> {
    fn new(inputs: &'a JournalInputs) -> Index<'a> {
        let workers = || inputs.workers.iter().enumerate();
        let records = || inputs.records.iter().enumerate();
        let mut index = Index {
            worker_by_id: first_index(workers().map(|(i, w)| (i, Some(w.worker_id.as_str())))),
            worker_by_record: first_index(
                workers().map(|(i, w)| (i, w.legacy_record_id.as_deref())),
            ),
            worker_by_session: first_index(workers().map(|(i, w)| (i, w.session_id.as_deref()))),
            record_by_id: first_index(records().map(|(i, r)| (i, Some(r.record_id.as_str())))),
            record_by_session: first_index(records().map(|(i, r)| (i, r.session_id.as_deref()))),
            record_worker: Vec::new(),
        };
        index.record_worker = inputs
            .records
            .iter()
            .map(|r| {
                let by_session = r
                    .session_id
                    .as_deref()
                    .and_then(|s| index.worker_by_session.get(s));
                index
                    .worker_by_record
                    .get(r.record_id.as_str())
                    .or(by_session)
                    .copied()
            })
            .collect();
        index
    }

    fn settle(&self, record: usize) -> Owner {
        match self.record_worker.get(record).copied().flatten() {
            Some(worker) => Owner::Worker(worker),
            None => Owner::Record(record),
        }
    }

    fn hinted(&self, e: &HookEvent) -> Option<Owner> {
        let by_worker = e
            .worker_id
            .as_deref()
            .and_then(|id| self.worker_by_id.get(id));
        if let Some(i) = by_worker {
            return Some(Owner::Worker(*i));
        }
        let record = e.record_id.as_deref()?;
        if let Some(i) = self.worker_by_record.get(record) {
            return Some(Owner::Worker(*i));
        }
        self.record_by_id.get(record).map(|i| self.settle(*i))
    }

    fn by_session(&self, session: &str) -> Option<Owner> {
        if let Some(i) = self.worker_by_session.get(session) {
            return Some(Owner::Worker(*i));
        }
        self.record_by_session.get(session).map(|i| self.settle(*i))
    }
}

pub(super) struct Owners<'a> {
    by_worker: HashMap<usize, Vec<&'a HookEvent>>,
    by_record: HashMap<usize, Vec<&'a HookEvent>>,
    pub(super) operator: BTreeMap<&'a str, Vec<&'a HookEvent>>,
    record_worker: Vec<Option<usize>>,
}

impl<'a> Owners<'a> {
    pub(super) fn resolve(inputs: &'a JournalInputs) -> Owners<'a> {
        let index = Index::new(inputs);
        let mut seen = HashSet::new();
        let mut hooks: Vec<&HookEvent> = inputs
            .hooks
            .iter()
            .filter(|e| seen.insert(e.event_id.as_str()))
            .collect();
        hooks.sort_by_key(|e| clock::parse(&e.ts));
        let mut sessions: HashMap<&str, Owner> = HashMap::new();
        for e in &hooks {
            if let Some(owner) = index.hinted(e) {
                sessions.entry(e.session_id.as_str()).or_insert(owner);
            }
        }
        let mut owners = Owners {
            by_worker: HashMap::new(),
            by_record: HashMap::new(),
            operator: BTreeMap::new(),
            record_worker: index.record_worker.clone(),
        };
        for e in hooks {
            let owner = index
                .hinted(e)
                .or_else(|| sessions.get(e.session_id.as_str()).copied())
                .or_else(|| index.by_session(&e.session_id));
            match owner {
                Some(Owner::Worker(i)) => owners.by_worker.entry(i).or_default().push(e),
                Some(Owner::Record(i)) => owners.by_record.entry(i).or_default().push(e),
                None => owners.operator.entry(&e.session_id).or_default().push(e),
            }
        }
        owners
    }

    pub(super) fn of_worker(&self, worker: usize) -> &[&'a HookEvent] {
        self.by_worker.get(&worker).map_or(&[], Vec::as_slice)
    }

    pub(super) fn of_record(&self, record: usize) -> &[&'a HookEvent] {
        self.by_record.get(&record).map_or(&[], Vec::as_slice)
    }

    pub(super) fn worker_of_record(&self, record: usize) -> Option<usize> {
        self.record_worker.get(record).copied().flatten()
    }

    pub(super) fn record_of_worker(&self, worker: usize) -> Option<usize> {
        self.record_worker.iter().position(|w| *w == Some(worker))
    }
}
