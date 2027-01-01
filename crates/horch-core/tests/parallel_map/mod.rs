mod contention_causes;
mod git_history;
mod god_files;
mod grouping;
mod own_rules;
mod report_and_proof;
mod shared_worktree_broker;
mod shared_worktree_commit;
mod shared_worktree_finish;
mod shared_worktree_late_commits;
mod shared_worktree_schema;
mod team_in_a_group;

use std::path::{Path, PathBuf};

use horch_core::roster::Roster;
use horch_core::routing::runs_on::Computer;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::contention::git_history::GodFileHistory;
use horch_core::taskledger::contention::grouping::WorktreeOverride;
use horch_core::taskledger::map::{self, Selector};

const MAP: &str = "| # | Title | Blocked by |\n|---|---|---|\n\
    | 01 | [Split](01-split.md) | - |\n\
    | 02 | [Use](02-use.md) | 01 |\n";

fn ticket(title: &str, own: &str, after_own: &str) -> String {
    format!(
        "# {title}\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `opus` · **Parallel:** yes\n\
         **Kind:** refactor\n\
         **Own:** `{own}`\n{after_own}"
    )
}

fn write_split_map(dir: &Path) -> PathBuf {
    let split = ticket(
        "01: Split",
        "src/monolith.rs",
        "**Breaks down:** `src/monolith.rs`\n**Worktree:** isolated\n**Do not touch:** `docs/`\n",
    );
    std::fs::write(dir.join("01-split.md"), split).unwrap();
    std::fs::write(
        dir.join("02-use.md"),
        ticket("02: Use", "src/monolith/a.rs", ""),
    )
    .unwrap();
    let path = dir.join("MAP.md");
    std::fs::write(&path, MAP).unwrap();
    path
}

#[test]
fn a_map_check_returns_the_break_down_fields_and_a_wave_report() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_split_map(dir.path());
    let selector = Selector::new(
        SkillCatalog::bundled().unwrap(),
        Roster::builtin().unwrap(),
        None,
        Computer::with_every_harness(),
    )
    .unwrap();

    let (parsed, problems, report) =
        map::check_with_history(&path, dir.path(), &selector, &GodFileHistory::default()).unwrap();

    assert_eq!(problems, Vec::new());
    assert_eq!(parsed.items[0].task.breaks_down, ["src/monolith.rs"]);
    assert_eq!(
        parsed.items[0].worktree_override,
        Some(WorktreeOverride::Isolated)
    );
    assert_eq!(parsed.items[1].task.breaks_down, Vec::<String>::new());
    assert_eq!(parsed.items[1].worktree_override, None);
    let waves: Vec<(usize, &[String])> = report
        .waves
        .iter()
        .map(|w| (w.wave, w.keys.as_slice()))
        .collect();
    assert_eq!(
        waves,
        [(1, &["01".to_string()][..]), (2, &["02".to_string()][..])]
    );
}
