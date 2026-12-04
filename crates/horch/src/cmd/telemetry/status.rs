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
}

impl Status {
    pub fn lines(&self) -> Vec<String> {
        let url = self.url.as_deref().unwrap_or("http server unavailable");
        let last_tick = self
            .last_tick_ms
            .map_or_else(|| "-".to_string(), |ms| format!("{ms:.0} ms"));
        vec![
            "horch telemetry collector".to_string(),
            format!("url         {url}"),
            format!("pid         {}", self.pid),
            format!("ticks       {}", self.ticks),
            format!("last tick   {last_tick}"),
            format!("last error  {}", self.last_error.as_deref().unwrap_or("-")),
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
                "Ctrl-C to stop",
            ]
        );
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
        let (first, second) = text.split_once("\r\x1b[7A").expect("moves up 7 lines");
        assert!(!first.contains("\x1b[2J") && !second.contains("\x1b[2J"));
        assert_eq!(first.matches("\x1b[2K").count(), 7, "{first:?}");
        assert!(second.contains("ticks       1"), "{second:?}");
    }

    #[test]
    fn spc_09_the_tick_interval_counts_from_the_tick_start() {
        let (_tx, rx) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let mut starts = Vec::new();
        run_ticks(Duration::from_millis(250), &rx, &stop, || {
            starts.push(Instant::now());
            std::thread::sleep(Duration::from_millis(200));
            if starts.len() == 3 {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(starts.len(), 3);
        for pair in starts.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(gap >= Duration::from_millis(250), "{gap:?}");
            assert!(
                gap < Duration::from_millis(450),
                "a wait from the tick end gives 450 ms or more: {gap:?}"
            );
        }
    }

    #[test]
    fn spc_09_a_refresh_wakes_the_next_tick_at_once() {
        let (tx, rx) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let mut ticks = 0;
        let began = Instant::now();
        run_ticks(Duration::from_secs(30), &rx, &stop, || {
            ticks += 1;
            if ticks == 1 {
                tx.send(()).unwrap();
            } else {
                stop.store(true, Ordering::SeqCst);
            }
        });
        assert_eq!(ticks, 2);
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn spc_04_a_stop_ends_the_wait_between_ticks() {
        let (_tx, rx) = mpsc::channel::<()>();
        let stop = AtomicBool::new(false);
        let began = Instant::now();
        let mut ticks = 0;
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                stop.store(true, Ordering::SeqCst);
            });
            run_ticks(Duration::from_secs(30), &rx, &stop, || ticks += 1);
        });
        assert_eq!(ticks, 1);
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
