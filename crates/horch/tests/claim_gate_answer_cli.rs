use std::path::{Path, PathBuf};
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const FIELDS: &str = "**Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

const PLAIN_MAP: &str =
    "# Map\n\n| # | Title | Blocked by |\n|---|---|---|\n| 01 | [A](a.md) | |\n";

const GATED_MAP: &str = "# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n| 01 | [A](a.md) | | operator: Which findings do we fix? |\n";

const ANSWER_HEADING: &str = "The operator answered the gate of this task";

const LAST_ROUND: &str = "\n**Loop:** fix `04` · max 1";

const REVIEW_LOOP: &str = "\n**Loop:** fix `04` · max 3";

const CHANGES: &str = "# Review\n\n- [ ] fix this\n\nVerdict: changes\n";

const NO_WAITING: &str = r#"Between 2 gates, do not wait for the operator. This wins over each line of the ticket that tells you to ask, to send a QUESTION or to wait.
1. When a choice is open, take the option that keeps what the operator has now: each function, result, approved text, limit and security control. Add no dependency and no outside service that nobody approved. Then do the rest of the work.
2. Write the choice, the option that you took and your recommendation as a fact under "Open points" in your output file, before its last line. With no output file, write it in your done summary. Never write that someone must ask.
3. In a review, write a finding that no fix can close as an open line with what closes it, and give the negative verdict. Never accept it, and ask nobody to accept it.
4. Send a QUESTION and wait only in these cases:
   - only the operator has a fact that the work needs
   - an answer in this ticket is wrong and switches a phase
   - the ticket orders an approval by the operator
   - the step deletes data, costs money, publishes or installs something, or needs a login or a decision about a licence
   - you found a security hole, and a landing would publish it
   - no option keeps what the operator has
5. Send a question that the orchestrator can answer, for example 2 files that do not agree, to the orchestrator.
"#;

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
            w.git(args);
        }
        w.write("a.md", &ticket(fields));
        w.write("MAP.md", map);
        w.ledger(&["run", "new", "r1", "--steps", "check,land"]);
        w.ledger(&["add-map", "tickets/MAP.md"]);
        w
    }

    fn with_fan_out(map: &str) -> World {
        let fan_out = format!(
            "{FIELDS}\n**Phase:** `wf-new-feature/04`\n**Fan-out:** `tickets/parts/MAP.md`\n**Team:** `rust-developer`"
        );
        let w = World::new(map, &fan_out);
        w.write("parts/a.md", &ticket(FIELDS));
        w.write("parts/MAP.md", PLAIN_MAP);
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn git(&self, args: &[&str]) {
        let status = self
            .command("git", args)
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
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
        self.claim_as_new_worker().1
    }

    fn claim_as_new_worker(&self) -> (String, String) {
        let worker = self.ledger(&["worker", "new", "--persona", "rust-developer"]);
        let worker = worker.trim().to_string();
        let claim = self.ledger_with(Some(("HORCH_WORKER_ID", &worker)), &["claim"]);
        (worker, claim)
    }

    fn claim_and_end(&self) -> String {
        let (worker, claim) = self.claim_as_new_worker();
        for end in [&["finish", "--wait"][..], &["done", "did it"]] {
            self.ledger_with(Some(("HORCH_WORKER_ID", &worker)), end);
        }
        claim
    }

    fn land_the_fix(&self) -> String {
        let (worker, claim) = self.claim_as_new_worker();
        let as_worker = |args: &[&str]| self.ledger_with(Some(("HORCH_WORKER_ID", &worker)), args);
        let made = as_worker(&["worktree", "new", "fix"]);
        let path = made.lines().find_map(|line| line.strip_prefix("path: "));
        std::fs::write(Path::new(path.unwrap()).join("fixed.txt"), "fixed\n").unwrap();
        self.git(&["-C", path.unwrap(), "add", "fixed.txt"]);
        self.git(&["-C", path.unwrap(), "commit", "-q", "-m", "fix"]);
        as_worker(&["finish", "--wait"]);
        as_worker(&["done", "fixed"]);
        claim
    }

    fn with_a_review_that_asks_for_changes(review_loop: &str) -> World {
        let w = World::new(PLAIN_MAP, &phase_fields("04", ""));
        w.write("b.md", &ticket(&phase_fields("09", review_loop)));
        w.write("REVIEW.md", &PLAIN_MAP.replace("(a.md)", "(b.md)"));
        w.ledger(&["add-map", "tickets/REVIEW.md"]);
        std::fs::create_dir_all(w.proj().join("docs")).unwrap();
        std::fs::write(w.proj().join("docs/review.md"), CHANGES).unwrap();
        w
    }
}

