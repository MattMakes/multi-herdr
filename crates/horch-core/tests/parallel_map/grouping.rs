use std::collections::BTreeMap;

use horch_core::taskledger::contention::grouping::{
    propose_worktree_groups, GroupOverlapError, GroupingResult, GroupingTask, IsolatedTaskNote,
    ProposedGroup, WorktreeGroupJudgement, WorktreeOverride, WorktreeSummary, MAX_GROUP_SIZE,
};

const NO_SIBLING: &str = "no disjoint sibling in same wave/blocker bucket";
const NOT_CLEAN: &str = "check requires full workspace or clean tree";

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn task(key: &str, wave: usize, blockers: &[&str], own: &[&str]) -> GroupingTask {
    GroupingTask {
        key: key.into(),
        wave,
        blockers: strings(blockers),
        own: strings(own),
        parallel: true,
        is_report: false,
        is_fan_out: false,
        check: Some("cargo test -p horch-core --test all parallel_map::".into()),
        breaks_down: Vec::new(),
        worktree_override: None,
    }
}

fn break_down(key: &str, path: &str) -> GroupingTask {
    GroupingTask {
        breaks_down: strings(&[path]),
        ..task(key, 1, &[], &[path])
    }
}

fn in_group(name: &str, task: GroupingTask) -> GroupingTask {
    GroupingTask {
        worktree_override: Some(WorktreeOverride::Group(name.into())),
        ..task
    }
}

fn propose(tasks: &[GroupingTask]) -> GroupingResult {
    propose_worktree_groups(tasks, &BTreeMap::new())
}

fn members(result: &GroupingResult) -> Vec<(&str, Vec<&str>)> {
    result
        .groups
        .iter()
        .map(|group| {
            let keys = group.member_keys.iter().map(String::as_str).collect();
            (group.name.as_str(), keys)
        })
        .collect()
}

fn isolated(result: &GroupingResult) -> Vec<(&str, &str)> {
    result
        .isolated
        .iter()
        .map(|note| (note.key.as_str(), note.reason.as_str()))
        .collect()
}

fn monolith_split(split_files: &[&str]) -> Vec<GroupingTask> {
    let mut tasks = vec![break_down("01", "src/monolith.rs")];
    for (index, file) in split_files.iter().enumerate() {
        tasks.push(task(&format!("{:02}", index + 2), 2, &["01"], &[file]));
    }
    tasks
}

#[test]
fn tasks_that_a_break_down_unblocks_share_one_worktree() {
    let tasks = monolith_split(&[
        "src/monolith/a.rs",
        "src/monolith/b.rs",
        "src/monolith/c.rs",
        "src/monolith/d.rs",
    ]);

    assert_eq!(
        propose(&tasks),
        GroupingResult {
            groups: vec![ProposedGroup {
                name: "monolith-split".into(),
                is_explicit: false,
                wave: 2,
                blockers: strings(&["01"]),
                member_keys: strings(&["02", "03", "04", "05"]),
                worktrees_saved: 3,
                own_overlaps: 0,
                judgement: None,
            }],
            isolated: vec![IsolatedTaskNote {
                key: "01".into(),
                reason: "Breaks down `src/monolith.rs` — runs alone first".into(),
            }],
            errors: Vec::new(),
            summary: WorktreeSummary {
                worktrees_total: 2,
                worktree_using_tasks: 5,
                worktree_groups_count: 1,
                grouped_tasks_count: 4,
                isolated_tasks_count: 1,
                workers_per_worktree: 2.5,
                worktrees_saved: 3,
            },
        }
    );
    assert_eq!(propose(&tasks[1..]).summary.workers_per_worktree, 4.0);
}

#[test]
fn a_bucket_over_the_cap_splits_by_module_whatever_the_task_order() {
    let mut tasks = monolith_split(&[
        "src/monolith/x/a.rs",
        "src/monolith/y/a.rs",
        "src/monolith/x/b.rs",
        "src/monolith/y/b.rs",
        "src/monolith/x/c.rs",
        "src/monolith/y/c.rs",
    ]);
    let result = propose(&tasks);

    assert_eq!(
        members(&result),
        [
            ("monolith-split", vec!["02", "04", "06"]),
            ("monolith-split-2", vec!["03", "05", "07"]),
        ]
    );
    tasks.reverse();
    assert_eq!(propose(&tasks), result);
}

