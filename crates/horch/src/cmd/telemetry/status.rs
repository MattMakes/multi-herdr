use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const STOP_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub url: Option<String>,
    pub pid: u32,
    pub ticks: u64,
    pub last_tick_ms: Option<f64>,
    pub last_error: Option<String>,
    pub in_flight: Option<InFlight>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InFlight {
    pub tasks: usize,
    pub operator: usize,
}

impl Status {
    pub fn lines(&self) -> Vec<String> {
        let url = self.url.as_deref().unwrap_or("http server unavailable");
        let last_tick = self
            .last_tick_ms
            .map_or_else(|| "-".to_string(), |ms| format!("{ms:.0} ms"));
        let in_flight = self.in_flight.map_or_else(
            || "-".to_string(),
            |n| format!("{} tasks, {} operator", n.tasks, n.operator),
        );
        vec![
            "horch telemetry collector".to_string(),
            format!("url         {url}"),
            format!("pid         {}", self.pid),
            format!("ticks       {}", self.ticks),
            format!("last tick   {last_tick}"),
            format!("last error  {}", self.last_error.as_deref().unwrap_or("-")),
            format!("in flight   {in_flight}"),
            "Ctrl-C to stop".to_string(),
        ]
    }

    pub fn record(&mut self, took: Duration, outcome: Result<(), String>) {
        self.ticks += 1;
        self.last_tick_ms = Some(took.as_secs_f64() * 1000.0);
        self.last_error = outcome.err();
    }
}

pub struct Pane<W: Write> {
    out: W,
    drawn: usize,
}

impl<W: Write> Pane<W> {
    pub fn new(out: W) -> Pane<W> {
        Pane { out, drawn: 0 }
    }

    pub fn draw(&mut self, status: &Status) -> std::io::Result<()> {
        let lines = status.lines();
        if self.drawn > 0 {
            write!(self.out, "\r\x1b[{}A", self.drawn)?;
        }
        for line in &lines {
            write!(self.out, "\x1b[2K{line}\r\n")?;
        }
        self.drawn = lines.len();
        self.out.flush()
    }
}

pub fn run_ticks(
    tick: Duration,
    wake: &Receiver<()>,
    stop: &AtomicBool,
    mut on_tick: impl FnMut(),
) {
    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        on_tick();
        wait_next(started + tick, wake, stop);
    }
}

fn wait_next(due: Instant, wake: &Receiver<()>, stop: &AtomicBool) {
    while !stop.load(Ordering::SeqCst) {
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        match wake.recv_timeout(left.min(STOP_POLL)) {
            Ok(()) => return,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(left.min(STOP_POLL)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn live_status() -> Status {
        Status {
            url: Some("http://127.0.0.1:4690/".into()),
            pid: 4242,
            ticks: 0,
            last_tick_ms: None,
            last_error: None,
            in_flight: None,
        }
    }

    #[test]
    fn spc_04_the_status_names_the_url_pid_ticks_and_the_way_to_stop() {
        let mut status = live_status();
        status.record(Duration::from_millis(118), Ok(()));
        assert_eq!(
            status.lines(),
            [
                "horch telemetry collector",
                "url         http://127.0.0.1:4690/",
                "pid         4242",
                "ticks       1",
                "last tick   118 ms",
                "last error  -",
                "in flight   -",
                "Ctrl-C to stop",
            ]
        );
    }

    #[test]
    fn the_status_counts_the_journal_entries_in_flight_today() {
        let status = Status {
            in_flight: Some(InFlight {
                tasks: 3,
                operator: 1,
            }),
            ..live_status()
        };
        assert_eq!(status.lines()[6], "in flight   3 tasks, 1 operator");
    }

    #[test]
    fn spc_04_a_tick_error_shows_until_the_next_good_tick() {
        let mut status = live_status();
        status.record(Duration::from_millis(5), Err("ledger unreadable".into()));
        assert_eq!(status.lines()[5], "last error  ledger unreadable");
        status.record(Duration::from_millis(5), Ok(()));
        assert_eq!(status.lines()[5], "last error  -");
        assert_eq!(status.ticks, 2);
    }

    #[test]
    fn spc_04_no_server_shows_in_the_status() {
        let status = Status {
            url: None,
            ..live_status()
        };
        assert_eq!(status.lines()[1], "url         http server unavailable");
    }

    #[test]
    fn spc_04_the_pane_redraws_the_status_in_place() {
        let mut pane = Pane::new(Vec::new());
        let mut status = live_status();
        pane.draw(&status).unwrap();
        status.record(Duration::from_millis(7), Ok(()));
        pane.draw(&status).unwrap();
        let text = String::from_utf8(pane.out).unwrap();
        let (first, second) = text.split_once("\r\x1b[8A").expect("moves up 8 lines");
        assert!(!first.contains("\x1b[2J") && !second.contains("\x1b[2J"));
        assert_eq!(first.matches("\x1b[2K").count(), 8, "{first:?}");
        assert!(second.contains("ticks       1"), "{second:?}");
    }

    #[test]
    fn spc_09_the_tick_interval_counts_from_the_tick_start() {
        let (tx, rx) = mpsc::channel();
        tx.send(()).unwrap();
        let stop = AtomicBool::new(false);
        let mut ticks = 0;
        run_ticks(Duration::from_millis(5), &rx, &stop, || {
            ticks += 1;
            match ticks {
                1 => std::thread::sleep(Duration::from_millis(20)),
                _ => stop.store(true, Ordering::SeqCst),
            }
        });
        assert_eq!(ticks, 2);
        assert_eq!(
            rx.try_recv(),
            Ok(()),
            "a tick longer than the interval starts the next tick with no wait"
        );
    }

    #[test]
    fn spc_09_a_refresh_wakes_the_next_tick_at_once() {
        let (tx, rx) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let mut ticks = 0;
        run_ticks(Duration::from_secs(30), &rx, &stop, || {
            ticks += 1;
            if ticks == 1 {
                tx.send(()).unwrap();
            } else {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(ticks, 2);
        assert_eq!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Empty),
            "the second tick ran without taking the refresh"
        );
    }

    #[test]
    fn spc_04_a_stop_ends_the_wait_between_ticks() {
        let (ticked_tx, ticked_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let runner_stop = std::sync::Arc::clone(&stop);
        std::thread::spawn(move || {
            let (_wake_tx, wake_rx) = mpsc::channel::<()>();
            let mut ticks = 0;
            run_ticks(Duration::from_secs(3600), &wake_rx, &runner_stop, || {
                ticks += 1;
                ticked_tx.send(()).unwrap();
            });
            done_tx.send(ticks).unwrap();
        });
        ticked_rx.recv().unwrap();
        stop.store(true, Ordering::SeqCst);
        let ticks = done_rx
            .recv_timeout(Duration::from_secs(60))
            .expect("run_ticks kept waiting for the next tick after the stop");
        assert_eq!(ticks, 1);
    }
}