fn phase_fields(phase: &str, more: &str) -> String {
    format!(
        "**Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** report\n**Check:** `true`\n**Own:** `docs/review.md`\n**Worktree:** none\n**Phase:** `wf-new-feature/{phase}`{more}"
    )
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
    assert_question_answered(claim, "Which findings do we fix?", answer);
}

fn assert_question_answered(claim: &str, question: &str, answer: &str) {
    let told = format!(
        "{ANSWER_HEADING}.\n  Question: {question}\n  Answer: {answer}\nThe answer limits your work"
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
    let w = World::with_fan_out(GATED_MAP);
    w.ledger(&[INTO, &["--answer", "only F1 and F3"]].concat());
    let claim = w.claim();
    assert!(claim.contains("Claimed T-2"), "{claim}");
    assert_answered(&claim, "only F1 and F3");
}

#[test]
fn a_fan_out_behind_a_gate_is_refused_without_the_answer_and_names_the_command() {
    let w = World::with_fan_out(GATED_MAP);
    let (ok, said) = w.try_ledger(None, INTO);
    assert!(!ok, "{said}");
    let command = format!("horch ledger {} --answer '", INTO.join(" "));
    assert!(said.contains(&command), "{said}");
    assert!(said.contains("Which findings do we fix?"), "{said}");
    let events = w.ledger(&["events"]);
    assert!(!events.contains("T-2"), "{events}");
}

fn assert_no_waiting_in_phase(claim: &str, phase: &str) {
    let told = format!("Phase: wf-new-feature/{phase}.\n{NO_WAITING}");
    assert!(claim.contains(&told), "{claim}");
}

#[test]
fn a_phase_its_review_and_the_fix_ticket_say_what_to_do_with_an_open_choice() {
    let w = World::with_a_review_that_asks_for_changes(REVIEW_LOOP);
    assert_no_waiting_in_phase(&w.claim_and_end(), "04");
    assert_no_waiting_in_phase(&w.claim_and_end(), "09");
    let fix = w.claim();
    assert!(fix.contains("Fix phase wf-new-feature/04"), "{fix}");
    assert_no_waiting_in_phase(&fix, "04");
}

#[test]
fn a_ticket_of_a_fan_out_says_what_to_do_with_an_open_choice() {
    let w = World::with_fan_out(GATED_MAP);
    w.ledger(&[INTO, &["--answer", "all"]].concat());
    let claim = w.claim();
    assert!(claim.contains("Claimed T-2"), "{claim}");
    assert_no_waiting_in_phase(&claim, "04");
}

#[test]
fn a_task_with_no_phase_can_wait_for_the_operator() {
    let claim = World::new(PLAIN_MAP, FIELDS).claim();
    assert!(claim.contains("Claimed T-1"), "{claim}");
    assert!(!claim.contains("Between 2 gates"), "{claim}");
}

#[test]
fn the_next_review_shows_the_answer_to_the_gate_after_the_last_round() {
    let w = World::with_a_review_that_asks_for_changes(LAST_ROUND);
    w.claim_and_end();
    let first_review = w.claim_and_end();
    assert!(!first_review.contains(ANSWER_HEADING), "{first_review}");
    let answer = "yes, 80% is the new floor";
    w.ledger(&["requeue", "T-3", answer]);
    let question = "Phase 09 still asks for changes after 1 round. Continue?";
    assert_question_answered(&w.land_the_fix(), question, answer);
    let next_review = w.claim();
    assert!(next_review.contains("Claimed T-4"), "{next_review}");
    assert_question_answered(&next_review, question, answer);
}

#[test]
fn a_worker_cannot_claim_a_fan_out_ticket_that_has_no_gate() {
    let w = World::with_fan_out(PLAIN_MAP);
    let claim = w.claim();
    assert!(!claim.contains("Claimed T-1"), "{claim}");
    let plan = w.ledger(&["plan-workers"]);
    assert!(!plan.contains("rust-developer"), "{plan}");
    let (_, status) = w.try_ledger(None, &["status"]);
    let command = format!("horch ledger {}", INTO.join(" "));
    assert!(status.contains(&command), "{status}");

    w.ledger(INTO);
    let claim = w.claim();
    assert!(claim.contains("Claimed T-2"), "{claim}");
}
