use horch_core::taskledger::model::StepName;
use horch_core::taskledger::orchestrator_heartbeat::Lists;
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::teams;
use horch_core::taskledger::{orchestrator_steps, runs, wakes};

use super::shared_worktree_finish::{grouped, sh, world, write, Member, World, GROUP, RUN_BRANCH};

const TEAM: &str = "# 01: Build\n\n<!-- horch-ticket: 1 -->\n**Kind:** feature\n**Fan-out:** `x/MAP.md`\n**Member:** 3 x `dev`\n**Teamwork:** split · at least 2\n";

fn team_of_3() -> (World, [Member; 2]) {
    let mut w = world(&[StepName::Check, StepName::Land, StepName::Cleanup]);
    let mut team = NewTask::work("build", "build.md", "orchestrator");
    team.ticket_snapshot = Some(TEAM.into());
    let placeholder = w.add(&team);
    let mut next = NewTask::work("next", "next.md", "dev");
    next.blocked_by = vec!["T-1".into()];
    w.add(&next);
    let part = |name: &str| {
        let mut part = grouped(&format!("src/{name}.rs"), "true");
        part.task_file = format!("x/{name}.md");
        part.ticket_snapshot = Some(format!(
            "# {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n"
        ));
        (name.to_string(), part)
    };
    let items = ["a", "b", "c"].map(part).to_vec();
    let run = w.run.clone();
    w.store
        .immediate(|tx| placeholder.expand_into(tx, &run, items, None))
        .unwrap();
    let members = [w.join(), w.join()];
    (w, members)
}

fn finish_both(w: &mut World, members: &[Member; 2]) {
    for (member, file) in members.iter().zip(["src/a.rs", "src/b.rs"]) {
        w.commit(member, file, "pub fn f() {}\n");
        assert!(w.finish(member).complete);
        assert_eq!(w.task(member).status, "landing");
    }
}

fn hold_after_failures(w: &World, task: &Task) {
    let sql = "UPDATE tasks SET held_reason = '3 attempts failed' WHERE task_id = ?1";
    assert_eq!(w.store.conn().execute(sql, [&task.task_id]).unwrap(), 1);
}

fn group_wakes(w: &World) -> Vec<String> {
    let wakes = orchestrator_steps::wakes(w.store.conn(), &w.tools.git, &w.run).unwrap();
    wakes.into_iter().map(|wake| wake.text).collect()
}

#[test]
fn a_team_in_1_shared_worktree_goes_on_and_lands_without_its_failed_member() {
    let (mut w, members) = team_of_3();
    finish_both(&mut w, &members);
    assert_eq!(teams::go_on(&w.store, &w.run).unwrap(), [], "T-5 can work");
    assert_eq!(group_wakes(&w), Vec::<String>::new());
    hold_after_failures(&w, &w.task_named("T-5"));
    let said = teams::view(w.store.conn(), &w.task_named("T-1")).unwrap();
    assert!(said.unwrap().to_string().contains("2 of 3 members done"));

    let cancelled = teams::go_on(&w.store, &w.run).unwrap();

    assert_eq!(
        cancelled.iter().map(Task::short).collect::<Vec<_>>(),
        ["T-5"]
    );
    let wakes = group_wakes(&w);
    assert_eq!(wakes.len(), 1, "{wakes:?}");
    for part in ["T-3, T-4", "horch ledger group land pair"] {
        assert!(wakes[0].contains(part), "{part}: {wakes:?}");
    }
    let now = "2031-01-01T10:00:00Z";
    let lists = Lists::read(w.store.conn(), &w.run, now, &|_| None).unwrap();
    assert_eq!(lists.orchestrator, ["horch ledger group land pair"]);
    let landed = w.land_group().unwrap();
    assert_eq!(
        (landed.group.as_str(), landed.members),
        (GROUP, vec!["T-3".into(), "T-4".into()])
    );
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    assert_eq!(group_wakes(&w), Vec::<String>::new());
    let next = tasks::startable(w.store.conn(), &w.run.run_id).unwrap();
    assert_eq!(next.iter().map(Task::short).collect::<Vec<_>>(), ["T-2"]);
}

#[test]
fn a_member_that_only_waits_to_land_counts_in_the_question_of_a_held_member() {
    let (mut w, members) = team_of_3();
    finish_both(&mut w, &members);
    let held = w.task_named("T-5");
    hold_after_failures(&w, &held);
    let run = runs::get(w.store.conn(), &w.run.run_id).unwrap();
    let cause = wakes::Cause::HeldAfterAttempts {
        task_id: &held.task_id,
    };
    let wake = w
        .store
        .immediate(|tx| wakes::decide(tx, &run, &cause))
        .unwrap()
        .unwrap();
    assert!(wake.text.contains("2 of the 3 members"), "{}", wake.text);
}

