use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use horch_core::roster::Roster;
use horch_core::routing::runs_on::Computer;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::contention::git_history::GodFileHistory;
use horch_core::taskledger::contention::god_files::{GitSignal, GitSourceStatus};
use horch_core::taskledger::contention::ledger_history::LedgerFileHistory;
use horch_core::taskledger::map::report::{
    render_add_map_judgement_summary, render_parallelism_report, ParallelismReport,
};
use horch_core::taskledger::map::{self, Map, Problem, Selector};
use horch_core::taskledger::model::WorktreeMode;
use serde_json::{json, Value};

const MONOLITH: &str = "src/monolith.rs";

struct Ticket {
    key: &'static str,
    blocked_by: &'static str,
    wave: &'static str,
    parallel: &'static str,
    kind: &'static str,
    fields: &'static str,
}

const FEATURE: Ticket = Ticket {
    key: "",
    blocked_by: "",
    wave: "",
    parallel: "yes",
    kind: "feature",
    fields: "",
};

struct Project {
    dir: tempfile::TempDir,
    map: PathBuf,
}

struct Checked {
    map: Map,
    problems: Vec<Problem>,
    report: ParallelismReport,
}

fn bundled_selector() -> &'static Selector {
    static SELECTOR: OnceLock<Selector> = OnceLock::new();
    SELECTOR.get_or_init(|| {
        Selector::new(
            SkillCatalog::bundled().unwrap(),
            Roster::builtin().unwrap(),
            None,
            Computer::with_every_harness(),
        )
        .unwrap()
    })
}

fn check(map: &Path, project_root: &Path, history: &GodFileHistory) -> Checked {
    let (map, problems, report) =
        map::check_with_history(map, project_root, bundled_selector(), history).unwrap();
    Checked {
        map,
        problems,
        report,
    }
}

impl Project {
    fn with(tickets: &[Ticket], judgements: &str) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let mut table = "| # | Title | Blocked by | Wave |\n|---|---|---|---|\n".to_string();
        for t in tickets {
            let key = t.key;
            table += &format!(
                "| {key} | [Task {key}]({key}-t.md) | {} | {} |\n",
                t.blocked_by, t.wave
            );
            let text = format!(
                "# {key}: Task {key}\n\n<!-- horch-ticket: 1 -->\n\
                 **Persona:** primary `opus` · **Parallel:** {}\n**Kind:** {}\n\
                 **Check:** `cargo test -p app task`\n{}\n",
                t.parallel, t.kind, t.fields
            );
            std::fs::write(dir.path().join(format!("{key}-t.md")), text).unwrap();
        }
        let map = dir.path().join("MAP.md");
        std::fs::write(&map, format!("# Map\n\n{table}\n{judgements}")).unwrap();
        Project { dir, map }
    }

    fn check(&self, history: &GodFileHistory) -> Checked {
        check(&self.map, self.dir.path(), history)
    }

    fn queued(&self) -> Map {
        map::read_with_history(
            &self.map,
            self.dir.path(),
            bundled_selector(),
            &GodFileHistory::default(),
        )
        .unwrap()
    }
}

impl Checked {
    fn text(&self) -> String {
        render_parallelism_report(&self.report)
    }

    fn json(&self) -> Value {
        serde_json::to_value(&self.report).unwrap()
    }

    fn assert_accepted(&self) {
        assert_eq!(self.problems, Vec::new());
    }
}

fn contended(paths: &[&str]) -> GodFileHistory {
    let mut history = GodFileHistory::default();
    history.ledger.window_runs = 20;
    history.git.status = GitSourceStatus::Available;
    for path in paths {
        history.ledger.files.insert(
            path.to_string(),
            LedgerFileHistory {
                past_owners: 18,
                past_runs: 6,
                past_waits: 4,
                past_conflicts: 5,
            },
        );
        history.git.files.insert(
            path.to_string(),
            GitSignal {
                git_task_branches: 12,
                git_runs: 7,
                lines_added: 1100,
                lines_deleted: 78,
                git_net_growth_lines: 1022,
                exists_at_head: true,
                current_lines: Some(5183),
            },
        );
    }
    history
}

