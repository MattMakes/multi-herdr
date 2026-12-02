use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use horch_core::routing::quota_override::QuotaOverrides;
use horch_core::telemetry::collect::Snapshot;
use tiny_http::Request;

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

pub fn stream(ctx: &Arc<Ctx>, request: Request) {
    let Some(sub) = ctx.live.wake.subscribe() else {
        return respond(request, Reply::error(503, "too many open streams"));
    };
    let ctx = Arc::clone(ctx);
    let out = request.into_writer();
    let _ = std::thread::Builder::new()
        .name("telemetry-sse".into())
        .spawn(move || serve(&ctx, sub, out));
}

struct Shown {
    snapshot: Arc<Snapshot>,
    overrides: QuotaOverrides,
}

impl Shown {
    fn now(ctx: &Ctx) -> Shown {
        let s = ctx
            .live
            .shared
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        Shown {
            snapshot: Arc::clone(&s.snapshot),
            overrides: s.overrides.clone(),
        }
    }

    fn same(&self, other: &Shown) -> bool {
        if self.overrides != other.overrides {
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

fn frame(ctx: &Ctx, seq: u64) -> String {
    format!(
        "event: snapshot\nid: {seq}\ndata: {}\n\n",
        snapshot::body(ctx)
    )
}

fn serve(ctx: &Ctx, mut sub: Subscription, mut out: Out) {
    let mut shown = Shown::now(ctx);
    if send(&mut out, HEAD) && send(&mut out, &frame(ctx, sub.seq())) {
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
    let next = Shown::now(ctx);
    if shown.same(&next) {
        return Some(false);
    }
    *shown = next;
    send(out, &frame(ctx, seq)).then_some(true)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::super::writes::kit::{kit, Kit, Stream};
    use crate::cmd::telemetry::collector::SUBSCRIBERS;

    const WAIT: Duration = Duration::from_secs(5);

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
