use std::path::PathBuf;
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const FIELDS: &str = "**Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

const PLAIN_MAP: &str =
    "# Map\n\n| # | Title | Blocked by |\n|---|---|---|\n| 01 | [A](a.md) | |\n";

const GATED_MAP: &str = "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n| 01 | [A](a.md) | | operator: Which findings do we fix? |\n";

const ANSWER_HEADING: &str = "The operator answered the gate of this task";

const INTO: &[&str] = &["add-map", "tickets/parts/MAP.md", "--into", "T-1"];

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new(map: &str, fields: &str) -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj().join("tickets/parts")).unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["commit", "-q", "--allow-empty", "-m", "init"],
        ] {
            let status = w
                .command("git", args)
                .env("GIT_AUTHOR_NAME", "n")
                .env("GIT_AUTHOR_EMAIL", "a@b")
                .env("GIT_COMMITTER_NAME", "n")
                .env("GIT_COMMITTER_EMAIL", "a@b")
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?}");
        }
        w.write("a.md", &ticket(fields));
        w.write("MAP.md", map);
        w.ledger(&["run", "new", "r1"]);
        w.ledger(&["add-map", "tickets/MAP.md"]);
        w
    }

    fn with_fan_out() -> World {
        let fan_out = format!(
            "{FIELDS}\n**Phase:** `wf-new-feature/04`\n**Fan-out:** `tickets/parts/MAP.md`\n**Team:** `rust-developer`"
        );
        let w = World::new(GATED_MAP, &fan_out);
        w.write("parts/a.md", &ticket(FIELDS));
        w.write("parts/MAP.md", PLAIN_MAP);
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.proj().join("tickets").join(name), text).unwrap();
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        let root = self.tmp.path();
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1");
        cmd
    }

    fn try_ledger(&self, env: Option<(&str, &str)>, args: &[&str]) -> (bool, String) {
        let line = [&["ledger"], args].concat();
        let mut horch = self.command(env!("CARGO_BIN_EXE_horch"), &line);
        let o = horch.envs(env).output().unwrap();
        let out = String::from_utf8(o.stdout).unwrap();
        let err = String::from_utf8(o.stderr).unwrap();
        (o.status.success(), format!("{out}{err}"))
    }

    fn ledger_with(&self, env: Option<(&str, &str)>, args: &[&str]) -> String {
        let (ok, said) = self.try_ledger(env, args);
        assert!(ok, "{args:?}: {said}");
        said
    }

    fn ledger(&self, args: &[&str]) -> String {
        self.ledger_with(None, args)
    }

    fn let_the_gate_time_end(&self) {
        let later = ("HORCH_NOW", "2099-01-01T00:00:00Z");
        self.ledger_with(Some(later), &["watch", "--once"]);
    }

    fn claim(&self) -> String {
        let worker = self.ledger(&["worker", "new", "--persona", "rust-developer"]);
        self.ledger_with(Some(("HORCH_WORKER_ID", worker.trim())), &["claim"])
    }
}

fn ticket(fields: &str) -> String {
    format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\n## Goal\n\nDo A.\n")
}

fn map_with_default(answer: &str) -> String {
    GATED_MAP.replace(
        "operator:",
        &format!("operator (default {answer} after 30s):"),
    )
}

fn assert_answered(claim: &str, answer: &str) {
    let told = format!(
        "{ANSWER_HEADING}.\n  Question: Which findings do we fix?\n  Answer: {answer}\nThe answer limits your work"
    );
    assert!(claim.contains(&told), "{claim}");
}

#[test]
fn a_claim_behind_a_gate_shows_the_question_and_the_answer_word_for_word() {
    let w = World::new(GATED_MAP, FIELDS);
    w.ledger(&["requeue", "T-1", "only F1 and F3"]);
    assert_answered(&w.claim(), "only F1 and F3");
}

#[test]
fn a_later_requeue_for_another_reason_does_not_replace_the_answer() {
    let w = World::new(GATED_MAP, FIELDS);
    w.ledger(&["requeue", "T-1", "only F1 and F3"]);
    w.ledger(&["cancel", "T-1", "the API is down"]);
    w.ledger(&["requeue", "T-1", "the API is up"]);
    let claim = w.claim();
    assert_answered(&claim, "only F1 and F3");
    assert!(!claim.contains("the API is up"), "{claim}");
}

#[test]
fn a_claim_of_a_task_with_no_gate_names_no_answer_after_a_requeue() {
    let w = World::new(PLAIN_MAP, FIELDS);
    w.ledger(&["hold", "T-1", "the API is down"]);
    w.ledger(&["requeue", "T-1", "the API is up"]);
    let claim = w.claim();
    assert!(claim.contains("Claimed T-1"), "{claim}");
    assert!(!claim.contains(ANSWER_HEADING), "{claim}");
    assert!(!claim.contains("the API is up"), "{claim}");
}

#[test]
fn a_gate_that_opened_by_its_default_never_looks_like_an_answer_of_the_operator() {
    let w = World::new(&map_with_default("yes"), FIELDS);
    w.let_the_gate_time_end();
    let claim = w.claim();
    let told = "The operator did not answer.\n  Question: Which findings do we fix?\n  Result: no answer in 30 s, default yes\n";
    assert!(claim.contains(told), "{claim}");
    assert!(!claim.contains(ANSWER_HEADING), "{claim}");
}

#[test]
fn an_answer_that_replaces_a_default_no_is_shown_with_its_question() {
    let w = World::new(&map_with_default("no"), FIELDS);
    w.let_the_gate_time_end();
    w.ledger(&["requeue", "T-1", "only F1 and F3"]);
    assert_answered(&w.claim(), "only F1 and F3");
}

#[test]
fn a_ticket_of_a_fan_out_shows_the_answer_to_the_gate_of_its_placeholder() {
    let w = World::with_fan_out();
    w.ledger(&[INTO, &["--answer", "only F1 and F3"]].concat());
    let claim = w.claim();
    assert!(claim.contains("Claimed T-2"), "{claim}");
    assert_answered(&claim, "only F1 and F3");
}

#[test]
fn a_fan_out_behind_a_gate_is_refused_without_the_answer_and_names_the_command() {
    let w = World::with_fan_out();
    let (ok, said) = w.try_ledger(None, INTO);
    assert!(!ok, "{said}");
    let command = format!("horch ledger {} --answer \"", INTO.join(" "));
    assert!(said.contains(&command), "{said}");
    assert!(said.contains("Which findings do we fix?"), "{said}");
    let events = w.ledger(&["events"]);
    assert!(!events.contains("T-2"), "{events}");
}
