#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use horch_core::messaging::mail::Mail;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::taskledger::model::{Actor, WorkerStatus};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

const PATH: &str = "/usr/bin:/bin";
const WORKSPACE: &str = "w1";
const DEV: &str = "dev-1";
const AUDITOR: &str = "auditor-1";
const WARNING: &str = "Put content longer than 1 line in a file";

#[derive(Debug, Clone, PartialEq)]
struct Event {
    kind: String,
    actor: String,
    task_id: Option<String>,
    worker_id: Option<String>,
    mail_id: Option<String>,
    from: Option<String>,
    to: Option<String>,
    ref_path: Option<String>,
    text: String,
}

impl Event {
    fn mail(&self) -> &str {
        let id = self.mail_id.as_deref().expect("a message has a mail id");
        assert!(
            id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "{id}"
        );
        id
    }

    fn ends(&self) -> (&str, &str) {
        (self.from.as_deref().unwrap(), self.to.as_deref().unwrap())
    }
}

struct Said {
    code: Option<i32>,
    stderr: String,
}

struct World {
    tmp: tempfile::TempDir,
    _no_courier: std::fs::File,
    task: String,
    dev: String,
    auditor: String,
    orchestrator: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("proj")).unwrap();
        write_herdr(root);
        let mailbox = Mailbox::under(&root.join("state"), WORKSPACE);
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        for (role, pane) in [
            ("orchestrator", "w1:p1"),
            (DEV, "w1:p2"),
            (AUDITOR, "w1:p3"),
        ] {
            mailbox.register_role(role, pane).unwrap();
        }
        let _no_courier = held_courier_lock(&root.join("state"));
        let mut store = Store::open(&root.join("ledger.sqlite3")).unwrap();
        let [task, orchestrator, dev, auditor] = seed(&mut store, &root.join("proj"));
        World {
            _no_courier,
            task,
            dev,
            auditor,
            orchestrator,
            tmp,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn store(&self) -> Store {
        Store::open(&self.path("ledger.sqlite3")).unwrap()
    }

    fn say(&self, role: Option<(&str, &str)>, args: &[&str]) -> Said {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(self.path("proj"))
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.path("home"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.path("proj"))
            .env("HORCH_HERDR_BIN", self.path("herdr"))
            .env("HORCH_WORKSPACE_ID", WORKSPACE)
            .env("HORCH_TELL_GRACE_MS", "0")
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .stdin(Stdio::null());
        if let Some((role, worker)) = role {
            cmd.env("HORCH_ROLE", role).env("HORCH_WORKER_ID", worker);
        }
        let out = cmd.output().unwrap();
        Said {
            code: out.status.code(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn ok(&self, role: Option<(&str, &str)>, args: &[&str]) -> String {
        let said = self.say(role, args);
        assert_eq!(said.code, Some(0), "{args:?}: {}", said.stderr);
        said.stderr
    }

    fn dev_says(&self, text: &str) -> Event {
        self.ok(Some((DEV, &self.dev)), &["tell", "orchestrator", text]);
        self.last_event()
    }

    fn orchestrator_says(&self, args: &[&str]) -> Event {
        self.ok(None, args);
        self.last_event()
    }

    fn events(&self) -> Vec<Event> {
        self.store()
            .conn()
            .prepare(
                "SELECT kind, actor, task_id, worker_id, mail_id, from_role, to_role, ref_path, text
                 FROM events WHERE mail_id IS NOT NULL OR text LIKE 'Fact: %' ORDER BY event_id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok(Event {
                    kind: r.get(0)?,
                    actor: r.get(1)?,
                    task_id: r.get(2)?,
                    worker_id: r.get(3)?,
                    mail_id: r.get(4)?,
                    from: r.get(5)?,
                    to: r.get(6)?,
                    ref_path: r.get(7)?,
                    text: r.get(8)?,
                })
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn last_event(&self) -> Event {
        self.events().pop().expect("an event")
    }

    fn assert_keyed_to(&self, event: &Event, worker: &str) {
        assert_eq!(event.task_id.as_deref(), Some(self.task.as_str()));
        assert_eq!(event.worker_id.as_deref(), Some(worker));
    }
}

fn write_herdr(root: &Path) {
    let path = root.join("herdr");
    let script = format!(
        "#!/bin/sh\n\
         case \"$1 $2\" in\n\
         'warm ') ;;\n\
         'pane get') echo \"{{\\\"result\\\":{{\\\"pane\\\":{{\\\"pane_id\\\":\\\"$3\\\",\\\"workspace_id\\\":\\\"w1\\\",\\\"agent\\\":\\\"claude\\\",\\\"agent_status\\\":\\\"idle\\\"}}}}}}\" ;;\n\
         'agent prompt') printf '%s\\n' \"$4\" >> '{}' ;;\n\
         *) exit 1 ;;\n\
         esac\n",
        root.join("typed").display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    while Command::new(&path).arg("warm").status().is_err() {
        assert!(Instant::now() < until, "warming {}", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn held_courier_lock(state: &Path) -> std::fs::File {
    let mail = Mail::under(state, WORKSPACE);
    mail.ensure_dir().unwrap();
    let lock = std::fs::File::create(mail.dir().join("courier.lock")).unwrap();
    lock.try_lock().unwrap();
    lock
}

fn seed(store: &mut Store, project: &Path) -> [String; 4] {
    store
        .immediate(|tx| {
            let run = runs::create(
                tx,
                project,
                &NewRun {
                    slug: "r1".into(),
                    workspace_id: Some(WORKSPACE.into()),
                    ..Default::default()
                },
            )?;
            let ticket = NewTask::work("t", "t.md", "dev");
            let task = tasks::add(tx, &run, &ticket, Actor::Orchestrator)?.task_id;
            let worker = |role: &str, controller: Option<&String>| {
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "dev".into(),
                        role: Some(role.into()),
                        workspace_id: Some(WORKSPACE.into()),
                        controller_worker_id: controller.cloned(),
                        ..Default::default()
                    },
                )
            };
            let orchestrator = worker("orchestrator", None)?;
            runs::set_orchestrator(tx, &run.run_id, &orchestrator)?;
            let dev = worker(DEV, None)?;
            let auditor = worker(AUDITOR, Some(&dev))?;
            tx.execute(
                "UPDATE workers SET status = ?2, task_id = ?3 WHERE worker_id = ?1",
                [&dev, WorkerStatus::Working.as_str(), &task],
            )?;
            Ok([task, orchestrator, dev, auditor])
        })
        .unwrap()
}

fn long_text() -> String {
    format!("NOTE: {}", "finding ".repeat(100).trim_end())
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .map(|e| e.unwrap().path())
        .flat_map(|p| if p.is_dir() { files_under(&p) } else { vec![p] })
        .collect()
}

#[test]
fn a_worker_tell_is_recorded_with_its_kind_ends_and_task() {
    let w = World::new();
    for (text, kind) in [
        ("NOTE: half done", "note"),
        ("QUESTION: A or B?", "question"),
        ("BLOCKED: no toolchain", "blocked"),
    ] {
        let event = w.dev_says(text);
        assert_eq!((event.kind.as_str(), event.text.as_str()), (kind, text));
        assert_eq!(event.actor, "worker");
        assert_eq!(event.ends(), (DEV, "orchestrator"));
        assert_eq!(event.ref_path, None);
        w.assert_keyed_to(&event, &w.dev);
        let mail = Mail::under(&w.path("state"), WORKSPACE).pending().unwrap();
        assert_eq!(event.mail(), mail.last().unwrap().id.short());
    }
    assert_eq!(w.events().len(), 3);
}

#[test]
fn an_orchestrator_tell_is_recorded_on_the_task_of_the_worker() {
    let w = World::new();
    let event = w.orchestrator_says(&["tell", DEV, "Use the second table"]);
    assert_eq!(
        (event.kind.as_str(), event.actor.as_str()),
        ("note", "orchestrator")
    );
    assert_eq!(event.ends(), ("orchestrator", DEV));
    assert_eq!(event.text, "Use the second table");
    event.mail();
    w.assert_keyed_to(&event, &w.dev);
}

#[test]
fn a_tell_that_no_pane_received_is_not_recorded() {
    let w = World::new();
    let said = w.say(None, &["tell", "nobody", "hello"]);
    assert_ne!(said.code, Some(0));
    assert_eq!(w.events(), []);
}

#[test]
fn an_answer_pairs_with_its_question_even_after_the_worker_ended() {
    for ended in [false, true] {
        let w = World::new();
        let question = w.dev_says("QUESTION: A or B?");
        if ended {
            Mailbox::under(&w.path("state"), WORKSPACE).unregister(DEV);
            w.store()
                .conn()
                .execute(
                    "UPDATE workers SET status = ?2, task_id = NULL WHERE worker_id = ?1",
                    [&w.dev, WorkerStatus::Incomplete.as_str()],
                )
                .unwrap();
        }
        let answer = w.orchestrator_says(&["tell", DEV, "--answers", question.mail(), "Use A"]);
        assert_eq!(
            (answer.kind.as_str(), answer.text.as_str()),
            ("answered", "Use A")
        );
        assert_eq!(answer.actor, "orchestrator");
        assert_eq!(answer.mail_id, question.mail_id);
        w.assert_keyed_to(&answer, &w.dev);
    }
}

#[test]
fn a_report_worker_tell_is_recorded_on_the_task_of_its_controller() {
    let w = World::new();
    w.ok(
        Some((AUDITOR, &w.auditor)),
        &["tell", DEV, "NOTE: audit passed"],
    );
    let event = w.last_event();
    assert_eq!(event.ends(), (AUDITOR, DEV));
    w.assert_keyed_to(&event, &w.auditor);
}

#[test]
fn a_long_tell_warns_and_keeps_its_text_in_the_evidence_folder() {
    let w = World::new();
    let text = long_text();
    let stderr = w.ok(Some((DEV, &w.dev)), &["tell", "orchestrator", &text]);
    assert!(stderr.contains(WARNING), "{stderr}");

    let event = w.last_event();
    assert_eq!(event.text, text);
    let spool = PathBuf::from(event.ref_path.expect("a spool path"));
    assert_eq!(
        spool.parent().unwrap(),
        w.path("evidence").join(&w.task).join("messages")
    );
    let kept = std::fs::read_to_string(&spool).unwrap();
    assert!(kept.ends_with(&format!("[{DEV}] {text}")), "{kept}");
    let mail = Mail::under(&w.path("state"), WORKSPACE).pending().unwrap();
    assert!(mail[0].text.contains(spool.to_str().unwrap()));
    let recorded: (String, String, String) = w
        .store()
        .conn()
        .query_row(
            "SELECT kind, task_id, evidence_path FROM run_files",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        recorded,
        (
            "message_spool".into(),
            w.task.clone(),
            spool.to_string_lossy().into_owned()
        )
    );
    assert_eq!(files_under(&w.path("state/messages")), [] as [PathBuf; 0]);
}

#[test]
fn a_long_message_with_no_task_is_kept_under_the_run() {
    let w = World::new();
    w.store()
        .conn()
        .execute("UPDATE workers SET task_id = NULL", [])
        .unwrap();
    let event = {
        w.ok(Some((DEV, &w.dev)), &["tell", "orchestrator", &long_text()]);
        w.last_event()
    };
    let run: String = w
        .store()
        .conn()
        .query_row("SELECT run_id FROM runs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(event.task_id, None);
    assert_eq!(
        Path::new(&event.ref_path.unwrap()).parent().unwrap(),
        w.path("evidence").join(format!("run-{run}/messages"))
    );
}

#[test]
fn a_short_tell_has_no_length_warning() {
    let w = World::new();
    let stderr = w.ok(Some((DEV, &w.dev)), &["tell", "orchestrator", "NOTE: ok"]);
    assert!(!stderr.contains(WARNING), "{stderr}");
}

#[test]
fn a_long_done_summary_warns_before_it_does_anything_else() {
    let w = World::new();
    let said = w.say(None, &["done", &long_text()]);
    assert!(said.stderr.contains("horch done: "), "{}", said.stderr);
    assert!(said.stderr.contains(WARNING), "{}", said.stderr);
}

#[test]
fn the_state_sweep_leaves_the_evidence_spool() {
    let w = World::new();
    w.ok(Some((DEV, &w.dev)), &["tell", "orchestrator", &long_text()]);
    let spool = PathBuf::from(w.last_event().ref_path.unwrap());
    let expired = w.path("state/messages/w1/old.md");
    std::fs::create_dir_all(expired.parent().unwrap()).unwrap();
    std::fs::write(&expired, "x").unwrap();
    for file in [&spool, &expired] {
        std::fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(30 * 24 * 3600))
            .unwrap();
    }
    let herdr = std::fs::read_to_string(w.path("herdr")).unwrap().replace(
        "*) exit 1",
        "'workspace list') echo '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\",\"label\":\"x\"}]}}' ;;\n*) exit 1",
    );
    std::fs::write(w.path("herdr"), herdr).unwrap();
    w.say(None, &["doctor", "--clean"]);
    assert!(!expired.exists(), "the sweep ran");
    assert!(spool.exists());
}

#[test]
fn a_project_fact_is_recorded_for_the_worker_or_the_orchestrator() {
    let w = World::new();
    w.ok(Some((DEV, &w.dev)), &["note", "--fact", "BSD sed"]);
    w.ok(None, &["note", "--fact", "zsh globs"]);
    let events = w.events();
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[0].actor.as_str(), events[0].text.as_str()),
        ("worker", "Fact: BSD sed")
    );
    w.assert_keyed_to(&events[0], &w.dev);
    assert_eq!(
        (events[1].actor.as_str(), events[1].text.as_str()),
        ("orchestrator", "Fact: zsh globs")
    );
    assert_eq!(events[1].worker_id.as_ref(), Some(&w.orchestrator));
    assert!(events
        .iter()
        .all(|e| e.kind == "note" && e.mail_id.is_none()));
}

#[test]
fn message_text_stays_out_of_the_telemetry_folder() {
    let w = World::new();
    w.dev_says("NOTE: sentinel-7f3a");
    for file in files_under(&w.path("state/telemetry")) {
        let bytes = std::fs::read(&file).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains("sentinel-7f3a"),
            "{}",
            file.display()
        );
    }
}

#[test]
fn a_closed_run_records_no_message() {
    let w = World::new();
    w.store()
        .conn()
        .execute("UPDATE runs SET status = 'done'", [])
        .unwrap();
    w.ok(Some((DEV, &w.dev)), &["tell", "orchestrator", "NOTE: late"]);
    assert_eq!(w.events(), []);
}
