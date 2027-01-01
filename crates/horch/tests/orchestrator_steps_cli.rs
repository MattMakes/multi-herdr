#![cfg(unix)]

use std::path::PathBuf;
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";

const WORK: &str =
    "**Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** report\n**Check:** none";

const DECIDE: &str = "**Orchestrator:** decide";

const TOGETHER: &str = "**Kind:** report\n**Check:** none\n**Member:** 2 x `rust-developer` · skills `tdd`\n**Teamwork:** together · at least 1";

const PLAN: &str = "**Kind:** report\n**Orchestrator:** plan\n**Fan-out:** `tickets/parts/MAP.md`\n**Member:** 1 to 2 x `rust-developer`";

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new(middle: &str) -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj().join("tickets/parts")).unwrap();
        w.git(&["init", "-q", "-b", "main"]);
        w.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        w.write("tickets/a.md", &ticket(WORK, "Find 3 designs."));
        w.write(
            "tickets/b.md",
            &ticket(middle, "Pick a design. Write `design-{member}.md`."),
        );
        w.write("tickets/c.md", &ticket(WORK, "Write the guide."));
        w.write(
            "tickets/MAP.md",
            "# Map\n\n| # | Title | Blocked by |\n|---|---|---|\n| 01 | [Find](a.md) | |\n| 02 | [Pick](b.md) | 01 |\n| 03 | [Guide](c.md) | 02 |\n",
        );
        w.ledger(&["run", "new", "r1"]);
        w.ledger(&["add-map", "tickets/MAP.md"]);
        w.finish_next("T-1");
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.proj().join(name), text).unwrap();
    }

    fn has_a_claude(&self) {
        let bin = self.tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink("/usr/bin/true", bin.join("claude")).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let mut git = self.command("git", args);
        for name in ["AUTHOR", "COMMITTER"] {
            git.env(format!("GIT_{name}_NAME"), "n");
            git.env(format!("GIT_{name}_EMAIL"), "a@b");
        }
        assert!(git.status().unwrap().success(), "git {args:?}");
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        let root = self.tmp.path();
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", format!("{}:{PATH}", root.join("bin").display()))
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_WORKSPACE_ID", "w1")
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1");
        cmd
    }

    fn said(&self, worker: Option<&str>, args: &[&str]) -> (bool, String) {
        let line = [&["ledger"], args].concat();
        let mut horch = self.command(env!("CARGO_BIN_EXE_horch"), &line);
        let o = horch
            .envs(worker.map(|id| ("HORCH_WORKER_ID", id)))
            .output()
            .unwrap();
        let text = [o.stdout, o.stderr].concat();
        (o.status.success(), String::from_utf8(text).unwrap())
    }

    fn ledger_as(&self, worker: Option<&str>, args: &[&str]) -> String {
        let (ok, said) = self.said(worker, args);
        assert!(ok, "{args:?}: {said}");
        said
    }

    fn ledger(&self, args: &[&str]) -> String {
        self.ledger_as(None, args)
    }

    fn claim(&self) -> (String, String) {
        let args = ["worker", "new", "--persona", "rust-developer"];
        let worker = self.ledger(&args).trim().to_string();
        let claim = self.ledger_as(Some(&worker), &["claim"]);
        (worker, claim)
    }

    fn finish_next(&self, key: &str) {
        let (worker, claim) = self.claim();
        assert!(claim.contains(&format!("Claimed {key} ")), "{claim}");
        self.ledger_as(Some(&worker), &["finish"]);
        self.ledger_as(Some(&worker), &["done", "the report is written"]);
    }

    fn add(&self, name: &str) -> String {
        self.ledger(&["add", "--file", name, "--primary", "rust-developer"])
    }
}

fn ticket(fields: &str, body: &str) -> String {
    format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\n## Goal\n\n{body}\n")
}

fn assert_has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part}\n---\n{text}");
    }
}

#[test]
fn a_decision_of_the_orchestrator_goes_from_the_map_to_the_next_claim() {
    let w = World::new(DECIDE);
    let (_, status) = w.said(None, &["status"]);
    assert_has(&status, &["horch ledger orchestrator-step show T-2"]);
    let shown = w.ledger(&["orchestrator-step", "show", "T-2"]);
    assert_has(&shown, &["Pick a design.", "orchestrator-step done T-2"]);
    w.write("choice.md", "Take design B.\n");
    w.ledger(&["orchestrator-step", "done", "T-2", "--result", "choice.md"]);
    let (_, claim) = w.claim();
    assert_has(
        &claim,
        &["Claimed T-3", "The orchestrator decided in T-2 (Pick)"],
    );
}

