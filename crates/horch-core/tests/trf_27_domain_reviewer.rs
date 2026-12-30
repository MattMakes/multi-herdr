use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::finish::{self, CodexSandbox, Tools};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, ReviewMode, StepName};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;

const RUN_BRANCH: &str = "fleet/r1";

const REVIEWER_NAMES: &[&str] = &[
    "bug-hunter",
    "vulnerability-scanner",
    "structure-inspector",
    "efficiency-auditor",
    "clarity-checker",
    "coverage-analyst",
    "contract-guardian",
    "waste-detector",
    "reliability-auditor",
    "dependency-examiner",
    "power-of-ten-reviewer",
    "interface-auditor",
];

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn commit(dir: &Path, file: &str, body: &str) {
    std::fs::write(dir.join(file), body).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "--quiet", "-m", file]);
}

struct World {
    _tmp: tempfile::TempDir,
    store: Store,
    tools: Tools,
    worker: String,
}

impl World {
    fn new(files: &[&str]) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = top.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "--quiet", "-b", "main"]);
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&root, &["config", k, v]);
        }
        commit(&root, "README.md", "base\n");
        git(&root, &["branch", RUN_BRANCH]);
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some(RUN_BRANCH.into()),
                        finish_steps: vec![StepName::CodeSweep],
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let sweep = top.join("code-sweep");
        std::fs::create_dir_all(sweep.join("reviewers")).unwrap();
        for r in REVIEWER_NAMES {
            std::fs::write(sweep.join("reviewers").join(format!("{r}.md")), "x\n").unwrap();
        }
        let tools = Tools {
            git: Git::new("git"),
            gh: top.join("gh"),
            node: "/bin/sh".into(),
            complexity_cli: None,
            gdcomplexity_cli: None,
            code_sweep_dir: Some(sweep),
            evidence_root: top.join("evidence"),
            shell: "/bin/sh".into(),
            reviewers_down: Vec::new(),
            codex: CodexSandbox::default(),
            broker: None,
            hooks: None,
        };
        let mut t = NewTask::work("feature", "t.md", "opus");
        t.review_mode = Some(ReviewMode::Full);
        let r = run.clone();
        let worker = store
            .immediate(|tx| {
                tasks::add(tx, &r, &t, Actor::Orchestrator)?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: r.run_id.clone(),
                        persona: "opus".into(),
                        role: Some("opus-1".into()),
                        ..Default::default()
                    },
                )?;
                workers::supervisor_started(tx, &id, 4242, Some(1))?;
                workers::agent_started(tx, &id, 4243, Some(2))?;
                tasks::claim(tx, &id)?;
                Ok(id)
            })
            .unwrap();
        let wt = finish::worktree_new_in(&mut store, &tools.git, &worker, "feat", None).unwrap();
        let wt = PathBuf::from(&wt.path);
        for file in files {
            commit(
                &wt,
                file,
                "pub struct A;\nlet password = 1;\nfor x in y {}\npub fn f() {}\n",
            );
        }
        World {
            _tmp: tmp,
            store,
            tools,
            worker,
        }
    }

    fn round_1(&mut self) -> Vec<(String, String)> {
        finish::finish(&mut self.store, &self.tools, &self.worker).unwrap();
        let mut stmt = self
            .store
            .conn()
            .prepare(
                "SELECT primary_persona, fallback_persona FROM tasks
                 WHERE kind = 'review' ORDER BY seq",
            )
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }
}

fn pair(persona: &str, fallback: &str) -> (String, String) {
    (persona.into(), fallback.into())
}

fn generic() -> (String, String) {
    pair("codex-reviewer", "architect-reviewer")
}

#[test]
fn a_queued_round_1_review_names_the_domain_reviewer_in_its_first_slot_only() {
    for (file, domain) in [
        ("lib.rs", "rust-reviewer"),
        ("player.gd", "godot-code-reviewer"),
        ("Main.swift", "swift-reviewer"),
    ] {
        let queued = World::new(&[file]).round_1();
        assert_eq!(queued.len(), 3, "{file}: {queued:?}");
        assert_eq!(queued[0], pair(domain, "codex-reviewer"), "{file}");
        assert!(queued[1..].iter().all(|q| *q == generic()), "{queued:?}");
    }
}

#[test]
fn a_domain_reviewer_that_is_down_leaves_every_slot_generic() {
    let mut w = World::new(&["lib.rs"]);
    w.tools.reviewers_down = vec![("rust-reviewer".into(), "claude is not installed".into())];
    let queued = w.round_1();
    assert_eq!(queued.len(), 3, "{queued:?}");
    assert!(queued.iter().all(|q| *q == generic()), "{queued:?}");
}
