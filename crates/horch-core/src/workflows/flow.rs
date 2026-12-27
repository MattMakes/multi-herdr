use std::collections::{BTreeMap, BTreeSet};

use super::answers::Answers;
use super::schema::Phase;
use super::text::dedup;
use super::when::{Condition, WhenError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle(pub Vec<String>);

impl std::fmt::Display for Cycle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "these phases wait for each other: {}",
            self.0.join(" -> ")
        )
    }
}

impl std::error::Error for Cycle {}

pub struct Flow<'a> {
    pub order: Vec<&'a Phase>,
    before: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

impl<'a> Flow<'a> {
    pub fn of(phases: &'a [Phase]) -> Result<Flow<'a>, Cycle> {
        let order = sorted(phases)?;
        let mut before: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for phase in &order {
            let mut all = BTreeSet::new();
            for id in &phase.after {
                all.insert(id.as_str());
                all.extend(before.get(id.as_str()).into_iter().flatten());
            }
            before.insert(&phase.id, all);
        }
        Ok(Flow { order, before })
    }

    pub fn is_before(&self, first: &str, then: &str) -> bool {
        self.before.get(then).is_some_and(|ids| ids.contains(first))
    }

    pub fn writers_before(&self, path: &str, reader: &str) -> Vec<&'a Phase> {
        self.order
            .iter()
            .copied()
            .filter(|p| self.is_before(&p.id, reader) && writes(p, path))
            .collect()
    }

    pub fn inputs(&self, reader: &Phase, active: &BTreeSet<&str>) -> Vec<String> {
        let mut found = Vec::new();
        self.read(reader, active, &mut BTreeSet::new(), &mut found);
        dedup(found)
    }

    fn read<'p>(
        &'p self,
        reader: &'p Phase,
        active: &BTreeSet<&str>,
        replaced: &mut BTreeSet<&'p str>,
        found: &mut Vec<String>,
    ) {
        for input in &reader.inputs {
            let writers = self.writers_before(input, &reader.id);
            let is_written = writers.iter().any(|w| active.contains(w.id.as_str()));
            if writers.is_empty() || is_written {
                found.push(input.clone());
                continue;
            }
            for writer in writers {
                if replaced.insert(&writer.id) {
                    self.read(writer, active, replaced, found);
                }
            }
        }
    }
}

pub fn overlaps(a: &str, b: &str) -> bool {
    let holds = |folder: &str, path: &str| folder.ends_with('/') && path.starts_with(folder);
    a == b || holds(a, b) || holds(b, a)
}

pub fn writes(phase: &Phase, path: &str) -> bool {
    phase.outputs().iter().any(|output| overlaps(output, path))
}

pub fn holds(when: Option<&str>, answers: &Answers) -> Result<bool, WhenError> {
    when.map_or(Ok(true), |text| Condition::parse(text)?.eval(answers))
}

fn sorted(phases: &[Phase]) -> Result<Vec<&Phase>, Cycle> {
    let known: BTreeSet<&str> = phases.iter().map(|p| p.id.as_str()).collect();
    let mut left: Vec<&Phase> = phases.iter().collect();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    let mut order = Vec::new();
    while !left.is_empty() {
        let is_free = |phase: &&Phase| {
            phase
                .after
                .iter()
                .all(|id| placed.contains(id.as_str()) || !known.contains(id.as_str()))
        };
        let Some(at) = left.iter().position(is_free) else {
            return Err(cycle_in(&left));
        };
        let phase = left.remove(at);
        placed.insert(&phase.id);
        order.push(phase);
    }
    Ok(order)
}

fn cycle_in(left: &[&Phase]) -> Cycle {
    let blocker_of = |id: &str| {
        let phase = left.iter().find(|p| p.id == id)?;
        phase
            .after
            .iter()
            .find(|after| left.iter().any(|p| p.id == **after))
    };
    let mut path: Vec<String> = left.first().map(|p| p.id.clone()).into_iter().collect();
    while let Some(next) = path.last().and_then(|id| blocker_of(id)) {
        let start = path.iter().position(|id| id == next);
        path.push(next.clone());
        if let Some(start) = start {
            path.drain(..start);
            break;
        }
    }
    path.reverse();
    Cycle(path)
}