#[test]
fn no_split_exceeds_the_cap_or_leaves_a_task_alone() {
    for count in 2..=17 {
        let files: Vec<String> = (0..count).map(|i| format!("src/m/{i:02}.rs")).collect();
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let result = propose(&monolith_split(&files));

        let sizes: Vec<usize> = result.groups.iter().map(|g| g.member_keys.len()).collect();
        assert_eq!(sizes.iter().sum::<usize>(), count, "{sizes:?}");
        assert!(
            sizes.iter().all(|size| (2..=MAX_GROUP_SIZE).contains(size)),
            "{sizes:?}"
        );
    }
}

#[test]
fn an_ineligible_task_stays_isolated_and_says_why() {
    let base = || task("03", 1, &[], &["src/c.rs"]);
    let with_check = |check: &str| GroupingTask {
        check: Some(check.into()),
        ..base()
    };
    let cases = [
        (
            GroupingTask {
                breaks_down: strings(&["src/c.rs"]),
                ..base()
            },
            "Breaks down `src/c.rs` — runs alone first",
        ),
        (
            GroupingTask {
                is_report: true,
                ..base()
            },
            "report / no tracked Own files",
        ),
        (
            GroupingTask {
                own: Vec::new(),
                ..base()
            },
            "report / no tracked Own files",
        ),
        (
            GroupingTask {
                parallel: false,
                ..base()
            },
            "Parallel: no",
        ),
        (with_check("HORCH_REQUIRE_GIT=1 just gate"), NOT_CLEAN),
        (with_check("bash ./scripts/phase-gate.sh"), NOT_CLEAN),
        (
            with_check("cargo fmt --all --check && cargo test --locked --workspace"),
            NOT_CLEAN,
        ),
        (
            with_check("HORCH_BLESS=1 cargo test -p horch-core"),
            NOT_CLEAN,
        ),
        (task("03", 2, &["02"], &["src/c.rs"]), NO_SIBLING),
        (task("03", 1, &["T-9"], &["src/c.rs"]), NO_SIBLING),
        (task("03", 1, &[], &["src/a.rs", "src/b.rs"]), NO_SIBLING),
    ];
    for (excluded, reason) in cases {
        let result = propose(&[
            task("01", 1, &[], &["src/a.rs"]),
            task("02", 1, &[], &["src/b.rs"]),
            excluded.clone(),
        ]);

        assert_eq!(members(&result)[0].1, ["01", "02"], "{excluded:?}");
        assert_eq!(isolated(&result), [("03", reason)], "{excluded:?}");
        assert_eq!(result.errors, Vec::new(), "{excluded:?}");
    }
}

#[test]
fn a_narrow_check_beside_a_workspace_format_check_can_share() {
    let check = "cargo fmt --all --check && cargo test -p horch-core --test all grouping::";
    let tasks = ["src/a.rs", "src/b.rs"].map(|own| GroupingTask {
        check: Some(check.into()),
        ..task(own, 1, &[], &[own])
    });

    assert_eq!(members(&propose(&tasks))[0].1, ["src/a.rs", "src/b.rs"]);
}

#[test]
fn overlapping_tasks_land_in_different_groups() {
    let result = propose(&[
        task("01", 1, &[], &["src/a/"]),
        task("02", 1, &[], &["src/a/x.rs"]),
        task("03", 1, &[], &["src/b.rs"]),
        task("04", 1, &[], &["src/b.rs"]),
    ]);

    let groups: Vec<Vec<&str>> = members(&result).into_iter().map(|(_, keys)| keys).collect();
    assert_eq!(groups, [["01", "03"], ["02", "04"]]);
}

#[test]
fn a_report_uses_no_worktree() {
    let report = GroupingTask {
        is_report: true,
        ..task("01", 1, &[], &[])
    };

    let result = propose(&[report]);

    assert_eq!(isolated(&result), [("01", "report / no tracked Own files")]);
    assert_eq!(result.summary, WorktreeSummary::default());
}

#[test]
fn a_fan_out_uses_no_worktree_and_joins_no_group() {
    let fan_out = GroupingTask {
        is_fan_out: true,
        ..task("01", 1, &[], &["tickets/parts/MAP.md"])
    };
    let sibling = task("02", 1, &[], &["src/a.rs"]);

    let computed = propose(&[fan_out.clone(), sibling.clone()]);
    let explicit = propose(&[in_group("pair", fan_out), in_group("pair", sibling)]);

    assert_eq!(members(&computed), []);
    assert_eq!(computed.summary.worktrees_total, 1);
    assert_eq!(
        explicit.errors[0].problem,
        "Worktree group `pair`: 01 cannot share a worktree: Fan-out: other tickets replace it"
    );
}

