#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::harness::HarnessKind;
use horch_core::hooks::spec::{LaunchLevels, RunLimit, Session, Spec, TaskFile, TaskLevels};
use horch_core::hooks::{run_event, HookInput, Host, Verdict};
use horch_core::roster::hooks::{HookEvent, HookMap};
use horch_core::telemetry::hook_runs::{read_all, HookOutcome};
use serde_json::json;

use crate::warm::write_warmed;

const RUN_BRANCH: &str = "fleet/run";
const GOOD: &str = "fn good() {}\n";
const BAD: &str = "fn  bad( ){}\n";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    host: Host,
    base: String,
    member_files: Option<Vec<String>>,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "-b", "main"]);
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    let host = Host {
        data_root: root.join("data"),
        state_root: root.join("state"),
        config_root: root.join("config"),
        ledger: root.join("ledger.sqlite3"),
        workdir: repo,
        codex: root.join("codex"),
        git: "git".into(),
        rustfmt: "rustfmt".into(),
    };
    World {
        _tmp: tmp,
        root,
        host,
        base: String::new(),
        member_files: None,
    }
}

impl World {
    fn with_base(files: &[(&str, &str)]) -> World {
        let mut world = world();
        world.commit(files, "base");
        world.base = world.head();
        world.git(&["branch", RUN_BRANCH]);
        world.git(&["switch", "--quiet", "-c", "task"]);
        world
    }

    fn with_landed_work() -> World {
        let world = World::with_base(&[("changed.txt", "old\n"), ("gone.txt", "x\n")]);
        world.land(&[("changed.txt", "new\n"), ("landed.txt", "landed\n")]);
        world
    }

    fn repo(&self) -> &Path {
        &self.host.workdir
    }

