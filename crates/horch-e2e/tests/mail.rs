use std::fs::File;
use std::path::Path;
use std::process::Output;

use horch_core::fsx::pid_alive;
use horch_core::messaging::mail::Mail;
use horch_e2e::harness::{wait_for_or, Harness};

fn text(output: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn courier_holds(path: &Path) -> Option<bool> {
    let lock = File::options().read(true).write(true).open(path).ok()?;
    if lock.try_lock().is_err() {
        return Some(true);
    }
    let _ = lock.unlock();
    Some(false)
}

pub(crate) fn worker_tell(h: &Harness, text: &str) -> std::process::Output {
    h.horch(&["tell", "orchestrator", text])
        .env("HORCH_ROLE", "worker-1")
        .output()
        .unwrap()
}
pub(crate) fn world(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_TEST_MAIL_POLL_MS", "10");
    h
}
pub(crate) fn open_id(state: &std::path::Path) -> String {
    Mail::under(state, "w1").open_questions().unwrap()[0]
        .id
        .short()
}
pub(crate) fn fake(h: &Harness, args: &[&str]) {
    let mut cmd = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut cmd);
    let o = cmd.args(args).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}
pub(crate) fn pane_lookups(h: &Harness) -> usize {
    h.calls_of("herdr")
        .iter()
        .filter(|c| c["argv"][0] == "pane" && c["argv"][1] == "get")
        .count()
}

pub(crate) struct Agent(pub(crate) std::process::Child);
impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn g59_peek_unknown_role_is_clear() {
    let h = world("g59-peek");
    let o = h.run(&["peek", "missing", "--lines", "5"]);
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("role 'missing' is not registered"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn g59_statuses_and_five_line_peek_are_read_only() {
    let h = world("g59-status-tail");
    fake(&h, &["workspace", "create", "--label", "roles"]);
    let mb = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("idle.id"), "w1:p1").unwrap();
    std::fs::write(mb.join("closed.id"), "w1:p99").unwrap();
    fake(
        &h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "zero\none\ntwo\nthree\nfour\nfive\n",
            "--status",
            "idle",
            "--agent",
            "claude",
        ],
    );
    for status in ["idle", "working", "blocked", "done", "unknown"] {
        fake(&h, &["pane", "test-state", "w1:p1", "--status", status]);
        for args in [&["inbox", "--roles"][..], &["inbox"][..]] {
            let o = h.run(args);
            let text = String::from_utf8_lossy(&o.stdout);
            assert!(o.status.success());
            assert!(text.contains(&format!("idle: {status}")), "{text}");
            assert!(text.contains("pane closed"), "{text}");
        }
    }
    let before = h.calls_of("herdr").len();
    let o = h.run(&["peek", "idle", "--lines", "5"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "one\ntwo\nthree\nfour\nfive\n"
    );
    for call in h.calls_of("herdr").iter().skip(before) {
        let args = call["argv"].to_string();
        assert!(
            !args.contains("prompt") && !args.contains("send-text") && !args.contains("send-keys"),
            "{call}"
        );
    }
}

fn fleet() -> Harness {
    let mut harness = Harness::new("mail-courier");
    harness.set("HORCH_WORKSPACE_ID", "w1");
    harness.set("HORCH_FAKE_SCENARIO", "mail_drop");
    harness.set("HORCH_TEST_MAIL_POLL_MS", "20");
    harness.set("HORCH_TEST_MAIL_REDELIVERY_MS", "50");
    let mut create = std::process::Command::new(harness.bin.join("herdr"));
    harness.seal(&mut create);
    let output = create
        .args(["workspace", "create", "--label", "mail-courier"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let mailbox = harness.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p1").unwrap();
    harness
}

#[test]
fn mail_u1_courier_digests_unread_mail_to_an_idle_orchestrator_until_inbox_acks() {
    let harness = fleet();
    let mut tell = harness.horch(&["tell", "orchestrator", "DONE: do not lose this"]);
    tell.env("HERDR_PANE_ID", "w1:p2")
        .env("HORCH_ROLE", "sonnet-1")
        .env("HORCH_RECORD_ID", "r1");
    let sent = tell.output().unwrap();
    assert!(sent.status.success(), "{}", text(&sent));

    let lock_path = harness.state.join("mail/w1/courier.lock");
    wait_for_or(
        "the courier lock",
        || courier_holds(&lock_path)?.then_some(()),
        || format!("calls: {:?}", harness.calls_of("herdr")),
    );
    let digest = "[horch] NOTE: 1 unread message (sonnet-1 DONE). Run horch inbox.";
    wait_for_or(
        "the digest line",
        || {
            harness
                .calls_of("herdr")
                .iter()
                .any(|call| call["argv"].get(3).and_then(|a| a.as_str()) == Some(digest))
                .then_some(())
        },
        || format!("calls: {:?}", harness.calls_of("herdr")),
    );
    let id = Mail::under(&harness.state, "w1").pending().unwrap()[0]
        .id
        .short();

    let inbox = harness.run(&["inbox"]);
    assert!(inbox.status.success(), "{}", text(&inbox));
    assert!(String::from_utf8_lossy(&inbox.stdout)
        .contains(&format!("[sonnet-1 #{id}] DONE: do not lose this")));
    wait_for_or(
        "the courier to exit",
        || (!courier_holds(&lock_path)?).then_some(()),
        || format!("calls: {:?}", harness.calls_of("herdr")),
    );
}

fn pane_lookup_callers(h: &Harness) -> Vec<u32> {
    h.calls_of("herdr")
        .iter()
        .filter(|c| c["argv"][0] == "pane" && c["argv"][1] == "get")
        .map(|c| c["caller"].as_u64().expect("the caller of a pane lookup") as u32)
        .collect()
}

#[test]
fn trf_04_courier_stays_while_mail_is_pending_and_the_pane_is_gone() {
    let harness = fleet();
    let mailbox = harness.state.join("herdr-orchestration-w1");
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p9").unwrap();
    let mut tell = harness.horch(&["tell", "orchestrator", "NOTE: still here"]);
    tell.env("HERDR_PANE_ID", "w1:p2")
        .env("HORCH_ROLE", "sonnet-1")
        .env("HORCH_RECORD_ID", "r1");
    let _ = tell.output().unwrap();

    let after_tell = pane_lookup_callers(&harness).len();
    let courier = wait_for_or(
        "a pane lookup of the courier",
        || pane_lookup_callers(&harness).get(after_tell).copied(),
        || format!("calls: {:?}", harness.calls_of("herdr")),
    );
    wait_for_or(
        "10 passes of the same courier, or its exit",
        || {
            let callers = pane_lookup_callers(&harness);
            let passes = callers.iter().filter(|pid| **pid == courier).count();
            (passes > 10 || !pid_alive(courier)).then_some(())
        },
        || format!("calls: {:?}", harness.calls_of("herdr")),
    );
    assert!(pid_alive(courier), "the courier stays");
    let pending = std::fs::read_dir(harness.state.join("mail/w1/pending")).unwrap();
    assert_eq!(pending.count(), 1, "the message stays pending");

    let inbox = harness.run(&["inbox"]);
    assert!(inbox.status.success(), "{}", text(&inbox));
    wait_for_or(
        "the courier to exit",
        || (!pid_alive(courier)).then_some(()),
        || format!("calls: {:?}", harness.calls_of("herdr")),
    );
}
