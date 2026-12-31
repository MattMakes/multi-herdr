use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use horch_core::routing::quota_override::QuotaOverrides;
use horch_core::telemetry::collect::{SharedState, Snapshot};

use super::http::Request;
use super::{respond, snapshot, Ctx, Reply};
use crate::cmd::telemetry::collector::{Subscription, Waited};
use crate::cmd::telemetry::SHUTDOWN;

const KEEPALIVE: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(250);
const HEAD: &str = "HTTP/1.1 200 OK\r\n\
                    Content-Type: text/event-stream; charset=utf-8\r\n\
                    Cache-Control: no-cache\r\n\
                    Connection: keep-alive\r\n\
                    X-Content-Type-Options: nosniff\r\n\r\n";

type Out = Box<dyn Write + Send>;

pub fn stream(ctx: &Arc<Ctx>, request: Request<'_>) {
    let Some(sub) = ctx.live.wake.subscribe() else {
        return respond(request, Reply::error(503, "too many open streams"));
    };
    let ctx = Arc::clone(ctx);
    let Ok(stream) = request.into_stream() else {
        return;
    };
    let out: Out = Box::new(stream);
    let _ = std::thread::Builder::new()
        .name("telemetry-sse".into())
        .spawn(move || serve(&ctx, sub, out));
}

struct Shown {
    snapshot: Arc<Snapshot>,
    overrides: QuotaOverrides,
    tick_count: u64,
    last_error: Option<String>,
}

impl Shown {
    fn capture(s: &SharedState) -> Shown {
        Shown {
            snapshot: Arc::clone(&s.snapshot),
            overrides: s.overrides.clone(),
            tick_count: s.tick_count,
            last_error: s.last_error.clone(),
        }
    }

    fn same(&self, other: &SharedState) -> bool {
        if self.tick_count != other.tick_count
            || self.last_error != other.last_error
            || self.overrides != other.overrides
        {
            return false;
        }
        if Arc::ptr_eq(&self.snapshot, &other.snapshot) {
            return true;
        }
        let mut theirs = (*other.snapshot).clone();
        theirs.generated_at.clone_from(&self.snapshot.generated_at);
        *self.snapshot == theirs
    }
}

fn send(out: &mut Out, text: &str) -> bool {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .is_ok()
}

fn frame(ctx: &Ctx, seq: u64, held: snapshot::Held) -> String {
    format!(
        "event: snapshot\nid: {seq}\ndata: {}\n\n",
        snapshot::body(ctx, held)
    )
}

fn serve(ctx: &Ctx, mut sub: Subscription, mut out: Out) {
    let state = snapshot::read(ctx);
    let mut shown = Shown::capture(&state);
    let held = snapshot::hold(&state);
    drop(state);
    if send(&mut out, HEAD) && send(&mut out, &frame(ctx, sub.seq(), held)) {
        sub.ack();
        follow(ctx, &mut sub, &mut out, &mut shown);
    }
    drop(sub);
}

fn follow(ctx: &Ctx, sub: &mut Subscription, out: &mut Out, shown: &mut Shown) {
    let mut quiet = Instant::now();
    while !SHUTDOWN.load(Ordering::SeqCst) {
        let wrote = match sub.wait(POLL) {
            Waited::Closed => return,
            Waited::Changed(seq) => changed(ctx, seq, out, shown),
            Waited::Timeout if quiet.elapsed() >= KEEPALIVE => {
                send(out, ": keepalive\n\n").then_some(true)
            }
            Waited::Timeout => continue,
        };
        sub.ack();
        match wrote {
            None => return,
            Some(true) => quiet = Instant::now(),
            Some(false) => {}
        }
    }
}