#[test]
fn a_step_that_is_queued_for_a_teammate_still_goes_to_nobody_but_the_orchestrator() {
    for fields in [DECIDE, PLAN] {
        let w = World::new(WORK);
        w.finish_next("T-2");
        w.finish_next("T-3");
        w.write("tickets/step.md", &ticket(fields, "Pick a design."));
        assert_has(
            &w.add("tickets/step.md"),
            &["T-4 queued for rust-developer"],
        );
        let (_, claim) = w.claim();
        assert!(!claim.contains("Claimed"), "{fields}: {claim}");
        let (_, status) = w.said(None, &["status"]);
        assert_has(&status, &["horch ledger orchestrator-step show T-4"]);
    }
}

#[test]
fn a_field_that_does_not_parse_is_refused_by_each_command_that_queues_a_ticket() {
    let w = World::new(WORK);
    w.write("tickets/good.md", &ticket(DECIDE, "Pick a design."));
    w.add("tickets/good.md");
    let shared = |fields: &str| ticket(fields, "Write `d.md`.");
    let member = |line: &str| format!("**Kind:** report\n**Member:** {line}\n**Teamwork:** same");
    for (text, says) in [
        (shared("**Orchestrator:** Decide"), "decide or plan"),
        (
            shared(&format!("{WORK}\n\n{DECIDE}")),
            "no worker obeys 'Orchestrator' here",
        ),
        (shared(&member("13 x `rust-developer`")), "at most 12"),
        (
            shared("**Kind:** feature\n**Member:** 2 x `opus`"),
            "split needs Fan-out",
        ),
        (shared(&member("2 x `opus`")), "{member}"),
        (shared("**Kind:** sometimes"), "Kind 'sometimes'"),
        (format!("# 01: A\n\n{DECIDE}\n"), "horch-ticket: 1"),
        (
            shared("**Orchestrater:** decide"),
            "**Orchestrator:** decide",
        ),
        (shared("- **Member:** 2 x `opus`"), "**Member:** <number>"),
        (
            shared("**Kind:** docs · **Teamwork:** same"),
            "**Teamwork:** split",
        ),
    ] {
        w.write("tickets/good.md", &text);
        w.write("tickets/wrong.md", &text);
        w.write(
            "wrong.md",
            "| # | Title |\n|---|---|\n| 09 | [W](tickets/wrong.md) |\n",
        );
        let file = "tickets/wrong.md";
        for args in [
            &["add", "--file", file, "--primary", "rust-developer"][..],
            &["task", "W", "--file", file, "--persona", "rust-developer"],
            &["add-map", "wrong.md"],
            &["refresh", "T-4"],
        ] {
            let (ok, refused) = w.said(None, args);
            assert!(!ok, "{args:?}: {text}: {refused}");
            assert_has(&refused, &[says]);
        }
    }
}

#[test]
fn an_own_flag_that_the_members_of_a_team_share_is_refused_like_the_line_of_the_ticket() {
    let w = World::new(WORK);
    let fields = "**Kind:** report\n**Member:** 2 x `rust-developer`\n**Teamwork:** same";
    w.write(
        "tickets/team.md",
        &ticket(fields, "Write `docs/{member}.md`."),
    );
    let add = |own| {
        let file = "tickets/team.md";
        let args = [
            "add",
            "--file",
            file,
            "--primary",
            "rust-developer",
            "--own",
            own,
        ];
        w.said(None, &args)
    };
    let (ok, refused) = add("docs/one.md");
    assert!(!ok, "{refused}");
    assert_has(&refused, &["all of them own docs/one.md", "{member}"]);
    let (ok, queued) = add("docs/{member}.md");
    assert!(ok, "{queued}");
}

#[test]
fn a_worker_approves_no_model_with_a_ticket_that_it_queues_itself() {
    let w = World::new(WORK);
    w.has_a_claude();
    let (worker, _) = w.claim();
    let fields = WORK.replace(
        "\n**Kind",
        "\n**Runs on:** primary model `fable` · **Approved:** `fable`\n**Kind",
    );
    let fields = fields.replace("rust-developer", "opus");
    w.write("tickets/own.md", &ticket(&fields, "Do it."));
    w.write(
        "own.md",
        "| # | Title |\n|---|---|\n| 09 | [W](tickets/own.md) |\n",
    );
    let add = ["add", "--file", "tickets/own.md", "--primary", "opus"];
    for args in [&add[..], &["add-map", "own.md"]] {
        let (ok, refused) = w.said(Some(&worker), args);
        assert!(!ok, "{args:?}: {refused}");
        assert_has(&refused, &["approves the model fable", "the operator"]);
    }
    assert_has(&w.ledger(&add), &["T-4 queued for opus"]);
}