fn section<'a>(text: &'a str, title: &str) -> Vec<&'a str> {
    text.lines()
        .skip_while(|line| !line.starts_with(&format!("  {title}")))
        .skip(1)
        .take_while(|line| line.starts_with("    "))
        .map(str::trim_start)
        .collect()
}

fn before_the_break_down() -> Project {
    let step = |key, blocked_by, wave| Ticket {
        key,
        blocked_by,
        wave,
        fields: "**Own:** `src/monolith.rs`",
        ..FEATURE
    };
    Project::with(
        &[
            step("01", "", "1"),
            step("02", "01", "2"),
            step("03", "02", "3"),
            step("04", "03", "4"),
        ],
        "",
    )
}

fn after_the_break_down() -> Project {
    let part = |key, fields| Ticket {
        key,
        blocked_by: "01",
        wave: "2",
        fields,
        ..FEATURE
    };
    Project::with(
        &[
            Ticket {
                key: "01",
                wave: "1",
                kind: "refactor",
                fields: "**Own:** `src/monolith.rs`\n**Breaks down:** `src/monolith.rs`",
                ..FEATURE
            },
            part("02", "**Own:** `src/monolith/a.rs`"),
            part("03", "**Own:** `src/monolith/b.rs`"),
            part("04", "**Own:** `src/monolith/c.rs`"),
            part("05", "**Own:** `src/monolith/d.rs`"),
        ],
        "## God files\n\n\
         - `src/monolith.rs`: break down (in 01) — 4 tasks need 4 parts of it.\n\n\
         ## Worktree groups\n\n\
         - group monolith-split: 02, 03, 04, 05 — They finish 1 split together.\n",
    )
}

#[test]
fn a_chain_on_1_file_is_queued_with_evidence_and_no_parallel_work() {
    let before = before_the_break_down().check(&contended(&[MONOLITH]));
    let text = before.text();

    before.assert_accepted();
    assert_eq!(
        text.lines().skip(1).take(3).collect::<Vec<_>>(),
        [
            "  Parallel ratio: 1.00x (1.00x without false waits) | 4 tasks across 4 rounds (4 waves)",
            "  False waits: 0 tasks (0 Own overlap, 0 exclusive) | Conflict risk (parked worktrees): 4 tasks (0 unblocked overlap pairs)",
            "  Worktrees: 4 worktrees for 4 tasks (1.00 workers/worktree; 0 saved vs 1-per-task) | 0 groups (0 tasks), 4 isolated",
        ]
    );
    assert_eq!(
        section(&text, "God-file evidence"),
        [
            "- src/monolith.rs | judgement: no written judgement yet",
            "source map: 4 tasks (01, 02, 03, 04), longest shared chain 4 (4 forced solely by this file)",
            "source ledger (last 20 runs): 18 tasks across 6 runs, 4 waits, 5 landing conflicts",
            "source git (last 20 runs): 12 task branches across 7 runs, +1022 net lines (5183 lines now)",
            "suggested break-down shape: Kind: refactor | Breaks down: `src/monolith.rs` | Own: `src/monolith.rs` + split files | blocks 01, 02, 03, 04",
        ]
    );
}

#[test]
fn a_break_down_puts_more_workers_on_fewer_worktrees() {
    let before = before_the_break_down()
        .check(&contended(&[MONOLITH]))
        .json();
    let after = after_the_break_down().check(&contended(&[MONOLITH]));
    let (text, after_json) = (after.text(), after.json());

    after.assert_accepted();
    assert_eq!(before["effective_parallel_ratio"], json!(1.0));
    assert_eq!(after_json["effective_parallel_ratio"], json!(2.5));
    assert_eq!(before["worktree_summary"]["worktrees_total"], json!(4));
    assert_eq!(
        after_json["worktree_summary"],
        json!({
            "worktrees_total": 2,
            "worktree_using_tasks": 5,
            "worktree_groups_count": 1,
            "grouped_tasks_count": 4,
            "isolated_tasks_count": 1,
            "workers_per_worktree": 2.5,
            "worktrees_saved": 3,
        })
    );
    assert_eq!(after_json["waves"][1]["workers_per_worktree"], json!(4.0));
    assert_eq!(after_json["serial_chains"], json!([]));
    assert_eq!(after_json["false_waits"]["total"], json!(0));
    assert_eq!(
        section(&text, "God-file evidence"),
        [
            "- src/monolith.rs | judgement: break down (in 01) - 4 tasks need 4 parts of it.",
            "source map: 0 tasks, longest shared chain 0 (0 forced solely by this file) | source ledger (last 20 runs): 18 tasks across 6 runs, 4 waits, 5 landing conflicts | source git (last 20 runs): 12 task branches across 7 runs, +1022 net lines (5183 lines now)",
        ]
    );
    assert_eq!(
        section(&text, "Worktree groups"),
        [
            "- group monolith-split (Wave 2, 4 tasks -> 1 worktree, saves 3): 02, 03, 04, 05 | blockers: 01 | Own overlaps: 0 | judgement: They finish 1 split together.",
            "isolated (1): 01 (Breaks down `src/monolith.rs` - runs alone first)",
        ]
    );
}

