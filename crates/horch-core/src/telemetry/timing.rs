use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const PHASES: [&str; 10] = [
    "ledgers",
    "invocations",
    "resolve",
    "read",
    "append",
    "cursor_save",
    "quota",
    "build",
    "serialize",
    "write",
];

pub const FILES: [&str; 5] = ["events", "cursors", "quota", "history", "snapshot"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TickTiming {
    pub phases: [Duration; PHASES.len()],
    pub bytes: [u64; FILES.len()],
    pub total: Duration,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TickSample {
    pub ts: String,
    pub total_ms: f64,
    pub phases: BTreeMap<String, f64>,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

impl TickTiming {
    pub fn sample(&self, ts: String) -> TickSample {
        TickSample {
            ts,
            total_ms: ms(self.total),
            phases: (PHASES.iter().zip(self.phases))
                .map(|(p, d)| (p.to_string(), ms(d)))
                .collect(),
        }
    }

    pub(crate) fn lap(&mut self, phase: &str, start: Instant) -> Instant {
        let now = Instant::now();
        self.add(phase, now - start);
        now
    }

    pub(crate) fn add(&mut self, phase: &str, d: Duration) {
        if let Some(i) = PHASES.iter().position(|p| *p == phase) {
            self.phases[i] += d;
        }
    }

    pub(crate) fn wrote(&mut self, file: &str, bytes: u64) {
        if let Some(i) = FILES.iter().position(|f| *f == file) {
            self.bytes[i] += bytes;
        }
    }

    pub fn phase(&self, phase: &str) -> Duration {
        PHASES
            .iter()
            .position(|p| *p == phase)
            .map_or(Duration::ZERO, |i| self.phases[i])
    }

    pub fn written(&self, file: &str) -> u64 {
        FILES
            .iter()
            .position(|f| *f == file)
            .map_or(0, |i| self.bytes[i])
    }

    pub fn written_total(&self) -> u64 {
        self.bytes.iter().sum()
    }

    pub fn line(&self) -> String {
        let ms = |d: Duration| format!("{:.1}ms", ms(d));
        let mut out = format!("telemetry tick {}", ms(self.total));
        for (p, d) in PHASES.iter().zip(self.phases) {
            out.push_str(&format!(" {p}={}", ms(d)));
        }
        out.push_str(" |");
        for (f, b) in FILES.iter().zip(self.bytes) {
            out.push_str(&format!(" {f}={b}B"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfr_02_timing_adds_per_phase_and_per_file() {
        let mut t = TickTiming::default();
        t.add("read", Duration::from_millis(2));
        t.add("read", Duration::from_millis(3));
        t.add("no such phase", Duration::from_millis(7));
        t.wrote("cursors", 10);
        t.wrote("snapshot", 5);
        assert_eq!(t.phase("read"), Duration::from_millis(5));
        assert_eq!(t.written("cursors"), 10);
        assert_eq!(t.written_total(), 15);
        assert!(t.line().contains(" read=5.0ms"), "{}", t.line());
        assert!(t.line().contains(" cursors=10B"), "{}", t.line());
    }

    #[test]
    fn a_sample_names_every_phase_in_milliseconds() {
        let mut t = TickTiming::default();
        t.add("invocations", Duration::from_millis(4));
        t.total = Duration::from_millis(9);
        let s = t.sample("2026-09-28T18:00:00Z".into());
        assert_eq!(s.ts, "2026-09-28T18:00:00Z");
        assert_eq!(s.total_ms, 9.0);
        assert_eq!(s.phases.len(), PHASES.len());
        assert_eq!(s.phases["invocations"], 4.0);
        assert_eq!(s.phases["read"], 0.0);
    }
}