#[test]
fn a_team_that_works_together_gets_its_tickets_from_horch_and_knows_its_members() {
    let w = World::new(TOGETHER);
    let (first, claim) = w.claim();
    assert_has(&claim, &["Claimed T-4", "design-1.md", "LOAD FIRST", "tdd"]);
    w.ledger_as(Some(&first), &["note", "design 1 uses a queue"]);
    let (_, claim) = w.claim();
    assert_has(
        &claim,
        &[
            "Claimed T-5",
            "Team T-2: Pick. Teamwork: together, at least 1. 0 of 2 members done.",
            "T-4 running: Pick (1 of 2)",
            "design 1 uses a queue",
        ],
    );
    let shown = w.ledger(&["show", "T-2"]);
    assert_has(&shown, &["T-5 running: Pick (2 of 2)", "uses a queue"]);
    let json: serde_json::Value =
        serde_json::from_str(&w.ledger(&["show", "T-2", "--json"])).unwrap();
    assert_eq!(json["team"]["members"][1]["task"], "T-5");
}

#[test]
fn a_member_that_is_dropped_is_named_to_the_next_step() {
    let w = World::new(TOGETHER);
    w.finish_next("T-4");
    w.ledger(&["cancel", "T-5", "not needed"]);
    w.ledger(&["watch", "--once"]);
    let (_, claim) = w.claim();
    let missing = "The team T-2 has no result of T-5 (Pick (2 of 2)): cancelled: not needed.";
    assert_has(&claim, &["Claimed T-3", missing]);
}

#[test]
fn a_team_that_the_orchestrator_plans_takes_the_number_of_members_it_asks_for() {
    let w = World::new(PLAN);
    let shown = w.ledger(&["orchestrator-step", "show", "T-2"]);
    let command = ["add-map", "tickets/parts/MAP.md", "--into", "T-2"];
    assert_has(&shown, &[&format!("horch ledger {}", command.join(" "))]);
    let part = ticket(
        &WORK.replace("none", "`true`\n**Worktree:** none"),
        "Do 1 part.",
    );
    let mut map = String::from("# Map\n\n| # | Title | Blocked by |\n|---|---|---|\n");
    for name in ["x", "y", "z"] {
        w.write(&format!("tickets/parts/{name}.md"), &part);
        map.push_str(&format!("| {} | [{name}]({name}.md) | |\n", map.len()));
    }
    w.write("tickets/parts/MAP.md", &map);
    let (ok, refused) = w.said(None, &command);
    assert!(!ok, "{refused}");
    assert_has(
        &refused,
        &[
            "3 x rust-developer, and the team takes 1 to 2",
            "Nothing was queued",
        ],
    );
    let two: Vec<&str> = map.lines().filter(|l| !l.contains("[z]")).collect();
    w.write("tickets/parts/MAP.md", &(two.join("\n") + "\n"));
    w.ledger(&command);
    w.finish_next("T-4");
    w.finish_next("T-5");
    let (_, claim) = w.claim();
    assert_has(&claim, &["Claimed T-3"]);
}

#[test]
fn a_team_that_is_queued_alone_is_checked_like_one_of_a_map() {
    let w = World::new(DECIDE);
    w.has_a_claude();
    let line = "2 x `opus` · model `fable` · **Approved:** `fable`";
    let fields = TOGETHER.replace("2 x `rust-developer` · skills `tdd`", line);
    w.write("tickets/d.md", &ticket(&fields, "Write `d-{member}.md`."));
    let add = ["add", "--file", "tickets/d.md", "--primary", "opus"];
    let said = w.ledger(&add);
    let note = "no workflow of the operator shows it: T-4 (fable)";
    assert_has(&said, &["T-4 queued", note]);
    let bad = fields.replace("`opus`", "`no-such-one`");
    w.write("tickets/d.md", &ticket(&bad, "Write `d-{member}.md`."));
    let refresh = ["refresh", "T-4"];
    for args in [&add[..], &refresh] {
        let (ok, refused) = w.said(None, args);
        assert!(!ok, "{args:?}: {refused}");
        assert_has(&refused, &["Member names 'no-such-one'"]);
    }
}
