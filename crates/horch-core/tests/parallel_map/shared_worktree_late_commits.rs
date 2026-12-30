use horch_core::taskledger::finish::{self, hooks};
use horch_core::taskledger::model::StepName;

use super::shared_worktree_finish::{world, Member, World, CLEAN_TREE};

const STEPS: [StepName; 3] = [StepName::Check, StepName::Recheck, StepName::Land];

fn done(w: &mut World, member: &Member) -> anyhow::Result<finish::Completed> {
    hooks::before_done(&w.store, &w.tools, &member.worker)?;
    finish::complete(&mut w.store, &member.worker, "it works", None)
}

fn b_is_ready() -> (World, Member, Member) {
    let mut w = world(&STEPS);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&b).complete);
    (w, a, b)
}

fn landed_by_a() -> (World, Member, Member) {
    let (mut w, a, b) = b_is_ready();
    assert!(w.finish(&a).complete);
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    (w, a, b)
}

fn assert_late_commit_lands_before_done(w: &mut World, member: &Member, file: &str) {
    w.commit(member, file, "pub fn late() {}\n");

    let refused = done(w, member).unwrap_err().to_string();

    assert!(refused.contains("1 commit in the worktree"), "{refused}");
    assert!(refused.contains("G-pair"), "{refused}");
    let report = w.finish(member);
    assert!(report.complete, "{report:?}");
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/a.rs", "src/b.rs"]);
    assert_eq!(w.task(member).status, "done");
    assert_eq!(w.member_status(member), "landed");
    done(w, member).unwrap();
}

#[test]
fn the_last_member_cannot_close_with_a_commit_after_the_group_landed() {
    let (mut w, a, _b) = landed_by_a();
    assert_late_commit_lands_before_done(&mut w, &a, "src/a.rs");
}

#[test]
fn an_earlier_member_cannot_close_with_a_commit_after_the_group_landed() {
    let mut w = world(&STEPS);
    let (a, b) = w.pair(CLEAN_TREE);
    w.commit(&a, "src/a.rs", "pub fn a() {}\n");
    w.commit(&b, "src/b.rs", "pub fn b() {}\n");
    assert!(w.finish(&a).complete);
    assert!(w.finish(&b).complete);
    assert_late_commit_lands_before_done(&mut w, &a, "src/a.rs");
    done(&mut w, &b).unwrap();
}

#[test]
fn a_late_commit_that_breaks_the_check_stops_the_second_landing() {
    let (mut w, a, _b) = landed_by_a();
    w.commit(&a, "src/a.rs", "BROKEN {\n");

    let report = w.finish(&a);

    assert_eq!(report.stopped_at.as_deref(), Some("check"), "{report:?}");
    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs"]);
    assert_eq!(w.task(&a).status, "landing");
    let refused = done(&mut w, &a).unwrap_err().to_string();
    assert!(refused.contains("check (failed)"), "{refused}");
}

#[test]
fn a_late_commit_of_a_sibling_blocks_only_the_sibling() {
    let (mut w, a, b) = landed_by_a();
    w.commit(&b, "src/b.rs", "pub fn late() {}\n");

    done(&mut w, &a).unwrap();

    let refused = done(&mut w, &b).unwrap_err().to_string();
    assert!(refused.contains("1 commit in the worktree"), "{refused}");
}

#[test]
fn a_member_that_closed_before_the_group_landed_lands_its_late_commit_with_the_last_member() {
    let (mut w, a, b) = b_is_ready();
    w.commit(&b, "src/b.rs", "pub fn late() {}\n");
    done(&mut w, &b).unwrap();
    assert_eq!(w.task(&b).status, "landing");

    assert!(w.finish(&a).complete);

    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs", "src/b.rs"]);
    assert_eq!(w.task(&b).status, "done");
}

#[test]
fn the_group_land_checks_the_late_commit_of_a_member_that_already_closed() {
    let (mut w, a, b) = b_is_ready();
    w.commit(&b, "src/b.rs", "BROKEN {\n");
    done(&mut w, &b).unwrap();

    let report = w.finish(&a);

    assert_eq!(report.stopped_at.as_deref(), Some("check"), "{report:?}");
    assert_eq!(w.on_run_branch(), Vec::<String>::new());
    assert_eq!(w.task(&b).status, "landing");
}

#[test]
fn group_land_takes_the_late_commit_when_the_last_member_is_cancelled() {
    let (mut w, a, b) = b_is_ready();
    w.commit(&b, "src/b.rs", "pub fn late() {}\n");
    done(&mut w, &b).unwrap();
    w.cancel(&a);

    w.land_group_with(&["T-1"], "it is complete").unwrap();

    assert_eq!(w.on_run_branch(), ["src/a.rs", "src/b.rs", "src/b.rs"]);
    assert_eq!(w.task(&b).status, "done");
}