fn placement(map: &Map) -> Vec<(&str, WorktreeMode, Option<&str>)> {
    map.items
        .iter()
        .map(|item| {
            let task = &item.task;
            (
                item.key.as_str(),
                task.worktree_mode,
                task.worktree_group.as_deref(),
            )
        })
        .collect()
}

#[test]
fn queueing_puts_the_tasks_of_a_computed_group_in_1_worktree() {
    let split = Some("monolith-split");
    assert_eq!(
        placement(&after_the_break_down().queued()),
        [
            ("1", WorktreeMode::Worktree, None),
            ("2", WorktreeMode::Group, split),
            ("3", WorktreeMode::Group, split),
            ("4", WorktreeMode::Group, split),
            ("5", WorktreeMode::Group, split),
        ]
    );
}

#[test]
fn queueing_keeps_an_isolated_and_a_shared_checkout_override() {
    let own = |key, fields| Ticket {
        key,
        fields,
        ..FEATURE
    };
    let project = Project::with(
        &[
            own("01", "**Own:** `src/a.rs`\n**Worktree:** isolated"),
            own("02", "**Own:** `src/b.rs`\n**Worktree:** shared"),
            own("03", "**Own:** `src/c.rs`"),
            own("04", "**Own:** `src/d.rs`"),
        ],
        "",
    );
    assert_eq!(
        placement(&project.queued()),
        [
            ("1", WorktreeMode::Worktree, None),
            ("2", WorktreeMode::Shared, None),
            ("3", WorktreeMode::Group, Some("src")),
            ("4", WorktreeMode::Group, Some("src")),
        ]
    );
}

fn map_with_every_finding() -> Project {
    let first = |key, fields| Ticket {
        key,
        wave: "1",
        fields,
        ..FEATURE
    };
    Project::with(
        &[
            first("01", "**Own:** `src/big.rs`"),
            Ticket {
                blocked_by: "01",
                wave: "2",
                ..first("02", "**Own:** `src/big.rs`")
            },
            Ticket {
                blocked_by: "02, T-9",
                wave: "2",
                ..first("03", "**Own:** `src/big.rs`")
            },
            first("04", "**Own:** `docs/guide.md`, `src/side.rs`"),
            first("05", "**Own:** `docs/guide.md`"),
            Ticket {
                parallel: "no",
                ..first("06", "**Own:** `src/gate.rs`")
            },
            Ticket {
                kind: "report",
                ..first("07", "")
            },
            first("08", "**Own:** `assets/a.png`\n**Worktree:** shared"),
            first("09", "**Own:** `assets/b.png`\n**Worktree:** shared"),
        ],
        "## God files\n\n- `docs/guide.md`: leave — The 2 edits are small.\n",
    )
}