#[test]
fn blocker_order_does_not_separate_siblings() {
    let result = propose(&[
        task("03", 2, &["01", "02"], &["src/a.rs"]),
        task("04", 2, &["02", "01"], &["src/b.rs"]),
    ]);

    assert_eq!(members(&result)[0].1, ["03", "04"]);
    assert_eq!(result.groups[0].blockers, ["01", "02"]);
}

#[test]
fn a_computed_name_comes_from_the_common_path_or_the_wave() {
    let name_of = |first: &str, second: &str| {
        let result = propose(&[task("01", 1, &[], &[first]), task("02", 1, &[], &[second])]);
        result.groups[0].name.clone()
    };

    assert_eq!(
        name_of("src/Task_Ledger/a.rs", "src/Task_Ledger/b.rs"),
        "src-task-ledger"
    );
    assert_eq!(name_of("docs/a.md", "src/b.rs"), "wave-1-group-1");
    assert_eq!(name_of("shared/a.rs", "shared/b.rs"), "shared-2");
    assert_eq!(
        name_of(
            "crates/horch-core/src/telemetry/query/run_board/a.rs",
            "crates/horch-core/src/telemetry/query/run_board/b.rs"
        ),
        "horch-core-src-telemetry-query-run-board"
    );
    let long = "x".repeat(60);
    assert_eq!(
        name_of(&format!("{long}/a.rs"), &format!("{long}/b.rs")),
        "x".repeat(40)
    );
}

#[test]
fn a_computed_name_never_repeats_an_explicit_one() {
    let mut tasks = monolith_split(&["src/m/a.rs", "src/m/b.rs", "src/m/c.rs", "src/m/d.rs"]);
    for index in [1, 2] {
        tasks[index] = in_group("monolith-split", tasks[index].clone());
    }

    assert_eq!(
        members(&propose(&tasks)),
        [
            ("monolith-split", vec!["02", "03"]),
            ("monolith-split-2", vec!["04", "05"]),
        ]
    );
}

#[test]
fn worktree_isolated_takes_a_task_out_with_its_written_reason() {
    let mut tasks = monolith_split(&["src/m/a.rs", "src/m/b.rs", "src/m/c.rs", "src/m/d.rs"]);
    tasks[3].worktree_override = Some(WorktreeOverride::Isolated);
    tasks[4].worktree_override = Some(WorktreeOverride::Isolated);
    let judgements = BTreeMap::from([(
        "isolated 04".to_string(),
        WorktreeGroupJudgement::Isolated {
            keys: strings(&["04"]),
            reason: "It unblocks 09 early".into(),
        },
    )]);

    let result = propose_worktree_groups(&tasks, &judgements);

    assert_eq!(members(&result), [("monolith-split", vec!["02", "03"])]);
    assert_eq!(
        isolated(&result)[1..],
        [
            ("04", "It unblocks 09 early"),
            ("05", "explicit Worktree: isolated"),
        ]
    );
    assert_eq!(result.summary.worktrees_total, 4);
}

#[test]
fn worktree_shared_uses_no_new_worktree() {
    let mut tasks = monolith_split(&["src/m/a.rs", "src/m/b.rs", "src/m/c.rs"]);
    tasks[3].worktree_override = Some(WorktreeOverride::Shared);

    let result = propose(&tasks);

    assert_eq!(members(&result), [("monolith-split", vec!["02", "03"])]);
    assert_eq!(isolated(&result).len(), 1);
    assert_eq!(result.summary.worktree_using_tasks, 3);
    assert_eq!(result.summary.worktrees_total, 2);
}

#[test]
fn an_explicit_group_keeps_its_name_and_a_broad_check() {
    let broad = GroupingTask {
        check: Some("just gate".into()),
        ..task("02", 1, &[], &["docs/b.md"])
    };
    let result = propose(&[
        in_group("my-grp", task("01", 1, &[], &["src/a.rs"])),
        in_group("my-grp", broad),
        in_group("lonely", task("03", 1, &[], &["src/c.rs"])),
    ]);

    assert_eq!(members(&result), [("my-grp", vec!["01", "02"])]);
    assert!(result.groups[0].is_explicit);
    assert_eq!(
        isolated(&result),
        [("03", "only member of explicit group `lonely`")]
    );
    assert_eq!(result.errors, Vec::new());
}

