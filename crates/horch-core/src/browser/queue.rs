use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::{fsx, procid};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Standing {
    pub(super) ahead: usize,
    pub(super) waiting: usize,
}

#[derive(Debug)]
pub(super) struct Place {
    queue: PathBuf,
    ticket: Ticket,
}

impl Place {
    pub(super) fn take(queue: &Path) -> Result<Place> {
        fsx::ensure_private_dir(queue)?;
        let last = tickets(queue).iter().map(|t| t.number).max();
        let pid = std::process::id();
        let ticket = Ticket {
            number: last.unwrap_or(0).saturating_add(1),
            pid,
            started: procid::start_time(pid),
        };
        let place = Place {
            queue: queue.to_path_buf(),
            ticket,
        };
        let file = place.file(ticket);
        std::fs::write(&file, b"").with_context(|| format!("writing {}", file.display()))?;
        Ok(place)
    }

    pub(super) fn standing(&self) -> Standing {
        let others = tickets(&self.queue)
            .into_iter()
            .filter(|t| *t != self.ticket);
        let (waiting, gone): (Vec<Ticket>, Vec<Ticket>) = others.partition(Ticket::is_waiting);
        for ticket in gone {
            let _ = std::fs::remove_file(self.file(ticket));
        }
        Standing {
            ahead: waiting.iter().filter(|t| **t < self.ticket).count(),
            waiting: waiting.len() + 1,
        }
    }

    fn file(&self, ticket: Ticket) -> PathBuf {
        self.queue.join(ticket.file_name())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.file(self.ticket));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Ticket {
    number: u64,
    pid: u32,
    started: Option<u64>,
}

impl Ticket {
    fn file_name(&self) -> String {
        let Ticket {
            number,
            pid,
            started,
        } = self;
        format!("{number}-{pid}-{}", started.unwrap_or(0))
    }

    fn parse(name: &str) -> Option<Ticket> {
        let mut parts = name.splitn(3, '-');
        Some(Ticket {
            number: parts.next()?.parse().ok()?,
            pid: parts.next()?.parse().ok()?,
            started: Some(parts.next()?.parse().ok()?).filter(|started| *started != 0),
        })
    }

    fn is_waiting(&self) -> bool {
        procid::alive(self.pid, self.started)
    }
}

fn tickets(queue: &Path) -> Vec<Ticket> {
    let entries = std::fs::read_dir(queue).into_iter().flatten().flatten();
    entries
        .filter_map(|e| Ticket::parse(e.file_name().to_str()?))
        .collect()
}