fn team_that_drops_a_member_with(work: impl FnOnce(&World, &Member) -> String) -> (World, String) {
    let (mut w, members) = team_of_3();
    let dropped = w.join();
    let left = work(&w, &dropped);
    finish_both(&mut w, &members);
    let sql = "UPDATE tasks SET status = 'queued', current_worker_id = NULL WHERE task_id = ?1";
    let id = &dropped.task.task_id;
    assert_eq!(w.store.conn().execute(sql, [id]).unwrap(), 1);
    hold_after_failures(&w, &dropped.task);
    assert_eq!(teams::go_on(&w.store, &w.run).unwrap().len(), 1);
    (w, left)
}

fn commit_of_the_dropped(w: &World, dropped: &Member) -> String {
    w.commit(dropped, "src/c.rs", "half\n")
}

fn assert_lands_nothing(w: &mut World, consent: &[&str], says: &[&str]) {
    let refused = w.land_group_with(consent, "it is fine").unwrap_err();
    let refused = refused.to_string();
    for part in says {
        assert!(refused.contains(part), "{part}: {refused}");
    }
    assert!(!refused.contains("Commit your work"), "{refused}");
    assert_eq!(w.on_run_branch(), Vec::<String>::new());
}

#[test]
fn a_commit_of_a_cancelled_member_lands_only_when_the_orchestrator_says_yes() {
    let (mut w, sha) = team_that_drops_a_member_with(commit_of_the_dropped);
    let says = ["T-5", &sha[..12], "src/c.rs", "--with-cancelled T-5"];
    let wakes = group_wakes(&w);
    for part in says {
        assert!(wakes[0].contains(part), "{part}: {wakes:?}");
    }
    assert_lands_nothing(&mut w, &[], &says);
    assert_lands_nothing(&mut w, &["T-4"], &says);
    assert_eq!(sh(&w.shared(), &["status", "--porcelain"]), "");
    assert!(w.shared().join("src/c.rs").is_file());

    assert!(w.land_group_with(&["T-5"], " ").is_err(), "no reason");
    w.land_group_with(&["T-5"], "the parser is complete")
        .unwrap();

    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs", "src/c.rs"]);
    let notes = w.text(
        "SELECT group_concat(text) FROM events WHERE task_id = ?1 AND actor = 'orchestrator'",
        &w.task_named("T-5").task_id,
    );
    for part in [&sha[..12], "the parser is complete"] {
        assert!(notes.contains(part), "{part}: {notes}");
    }
}

#[test]
fn a_reverted_commit_of_a_cancelled_member_does_not_stop_its_group() {
    let (mut w, sha) = team_that_drops_a_member_with(commit_of_the_dropped);
    sh(&w.shared(), &["revert", "--no-edit", &sha]);

    assert!(!group_wakes(&w)[0].contains("--with-cancelled"));
    w.land_group().unwrap();

    let seed = ["ls-tree", "-r", "--name-only", RUN_BRANCH, "src"];
    assert_eq!(
        sh(&w.root, &seed),
        "src/a.rs\nsrc/b.rs\nsrc/seed.rs",
        "the file of the cancelled member is not there"
    );
}

#[test]
fn a_commit_that_no_member_made_lands_only_when_it_is_named() {
    let (mut w, _) = team_that_drops_a_member_with(|_, _| String::new());
    let sha = w.commit_by_hand(&[("src/seed.rs", "changed\n")]);
    let says = ["unknown", &sha[..12], "src/seed.rs"];
    assert_lands_nothing(&mut w, &["T-5"], &says);

    w.land_group_with(&[&sha[..12]], "a repair of the seed")
        .unwrap();

    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs", "src/seed.rs"]);
}

#[test]
fn an_uncommitted_file_of_a_cancelled_member_is_named_and_never_deleted() {
    let (mut w, _) = team_that_drops_a_member_with(|w, _| {
        write(&w.shared(), "src/c.rs", "half\n");
        String::new()
    });
    let says = [
        "T-5",
        "not committed",
        "src/c.rs",
        "The orchestrator decides",
    ];

    assert_lands_nothing(&mut w, &[], &says);
    assert_lands_nothing(&mut w, &["T-5"], &says);

    assert!(w.shared().join("src/c.rs").is_file());
    std::fs::remove_file(w.shared().join("src/c.rs")).unwrap();
    w.land_group().unwrap();
}

#[test]
fn the_last_member_does_not_land_a_commit_of_a_cancelled_member() {
    let mut w = world(&[StepName::Check, StepName::Land]);
    let (a, b) = w.pair("true");
    let sha = w.commit(&a, "src/a.rs", "half\n");
    w.cancel(&a);
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");

    let report = w.finish(&b);

    assert_eq!(report.stopped_at.as_deref(), Some("land"), "{report:?}");
    assert!(report.message.contains(&sha[..12]), "{report:?}");
    assert_eq!(w.on_run_branch(), Vec::<String>::new());
    w.land_group_with(&["T-1"], "it is complete").unwrap();
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
}