const EVERY_FINDING: &str = "\
Parallelism report:
  Parallel ratio: 1.80x (3.00x without false waits) | 9 tasks across 5 rounds (3 waves)
  False waits: 3 tasks (1 Own overlap, 1 exclusive, 1 shared checkout) | Conflict risk (parked worktrees): 5 tasks (1 unblocked overlap pair)
  Worktrees: 5 worktrees for 6 tasks (1.20 workers/worktree; 1 saved vs 1-per-task) | 1 group (2 tasks), 4 isolated
  Waves:
    Wave 1: 7 tasks (4 concurrent, 3 false waits, 3 worktrees [wave-1-group-1: 2 tasks]) - 01, 04, 05, 06, 07, 08, 09
    Wave 2: 1 task (1 concurrent, 0 false waits, 1 worktree) - 02
    Wave 3: 1 task (1 concurrent, 0 false waits, 1 worktree) - 03
    note: 03 says Wave 2, but its blockers put it in Wave 3
    note: 03 also waits for T-9, outside this map
  God-file evidence (judgement for ticket-writer, orchestrator, operator):
    - src/big.rs | judgement: no written judgement yet
      source map: 3 tasks (01, 02, 03), longest shared chain 3 (3 forced solely by this file)
      source ledger (last 20 runs): 0 tasks across 0 runs, 0 waits, 0 landing conflicts
      source git (last 20 runs): 0 task branches across 0 runs, +0 net lines
      suggested break-down shape: Kind: refactor | Breaks down: `src/big.rs` | Own: `src/big.rs` + split files | blocks 01, 02, 03
    - docs/guide.md | judgement: leave - The 2 edits are small.
      source map: 2 tasks (04, 05), longest shared chain 1 (1 forced solely by this file) | source ledger (last 20 runs): 18 tasks across 6 runs, 4 waits, 5 landing conflicts | source git (last 20 runs): 12 task branches across 7 runs, +1022 net lines (5183 lines now)
  God-file watch (1 task in map): src/side.rs (04)
  Worktree groups (more workers on fewer worktrees):
    - group wave-1-group-1 (Wave 1, 2 tasks -> 1 worktree, saves 1): 01, 04 | blockers: none | Own overlaps: 0 | judgement: no written judgement yet
    isolated (4): 02 (no disjoint sibling in same wave/blocker bucket), 03 (no disjoint sibling in same wave/blocker bucket), 05 (no disjoint sibling in same wave/blocker bucket), 06 (Parallel: no)
    no new worktree (3): 07 (Kind: report), 08 (Worktree: shared), 09 (Worktree: shared)
  Serial chains sharing a resource:
    - 01 -> 02 -> 03 | shared: src/big.rs (2 of 2 links)
    remedy: Break it down first, or put a contract in front of it, before the tasks that need it.
    chains with no shared Own path: 0
  Hotspots (3+ tasks):
    - src/big.rs: 3 tasks (01, 02, 03) | 3 owners; shared on a link of a chain of 3 or more tasks | remedy: Break it down first, or put a contract in front of it, before the tasks that need it.
  Exclusive tasks:
    - 06: Task 06
    remedy: Drop Parallel: no (parallel=0), or give the task a narrow Own list.
  Unblocked Own overlaps:
    - 04 and 05: docs/guide.md
";

#[test]
fn a_report_shows_each_finding_in_its_own_section() {
    let checked = map_with_every_finding().check(&contended(&["docs/guide.md", "src/side.rs"]));

    checked.assert_accepted();
    assert_eq!(checked.text(), EVERY_FINDING);
}

#[test]
fn the_same_map_gives_the_same_bytes_from_another_folder() {
    let history = contended(&["docs/guide.md"]);
    let rendered = || {
        let checked = map_with_every_finding().check(&history);
        let json = serde_json::to_string_pretty(&checked.report).unwrap();
        (checked.text(), json)
    };
    assert_eq!(rendered(), rendered());
}

#[test]
fn a_map_with_no_finding_says_none_in_each_section() {
    let only = Ticket {
        key: "01",
        wave: "1",
        fields: "**Own:** `src/a.rs`",
        ..FEATURE
    };
    let checked = Project::with(&[only], "").check(&GodFileHistory::default());

    checked.assert_accepted();
    assert_eq!(
        checked.text(),
        "\
Parallelism report:
  Parallel ratio: 1.00x (1.00x without false waits) | 1 task across 1 round (1 wave)
  False waits: 0 tasks (0 Own overlap, 0 exclusive) | Conflict risk (parked worktrees): 0 tasks (0 unblocked overlap pairs)
  Worktrees: 1 worktree for 1 task (1.00 workers/worktree; 0 saved vs 1-per-task) | 0 groups (0 tasks), 1 isolated
  Waves:
    Wave 1: 1 task (1 concurrent, 0 false waits, 1 worktree) - 01
  God-file evidence (judgement for ticket-writer, orchestrator, operator):
    none
  Worktree groups (more workers on fewer worktrees):
    none
    isolated (1): 01 (no disjoint sibling in same wave/blocker bucket)
  Serial chains sharing a resource:
    none
    chains with no shared Own path: 0
  Hotspots (3+ tasks):
    none
  Exclusive tasks:
    none
  Unblocked Own overlaps:
    none
"
    );
}