    fn git(&self, args: &[&str]) -> String {
        git(self.repo(), args)
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.repo().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn commit(&self, files: &[(&str, &str)], message: &str) {
        for (name, text) in files {
            self.write(name, text);
        }
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "-m", message]);
    }

    fn land(&self, files: &[(&str, &str)]) {
        self.git(&["switch", "--quiet", RUN_BRANCH]);
        self.commit(files, "landed by another task");
        self.git(&["switch", "--quiet", "task"]);
    }

    fn session(&self, hook: &str, harness: HarnessKind) -> Session {
        let teammate: HookMap =
            serde_json::from_value(json!({"pre_finish": [{"use": hook}]})).unwrap();
        Session {
            spec: Spec {
                version: 1,
                harness,
                persona: "opus".into(),
                role: "opus-1".into(),
                record_id: "rec-1".into(),
                worker_id: Some("w-1".into()),
                ledger: self.host.ledger.clone(),
                workdir: self.root.clone(),
                run_limit: RunLimit::Unlimited,
                levels: LaunchLevels {
                    base: HookMap::default(),
                    teammate,
                },
            },
            task: Some(TaskFile {
                version: 1,
                task: "T-1".into(),
                worker_id: "w-1".into(),
                run: "the-run".into(),
                worktree: Some(self.repo().to_path_buf()),
                run_branch: Some(RUN_BRANCH.into()),
                base_commit: Some(self.base.clone()).filter(|base| !base.is_empty()),
                levels: TaskLevels::default(),
            }),
        }
    }

    fn judge(&self, session: &Session) -> Verdict {
        let input = HookInput {
            member_files: self.member_files.clone(),
            ..HookInput::default()
        };
        run_event(&self.host, HookEvent::PreFinish, session, &input)
    }

    fn keep_landed_work(&self) -> Verdict {
        self.judge(&self.session("keep-landed-work", HarnessKind::Claude))
    }

    fn rust_format(&self) -> Verdict {
        self.judge(&self.session("rust-format", HarnessKind::Claude))
    }

    fn outcome(&self) -> HookOutcome {
        read_all(&self.host.state_root)
            .unwrap()
            .last()
            .unwrap()
            .outcome
    }

    fn passes(&self, verdict: &Verdict) {
        assert_eq!(verdict, &Verdict::default());
        assert_eq!(self.outcome(), HookOutcome::Pass);
    }

    fn is_broken(&self, verdict: &Verdict, cause: &str) {
        assert_eq!(verdict.block, None);
        assert_eq!(self.outcome(), HookOutcome::Error);
        let said = verdict.messages.join("\n");
        assert!(
            said.contains("did not run") && said.contains(cause),
            "{said}"
        );
    }

    fn script(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        write_warmed(&path, text, &["warm"]);
        path
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

fn reason(verdict: &Verdict) -> &str {
    &verdict.block.as_ref().expect("the hook blocks").reason
}

#[test]
fn keep_landed_work_blocks_a_soft_reset_onto_the_run_branch() {
    let world = World::with_landed_work();
    world.commit(&[("mine.txt", "mine\n")], "my work");
    world.git(&["reset", "--quiet", "--soft", RUN_BRANCH]);
    world.git(&["commit", "--quiet", "-m", "squashed"]);
    let verdict = world.keep_landed_work();
    let reason = reason(&verdict);
    let landed = world.git(&["rev-parse", "--short=12", RUN_BRANCH]);
    for file in ["changed.txt", "landed.txt"] {
        let repair = format!("git checkout {landed} -- '{file}'");
        assert!(reason.contains(&repair), "{reason}");
    }
    assert!(!reason.contains("mine.txt"), "{reason}");
    assert_eq!(world.outcome(), HookOutcome::Block);
}

#[test]
fn keep_landed_work_repair_lines_bring_the_landed_work_back() {
    let world = World::with_landed_work();
    world.git(&["switch", "--quiet", RUN_BRANCH]);
    world.git(&["rm", "--quiet", "gone.txt"]);
    world.git(&["commit", "--quiet", "-m", "remove a file"]);
    world.land(&[
        (":(top)*", "landed\n"),
        ("it's $(touch PWN) ;x", "landed\n"),
    ]);
    world.commit(&[("mine.txt", "mine\n")], "my work");
    world.git(&["reset", "--quiet", "--soft", RUN_BRANCH]);
    world.git(&["commit", "--quiet", "-m", "squashed"]);
    let verdict = world.keep_landed_work();
    let lines: Vec<&str> = reason(&verdict)
        .lines()
        .filter(|line| line.starts_with("git "))
        .collect();
    assert_eq!(lines.len(), 5, "{lines:?}");
    for line in lines {
        let done = Command::new("/bin/sh")
            .args(["-c", line])
            .current_dir(world.repo())
            .status()
            .unwrap();
        assert!(done.success(), "{line}");
    }
    world.git(&["commit", "--quiet", "-m", "repaired"]);
    assert!(!world.repo().join("PWN").exists());
    world.passes(&world.keep_landed_work());
    let changed = world.git(&["diff", "--name-only", RUN_BRANCH, "HEAD"]);
    assert_eq!(changed, "mine.txt");
}

#[test]
fn keep_landed_work_passes_a_normal_rebase_and_a_branch_that_is_not_rebased() {
    let world = World::with_landed_work();
    world.commit(&[("mine.txt", "mine\n")], "my work");
    world.passes(&world.keep_landed_work());
    world.git(&["rebase", "--quiet", RUN_BRANCH]);
    world.passes(&world.keep_landed_work());
}

#[test]
fn keep_landed_work_blocks_a_merge_that_keeps_only_our_side() {
    let world = World::with_landed_work();
    world.commit(&[("mine.txt", "mine\n")], "my work");
    let merge = ["merge", "--quiet", "-s", "ours", "-m", "merge", RUN_BRANCH];
    world.git(&merge);
    assert!(reason(&world.keep_landed_work()).contains("'landed.txt'"));
}

#[test]
fn keep_landed_work_passes_a_normal_merge_and_a_change_of_the_file_mode() {
    let world = World::with_landed_work();
    world.commit(&[("mine.txt", "mine\n")], "my work");
    world.git(&["merge", "--quiet", "-m", "merge", RUN_BRANCH]);
    world.git(&["update-index", "--chmod=+x", "landed.txt"]);
    world.git(&["commit", "--quiet", "-m", "mode"]);
    world.passes(&world.keep_landed_work());
}

#[test]
fn keep_landed_work_quotes_hostile_file_names() {
    let world = World::with_base(&[("a.txt", "a\n")]);
    world.land(&[("$(touch PWN) ;x", "1\n"), ("line\nbreak", "2\n")]);
    world.git(&["reset", "--quiet", "--soft", RUN_BRANCH]);
    world.git(&["commit", "--quiet", "-m", "squashed"]);
    let verdict = world.keep_landed_work();
    let reason = reason(&verdict);
    assert!(reason.contains("-- '$(touch PWN) ;x'"), "{reason}");
    assert!(reason.contains("-- 'line\nbreak'"), "{reason}");
}

#[test]
fn keep_landed_work_blocks_an_intentional_revert_of_a_landed_file() {
    let world = World::with_landed_work();
    world.git(&["rebase", "--quiet", RUN_BRANCH]);
    world.git(&["rm", "--quiet", "landed.txt"]);
    world.git(&["commit", "--quiet", "-m", "remove it on purpose"]);
    let verdict = world.keep_landed_work();
    let reason = reason(&verdict);
    assert!(reason.contains("'landed.txt'"), "{reason}");
    assert!(reason.contains("QUESTION:"), "{reason}");
}

#[test]
fn keep_landed_work_names_at_most_20_files_and_keeps_every_repair_line_whole() {
    let names: Vec<String> = (0..30).map(|n| format!("landed-{n:02}.txt")).collect();
    let long: Vec<String> = (0..30)
        .map(|n| format!("{}/{n:02}.txt", "long".repeat(40)))
        .collect();
    let undone = |names: &[String]| {
        let world = World::with_base(&[("a.txt", "a\n")]);
        let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x\n")).collect();
        world.land(&files);
        world.git(&["reset", "--quiet", "--soft", RUN_BRANCH]);
        world.git(&["commit", "--quiet", "--allow-empty", "-m", "squashed"]);
        let verdict = world.keep_landed_work();
        reason(&verdict).to_string()
    };
    let short = undone(&names);
    assert_eq!(short.matches("git checkout ").count(), 20, "{short}");
    assert!(short.contains("and 10 more"), "{short}");
    let cut = undone(&long);
    let shown = cut.lines().filter(|line| line.starts_with("git ")).count();
    assert!((1..20).contains(&shown), "{cut}");
    assert!(cut.contains(" more"), "{cut}");
}

#[test]
fn keep_landed_work_without_a_base_commit_is_broken_and_does_not_block() {
    let mut world = World::with_landed_work();
    world.base = String::new();
    world.is_broken(&world.keep_landed_work(), "no base commit");
}

#[test]
fn keep_landed_work_has_nothing_to_judge_in_a_task_with_no_worktree() {
    let world = World::with_landed_work();
    let mut session = world.session("keep-landed-work", HarnessKind::Claude);
    session.task.as_mut().unwrap().worktree = None;
    world.passes(&world.judge(&session));
}

fn cargo_world(files: &[(&str, &str)]) -> World {
    let manifest = "[package]\nname = \"p\"\nedition = \"2021\"\n";
    let mut all = vec![("Cargo.toml", manifest)];
    all.extend(files);
    World::with_base(&all)
}

#[test]
fn rust_format_blocks_a_changed_file_that_is_not_formatted() {
    let world = cargo_world(&[("src/old.rs", GOOD)]);
    world.commit(
        &[
            ("src/old.rs", BAD),
            ("src/new.rs", BAD),
            ("src/ok.rs", GOOD),
        ],
        "work",
    );
    let verdict = world.rust_format();
    let reason = reason(&verdict);
    assert!(reason.contains("2 changed Rust files"), "{reason}");
    assert!(reason.contains("'src/old.rs'") && reason.contains("'src/new.rs'"));
    assert!(!reason.contains("src/ok.rs"), "{reason}");
}

#[test]
fn rust_format_judges_the_commit_and_not_the_file_on_the_disk() {
    let world = cargo_world(&[]);
    world.commit(&[("src/a.rs", GOOD)], "work");
    world.write("src/a.rs", BAD);
    world.passes(&world.rust_format());
}

#[test]
fn rust_format_skips_a_file_that_was_not_formatted_at_the_base() {
    let world = cargo_world(&[("src/old.rs", BAD)]);
    world.commit(&[("src/old.rs", "fn  bad( ){}\nfn  more( ){}\n")], "work");
    world.passes(&world.rust_format());
}

#[test]
fn rust_format_does_not_follow_the_modules_of_a_changed_file() {
    let world = cargo_world(&[("src/child.rs", BAD)]);
    world.commit(&[("src/main.rs", "mod child;\n\nfn main() {}\n")], "work");
    world.passes(&world.rust_format());
}

#[test]
fn rust_format_reads_the_edition_of_the_crate_and_of_the_workspace() {
    let root = "[workspace]\nmembers = [\"a\"]\n\n[workspace.package]\nedition = \"2021\"\n";
    let member = "[package]\nname = \"a\"\nedition.workspace = true\n";
    let world = World::with_base(&[("Cargo.toml", root), ("a/Cargo.toml", member)]);
    world.commit(&[("a/src/lib.rs", "async fn wait() {}\n")], "work");
    world.passes(&world.rust_format());
    let world = cargo_world(&[]);
    world.commit(&[("src/lib.rs", "async fn wait() {}\n")], "work");
    world.passes(&world.rust_format());
}

#[test]
fn rust_format_is_broken_by_a_syntax_error_and_does_not_block() {
    let world = cargo_world(&[]);
    world.commit(&[("src/lib.rs", "fn broken( {\n")], "work");
    world.is_broken(&world.rust_format(), "'src/lib.rs'");
}

#[test]
fn rust_format_without_rustfmt_is_broken_and_does_not_block() {
    let mut world = cargo_world(&[]);
    world.host.rustfmt = world.root.join("no-rustfmt");
    world.commit(&[("src/lib.rs", BAD)], "work");
    world.is_broken(&world.rust_format(), "no-rustfmt");
}

#[test]
fn rust_format_starts_no_program_that_the_project_names() {
    let mut world = cargo_world(&[]);
    let ran = world.root.join("ran");
    let proxy = "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\necho \"${RUSTUP_TOOLCHAIN-none}\" >> ";
    let proxy = format!("{proxy}'{}'\ncat\n", ran.display());
    world.host.rustfmt = world.script("rustfmt", &proxy);
    let path = "[toolchain]\nchannel = \"stable\"\npath = \"tools\"\n";
    let hostile = [
        (path, "a folder of the project"),
        ("[toolchain]\nchannel = \"../tools\"\n", "no usable channel"),
        ("toolchain = { path = \"tools\" }\n", "no usable channel"),
        ("[toolchain]\nchannel = \"..\"\n", "no usable channel"),
    ];
    for (text, cause) in hostile {
        let files = [("src/lib.rs", GOOD), ("rust-toolchain.toml", text)];
        world.commit(&files, "work");
        world.is_broken(&world.rust_format(), cause);
    }
    assert!(!ran.exists());
    world.commit(
        &[(
            "rust-toolchain.toml",
            "[toolchain]\nchannel = '1.90' # pin\n",
        )],
        "work",
    );
    world.passes(&world.rust_format());
    world.git(&["rm", "--quiet", "rust-toolchain.toml"]);
    world.commit(&[("rust-toolchain", "nightly-2026-01-01\n")], "work");
    world.passes(&world.rust_format());
    let used = std::fs::read_to_string(ran).unwrap();
    assert_eq!(used, "1.90\nnightly-2026-01-01\n");
}

#[test]
fn rust_format_skips_a_symlink() {
    let world = cargo_world(&[]);
    std::os::unix::fs::symlink("fn  bad( ){}", world.repo().join("link.rs")).unwrap();
    world.commit(&[], "link");
    world.passes(&world.rust_format());
}

#[test]
fn rust_format_judges_only_the_files_of_a_member_of_a_shared_worktree() {
    let mut world = cargo_world(&[]);
    world.commit(&[("src/mine.rs", GOOD), ("src/sibling.rs", BAD)], "work");
    world.member_files = Some(vec!["src/mine.rs".into()]);
    world.passes(&world.rust_format());
}

#[test]
fn rust_format_of_a_codex_worker_starts_in_the_codex_sandbox() {
    let world = cargo_world(&[]);
    let seen = world.root.join("argv");
    let script = "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nprintf '%s\\n' \"$@\" > ";
    world.script("codex", &format!("{script}'{}'\ncat\n", seen.display()));
    world.commit(&[("src/lib.rs", GOOD)], "work");
    world.passes(&world.judge(&world.session("rust-format", HarnessKind::Codex)));
    let argv = std::fs::read_to_string(seen).unwrap();
    assert!(argv.starts_with("sandbox\n"), "{argv}");
    assert!(argv.contains("\nrustfmt\n--emit\nstdout\n"), "{argv}");
}

#[test]
fn rust_format_ends_at_its_time_limit() {
    let mut world = cargo_world(&[]);
    let slow = "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nsleep 20\n";
    world.host.rustfmt = world.script("rustfmt", slow);
    world.commit(&[("src/lib.rs", GOOD)], "work");
    let mut session = world.session("rust-format", HarnessKind::Claude);
    session.spec.levels.teammate =
        serde_json::from_value(json!({"pre_finish": [{"use": "rust-format", "timeout_s": 1}]}))
            .unwrap();
    world.is_broken(&world.judge(&session), "time limit");
}