fn changed(ctx: &Ctx, seq: u64, out: &mut Out, shown: &mut Shown) -> Option<bool> {
    let state = snapshot::read(ctx);
    if shown.same(&state) {
        return Some(false);
    }
    *shown = Shown::capture(&state);
    let held = snapshot::hold(&state);
    drop(state);
    send(out, &frame(ctx, seq, held)).then_some(true)
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::telemetry::timing::TickSample;
    use serde_json::Value;

    use super::super::writes::kit::{kit, Kit, Stream};
    use super::super::{PageLock, ServerInfo};
    use super::*;
    use crate::cmd::telemetry::collector::{Live, SUBSCRIBERS};

    const WAIT: Duration = Duration::from_secs(60);

    struct FrameWriter(Sender<String>);

    impl Write for FrameWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let frame = String::from_utf8(bytes.to_vec()).unwrap();
            self.0.send(frame).map_err(io::Error::other)?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct OpenStream {
        ctx: Arc<Ctx>,
        output: Receiver<String>,
        thread: Option<JoinHandle<()>>,
        _dir: tempfile::TempDir,
    }

    impl Drop for OpenStream {
        fn drop(&mut self) {
            self.ctx.live.wake.close();
            self.thread.take().unwrap().join().unwrap();
        }
    }

    impl OpenStream {
        fn update(&self, update: impl FnOnce(&mut SharedState)) -> Option<Value> {
            update(&mut self.ctx.live.shared.write().unwrap());
            let seq = self.ctx.live.wake.bump();
            assert!(self.ctx.live.wake.wait_acked(seq, WAIT));
            self.output.try_recv().ok().map(|frame| data(&frame))
        }
    }

    fn stream_context(dir: &std::path::Path, error: Option<&str>) -> Ctx {
        let runtime = RuntimeContext::from_env(&MapEnv::new("/")).unwrap();
        let shared = SharedState {
            snapshot: Arc::default(),
            overrides: Default::default(),
            table: Default::default(),
            records: Arc::default(),
            invocations: Vec::new(),
            invocations_complete_since: None,
            hooks: Vec::new(),
            tick_count: 0,
            tick_samples: Default::default(),
            last_error: error.map(str::to_owned),
            policy: Default::default(),
        };
        let info = ServerInfo {
            schema: 1,
            url: "http://127.0.0.1:4600".into(),
            host: "127.0.0.1".into(),
            port: 4600,
            pid: 1,
            pid_start: None,
            started_at: "2026-12-01T00:00:00Z".into(),
        };
        Ctx {
            live: Live {
                shared: Arc::new(std::sync::RwLock::new(shared)),
                wake: Arc::default(),
            },
            info,
            lock: PageLock::new(),
            state_root: dir.to_owned(),
            started: Instant::now(),
            runtime,
            part_search: Default::default(),
        }
    }

    fn data(frame: &str) -> Value {
        let (_, body) = frame.split_once("\ndata: ").expect("a snapshot frame");
        serde_json::from_str(body).unwrap()
    }

    fn open_stream(error: Option<&str>) -> OpenStream {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(stream_context(dir.path(), error));
        let sub = ctx.live.wake.subscribe().unwrap();
        let (tx, output) = mpsc::channel();
        let thread_ctx = Arc::clone(&ctx);
        let thread = thread::spawn(move || serve(&thread_ctx, sub, Box::new(FrameWriter(tx))));
        let stream = OpenStream {
            ctx,
            output,
            thread: Some(thread),
            _dir: dir,
        };
        assert_eq!(stream.output.recv_timeout(WAIT).unwrap(), HEAD);
        let first = stream.output.recv_timeout(WAIT).unwrap();
        assert_eq!(data(&first)["server"]["last_error"], Value::from(error));
        stream
    }

    fn append_tick(s: &mut SharedState) {
        s.tick_count += 1;
        s.tick_samples.push_back(TickSample {
            ts: "2026-12-01T00:00:01Z".into(),
            total_ms: 9.0,
            ..TickSample::default()
        });
    }

    #[test]
    fn an_open_stream_reports_a_collector_error() {
        let stream = open_stream(None);
        let frame = stream
            .update(|s| s.last_error = Some("read failed".into()))
            .expect("a snapshot when the collector fails");
        assert_eq!(frame["server"]["last_error"], "read failed");
    }

    #[test]
    fn an_open_stream_reports_a_changed_collector_error() {
        let stream = open_stream(Some("read failed"));
        let frame = stream
            .update(|s| s.last_error = Some("write failed".into()))
            .expect("a snapshot when the collector error changes");
        assert_eq!(frame["server"]["last_error"], "write failed");
    }

    #[test]
    fn an_open_stream_reports_collector_recovery() {
        let stream = open_stream(Some("read failed"));
        let frame = stream
            .update(|s| s.last_error = None)
            .expect("a snapshot when the collector recovers");
        assert!(frame["server"]["last_error"].is_null());
    }

    #[test]
    fn an_open_stream_reports_a_tick_with_stable_usage() {
        let stream = open_stream(None);
        let frame = stream.update(append_tick).expect("a snapshot for the tick");
        assert_eq!(frame["server"]["tick_count"], 1);
        assert_eq!(frame["server"]["tick_samples"][0]["total_ms"], 9.0);
        assert_eq!(frame["server"]["last_tick_ms"], 9.0);
    }

    #[test]
    fn an_open_stream_ignores_a_timestamp_only_wake() {
        let stream = open_stream(None);
        let frame = stream.update(|s| {
            Arc::make_mut(&mut s.snapshot).generated_at = "2026-12-01T00:00:01Z".into();
        });
        assert!(frame.is_none());
    }

    fn set(used: f64) -> String {
        format!(
            r#"{{"action":"set","pool":"claude","windows":[{{"window":"7d","used":{used}}}],"hold":"pinned"}}"#
        )
    }

    fn opened(k: &Kit) -> Stream {
        let mut s = k.stream();
        assert_eq!(s.status(), 200, "{}", s.head);
        s.frame(WAIT).expect("the first frame");
        s
    }

    #[test]
    fn the_first_frame_is_the_snapshot() {
        let k = kit();
        let mut s = k.stream();
        assert_eq!(s.status(), 200, "{}", s.head);
        let head = s.head.to_ascii_lowercase();
        assert!(head.contains("content-type: text/event-stream; charset=utf-8"));
        assert!(head.contains("cache-control: no-cache"));
        let (_, data) = s.frame(WAIT).expect("a frame on connect");
        assert_eq!(data["snapshot"]["schema"], 1);
        assert!(data["server"]["port"].is_number());
    }

    #[test]
    fn an_override_sends_a_second_frame() {
        let k = kit();
        let mut s = k.stream();
        let (first, _) = s.frame(WAIT).expect("the first frame");
        assert_eq!(k.post("/api/quota/override", &set(0.85)).0, 200);
        let (second, data) = s.frame(WAIT).expect("a frame after the override");
        assert!(second > first, "{second} > {first}");
        assert_eq!(data["overrides"]["overrides"][0]["used"], 0.85);
    }

    #[test]
    fn a_17th_subscriber_is_refused() {
        let k = kit();
        let held: Vec<Stream> = (0..SUBSCRIBERS).map(|_| opened(&k)).collect();
        let extra = k.stream();
        assert_eq!(extra.status(), 503, "{}", extra.head);
        drop(held);
    }

    #[test]
    fn a_dropped_client_frees_its_slot() {
        let k = kit();
        drop(opened(&k));
        let deadline = Instant::now() + WAIT;
        let mut used = 0.1;
        while k.live.wake.subscribers() > 0 && Instant::now() < deadline {
            assert_eq!(k.post("/api/quota/override", &set(used)).0, 200);
            used += 0.01;
        }
        assert_eq!(k.live.wake.subscribers(), 0);
    }

    #[test]
    fn a_closed_collector_ends_every_stream() {
        let k = kit();
        let _s = opened(&k);
        assert_eq!(k.live.wake.subscribers(), 1);
        k.live.wake.close();
        let deadline = Instant::now() + WAIT;
        while k.live.wake.subscribers() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(k.live.wake.subscribers(), 0);
    }
}
