use std::sync::{Arc, Mutex};

use super::*;
use crate::roster::{ExecDecision, Roster};

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|word| word.to_string()).collect()
}

fn sent(name: &str, text: &str) -> SentFile {
    SentFile {
        name: name.into(),
        text: text.into(),
    }
}

fn refusal(args: &[&str], files: &[SentFile]) -> String {
    match check(&words(args), files) {
        Ok(()) => panic!("{args:?} is not refused"),
        Err(e) => e.to_string(),
    }
}

fn rules(decision: ExecDecision) -> Vec<Vec<String>> {
    let roster = Roster::builtin().unwrap();
    let rules = roster.exec_rules().iter();
    let mut found: Vec<Vec<String>> = rules
        .filter(|rule| rule.decision == decision)
        .map(|rule| {
            let words = rule.pattern.split(',');
            let words = words.map(|word| word.trim().trim_matches('"').to_string());
            words.skip(1).collect()
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_parent_runs_the_commands_that_a_codex_pane_may_run() {
    let mut mine: Vec<Vec<String>> = COMMANDS.iter().map(|c| words(c.words)).collect();
    mine.push(words(&["ledger", "worktree"]));
    let not_in_codex = [
        words(SPAWN),
        words(&["inbox"]),
        words(&["ledger", "events"]),
    ];
    mine.retain(|c| !not_in_codex.contains(c));
    mine.sort();

    assert_eq!(mine, rules(ExecDecision::Allow));
}

#[test]
fn a_command_that_a_codex_pane_may_not_run_is_refused() {
    let forbidden = rules(ExecDecision::Forbidden);
    assert!(!forbidden.is_empty());
    for command in forbidden {
        let command: Vec<&str> = command.iter().map(String::as_str).collect();
        assert!(refusal(&command, &[]).contains("does not run"));
    }
}

#[test]
fn a_command_outside_the_list_is_refused() {
    for args in [
        &[][..],
        &["ledger"],
        &["ledger", "cancel", "T-1", "why"],
        &["ledger", "commit", "-m", "m", "--", "a"],
        &["ledger", "complexity"],
        &["Ledger", "claim"],
        &["skills", "install", "x"],
        &["worker"],
        &["quota", "clear"],
        &["--backend", "hc", "ledger", "claim"],
    ] {
        assert!(refusal(args, &[]).contains("does not run"), "{args:?}");
    }
}

#[test]
fn an_option_outside_the_list_of_its_command_is_refused() {
    for (args, option) in [
        (&["ledger", "claim", "--backend", "hc"][..], "--backend"),
        (&["ledger", "claim", "--backend=hc"], "--backend"),
        (&["spawn", "--resume", "s-1"], "--resume"),
        (&["spawn", "opus", "--force"], "--force"),
        (&["spawn", "opus", "--from-pane=p1"], "--from-pane"),
        (
            &["ledger", "done", "x", "--output", "/etc/hosts"],
            "--output",
        ),
        (&["ledger", "done", "x", "--output=/etc/hosts"], "--output"),
        (&["ledger", "done", "x", "--findings"], "--findings"),
        (&["ledger", "finish", "--run-steps"], "--run-steps"),
        (&["ledger", "finish", "--wait"], "--wait"),
        (&["ledger", "debug", "x", "--evidence=/x"], "--evidence"),
        (&["skills", "search", "x", "--project", "/"], "--project"),
        (&["skills", "search", "x", "--skills-dir=/"], "--skills-dir"),
    ] {
        let why = refusal(args, &[]);
        assert!(why.contains(&format!("takes no {option}")), "{why}");
    }
}

#[test]
fn a_text_that_only_starts_like_an_option_passes() {
    for args in [
        &["tell", "orchestrator", "--backend is a flag of horch"][..],
        &["ledger", "progress", "--"],
        &["ledger", "step", "tdd", "see-red", "--note", "a = b"],
        &["done", "--unlanded", "why", "text"],
    ] {
        check(&words(args), &[]).unwrap();
    }
}

#[test]
fn a_command_that_takes_a_file_refuses_a_path() {
    for args in [
        &["ledger", "handoff", "/etc/hosts"][..],
        &["ledger", "handoff", "--", "/etc/hosts"],
        &["ledger", "pr-note", "note.md"],
        &["ledger", "pr-note", "--no-section", "why"],
    ] {
        assert!(refusal(args, &[]).contains("not a path"), "{args:?}");
    }
    check(&words(&["ledger", "pr-note", "--no-section=why"]), &[]).unwrap();
    check(&words(&["ledger", "handoff"]), &[sent("h.md", "x")]).unwrap();
}

#[test]
fn a_nul_and_a_command_over_the_limit_are_refused() {
    assert!(refusal(&["tell", "a", "b\0"], &[]).contains("NUL"));
    let long = "x".repeat(MAX_REQUEST);
    assert!(refusal(&["ledger", "progress", &long], &[]).contains("over 16384 bytes"));
}

#[test]
fn the_number_and_the_size_of_the_files_have_a_limit() {
    let (one, two) = ([sent("a.md", "x")], [sent("a.md", "x"), sent("b.md", "x")]);
    assert!(refusal(&["tell", "a", "b"], &one).contains("at most 0 files"));
    assert!(refusal(&["ledger", "handoff"], &two).contains("at most 1 files"));
    let five = vec![sent("a.md", "x"); 5];
    assert!(refusal(&["ledger", "done", "x"], &five).contains("at most 4 files"));

    let handoff = ["ledger", "handoff"];
    check(&words(&handoff), &[sent("a.md", &"x".repeat(MAX_FILE))]).unwrap();
    let over = sent("a.md", &"x".repeat(MAX_FILE + 1));
    assert!(refusal(&handoff, &[over]).contains("over 1048576 bytes"));
}

type Seen = Arc<Mutex<Vec<(Vec<String>, Vec<String>)>>>;

fn reads_the_files_of(args: &[String]) -> Vec<String> {
    let paths = args.iter().filter_map(|word| {
        let path = word.split_once('=').map_or(word.as_str(), |(_, path)| path);
        path.starts_with('/').then_some(path)
    });
    paths
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

fn commands(folder: &Path) -> (Seen, Commands) {
    let seen = Seen::default();
    let log = seen.clone();
    let run = move |args: &[String], _stop: &Stop| {
        let texts = reads_the_files_of(args);
        log.lock().unwrap().push((args.to_vec(), texts));
        Ok(std::process::Command::new("true").output()?)
    };
    let commands = Commands {
        files: folder.join("r1.files"),
        may_spawn: false,
        run: Box::new(run),
    };
    (seen, commands)
}

#[test]
fn only_the_pane_of_a_teammate_with_a_spawn_only_list_spawns() {
    let tmp = tempfile::tempdir().unwrap();
    let (seen, mut commands) = commands(tmp.path());
    let spawn = words(&["spawn", "intake-writer", "--exact", "Read the brief."]);
    check(&spawn, &[]).unwrap();

    let refused = commands.run(&spawn, &[], &Stop::default()).unwrap_err();
    assert!(
        refused.to_string().contains("no spawn_only list"),
        "{refused}"
    );
    assert!(seen.lock().unwrap().is_empty());

    commands.may_spawn = true;
    commands.run(&spawn, &[], &Stop::default()).unwrap();
    assert_eq!(*seen.lock().unwrap(), [(spawn, Vec::new())]);
}

#[test]
fn the_parent_writes_the_text_to_a_private_file_with_its_own_name() {
    let tmp = tempfile::tempdir().unwrap();
    let (seen, commands) = commands(tmp.path());
    let files = [sent("../../report.md", "one"), sent("/x/y.sh", "two")];

    let done = words(&["ledger", "done", "all done"]);
    let reply = commands.run(&done, &files, &Stop::default()).unwrap();
    let handoff = words(&["ledger", "handoff"]);
    commands
        .run(&handoff, &files[..1], &Stop::default())
        .unwrap();

    assert_eq!((reply.ok, reply.code), (true, Some(0)));
    let folder = tmp.path().join("r1.files").to_string_lossy().into_owned();
    let output = |name: &str| format!("--output={folder}/{name}");
    let (first, second) = (output("file-1.md"), output("file-2.txt"));
    let expected = [
        (
            words(&["ledger", "done", &first, &second, "all done"]),
            words(&["one", "two"]),
        ),
        (
            words(&["ledger", "handoff", &format!("{folder}/file-1.md")]),
            words(&["one"]),
        ),
    ];
    assert_eq!(*seen.lock().unwrap(), expected);
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn the_sent_file_stays_only_for_a_command_that_goes_on_after_its_pane() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, mut commands) = commands(tmp.path());
    commands.run = Box::new(|_: &[String], _: &Stop| bail!("no result"));
    let done = words(&["ledger", "done", "all done"]);
    let sent_file = commands.files.join("file-1.md");
    let stop = Stop::default();

    commands
        .run(&done, &[sent("a.md", "one")], &stop)
        .unwrap_err();
    assert!(!sent_file.exists());

    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    commands
        .run(&done, &[sent("a.md", "one")], &stop)
        .unwrap_err();
    assert_eq!(std::fs::read_to_string(&sent_file).unwrap(), "one");
}

#[test]
fn the_pane_cannot_send_a_step_of_the_finish() {
    let tmp = tempfile::tempdir().unwrap();
    let exec = PaneExecutor {
        ledger: LedgerExecutor {
            ledger: tmp.path().join("ledger.sqlite3"),
            git: "git".into(),
            evidence_root: tmp.path().join("evidence"),
            hooks: tmp.path().join("hooks"),
            worktrees: None,
            env: Arc::new(crate::runtime::MapEnv::default()),
        },
        commands: commands(tmp.path()).1,
    };
    let identity = Identity {
        worker_id: "w1".into(),
    };
    let tested = "a".repeat(40);
    let of = crate::taskledger::finish::clean_copy::CopyOf::Head;
    for request in [
        Request::LandRebase {},
        Request::LandAdvance { tested },
        Request::WorktreeRemove {},
        Request::CleanCopyNew { of },
        Request::CleanCopyRemove {},
    ] {
        let refused = exec.run(&identity, &request, &Stop::default()).unwrap_err();
        assert!(refused.to_string().contains("only horch ledger finish"));
    }
}

#[cfg(unix)]
#[test]
fn a_file_folder_that_is_a_link_is_refused_and_runs_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (seen, commands) = commands(tmp.path());
    let target = tmp.path().join("target");
    std::fs::create_dir(&target).unwrap();
    std::os::unix::fs::symlink(&target, &commands.files).unwrap();

    let handoff = words(&["ledger", "handoff"]);
    let refused = commands
        .run(&handoff, &[sent("a.md", "x")], &Stop::default())
        .unwrap_err();

    assert!(refused.to_string().contains("is a link"), "{refused}");
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
}
