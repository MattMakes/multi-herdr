use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use anyhow::Result;
use horch_core::review::blob::blob_sha;
use horch_core::review::resolve::{next_round, notes_path};
use horch_core::review::store::ReviewStore;
use horch_core::review::{
    format_notes_file, quote_line, split_lines, walk, Direction, LineRange, NoteKind,
    ReviewDocument, ReviewNote, ReviewTarget, Verdict,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::assets;
use crate::cmd::telemetry::server::http::{header, Conn, Method, Next, Request};
use crate::cmd::telemetry::server::security::{self, PageLock};
use crate::cmd::telemetry::server::{bind, respond, spawn_accept, Reply, Slot, IDLE};

pub type Notify = Box<dyn Fn(&str) -> bool + Send + Sync>;
pub type Record = Box<dyn Fn(&Path, &str) + Send + Sync>;

pub struct Outlets {
    pub question: Notify,
    pub verdict: Notify,
    pub record_verdict: Record,
}

pub struct Doc {
    pub file: PathBuf,
    pub root: PathBuf,
    pub path: String,
    pub slug: String,
    pub target: ReviewTarget,
}

struct Ctx {
    doc: Doc,
    store: ReviewStore,
    lock: PageLock,
    port: u16,
    outlets: Outlets,
    gate: Mutex<()>,
}

pub struct ReviewServer {
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
    addr: SocketAddr,
    link: String,
}

impl ReviewServer {
    pub fn url(&self) -> String {
        page_url(self.addr.port())
    }

    pub fn write_link(&self) -> &str {
        &self.link
    }

    pub fn wait(mut self) {
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

impl Drop for ReviewServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

fn page_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/")
}

pub fn start(doc: Doc, state_root: &Path, port: u16, outlets: Outlets) -> Result<ReviewServer> {
    let (listener, port) = bind(&[port])?;
    let addr = listener.local_addr()?;
    let lock = PageLock::new();
    let link = security::link(&page_url(port), lock.token());
    let ctx = Arc::new(Ctx {
        store: ReviewStore::new(state_root, &doc.root, &doc.slug, doc.target),
        doc,
        lock,
        port,
        outlets,
        gate: Mutex::new(()),
    });
    let stop = Arc::new(AtomicBool::new(false));
    let accept = {
        let stop = Arc::clone(&stop);
        let open = Arc::new(AtomicUsize::new(0));
        spawn_accept(listener, Arc::clone(&stop), move |stream| {
            admit(stream, &ctx, &stop, &open);
        })?
    };
    Ok(ReviewServer {
        stop,
        accept: Some(accept),
        addr,
        link,
    })
}

fn admit(stream: TcpStream, ctx: &Arc<Ctx>, stop: &Arc<AtomicBool>, open: &Arc<AtomicUsize>) {
    let mut conn = Conn::new(stream, IDLE);
    let Some(slot) = Slot::take(open) else {
        let reply = Reply::error(503, "the server is busy");
        let headers = security::headers(reply.content_type, reply.page);
        return conn.turn_away(reply.status, &headers, &reply.body);
    };
    let (ctx, stop) = (Arc::clone(ctx), Arc::clone(stop));
    let _ = std::thread::Builder::new()
        .name("review-http".into())
        .spawn(move || {
            serve(&ctx, conn, &stop);
            drop(slot);
        });
}

fn serve(ctx: &Ctx, mut conn: Conn, stop: &AtomicBool) {
    while conn.open() && !stop.load(Ordering::SeqCst) {
        match conn.next() {
            Next::Request(request) => handle(ctx, request),
            Next::Malformed => {
                let reply = Reply::error(400, "a malformed request");
                let headers = security::headers(reply.content_type, reply.page);
                conn.refuse(reply.status, &headers, &reply.body);
            }
            Next::Closed => return,
        }
    }
}

fn handle(ctx: &Ctx, request: Request<'_>) {
    if !security::host_ok(request.headers(), ctx.port) {
        return respond(request, Reply::error(403, "invalid Host header"));
    }
    let url = request.url().to_string();
    let path = url.split_once('?').map_or(url.as_str(), |(path, _)| path);
    match request.method() {
        Method::Get => {
            let reply = get(ctx, path);
            respond(request, reply)
        }
        Method::Post => post(ctx, request, path),
        Method::Other => respond(request, Reply::error(405, "method not allowed")),
    }
}

fn get(ctx: &Ctx, path: &str) -> Reply {
    match path {
        "/" => assets::page(ctx.port),
        "/api/state" => reply(state(ctx)),
        "/api/thread" => reply(thread(ctx)),
        _ => path
            .strip_prefix("/assets/")
            .map_or_else(Reply::not_found, assets::reply),
    }
}

fn post(ctx: &Ctx, mut request: Request<'_>, path: &str) {
    let body = match read_post(&mut request, path, ctx) {
        Ok(body) => body,
        Err(refused) => return respond(request, refused),
    };
    let answer = match path {
        security::UNLOCK_PATH => ctx.lock.unlock(&body),
        "/api/draft" => reply(draft(ctx, &body)),
        "/api/ask" => reply(ask(ctx, &body)),
        "/api/submit" => reply(submit(ctx, &body)),
        _ => Reply::not_found(),
    };
    respond(request, answer)
}

fn read_post(request: &mut Request, path: &str, ctx: &Ctx) -> Result<Vec<u8>, Reply> {
    if header(request.headers(), "X-Horch-Review") != Some("1") {
        return Err(Reply::error(403, "forbidden"));
    }
    security::read_post(request, path, ctx.port, &ctx.lock, security::BODY_LIMIT)
}

fn reply(result: Result<Value, Reply>) -> Reply {
    result.map_or_else(|refused| refused, |value| Reply::json(200, &value))
}

fn internal(error: impl std::fmt::Display) -> Reply {
    Reply::error(500, &error.to_string())
}

fn bad(message: &str) -> Reply {
    Reply::error(400, message)
}

fn content(ctx: &Ctx) -> Result<Vec<u8>, Reply> {
    std::fs::read(&ctx.doc.file)
        .map_err(|e| internal(format!("reading {}: {e}", ctx.doc.file.display())))
}

fn round(ctx: &Ctx) -> Result<u32, Reply> {
    let dir = ctx.doc.root.join("ai_docs/plans").join(&ctx.doc.slug);
    let names = super::file_names(&dir).map_err(|e| internal(format!("{e:#}")))?;
    Ok(next_round(&names, ctx.doc.target))
}

fn state(ctx: &Ctx) -> Result<Value, Reply> {
    let bytes = content(ctx)?;
    let text = String::from_utf8_lossy(&bytes);
    let walkthrough = walk::load_or_fallback(&ctx.doc.file, &text).map_err(internal)?;
    let value = json!({
        "document": text,
        "blob": blob_sha(&bytes),
        "target": ctx.doc.target.to_string(),
        "slug": ctx.doc.slug,
        "round": round(ctx)?,
        "walkthrough": walkthrough,
        "draft": ctx.store.draft().map_err(internal)?,
        "thread": ctx.store.thread().map_err(internal)?,
        "sent": ctx.store.sent().map_err(internal)?,
    });
    Ok(value)
}

fn thread(ctx: &Ctx) -> Result<Value, Reply> {
    let bytes = content(ctx)?;
    let thread = ctx.store.thread().map_err(internal)?;
    Ok(json!({ "thread": thread, "blob": blob_sha(&bytes) }))
}

fn draft(ctx: &Ctx, body: &[u8]) -> Result<Value, Reply> {
    let draft: Value = serde_json::from_slice(body).map_err(|_| bad("the draft is not JSON"))?;
    if !draft.is_object() {
        return Err(bad("the draft is not a JSON object"));
    }
    let _gate = gate(ctx);
    let sent = sent_round(ctx)?;
    if basis(&draft) != sent {
        return Ok(json!({ "ok": false, "stale": true, "round": sent }));
    }
    ctx.store.save_draft(&draft).map_err(internal)?;
    Ok(json!({ "ok": true }))
}

fn gate(ctx: &Ctx) -> MutexGuard<'_, ()> {
    ctx.gate
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn basis(value: &Value) -> Option<u64> {
    value.get("basis").and_then(Value::as_u64)
}

fn sent_round(ctx: &Ctx) -> Result<Option<u64>, Reply> {
    let sent = ctx.store.sent().map_err(internal)?;
    Ok(sent.as_ref().and_then(|sent| sent.get("round")?.as_u64()))
}

#[derive(Deserialize)]
struct Ask {
    step: String,
    text: String,
}

fn one_line(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn now() -> u64 {
    u64::try_from(horch_core::clock::now().timestamp()).unwrap_or(0)
}

fn ask(ctx: &Ctx, body: &[u8]) -> Result<Value, Reply> {
    let asked: Ask =
        serde_json::from_slice(body).map_err(|_| bad("the question needs step and text"))?;
    let (step, text) = (one_line(&asked.step), one_line(&asked.text));
    if step.is_empty() || text.is_empty() {
        return Err(bad("the question needs a step and a text"));
    }
    let item = ctx.store.ask(&step, &text, now()).map_err(internal)?;
    let (slug, target) = (&ctx.doc.slug, ctx.doc.target);
    let line = format!(
        "[{}] NOTE: Review page question {id} ({slug}/{target}, step: {step}): {text} -- Answer on the page (write a ' in the answer as '\\'') with: horch review answer {id} '<answer>' --slug {slug} --target {target}",
        super::OPERATOR,
        id = item.id,
    );
    let sent = (ctx.outlets.question)(&line);
    Ok(json!({ "ok": sent, "item": item }))
}

#[derive(Deserialize)]
struct Submit {
    blob: String,
    verdict: String,
    #[serde(default)]
    notes: Vec<NoteIn>,
    #[serde(default)]
    directions: Vec<DirectionIn>,
    #[serde(default)]
    read: Vec<String>,
    #[serde(default)]
    basis: Option<u64>,
}

#[derive(Deserialize)]
struct NoteIn {
    step: String,
    kind: String,
    start: usize,
    end: usize,
    text: String,
}

#[derive(Deserialize)]
struct DirectionIn {
    title: String,
    answer: String,
    picked: bool,
}

fn verdict(text: &str) -> Result<Verdict, Reply> {
    match text {
        "approve" => Ok(Verdict::Approve),
        "revise" => Ok(Verdict::Revise),
        "stop" => Ok(Verdict::Stop),
        _ => Err(bad("the verdict is approve, revise or stop")),
    }
}

fn kind(text: &str) -> Result<NoteKind, Reply> {
    match text {
        "change" => Ok(NoteKind::Change),
        "question" => Ok(NoteKind::Question),
        "delete" => Ok(NoteKind::Delete),
        _ => Err(bad("a note kind is change, question or delete")),
    }
}

fn note(lines: &[String], given: &NoteIn) -> Result<ReviewNote, Reply> {
    let range = LineRange::new(given.start, given.end);
    let last = given.start.max(given.end);
    if range.start() == 0 || last > lines.len() {
        return Err(bad("a note is outside the document"));
    }
    Ok(ReviewNote {
        kind: kind(&given.kind)?,
        range,
        quote: quote_line(&lines[range.start() - 1]),
        text: given.text.clone(),
        step: Some(one_line(&given.step)),
    })
}

fn direction(given: &DirectionIn) -> Direction {
    Direction {
        title: one_line(&given.title),
        answer: one_line(&given.answer),
        picked: given.picked,
    }
}

fn document(ctx: &Ctx, bytes: &[u8], submitted: &Submit) -> Result<ReviewDocument, Reply> {
    let lines = split_lines(&String::from_utf8_lossy(bytes));
    let notes = submitted
        .notes
        .iter()
        .map(|given| note(&lines, given))
        .collect::<Result<Vec<_>, Reply>>()?;
    let verdict = verdict(&submitted.verdict)?;
    Ok(ReviewDocument {
        target: ctx.doc.target,
        round: 0,
        reviewed_path: ctx.doc.path.clone(),
        blob_sha: blob_sha(bytes),
        decision: verdict.decision(!notes.is_empty()),
        notes,
        verdict: Some(verdict),
        directions: submitted.directions.iter().map(direction).collect(),
        steps_read: submitted.read.iter().map(|step| one_line(step)).collect(),
    })
}

fn write(ctx: &Ctx, mut doc: ReviewDocument) -> Result<(u32, String), Reply> {
    doc.round = round(ctx)?;
    loop {
        let path = notes_path(&ctx.doc.slug, ctx.doc.target, doc.round);
        let written = super::write_notes(&ctx.doc.root.join(&path), &format_notes_file(&doc))
            .map_err(|e| internal(format!("writing {path}: {e:#}")))?;
        if written {
            return Ok((doc.round, path));
        }
        doc.round += 1;
    }
}

fn submit(ctx: &Ctx, body: &[u8]) -> Result<Value, Reply> {
    let submitted: Submit =
        serde_json::from_slice(body).map_err(|e| bad(&format!("the review is not valid: {e}")))?;
    let bytes = content(ctx)?;
    if submitted.blob != blob_sha(&bytes) {
        return Err(Reply::error(
            409,
            "the document changed on disk; reload the page",
        ));
    }
    let doc = document(ctx, &bytes, &submitted)?;
    let key = blob_sha(format_notes_file(&doc).as_bytes());
    let _gate = gate(ctx);
    let sent = ctx.store.sent().map_err(internal)?;
    if let Some(first) = sent.filter(|sent| sent.get("key") == Some(&json!(key))) {
        return repeat(ctx, first);
    }
    let round = sent_round(ctx)?;
    if submitted.basis != round {
        return Err(not_basis(round));
    }
    send(ctx, doc, &key)
}

fn repeat(ctx: &Ctx, mut first: Value) -> Result<Value, Reply> {
    let failed = first.get("ok") == Some(&json!(false));
    let notice = first
        .get("notice")
        .and_then(Value::as_str)
        .filter(|_| failed)
        .map(str::to_string);
    if let Some(line) = &notice {
        first["ok"] = json!((ctx.outlets.verdict)(line));
        ctx.store.save_sent(&first).map_err(internal)?;
    }
    Ok(json!({
        "ok": first.get("ok").cloned().unwrap_or(json!(true)),
        "round": first["round"],
        "result": first["result"],
        "path": first["path"],
        "repeat": true,
        "retried": notice.is_some(),
    }))
}

fn not_basis(round: Option<u64>) -> Reply {
    let message = round.map_or_else(
        || "this review was not sent before; reload the page".to_string(),
        |round| format!("this review already sent round {round}; reload the page"),
    );
    Reply::error(409, &message)
}

fn send(ctx: &Ctx, doc: ReviewDocument, key: &str) -> Result<Value, Reply> {
    let decision = doc.decision;
    let (round, path) = write(ctx, doc)?;
    let notice = super::notice(ctx.doc.target, round, decision, &path);
    (ctx.outlets.record_verdict)(&ctx.doc.root.join(&path), &notice);
    let delivered = (ctx.outlets.verdict)(&notice);
    let result = decision.to_string();
    let sent = json!({ "round": round, "result": result, "path": path, "key": key, "ok": delivered, "notice": notice });
    ctx.store.save_sent(&sent).map_err(internal)?;
    ctx.store.save_draft(&Value::Null).map_err(internal)?;
    Ok(json!({ "ok": delivered, "round": round, "result": result, "path": path, "repeat": false }))
}

#[cfg(test)]
mod tests {
    use super::super::tests::LedgerWorld;
    use super::*;
    use crate::cmd::telemetry::server::security::BODY_LIMIT;
    use std::io::{Read, Write};
    use std::net::Shutdown;
    use std::sync::Mutex;

    const DOC: &str = "# Retry\n\nline a\nline b\n";

    struct Fixture {
        repo: tempfile::TempDir,
        state: tempfile::TempDir,
        mail: Arc<Mutex<Vec<String>>>,
        deliver: Arc<AtomicBool>,
        server: ReviewServer,
        token: String,
    }

    fn retry_doc(root: &Path) -> Doc {
        Doc {
            file: root.join("docs/specs/retry.md"),
            root: root.to_path_buf(),
            path: "docs/specs/retry.md".into(),
            slug: "retry".into(),
            target: ReviewTarget::Spec,
        }
    }

    fn fixture() -> Fixture {
        let repo = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(repo.path().join("docs/specs")).unwrap();
        std::fs::write(repo.path().join("docs/specs/retry.md"), DOC).unwrap();
        let mail = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&mail);
        let deliver = Arc::new(AtomicBool::new(true));
        let up = Arc::clone(&deliver);
        let notify = Arc::new(move |line: &str| {
            let delivered = up.load(Ordering::SeqCst);
            if delivered {
                sink.lock().unwrap().push(line.to_string());
            }
            delivered
        });
        let outlets = Outlets {
            question: Box::new({
                let notify = Arc::clone(&notify);
                move |line: &str| notify(line)
            }),
            verdict: Box::new(move |line: &str| notify(line)),
            record_verdict: Box::new(|_, _| {}),
        };
        let server = start(retry_doc(repo.path()), state.path(), 0, outlets).unwrap();
        let mut f = Fixture {
            repo,
            state,
            mail,
            deliver,
            server,
            token: String::new(),
        };
        let link = f.server.write_link().to_string();
        f.token = f.unlock(key_of(&link)).json()["token"]
            .as_str()
            .unwrap()
            .into();
        f
    }

    #[test]
    fn the_accept_thread_ends_after_stop_without_a_connection() {
        let mut f = fixture();
        let accept = f.server.accept.take().unwrap();
        f.server.stop.store(true, Ordering::SeqCst);
        let (ended, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || ended.send(accept.join().is_ok()));
        let within = std::time::Duration::from_secs(60);
        assert_eq!(wait.recv_timeout(within), Ok(true));
    }

    fn key_of(link: &str) -> &str {
        link.split_once("#key=").unwrap().1
    }

    struct Got {
        status: u16,
        head: String,
        body: String,
    }

    impl Got {
        fn header(&self, name: &str) -> Option<&str> {
            self.head.lines().find_map(|line| {
                let (field, value) = line.split_once(':')?;
                field.eq_ignore_ascii_case(name).then(|| value.trim())
            })
        }

        fn json(&self) -> Value {
            serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
        }
    }

    fn call(port: u16, raw: &[u8]) -> Got {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(raw).unwrap();
        let _ = stream.shutdown(Shutdown::Write);
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        Got {
            status: head
                .split(' ')
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            head: head.to_string(),
            body: body.to_string(),
        }
    }

    impl Fixture {
        fn port(&self) -> u16 {
            self.server.addr.port()
        }

        fn local(&self) -> String {
            format!("127.0.0.1:{}", self.port())
        }

        fn get_as(&self, path: &str, host: &str) -> Got {
            let raw = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
            call(self.port(), raw.as_bytes())
        }

        fn get(&self, path: &str) -> Got {
            self.get_as(path, &self.local())
        }

        fn good_headers(&self) -> Vec<(String, String)> {
            vec![
                ("Host".into(), format!("localhost:{}", self.port())),
                ("Origin".into(), format!("http://{}", self.local())),
                ("X-Horch-Review".into(), "1".into()),
                ("X-Horch-Token".into(), self.token.clone()),
            ]
        }

        fn post_raw(&self, path: &str, headers: &[(String, String)], body: &[u8]) -> Got {
            let mut raw = format!("POST {path} HTTP/1.1\r\nConnection: close\r\n");
            for (field, value) in headers {
                raw.push_str(&format!("{field}: {value}\r\n"));
            }
            raw.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
            let mut bytes = raw.into_bytes();
            bytes.extend_from_slice(body);
            call(self.port(), &bytes)
        }

        fn post(&self, path: &str, body: &Value) -> Got {
            self.post_raw(path, &self.good_headers(), body.to_string().as_bytes())
        }

        fn unlock(&self, key: &str) -> Got {
            let headers = self.without("X-Horch-Token");
            let body = json!({ "key": key }).to_string();
            self.post_raw(security::UNLOCK_PATH, &headers, body.as_bytes())
        }

        fn without(&self, name: &str) -> Vec<(String, String)> {
            let mut headers = self.good_headers();
            headers.retain(|(field, _)| field != name);
            headers
        }

        fn with(&self, name: &str, value: &str) -> Vec<(String, String)> {
            let mut headers = self.without(name);
            headers.push((name.into(), value.into()));
            headers
        }

        fn draft_file(&self) -> PathBuf {
            ReviewStore::new(
                self.state.path(),
                self.repo.path(),
                "retry",
                ReviewTarget::Spec,
            )
            .dir()
            .join("draft.json")
        }

        fn mail(&self) -> Vec<String> {
            self.mail.lock().unwrap().clone()
        }

        fn notes(&self, round: u32) -> String {
            let path = format!("ai_docs/plans/retry/review-spec-{round}.md");
            std::fs::read_to_string(self.repo.path().join(path)).unwrap()
        }
    }

    fn assert_refused(got: &Got, what: &str) {
        assert_eq!(got.status, 403, "{what}: {}", got.body);
    }

    #[test]
    fn rev_sec_binds_the_loopback_address_only() {
        let f = fixture();
        assert_eq!(f.server.addr.ip().to_string(), "127.0.0.1");
        assert_ne!(f.port(), 0);
        assert_eq!(f.server.url(), format!("http://127.0.0.1:{}/", f.port()));
    }

    #[test]
    fn rev_sec_refuses_foreign_host() {
        let f = fixture();
        assert_refused(
            &f.get_as("/", &format!("evil.example:{}", f.port())),
            "foreign name",
        );
        assert_refused(&f.get_as("/api/state", "127.0.0.1:1"), "other port");
        assert_refused(&f.get_as("/", "127.0.0.1"), "no port");
        let headers = f.with("Host", &format!("evil.example:{}", f.port()));
        assert_refused(&f.post_raw("/api/draft", &headers, b"{}"), "post");
        assert!(!f.draft_file().exists());
        assert_eq!(
            f.get_as("/", &format!("localhost:{}", f.port())).status,
            200
        );
    }

    #[test]
    fn rev_sec_refuses_post_without_custom_header() {
        let f = fixture();
        let body = br#"{"at":1}"#;
        let refused = [
            ("no review header", f.without("X-Horch-Review")),
            ("review header 0", f.with("X-Horch-Review", "0")),
            ("no token", f.without("X-Horch-Token")),
            ("wrong token", f.with("X-Horch-Token", "0123456789abcdef")),
        ];
        for (what, headers) in &refused {
            assert_refused(&f.post_raw("/api/draft", headers, body), what);
        }
        assert!(!f.draft_file().exists());
        assert_eq!(
            f.post_raw("/api/draft", &f.good_headers(), body).status,
            200
        );
        assert!(f.draft_file().exists());
    }

    #[test]
    fn rev_sec_a_key_opens_the_page_for_writing_1_time() {
        let f = fixture();
        let link = f.server.write_link().to_string();
        assert!(link.starts_with(&f.server.url()), "{link}");
        assert_refused(&f.unlock(key_of(&link)), "a used key");
        let fresh = security::link(&f.server.url(), &f.token);
        for name in ["X-Horch-Review", "Origin"] {
            let mut headers = f.without("X-Horch-Token");
            headers.retain(|(field, _)| field != name);
            let body = json!({ "key": key_of(&fresh) }).to_string();
            let got = f.post_raw(security::UNLOCK_PATH, &headers, body.as_bytes());
            assert_refused(&got, name);
        }
        let got = f.unlock(key_of(&fresh));
        assert_eq!(got.status, 200, "{}", got.body);
        assert_eq!(got.json()["token"], json!(f.token));
    }

    #[test]
    fn rev_sec_a_page_with_no_key_gets_no_token() {
        let f = fixture();
        assert!(!f.get("/").body.contains(&f.token));
        assert!(!f.get("/api/state").body.contains(&f.token));
        let foreign = security::link(&f.server.url(), "0123456789abcdef");
        for key in ["", "k", key_of(&foreign), &f.token] {
            assert_refused(&f.unlock(key), key);
        }
        let headers = f.without("X-Horch-Token");
        let got = f.post_raw(security::UNLOCK_PATH, &headers, b"{}");
        assert_eq!(got.status, 400, "{}", got.body);
    }

    #[test]
    fn rev_sec_refuses_foreign_origin() {
        let f = fixture();
        let body = json!({ "step": "s1", "text": "Why?" });
        let origins = [
            f.with("Origin", "http://evil.example"),
            f.with("Origin", "http://127.0.0.1:1"),
            f.with("Origin", "null"),
            f.without("Origin"),
        ];
        for headers in &origins {
            let got = f.post_raw("/api/ask", headers, body.to_string().as_bytes());
            assert_refused(&got, &format!("{headers:?}"));
        }
        assert!(f.mail().is_empty());
        assert_eq!(f.get("/api/thread").json()["thread"], json!([]));
    }

    #[test]
    fn rev_sec_rejects_oversized_body() {
        let f = fixture();
        let big = vec![b' '; BODY_LIMIT + 1];
        let got = f.post_raw("/api/draft", &f.good_headers(), &big);
        assert_eq!(got.status, 413, "{}", got.body);
        assert!(!f.draft_file().exists());
        let fits = format!("{{\"pad\":\"{}\"}}", "x".repeat(BODY_LIMIT - 20));
        assert_eq!(
            f.post_raw("/api/draft", &f.good_headers(), fits.as_bytes())
                .status,
            200
        );
    }

    #[test]
    fn rev_sec_sets_csp_and_nosniff() {
        let f = fixture();
        let page = f.get("/");
        assert_eq!(page.header("Content-Security-Policy"), Some(security::CSP));
        assert!(security::CSP.starts_with("default-src 'none'; script-src 'self'"));
        for got in [&page, &f.get("/assets/app.js"), &f.get("/api/state")] {
            assert_eq!(got.status, 200, "{}", got.head);
            assert_eq!(got.header("X-Content-Type-Options"), Some("nosniff"));
            assert_eq!(got.header("Cache-Control"), Some("no-store"));
        }
        assert!(page.body.contains(&format!(
            "<meta name=\"horch-url\" content=\"http://127.0.0.1:{}\">",
            f.port()
        )));
    }

    #[test]
    fn rev_api_assets_and_unknown_paths() {
        let f = fixture();
        let css = f.get("/assets/styles.css");
        assert_eq!(css.header("Content-Type"), Some("text/css; charset=utf-8"));
        assert_eq!(f.get("/assets/../Cargo.toml").status, 404);
        assert_eq!(f.get("/assets/nope.js").status, 404);
        assert_eq!(f.get("/api/nope").status, 404);
        assert_eq!(f.post("/api/nope", &json!({})).status, 404);
    }

    #[test]
    fn rev_api_state_returns_the_document_and_the_walkthrough() {
        let f = fixture();
        let state = f.get("/api/state").json();
        assert_eq!(state["document"], DOC);
        assert_eq!(state["blob"], blob_sha(DOC.as_bytes()));
        assert_eq!(state["slug"], "retry");
        assert_eq!(state["target"], "spec");
        assert_eq!(state["round"], 1);
        assert!(!state["walkthrough"]["steps"].as_array().unwrap().is_empty());
        assert_eq!(state["draft"], Value::Null);
        assert_eq!(state["thread"], json!([]));
        assert_eq!(state["sent"], Value::Null);
    }

    #[test]
    fn rev_api_draft_round_trips_through_state() {
        let f = fixture();
        let draft = json!({ "at": 2, "mode": "full", "read": { "s1": true } });
        assert_eq!(f.post("/api/draft", &draft).json()["ok"], true);
        assert_eq!(f.get("/api/state").json()["draft"], draft);
        assert_eq!(f.post("/api/draft", &json!([1])).status, 400);
        assert_eq!(
            f.post_raw("/api/draft", &f.good_headers(), b"{").status,
            400
        );
        assert_eq!(f.get("/api/state").json()["draft"], draft);
    }

    #[test]
    fn rev_api_ask_appends_to_the_thread_and_mails_one_line() {
        let f = fixture();
        let got = f
            .post("/api/ask", &json!({ "step": "s1", "text": "Why\nthis?" }))
            .json();
        assert_eq!(got["ok"], true);
        assert_eq!(got["item"]["id"], "q1");
        assert_eq!(got["item"]["answer"], Value::Null);
        assert_eq!(f.mail(), [
            "[operator] NOTE: Review page question q1 (retry/spec, step: s1): Why this? -- Answer on the page (write a ' in the answer as '\\'') with: horch review answer q1 '<answer>' --slug retry --target spec"
        ]);
        let second = f
            .post("/api/ask", &json!({ "step": "s2", "text": "And?" }))
            .json();
        assert_eq!(second["item"]["id"], "q2");
        let thread = f.get("/api/thread").json();
        assert_eq!(thread["blob"], blob_sha(DOC.as_bytes()));
        assert_eq!(thread["thread"][0]["text"], "Why this?");
        assert_eq!(thread["thread"][1]["step"], "s2");
        assert_eq!(
            f.post("/api/ask", &json!({ "step": "s1", "text": " " }))
                .status,
            400
        );
        assert_eq!(f.mail().len(), 2);
    }

    fn review(blob: &str) -> Value {
        json!({
            "blob": blob,
            "verdict": "revise",
            "notes": [{ "step": "Retry", "kind": "change", "start": 3, "end": 3, "text": "Say more." }],
            "directions": [{ "id": "d1", "title": "Limit", "answer": "3 tries", "picked": false, "none": false }],
            "read": ["Retry"]
        })
    }

    #[test]
    fn rev_api_submit_writes_the_notes_file_and_mails_the_result() {
        let f = fixture();
        let got = f
            .post("/api/submit", &review(&blob_sha(DOC.as_bytes())))
            .json();
        let path = "ai_docs/plans/retry/review-spec-1.md";
        assert_eq!(
            got,
            json!({ "ok": true, "round": 1, "result": "annotated", "path": path, "repeat": false })
        );
        let notes = f.notes(1);
        for line in [
            "# Review: spec, round 1",
            "Reviewed: docs/specs/retry.md",
            "Result: annotated",
            "Next: Apply the notes and the directions, then show the revised spec to the operator again.",
            "N1 change L3-L3 \"line a\"\n(Retry) Say more.",
            "## Directions\n\n- Limit: 3 tries (not picked; recommendation)",
            "## Steps marked as read\n\n- Retry",
        ] {
            assert!(notes.contains(line), "{line}\n{notes}");
        }
        assert_eq!(
            f.mail(),
            [format!(
                "[operator] NOTE: Review spec round 1 is annotated: {path}"
            )]
        );
        let sent = f.get("/api/state").json()["sent"].clone();
        assert_eq!(sent["round"], 1);
        assert_eq!(sent["result"], "annotated");
        assert_eq!(sent["path"], path);
        assert_eq!(sent["ok"], true);
    }

    fn blob() -> String {
        blob_sha(DOC.as_bytes())
    }

    fn round_exists(f: &Fixture, round: u32) -> bool {
        let path = format!("ai_docs/plans/retry/review-spec-{round}.md");
        f.repo.path().join(path).exists()
    }

    fn submit_twice(w: &LedgerWorld) -> [Value; 2] {
        let doc = retry_doc(&w.root);
        std::fs::write(&doc.file, DOC).unwrap();
        let ctx = Ctx {
            store: ReviewStore::new(&w.ctx.paths.state_root, &doc.root, &doc.slug, doc.target),
            outlets: super::super::outlets(&w.ctx, &doc),
            doc,
            lock: PageLock::new(),
            port: 0,
            gate: Mutex::new(()),
        };
        let body = review(&blob()).to_string();
        [(); 2].map(|()| submit(&ctx, body.as_bytes()).ok().unwrap())
    }

    #[test]
    fn rf_g8_a_verdict_is_recorded_once_even_when_its_mail_fails() {
        let w = LedgerWorld::new(None);
        let run = w.run("retry", None);
        let [sent, again] = submit_twice(&w);
        assert_eq!(sent["ok"], false, "the mail fails: {sent}");
        assert_eq!(again["retried"], true, "{again}");
        let path = "ai_docs/plans/retry/review-spec-1.md";
        let notes = w.root.join(path);
        let sha = horch_core::digest::sha256_bytes(&std::fs::read(&notes).unwrap()).hex();
        let notes = notes.to_string_lossy().into_owned();
        assert_eq!(
            w.events(&run),
            [(
                "operator".to_string(),
                "note".to_string(),
                format!("[operator] NOTE: Review spec round 1 is annotated: {path}"),
                Some(notes.clone())
            )]
        );
        assert_eq!(
            w.run_files(&run),
            [("review_notes".to_string(), notes, sha)]
        );
    }

    #[test]
    fn rf_g8_a_verdict_that_is_mailed_has_1_event() {
        let w = LedgerWorld::new(Some("w1"));
        let run = w.run("retry", Some("w1"));
        let [sent, _] = submit_twice(&w);
        assert_eq!(sent["ok"], true, "the mail is queued: {sent}");
        let mail = horch_core::messaging::mail::Mail::under(&w.ctx.paths.state_root, "w1");
        assert_eq!(mail.pending().unwrap().len(), 1);
        let events = w.events(&run);
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(events[0].3.is_some(), "the event names the notes file");
    }

    #[test]
    fn rf_g8_a_verdict_outside_a_run_is_sent_and_not_recorded() {
        let w = LedgerWorld::new(None);
        let other = w.run("other", None);
        let [sent, again] = submit_twice(&w);
        assert_eq!(sent["round"], 1);
        assert_eq!(again["retried"], true, "{again}");
        assert!(w.events(&other).is_empty());
        assert!(w.run_files(&other).is_empty());
    }

    #[test]
    fn rev_api_an_identical_repeat_returns_the_first_round_and_mails_nothing() {
        let f = fixture();
        let first = f.post("/api/submit", &review(&blob())).json();
        let again = f.post("/api/submit", &review(&blob()));
        assert_eq!(again.status, 200, "{}", again.body);
        let again = again.json();
        assert_eq!(again["round"], 1);
        assert_eq!(again["path"], first["path"]);
        assert_eq!(again["repeat"], true);
        assert_eq!(again["retried"], false);
        assert_eq!(first["repeat"], false);
        assert!(!round_exists(&f, 2));
        assert_eq!(f.mail().len(), 1);
    }

    #[test]
    fn rev_api_a_repeat_after_a_failed_notice_sends_the_notice_again() {
        let f = fixture();
        f.deliver.store(false, Ordering::SeqCst);
        let first = f.post("/api/submit", &review(&blob())).json();
        assert_eq!(first["ok"], false);
        f.deliver.store(true, Ordering::SeqCst);
        let mut again = review(&blob());
        again["basis"] = json!(1);
        let again = f.post("/api/submit", &again).json();
        let path = "ai_docs/plans/retry/review-spec-1.md";
        assert_eq!(
            again,
            json!({ "ok": true, "round": 1, "result": "annotated", "path": path, "repeat": true, "retried": true })
        );
        assert!(!round_exists(&f, 2));
        assert_eq!(
            f.mail(),
            [format!(
                "[operator] NOTE: Review spec round 1 is annotated: {path}"
            )]
        );
        assert_eq!(f.get("/api/state").json()["sent"]["ok"], true);
        let last = f.post("/api/submit", &review(&blob())).json();
        assert_eq!(last["retried"], false);
        assert_eq!(f.mail().len(), 1);
    }

    #[test]
    fn rev_api_a_repeat_whose_notice_fails_again_says_it_tried() {
        let f = fixture();
        f.deliver.store(false, Ordering::SeqCst);
        f.post("/api/submit", &review(&blob()));
        let again = f.post("/api/submit", &review(&blob())).json();
        let path = "ai_docs/plans/retry/review-spec-1.md";
        assert_eq!(
            again,
            json!({ "ok": false, "round": 1, "result": "annotated", "path": path, "repeat": true, "retried": true })
        );
        assert!(f.mail().is_empty());
        assert_eq!(f.get("/api/state").json()["sent"]["ok"], false);
    }

    #[test]
    fn rev_api_two_identical_submits_at_once_write_one_round() {
        let f = fixture();
        let rounds: Vec<Value> = std::thread::scope(|scope| {
            let calls: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| f.post("/api/submit", &review(&blob())).json()))
                .collect();
            calls.into_iter().map(|call| call.join().unwrap()).collect()
        });
        for got in &rounds {
            assert_eq!(got["round"], 1, "{got}");
        }
        assert!(!round_exists(&f, 2));
        assert_eq!(f.mail().len(), 1);
    }

    #[test]
    fn rev_api_a_changed_review_after_a_send_is_a_new_round() {
        let f = fixture();
        f.post("/api/submit", &review(&blob()));
        let mut changed = review(&blob());
        changed["verdict"] = json!("approve");
        changed["basis"] = json!(1);
        let got = f.post("/api/submit", &changed).json();
        assert_eq!(got["round"], 2);
        assert_eq!(got["repeat"], false);
        assert_eq!(f.mail().len(), 2);
    }

    #[test]
    fn rev_api_a_changed_review_from_before_the_send_is_refused() {
        let f = fixture();
        f.post("/api/submit", &review(&blob()));
        let mut changed = review(&blob());
        changed["verdict"] = json!("approve");
        let got = f.post("/api/submit", &changed);
        assert_eq!(got.status, 409, "{}", got.body);
        assert!(got.body.contains("sent round 1"), "{}", got.body);
        assert!(!round_exists(&f, 2));
        assert_eq!(f.mail().len(), 1);
    }

    #[test]
    fn rev_api_a_send_clears_the_draft() {
        let f = fixture();
        let draft = json!({ "blob": blob(), "basis": null, "verdict": "revise" });
        f.post("/api/draft", &draft);
        assert_eq!(f.get("/api/state").json()["draft"], draft);
        f.post("/api/submit", &review(&blob()));
        assert_eq!(f.get("/api/state").json()["draft"], Value::Null);
    }

    #[test]
    fn rev_api_a_draft_save_from_before_the_send_does_not_come_back() {
        let f = fixture();
        f.post("/api/submit", &review(&blob()));
        let late = json!({ "blob": blob(), "basis": null, "verdict": "revise" });
        assert_eq!(
            f.post("/api/draft", &late).json(),
            json!({ "ok": false, "stale": true, "round": 1 })
        );
        assert_eq!(f.get("/api/state").json()["draft"], Value::Null);
        let after = json!({ "blob": blob(), "basis": 1, "verdict": "approve" });
        assert_eq!(f.post("/api/draft", &after).json()["ok"], true);
        assert_eq!(f.get("/api/state").json()["draft"], after);
    }

    #[test]
    fn rev_api_submit_refuses_a_stale_blob_and_bad_notes() {
        let f = fixture();
        assert_eq!(f.post("/api/submit", &review("0000")).status, 409);
        let mut outside = review(&blob_sha(DOC.as_bytes()));
        outside["notes"][0]["end"] = json!(99);
        assert_eq!(f.post("/api/submit", &outside).status, 400);
        let mut verdict = review(&blob_sha(DOC.as_bytes()));
        verdict["verdict"] = json!("maybe");
        assert_eq!(f.post("/api/submit", &verdict).status, 400);
        assert!(!f.repo.path().join("ai_docs").exists());
        assert!(f.mail().is_empty());
    }
}
