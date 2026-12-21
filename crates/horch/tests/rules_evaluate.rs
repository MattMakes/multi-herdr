use std::path::PathBuf;
use std::process::Command;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const ID: &str = "rust-one-job";

const RULE: &str = "---\nhorch-rule: 1\nid: rust-one-job\nlanguage: rust\npaths: [\"**/*.rs\"]\nkind: do\ndetects: [\"S:two-jobs\"]\n---\n# Give each function 1 job.\n";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "state", "data", "in", "proj/src"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let world = World { _tmp: tmp, root };
        world.write("src/a.rs", 20);
        world.git(&["init", "-q", "-b", "main"]);
        world.git(&["add", "."]);
        world.git(&["commit", "-q", "-m", "init"]);
        world
    }

    fn proj(&self) -> PathBuf {
        self.root.join("proj")
    }

    fn store(&self) -> PathBuf {
        self.root.join("home/.config/horch/rules")
    }

    fn write(&self, path: &str, lines: usize) {
        let text: String = (1..=lines).map(|n| format!("// line {n}\n")).collect();
        std::fs::write(self.proj().join(path), text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn run(&self, args: &[&str]) -> Out {
        let out = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.root.join("ledger.sqlite3"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NOW", "2026-12-20T10:00:00Z")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        Out {
            code: out.status.code().unwrap(),
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert_eq!(out.code, 0, "{args:?}: {}{}", out.stdout, out.stderr);
        out.stdout
    }

    fn input(&self, name: &str, text: &str) -> String {
        let path = self.root.join("in").join(name);
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    fn run_with_change(&self, slug: &str, lines: usize) {
        self.ok(&["ledger", "run", "new", slug]);
        let branch = format!("fleet/{slug}");
        self.git(&["checkout", "-q", &branch]);
        self.write("src/a.rs", lines);
        self.git(&["commit", "-q", "-am", "change"]);
        self.git(&["checkout", "-q", "main"]);
    }

    fn add_rule(&self, text: &str) {
        let file = self.input("rule.md", text);
        self.ok(&["rules", "add", &file]);
    }

    fn inject(&self, slug: &str) {
        let line = serde_json::json!({"v":1,"at":"2026-12-20T09:00:00Z","project":self.proj().display().to_string(),"run":slug,"task":"T-1","worker":"rust-developer","channel":"prompt","rules":[ID],"dropped":[]});
        let dir = self.root.join("state/langrules");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("injected.jsonl");
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        std::fs::write(path, format!("{old}{line}\n")).unwrap();
    }

    fn candidates(&self, lines: Option<(u32, u32)>) -> String {
        let list = match lines {
            Some((start, end)) => format!(
                r#"[{{"id": "S-1", "type": "two-jobs", "path": "src/a.rs", "start_line": {start}, "end_line": {end}, "evidence": {{}}}}]"#
            ),
            None => "[]".into(),
        };
        self.input(
            "s.json",
            &format!(r#"{{"lane": "S", "candidates": {list}}}"#),
        )
    }

    fn evaluate(&self, slug: &str, candidates: &str, extra: &[&str]) -> Out {
        let args = [
            "rules",
            "evaluate",
            "--run",
            slug,
            "--candidates",
            candidates,
        ];
        self.run(&[&args[..], extra].concat())
    }

    fn evidence(&self) -> Vec<serde_json::Value> {
        let path = self.store().join("evidence").join(format!("{ID}.jsonl"));
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn clean_lines(&self, runs: usize) {
        let path = self.store().join("evidence").join(format!("{ID}.jsonl"));
        let mut text = std::fs::read_to_string(&path).unwrap();
        for n in 1..=runs {
            text.push_str(&format!("{{\"v\":1,\"at\":\"2026-12-1{n}T00:00:00Z\",\"event\":\"clean\",\"run\":\"old-{n}\",\"injected\":true,\"matched_files\":1,\"by\":\"script\"}}\n"));
        }
        std::fs::write(path, text).unwrap();
    }

    fn rule_text(&self) -> String {
        std::fs::read_to_string(self.store().join(format!("{ID}.md"))).unwrap()
    }

    fn evaluation(&self, slug: &str) -> serde_json::Value {
        let path = self
            .root
            .join("state/langrules/evaluations")
            .join(format!("{slug}.json"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }
}

fn assert_refused(out: &Out, message: &str) {
    assert_eq!(out.code, 1, "{}{}", out.stdout, out.stderr);
    assert!(out.stderr.contains(message), "{}", out.stderr);
}

#[test]
fn evaluate_check_passes_with_no_rule_and_fails_before_an_evaluation() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.ok(&["rules", "evaluate", "--run", "r1", "--check"]);
    world.add_rule(RULE);
    let before = world.run(&["rules", "evaluate", "--run", "r1", "--check"]);
    assert_refused(
        &before,
        "the rules of run r1 are not evaluated; run horch rules evaluate --run r1 --apply",
    );
    let candidates = world.candidates(None);
    world.evaluate("r1", &candidates, &[]);
    let dry = world.run(&["rules", "evaluate", "--run", "r1", "--check"]);
    assert_eq!(dry.code, 1, "a dry run does not pass the check");
    world.evaluate("r1", &candidates, &["--apply"]);
    world.ok(&["rules", "evaluate", "--run", "r1", "--check"]);
}

#[test]
fn evaluate_apply_writes_one_evidence_line_per_matching_rule_and_is_idempotent() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.add_rule(RULE);
    world.inject("r1");
    let candidates = world.candidates(Some((21, 23)));
    let out = world.evaluate("r1", &candidates, &["--apply"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        format!("{ID} active -> keep [needed] found in this run\n")
    );
    let evidence = world.evidence();
    assert_eq!(evidence.len(), 2, "{evidence:?}");
    let found = &evidence[1];
    assert_eq!(found["event"], "found");
    assert_eq!(found["run"], "r1");
    assert_eq!(found["injected"], true);
    assert_eq!(found["by"], "script");
    assert_eq!(found["files"], serde_json::json!(["src/a.rs"]));
    assert_eq!(found["candidates"], serde_json::json!(["S-1"]));
    let evaluation = world.evaluation("r1");
    assert_eq!(evaluation["applied"], true);
    assert_eq!(
        evaluation["verdicts"][0],
        serde_json::json!({"id": ID, "level": "user", "state": "active", "result": "found",
            "action": "keep", "test": "needed", "auto": true, "needs_judgement": false,
            "reason": "found in this run", "status": "kept"})
    );
    let again = world.evaluate("r1", &candidates, &["--apply"]);
    assert_eq!(again.stdout, "already evaluated\n");
    assert_eq!(world.evidence().len(), 2);
}

#[test]
fn a_rule_that_matches_no_changed_file_gets_no_line() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.add_rule(
        &RULE
            .replace("**/*.rs", "**/*.py")
            .replace("language: rust", "language: python"),
    );
    let candidates = world.candidates(None);
    let out = world.evaluate("r1", &candidates, &["--apply"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(out.stdout, "");
    assert_eq!(world.evidence().len(), 1);
    assert_eq!(world.evaluation("r1")["verdicts"], serde_json::json!([]));
}

#[test]
fn five_clean_runs_archive_an_injected_rule_and_a_later_hit_restores_it() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.add_rule(RULE);
    world.clean_lines(4);
    world.inject("r1");
    let out = world.evaluate("r1", &world.candidates(None), &["--apply"]);
    assert_eq!(
        out.stdout,
        format!("{ID} active -> archive [clean-streak] 5 clean runs in a row while injected (needs 5)\n")
    );
    assert!(world.rule_text().contains("state: archived\n"));
    let archived = world.evidence().pop().unwrap();
    assert_eq!(
        (
            &archived["event"],
            &archived["to"],
            &archived["by"],
            &archived["reason"]
        ),
        (
            &serde_json::json!("state"),
            &serde_json::json!("archived"),
            &serde_json::json!("horch"),
            &serde_json::json!("clean-streak")
        )
    );
    world.run_with_change("r2", 30);
    let out = world.evaluate("r2", &world.candidates(Some((26, 28))), &["--apply"]);
    assert_eq!(
        out.stdout,
        format!("{ID} archived -> restore [needed-again] found again while archived\n")
    );
    assert!(world.rule_text().contains("state: active\n"));
    let events = world.evidence();
    let found = &events[events.len() - 2];
    assert_eq!(
        (&found["event"], &found["injected"]),
        (&serde_json::json!("found"), &serde_json::json!(false))
    );
    assert_eq!(events.last().unwrap()["to"], "active");
}

#[test]
fn evaluate_apply_refuses_when_a_judgement_is_absent() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.add_rule(&RULE.replace("detects: [\"S:two-jobs\"]\n", ""));
    let candidates = world.candidates(None);
    let dry = world.evaluate("r1", &candidates, &[]);
    assert_eq!(
        dry.stdout,
        format!("{ID} active -> keep [keep] 0 of 5 clean runs (needs judgement)\n")
    );
    let refused = world.evaluate("r1", &candidates, &["--apply"]);
    assert_refused(&refused, &format!("give --judgements for: {ID}"));
    assert_eq!(world.evidence().len(), 1);
    assert_eq!(world.evaluation("r1")["applied"], false);
    let judgements = world.input(
        "j.json",
        r#"{"rust-one-job": {"result": "clean", "verdict": null, "note": "read the diff"}}"#,
    );
    let out = world.evaluate("r1", &candidates, &["--apply", "--judgements", &judgements]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    let clean = world.evidence().pop().unwrap();
    assert_eq!(
        (&clean["event"], &clean["by"]),
        (&serde_json::json!("clean"), &serde_json::json!("judgement"))
    );
}

#[test]
fn auto_apply_false_makes_an_archive_wait() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.add_rule(RULE);
    std::fs::write(world.store().join("config.yaml"), "auto_apply: false\n").unwrap();
    world.clean_lines(4);
    world.inject("r1");
    let out = world.evaluate("r1", &world.candidates(None), &["--apply"]);
    assert_eq!(
        out.stdout,
        format!("{ID} active -> archive [clean-streak] 5 clean runs in a row while injected (needs 5) (needs approval)\n")
    );
    assert!(world.rule_text().contains("state: active\n"));
    assert_eq!(world.evaluation("r1")["verdicts"][0]["status"], "waits");
    let pending = world.ok(&["rules", "pending", "--run", "r1"]);
    assert_eq!(
        pending,
        format!("Applied by script: none\nWaits for your approval:\n  {ID} archive [clean-streak] 5 clean runs in a row while injected (needs 5); apply: horch rules archive {ID}\nKept: 0\nno proposals\n")
    );
}

#[test]
fn a_missing_run_branch_asks_for_base_and_head() {
    let world = World::new();
    world.run_with_change("r1", 25);
    world.add_rule(RULE);
    world.git(&["branch", "-q", "-D", "fleet/r1"]);
    let out = world.evaluate("r1", &world.candidates(None), &[]);
    assert_refused(
        &out,
        "the branch 'fleet/r1' is gone; give --base and --head",
    );
    let given = world.evaluate(
        "r1",
        &world.candidates(None),
        &["--base", "main", "--head", "main"],
    );
    assert_eq!(given.code, 0, "{}", given.stderr);
}