fn refusal(keys: &[&str], paths: &[&str], problem: &str) -> GroupOverlapError {
    GroupOverlapError {
        group: "my-grp".into(),
        keys: strings(keys),
        paths: strings(paths),
        problem: problem.into(),
    }
}

#[test]
fn an_unsafe_explicit_group_is_refused_with_its_details() {
    let good = task("01", 1, &[], &["src/a/x.rs", "src/z.rs"]);
    let other = || task("02", 1, &[], &["src/b.rs"]);
    let cases = [
        (
            task("02", 1, &[], &["src/a/", "src/z.rs"]),
            refusal(
                &["01", "02"],
                &["src/a/", "src/a/x.rs", "src/z.rs"],
                "Worktree group `my-grp`: 01 and 02 overlap in Own: `src/a/`, `src/a/x.rs`, `src/z.rs`",
            ),
        ),
        (
            GroupingTask {
                parallel: false,
                ..other()
            },
            refusal(
                &["02"],
                &[],
                "Worktree group `my-grp`: 02 cannot share a worktree: Parallel: no",
            ),
        ),
        (
            GroupingTask {
                breaks_down: strings(&["src/b.rs"]),
                ..other()
            },
            refusal(
                &["02"],
                &["src/b.rs"],
                "Worktree group `my-grp`: 02 cannot share a worktree: Breaks down `src/b.rs` — runs alone first",
            ),
        ),
        (
            GroupingTask {
                is_report: true,
                ..other()
            },
            refusal(
                &["02"],
                &[],
                "Worktree group `my-grp`: 02 cannot share a worktree: report / no tracked Own files",
            ),
        ),
        (
            GroupingTask {
                own: Vec::new(),
                ..other()
            },
            refusal(
                &["02"],
                &[],
                "Worktree group `my-grp`: 02 cannot share a worktree: report / no tracked Own files",
            ),
        ),
        (
            task("02", 2, &["00"], &["src/b.rs"]),
            refusal(
                &["01", "02"],
                &[],
                "Worktree group `my-grp`: members need the same wave and blockers: 01 (wave 1, blocked by none), 02 (wave 2, blocked by 00)",
            ),
        ),
        (
            task("02", 1, &["T-9"], &["src/b.rs"]),
            refusal(
                &["01", "02"],
                &[],
                "Worktree group `my-grp`: members need the same wave and blockers: 01 (wave 1, blocked by none), 02 (wave 1, blocked by T-9)",
            ),
        ),
    ];
    for (unsafe_task, expected) in cases {
        let result = propose(&[
            in_group("my-grp", good.clone()),
            in_group("my-grp", unsafe_task),
        ]);

        assert_eq!(result.errors, [expected]);
        assert_eq!(members(&result), []);
        assert_eq!(
            isolated(&result),
            [
                ("01", "explicit group `my-grp` is refused"),
                ("02", "explicit group `my-grp` is refused"),
            ]
        );
    }
}

#[test]
fn unjudged_groups_come_first_and_are_no_error() {
    let tasks = [
        task("01", 1, &[], &["src/a/x.rs"]),
        task("02", 1, &[], &["src/a/y.rs"]),
        task("03", 2, &["01"], &["src/b/x.rs"]),
        task("04", 2, &["01"], &["src/b/y.rs"]),
        task("05", 3, &["03"], &["src/c/x.rs"]),
        task("06", 3, &["03"], &["src/c/y.rs"]),
    ];
    let judgement = |keys: &[&str], reason: &str| WorktreeGroupJudgement::Group {
        keys: strings(keys),
        reason: reason.into(),
    };
    let judgements = BTreeMap::from([
        ("src-a".to_string(), judgement(&["01", "02"], "Same end")),
        (
            "renamed".to_string(),
            judgement(&["04", "03"], "Same tests"),
        ),
    ]);

    let result = propose_worktree_groups(&tasks, &judgements);

    let judged: Vec<(&str, Option<&str>)> = result
        .groups
        .iter()
        .map(|group| (group.name.as_str(), group.judgement.as_deref()))
        .collect();
    assert_eq!(
        judged,
        [
            ("src-c", None),
            ("src-a", Some("Same end")),
            ("src-b", Some("Same tests")),
        ]
    );
    assert_eq!(result.errors, Vec::new());
}