#[test]
fn the_queue_summary_shows_each_file_and_group_beside_its_judgement() {
    let unjudged = before_the_break_down().check(&GodFileHistory::default());
    assert_eq!(
        render_add_map_judgement_summary(&unjudged.report),
        "\
God-file evidence (judgement for ticket-writer, orchestrator, operator):
  - src/monolith.rs | judgement: no written judgement yet | source map: 4 tasks (01, 02, 03, 04), longest shared chain 4 (4 forced solely by this file)
Worktree groups (more workers on fewer worktrees):
  none
"
    );
    let judged = after_the_break_down().check(&GodFileHistory::default());
    assert_eq!(
        render_add_map_judgement_summary(&judged.report),
        "\
God-file evidence (judgement for ticket-writer, orchestrator, operator):
  - src/monolith.rs | judgement: break down (in 01) - 4 tasks need 4 parts of it. | source map: 0 tasks, longest shared chain 0 (0 forced solely by this file)
Worktree groups (more workers on fewer worktrees):
  - group monolith-split (Wave 2, 4 tasks -> 1 worktree, saves 3): 02, 03, 04, 05 | blockers: 01 | Own overlaps: 0 | judgement: They finish 1 split together.
"
    );
}

fn owners_of_the_monolith(keys: &[&'static str]) -> Project {
    let tickets: Vec<Ticket> = keys
        .iter()
        .map(|key| Ticket {
            key,
            fields: "**Own:** `src/monolith.rs`",
            ..FEATURE
        })
        .collect();
    Project::with(&tickets, "")
}

#[test]
fn a_file_with_contended_history_is_evidence_from_2_owners_and_a_watch_line_for_1() {
    let history = contended(&[MONOLITH]);

    let two = owners_of_the_monolith(&["01", "02"]).check(&history);
    two.assert_accepted();
    assert_eq!(
        section(&two.text(), "God-file evidence")[0],
        "- src/monolith.rs | judgement: no written judgement yet"
    );

    let one = owners_of_the_monolith(&["01"]).check(&history);
    one.assert_accepted();
    assert_eq!(section(&one.text(), "God-file evidence"), ["none"]);
    assert!(one
        .text()
        .contains("\n  God-file watch (1 task in map): src/monolith.rs (01)\n"));
}

#[test]
fn the_git_source_says_why_its_numbers_are_missing_or_partial() {
    let git_line = |status| {
        let mut history = contended(&[]);
        history.git.status = status;
        let text = before_the_break_down().check(&history).text();
        section(&text, "God-file evidence")[3].to_string()
    };
    assert_eq!(
        git_line(GitSourceStatus::NotAGitRepo),
        "source git: unavailable (not a git repository)"
    );
    assert_eq!(
        git_line(GitSourceStatus::AllCommitsMissing),
        "source git: unavailable (git has no landed commit of the last 20 runs)"
    );
    assert_eq!(
        git_line(GitSourceStatus::Partial {
            missing_runs: 1,
            missing_commits: 3,
            timed_out_runs: 0,
        }),
        "source git (last 20 runs, partial: 1 run missing, 3 commits missing, 0 runs timed out): 0 task branches across 0 runs, +0 net lines"
    );
}

#[test]
fn a_break_down_names_the_owners_that_do_not_wait_for_it() {
    let project = Project::with(
        &[
            Ticket {
                key: "01",
                kind: "refactor",
                fields: "**Own:** `src/monolith.rs`\n**Breaks down:** `src/monolith.rs`",
                ..FEATURE
            },
            Ticket {
                key: "02",
                blocked_by: "01",
                fields: "**Own:** `src/other.rs`",
                ..FEATURE
            },
            Ticket {
                key: "03",
                blocked_by: "02",
                fields: "**Own:** `src/monolith.rs`",
                ..FEATURE
            },
            Ticket {
                key: "04",
                fields: "**Own:** `src/monolith.rs`",
                ..FEATURE
            },
        ],
        "",
    );
    let checked = project.check(&GodFileHistory::default());

    checked.assert_accepted();
    let text = checked.text();
    let evidence = section(&text, "God-file evidence");
    assert_eq!(
        evidence[0],
        "- src/monolith.rs | judgement: break down (in 01)"
    );
    assert_eq!(
        evidence[2],
        "owners that do not wait for the break-down: 04"
    );
}

#[test]
fn a_task_that_owns_the_folder_of_a_file_counts_as_its_owner() {
    let own = |key, blocked_by, fields| Ticket {
        key,
        blocked_by,
        fields,
        ..FEATURE
    };
    let project = Project::with(
        &[
            own("01", "", "**Own:** `src/graph/` (new module)"),
            own("02", "01", "**Own:** `src/graph/mod.rs`"),
            own("03", "02", "**Own:** `src/graph/mod.rs`, `src/extra.rs`"),
            own("04", "03", "**Own:** `src/graph/mod.rs`, `src/extra.rs`"),
        ],
        "",
    );
    let text = project.check(&GodFileHistory::default()).text();

    assert_eq!(
        section(&text, "God-file evidence")[1],
        "source map: 4 tasks (01, 02, 03, 04), longest shared chain 4 (3 forced solely by this file)"
    );
}

fn refusals(tickets: &[Ticket]) -> Vec<String> {
    let checked = Project::with(tickets, "").check(&GodFileHistory::default());
    assert!(checked.text().starts_with("Parallelism report:\n"));
    checked.problems.iter().map(Problem::to_string).collect()
}

#[test]
fn an_explicit_group_with_overlapping_own_is_refused_and_still_reported() {
    let member = |key| Ticket {
        key,
        fields: "**Own:** `src/a.rs`\n**Worktree:** grp",
        ..FEATURE
    };
    assert_eq!(
        refusals(&[member("01"), member("02")]),
        ["01-t.md:8: Worktree group `grp`: 01 and 02 overlap in Own: `src/a.rs`"]
    );
}

#[test]
fn a_ticket_that_cannot_share_a_worktree_is_refused_once() {
    let break_down = Ticket {
        key: "01",
        kind: "refactor",
        fields: "**Own:** `src/a.rs`\n**Breaks down:** `src/a.rs`\n**Worktree:** grp",
        ..FEATURE
    };
    let not_parallel = Ticket {
        key: "01",
        parallel: "no",
        fields: "**Own:** `src/a.rs`\n**Worktree:** grp",
        ..FEATURE
    };
    let report = Ticket {
        key: "01",
        kind: "report",
        fields: "**Worktree:** grp",
        ..FEATURE
    };
    for (ticket, line, why) in [
        (break_down, "01-t.md:9: ", "has a Breaks down field"),
        (not_parallel, "01-t.md:8: ", "says Parallel: no"),
        (report, "01-t.md:7: ", "report / no tracked Own files"),
    ] {
        let found = refusals(&[ticket]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with(line) && found[0].contains(why),
            "{found:?}"
        );
    }
}

fn past_run(name: &str) -> Checked {
    let map = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parallel_map")
        .join(name)
        .join("MAP.md");
    check(
        &map,
        tempfile::tempdir().unwrap().path(),
        &GodFileHistory::default(),
    )
}

fn ticket_files(checked: &Checked) -> Vec<&str> {
    let files = checked.map.items.iter().map(|item| &item.task.task_file);
    files.map(|file| file.rsplit('/').next().unwrap()).collect()
}

fn assert_past_run(name: &str, tickets: &[&str], expected_report: &str) {
    let checked = past_run(name);
    checked.assert_accepted();
    assert_eq!(ticket_files(&checked), tickets);
    assert_eq!(checked.text(), expected_report);
    assert!(expected_report.is_ascii());
    assert_eq!(checked.json(), past_run(name).json());
}

#[test]
fn the_persona_skill_graph_run_shows_its_2_chains_and_its_2_god_files() {
    assert_past_run(
        "persona-skill-graph",
        &[
            "01.md", "02.md", "03.md", "04.md", "05.md", "06.md", "07.md", "08.md", "09.md",
            "10.md", "11.md", "12.md", "13.md", "14.md", "15.md", "16.md", "17.md",
        ],
        include_str!("../fixtures/parallel_map/persona-skill-graph/report.txt"),
    );
}

#[test]
fn the_bm25_run_shows_the_mutation_tests_file_that_made_it_serial() {
    assert_past_run(
        "bm25",
        &[
            "01.md", "09.md", "10.md", "11.md", "12.md", "02.md", "04.md", "05.md", "03.md",
            "07.md", "06.md", "08.md",
        ],
        include_str!("../fixtures/parallel_map/bm25/report.txt"),
    );
}

fn four_small_tickets(judgements: &str) -> Project {
    let own = |key, fields| Ticket {
        key,
        fields,
        ..FEATURE
    };
    Project::with(
        &[
            own("01", "**Own:** `src/a.rs`"),
            own("02", "**Own:** `src/b.rs`"),
            own("03", "**Own:** `src/c.rs`"),
            own("04", "**Own:** `src/d.rs`"),
        ],
        &format!("## Worktree groups\n\n{judgements}"),
    )
}

#[test]
fn a_written_group_and_a_written_isolation_win_over_the_computed_group() {
    let project = four_small_tickets(
        "- group api: 01, 03 — They serve 1 end.\n\
         - isolated (02, 04): each one unblocks a different ticket.\n",
    );
    let checked = project.check(&GodFileHistory::default());

    checked.assert_accepted();
    assert_eq!(
        section(&checked.text(), "Worktree groups"),
        [
            "- group api (Wave 1, 2 tasks -> 1 worktree, saves 1): 01, 03 | blockers: none | Own overlaps: 0 | judgement: They serve 1 end.",
            "written: group api (01, 03) | computed: group src (01, 02, 03, 04)",
            "- isolated 02, 04 | judgement: each one unblocks a different ticket.",
            "written: isolated 02, 04 | computed: group src (01, 02, 03, 04)",
        ]
    );
    assert_eq!(
        checked.json()["worktree_summary"]["worktrees_total"],
        json!(3)
    );
    assert_eq!(
        placement(&project.queued()),
        [
            ("1", WorktreeMode::Group, Some("api")),
            ("2", WorktreeMode::Worktree, None),
            ("3", WorktreeMode::Group, Some("api")),
            ("4", WorktreeMode::Worktree, None),
        ]
    );
}

#[test]
fn a_ticket_in_an_isolated_note_leaves_the_written_group_that_also_names_it() {
    let project = four_small_tickets(
        "- group all: 01, 02, 03, 04 — They are small.\n\
         - isolated (04): it is slow.\n",
    );
    let text = project.check(&GodFileHistory::default()).text();

    assert_eq!(
        section(&text, "Worktree groups"),
        [
            "- group all (Wave 1, 3 tasks -> 1 worktree, saves 2): 01, 02, 03 | blockers: none | Own overlaps: 0 | judgement: They are small.",
            "written: group all (01, 02, 03, 04) | computed: group src (01, 02, 03, 04) | used: group all (01, 02, 03), isolated 04",
            "- isolated 04 | judgement: it is slow.",
            "written: isolated 04 | computed: group src (01, 02, 03, 04)",
        ]
    );
}

#[test]
fn every_note_is_shown_also_when_it_names_no_ticket_of_the_map() {
    let project = four_small_tickets(
        "- group src: 1, 02, 03, #4 — They serve 1 end.\n\
         - group gone: 08, 09 — They left the map.\n\
         - isolated (07): it left the map too.\n\
         - keep the groups small\n",
    );
    let checked = project.check(&GodFileHistory::default());

    checked.assert_accepted();
    assert_eq!(
        section(&checked.text(), "Worktree groups"),
        [
            "- group src (Wave 1, 4 tasks -> 1 worktree, saves 3): 01, 02, 03, 04 | blockers: none | Own overlaps: 0 | judgement: They serve 1 end.",
            "- group gone (08, 09) | names no ticket of this map | judgement: They left the map.",
            "- isolated 07 | names no ticket of this map | judgement: it left the map too.",
            "- note that is not a judgement: keep the groups small",
        ]
    );
}

#[test]
fn a_note_names_the_tickets_that_are_not_in_the_map() {
    let project = four_small_tickets("- isolated (01, 09): they are slow.\n");
    let text = project.check(&GodFileHistory::default()).text();

    assert_eq!(
        section(&text, "Worktree groups")[1..],
        [
            "- isolated 01, 09 | not in this map: 09 | judgement: they are slow.",
            "written: isolated 01, 09 | computed: group src (01, 02, 03, 04)",
        ]
    );
}

#[test]
fn a_written_group_that_cannot_share_a_worktree_is_information_and_not_an_error() {
    let own = |key, fields| Ticket {
        key,
        fields,
        ..FEATURE
    };
    let project = Project::with(
        &[
            own("01", "**Own:** `src/a.rs`"),
            own("02", "**Own:** `src/a.rs`"),
        ],
        "## Worktree groups\n\n- group pair: 01, 02 — They serve 1 end.\n",
    );
    let checked = project.check(&GodFileHistory::default());

    checked.assert_accepted();
    assert_eq!(
        section(&checked.text(), "Worktree groups"),
        [
            "- group pair (01, 02) | judgement: They serve 1 end.",
            "written: group pair (01, 02) | computed: isolated 01, 02 | used: isolated 01, 02 (Worktree group `pair`: 01 and 02 overlap in Own: `src/a.rs`)",
            "isolated (2): 01 (no disjoint sibling in same wave/blocker bucket), 02 (no disjoint sibling in same wave/blocker bucket)",
        ]
    );
    let alone = WorktreeMode::Worktree;
    assert_eq!(
        placement(&project.queued()),
        [("1", alone, None), ("2", alone, None)]
    );
}

#[test]
fn the_worktree_field_of_a_ticket_wins_over_a_note() {
    let own = |key, fields| Ticket {
        key,
        fields,
        ..FEATURE
    };
    let project = Project::with(
        &[
            own("01", "**Own:** `src/a.rs`\n**Worktree:** pair"),
            own("02", "**Own:** `src/b.rs`\n**Worktree:** pair"),
        ],
        "## Worktree groups\n\n- isolated (02): it is slow.\n",
    );
    let text = project.check(&GodFileHistory::default()).text();

    assert_eq!(
        section(&text, "Worktree groups")[1..],
        [
            "- isolated 02 | judgement: it is slow.",
            "written: isolated 02 | computed: group pair (01, 02) | used: group pair (01, 02)",
        ]
    );
}

#[test]
fn a_judgement_of_2_files_is_printed_once_with_the_numbers_of_each_file() {
    let project = Project::with(
        &[Ticket {
            key: "01",
            fields: "**Own:** `src/a.rs`, `src/b.rs`",
            ..FEATURE
        }],
        "## God files\n\n- `src/a.rs`, `src/b.rs`: leave — The 2 files stay small.\n",
    );
    let checked = project.check(&GodFileHistory::default());
    let numbers = "source map: 1 task (01), longest shared chain 1 (1 forced solely by this file)";

    assert_eq!(
        section(&checked.text(), "God-file evidence"),
        [
            "- src/a.rs, src/b.rs | judgement: leave - The 2 files stay small.".to_string(),
            format!("src/a.rs: {numbers} | source ledger: no past runs | source git: unavailable (not a git repository)"),
            format!("src/b.rs: {numbers} | source ledger: no past runs | source git: unavailable (not a git repository)"),
        ]
    );
    assert!(
        render_add_map_judgement_summary(&checked.report).starts_with(&format!(
            "God-file evidence (judgement for ticket-writer, orchestrator, operator):\n  \
         - src/a.rs, src/b.rs | judgement: leave - The 2 files stay small.\n    \
         src/a.rs: {numbers}\n    src/b.rs: {numbers}\n"
        ))
    );
}

#[test]
fn the_parallel_map_run_shows_each_of_its_8_worktree_notes() {
    assert_past_run(
        "parallel-map",
        &[
            "01.md", "02.md", "03.md", "04.md", "05.md", "06.md", "07.md", "08.md", "09.md",
            "10.md", "11.md", "12.md", "13.md", "14.md", "15.md", "16.md", "17.md", "18.md",
            "19.md", "20.md", "21.md", "22.md", "23.md",
        ],
        include_str!("../fixtures/parallel_map/parallel-map/report.txt"),
    );
}
