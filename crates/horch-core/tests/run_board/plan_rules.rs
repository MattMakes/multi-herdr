use chrono::{DateTime, Duration, Utc};
use horch_core::taskledger::contention::causes::ResourceCause;
use horch_core::taskledger::contention::git_history::{FileGitChurn, RunGitStats};
use horch_core::taskledger::contention::god_files::{GitSignal, GitSourceStatus};
use horch_core::taskledger::contention::ledger_history::LedgerFileHistory;
use horch_core::telemetry::query::run_board::plan::{
    full_map, on_the_board, plan_verdict, BoxKind, ContendedResource, TreemapGroup,
};
use horch_core::telemetry::query::run_board::types::{
    BoardParams, BoardScope, DepRow, EventRow, Fact, FileRow, PlanVerdict, ProjectHistory, RunRow,
    RunSnapshot, TaskRow, TaskState, WorkerRow, WorktreeRow,
};

const EXCLUSIVE: &str = "(exclusive task, parallel=0)";
const SHARED_CHECKOUT: &str = "(shared checkout)";

fn t0() -> DateTime<Utc> {
    horch_core::clock::parse("2026-12-01T10:00:00Z").unwrap()
}

fn at(minutes: i64) -> DateTime<Utc> {
    t0() + Duration::minutes(minutes)
}

struct Run {
    snapshot: RunSnapshot,
}

fn run(slug: &str) -> Run {
    Run {
        snapshot: RunSnapshot {
            run: RunRow {
                run_id: format!("run-{slug}"),
                project_id: "project".into(),
                project_root: "/repo".into(),
                slug: slug.into(),
                title: None,
                workspace_id: None,
                run_branch: Some(format!("fleet/{slug}")),
                remote: None,
                pr_number: None,
                pr_declined_reason: None,
                pr_merged_at: None,
                orchestrator_worker_id: None,
                status: "done".into(),
                started_at: at(0),
                ended_at: Some(at(10_000)),
            },
            tasks: Vec::new(),
            deps: Vec::new(),
            files: Vec::new(),
            workers: Vec::new(),
            worktrees: Vec::new(),
            group_members: Vec::new(),
            steps: Vec::new(),
            events: Vec::new(),
            gates: Vec::new(),
            outbox: Vec::new(),
            states: Vec::new(),
            waits: Vec::new(),
            facts: None,
            git: Fact::not_recorded("no git in this test"),
        },
    }
}

impl Run {
    fn id(&self, seq: i64) -> String {
        format!("{}:T-{seq}", self.snapshot.run.slug)
    }

    fn task(&mut self, seq: i64, title: &str, own: &[&str], created: i64, claim: (i64, i64)) {
        let task_id = self.id(seq);
        self.snapshot.tasks.push(TaskRow {
            task_id: task_id.clone(),
            seq,
            title: title.into(),
            task_file: None,
            spec_ref: None,
            primary_persona: Some("rust-developer".into()),
            work_kind: None,
            parallel: true,
            wave: None,
            worktree_mode: "worktree".into(),
            worktree_group: None,
            kind: "work".into(),
            parent_task_id: None,
            status: "done".into(),
            held_reason: None,
            attempts: 1,
            summary: None,
            has_ticket_snapshot: false,
            created_at: at(created),
            finished_at: Some(at(claim.1)),
        });
        for path in own {
            self.snapshot.files.push(FileRow {
                task_id: task_id.clone(),
                path: (*path).into(),
                mode: "own".into(),
            });
        }
        self.snapshot.workers.push(WorkerRow {
            worker_id: format!("w-{task_id}"),
            kind: "worker".into(),
            persona: Some("rust-developer".into()),
            role: None,
            task_id: Some(task_id),
            attempt: Some(1),
            status: "done".into(),
            end_reason: None,
            handoff_path: None,
            legacy_record_id: None,
            claimed_at: Some(at(claim.0)),
            ended_at: Some(at(claim.1)),
        });
    }

    fn plain(&mut self, seq: i64, own: &[&str], created: i64, claim: (i64, i64)) {
        self.task(seq, &format!("Task {seq} work"), own, created, claim);
    }

    fn block(&mut self, seq: i64, by: i64) {
        self.snapshot.deps.push(DepRow {
            task_id: self.id(seq),
            blocked_by: self.id(by),
        });
    }

    fn own(&mut self, seq: i64, path: &str) {
        let task_id = self.id(seq);
        self.snapshot.files.push(FileRow {
            task_id,
            path: path.into(),
            mode: "own".into(),
        });
    }

    fn row(&mut self, seq: i64) -> &mut TaskRow {
        let id = self.id(seq);
        self.snapshot
            .tasks
            .iter_mut()
            .find(|t| t.task_id == id)
            .unwrap()
    }

    fn changed(&mut self, seq: i64, files: &[&str]) {
        let files: Vec<(&str, u64, u64)> = files.iter().map(|f| (*f, 1, 0)).collect();
        self.landed(seq, &files);
    }

    fn landed(&mut self, seq: i64, files: &[(&str, u64, u64)]) {
        let task_id = self.id(seq);
        self.snapshot.worktrees.push(WorktreeRow {
            worktree_id: format!("wt-{task_id}"),
            task_id: Some(task_id.clone()),
            path: format!("/repo/.worktrees/T{seq}"),
            branch: format!("fleet/T{seq}"),
            status: "landed".into(),
            base_commit: None,
            landed_commit: Some(format!("commit-{seq}")),
            landed_at: Some(at(seq)),
            group_name: None,
        });
        if !matches!(self.snapshot.git, Fact::Recorded { .. }) {
            self.snapshot.git = Fact::recorded(RunGitStats::default());
        }
        let Fact::Recorded { value } = &mut self.snapshot.git else {
            unreachable!()
        };
        let churn = |added, deleted| FileGitChurn {
            lines_added: added,
            lines_deleted: deleted,
        };
        let files = files
            .iter()
            .map(|(path, added, deleted)| (path.to_string(), churn(*added, *deleted)))
            .collect();
        value.changed_by_task.insert(task_id, files);
    }

    fn verdict(&self) -> PlanVerdict {
        plan_verdict(
            &self.snapshot,
            &ProjectHistory::default(),
            &params(BoardScope::Run, 20),
        )
    }
}

fn params(scope: BoardScope, project_runs: usize) -> BoardParams {
    BoardParams {
        scope,
        project_runs,
        ..BoardParams::live(at(20_000))
    }
}

fn resource<'a>(verdict: &'a PlanVerdict, path: &str) -> &'a ContendedResource {
    verdict
        .resources
        .iter()
        .find(|r| r.path == path)
        .unwrap_or_else(|| panic!("no contended resource {path} in {:?}", verdict.resources))
}

fn tags(resource: &ContendedResource) -> Vec<ResourceCause> {
    resource.causes.iter().map(|c| c.tag).collect()
}

fn group<'a>(verdict: &'a PlanVerdict, key: &str) -> &'a TreemapGroup {
    verdict
        .treemap
        .iter()
        .find(|g| g.key == key)
        .unwrap_or_else(|| panic!("no treemap group {key}"))
}

fn five_files(prefix: &str) -> Vec<String> {
    (0..5).map(|i| format!("{prefix}/file{i}.rs")).collect()
}

fn changed_five(run: &mut Run, seq: i64) {
    let files = five_files(&format!("src{seq}"));
    let mut all: Vec<&str> = files.iter().map(String::as_str).collect();
    all.push("CHANGELOG.md");
    run.changed(seq, &all);
}

#[test]
fn concurrent_owners_of_a_file_without_diffs_are_a_shared_edit_with_exact_false_wait() {
    let mut run = run("edit");
    run.plain(1, &["lib.rs"], 0, (0, 60));
    run.plain(2, &["lib.rs"], 10, (60, 90));

    let verdict = run.verdict();

    let lib = resource(&verdict, "lib.rs");
    assert_eq!(lib.wait_s, 50 * 60);
    assert_eq!(lib.overlap_pairs, 1);
    assert_eq!(tags(lib), vec![ResourceCause::SharedEdit]);
    assert_eq!(lib.remedy, "Split the file, or run 1 task first.");
    assert_eq!(
        verdict.verdict.text,
        "1 resource and 0 exclusive or shared-checkout tasks caused 50 m of false waiting in this run."
    );
}

#[test]
fn a_file_three_flow_items_append_to_with_many_changed_files_is_an_append_collision() {
    let mut run = run("append");
    for seq in 1..=3 {
        run.plain(seq, &["CHANGELOG.md"], 0, (seq * 10, seq * 10 + 15));
        changed_five(&mut run, seq);
    }

    let changelog = resource(&run.verdict(), "CHANGELOG.md").clone();

    assert_eq!(tags(&changelog), vec![ResourceCause::AppendCollision]);
    assert_eq!(
        changelog.remedy,
        "Use fragments: 1 new file per task, merged at release."
    );
    assert!(!changelog.folder);
}

#[test]
fn a_folder_with_a_trailing_slash_and_few_changed_files_is_own_too_wide() {
    let mut run = run("wide");
    run.plain(1, &["src/"], 0, (0, 60));
    run.plain(2, &["src/"], 0, (60, 90));
    run.changed(1, &["src/a.rs"]);
    run.changed(2, &["src/b.rs", "README.md"]);

    let src = resource(&run.verdict(), "src/").clone();

    assert!(src.folder);
    assert_eq!(tags(&src), vec![ResourceCause::OwnTooWide]);
    assert_eq!(
        src.remedy,
        "Narrow Own to the exact files each task changes."
    );
}

#[test]
fn a_path_without_a_trailing_slash_is_a_folder_when_a_changed_file_lies_inside_it() {
    let mut run = run("wide-bare");
    run.plain(1, &["src"], 0, (0, 60));
    run.plain(2, &["src"], 0, (60, 90));
    run.changed(1, &["src/a.rs"]);

    let src = resource(&run.verdict(), "src").clone();

    assert!(src.folder);
    assert_eq!(tags(&src), vec![ResourceCause::OwnTooWide]);
}

fn serial_run() -> Run {
    let mut run = run("serial");
    run.plain(1, &["core.rs"], 0, (0, 30));
    run.plain(2, &["core.rs"], 0, (30, 60));
    run.plain(3, &["core.rs"], 0, (60, 100));
    run.block(2, 1);
    run.block(3, 2);
    run
}

#[test]
fn a_path_shared_along_a_blocked_by_chain_is_a_serial_chain_with_its_link_waits() {
    let verdict = serial_run().verdict();

    let core = resource(&verdict, "core.rs");
    assert_eq!(tags(core), vec![ResourceCause::SerialChain]);
    assert_eq!(
        core.remedy,
        "Break it down first, or put a contract in front of it, before the tasks that need it."
    );
    assert_eq!(core.wait_s, 0);
    let chain = &verdict.chains[0];
    assert_eq!(chain.id, "chain:0");
    assert_eq!(chain.items, vec!["T-1", "T-2", "T-3"]);
    assert_eq!(chain.shared_paths, vec!["core.rs"]);
    assert_eq!(chain.cost_s, (30 + 60) * 60);
    assert_eq!(verdict.plain_chains, 0);
}

#[test]
fn causes_keep_priority_order_and_the_remedy_follows_the_first_match() {
    let mut run = serial_run();
    for seq in 1..=3 {
        changed_five(&mut run, seq);
        run.snapshot.files.push(FileRow {
            task_id: run.id(seq),
            path: "CHANGELOG.md".into(),
            mode: "own".into(),
        });
    }

    let changelog = resource(&run.verdict(), "CHANGELOG.md").clone();

    assert_eq!(
        tags(&changelog),
        vec![ResourceCause::AppendCollision, ResourceCause::SerialChain]
    );
    assert_eq!(
        changelog.remedy,
        "Use fragments: 1 new file per task, merged at release."
    );
}

#[test]
fn a_task_with_parallel_off_makes_others_wait_on_the_exclusive_task_key() {
    let mut run = run("exclusive");
    run.plain(1, &["a.rs"], 0, (0, 60));
    run.row(1).parallel = false;
    run.plain(2, &["b.rs"], 0, (60, 90));

    let verdict = run.verdict();

    let exclusive = resource(&verdict, EXCLUSIVE);
    assert_eq!(exclusive.wait_s, 60 * 60);
    assert_eq!(tags(exclusive), vec![ResourceCause::ExclusiveTask]);
    assert_eq!(
        exclusive.remedy,
        "Drop Parallel: no (parallel=0), or give the task a narrow Own list."
    );
    assert!(verdict.resources.iter().all(|r| r.path != "a.rs"));
}

#[test]
fn tasks_in_the_shared_checkout_wait_on_each_other() {
    let mut run = run("shared");
    run.plain(1, &["a.rs"], 0, (0, 40));
    run.plain(2, &["b.rs"], 0, (40, 90));
    run.row(1).worktree_mode = "shared".into();
    run.row(2).worktree_mode = "shared".into();

    let shared = resource(&run.verdict(), SHARED_CHECKOUT).clone();

    assert_eq!(shared.wait_s, 40 * 60);
    assert_eq!(tags(&shared), vec![ResourceCause::SharedCheckout]);
    assert_eq!(
        shared.remedy,
        "Use isolated or grouped task worktrees unless large assets require shared checkout."
    );
}

fn god_file_run(owners: i64) -> Run {
    let mut run = run("god");
    for seq in 1..=owners {
        run.plain(seq, &["god.rs"], 0, (seq * 10, seq * 10 + 10));
    }
    run
}

#[test]
fn run_scope_breaks_down_a_file_that_4_tasks_of_the_run_own() {
    let three = god_file_run(3).verdict();
    let four = god_file_run(4).verdict();

    assert!(!resource(&three, "god.rs").break_down_first);
    let god = resource(&four, "god.rs");
    assert!(god.break_down_first);
    assert_eq!(god.god_file.as_ref().unwrap().current_owners, 4);
    assert!(group(&four, "(root)").boxes[0].break_down_first);
}

#[test]
fn run_scope_breaks_down_a_file_that_alone_forces_a_chain_of_3_tasks() {
    let forced = serial_run().verdict();
    let mut shared = serial_run();
    for seq in 1..=3 {
        shared.own(seq, "other.rs");
    }

    let core = resource(&forced, "core.rs").god_file.clone().unwrap();
    assert_eq!((core.chain_len, core.sole_chain_len), (3, 3));
    assert!(!resource(&shared.verdict(), "core.rs").break_down_first);
}

#[test]
fn a_god_file_is_broken_down_first_whatever_its_primary_cause() {
    let mut run = god_file_run(4);
    for seq in 1..=4 {
        run.landed(
            seq,
            &[
                ("god.rs", 3, 0),
                ("a.rs", 9, 9),
                ("b.rs", 9, 9),
                ("c.rs", 9, 9),
            ],
        );
    }

    let verdict = run.verdict();

    let god = resource(&verdict, "god.rs");
    assert_eq!(tags(god), vec![ResourceCause::AppendCollision]);
    assert!(god.break_down_first);
}

fn history_of(path: &str, git_status: GitSourceStatus) -> ProjectHistory {
    let mut history = ProjectHistory::default();
    history.god_files.ledger.window_runs = 5;
    history.god_files.ledger.files.insert(
        path.into(),
        LedgerFileHistory {
            past_owners: 5,
            past_runs: 5,
            past_waits: 2,
            past_conflicts: 0,
        },
    );
    history.god_files.git.status = git_status;
    history.god_files.git.files.insert(
        path.into(),
        GitSignal {
            git_task_branches: 10,
            git_runs: 5,
            lines_added: 250,
            lines_deleted: 50,
            git_net_growth_lines: 200,
            exists_at_head: true,
            current_lines: Some(900),
        },
    );
    history
}

#[test]
fn project_scope_breaks_down_a_file_on_its_ledger_and_git_history() {
    let mut run = run("quiet");
    run.plain(1, &["lib.rs"], 0, (0, 60));
    let verdict = |scope, status| {
        let history = history_of("lib.rs", status);
        plan_verdict(&run.snapshot, &history, &params(scope, 20))
    };

    let project = verdict(BoardScope::Project, GitSourceStatus::Available);
    let without_git = verdict(BoardScope::Project, GitSourceStatus::NotAGitRepo);
    let this_run = verdict(BoardScope::Run, GitSourceStatus::Available);

    let god = resource(&project, "lib.rs").god_file.clone().unwrap();
    assert_eq!(god.ledger.past_owners, 5);
    assert_eq!(god.git.git_net_growth_lines, 200);
    assert!(without_git.resources.is_empty());
    assert!(this_run.resources.is_empty());
}

#[test]
fn cancelled_tasks_own_nothing_on_the_plan() {
    let mut run = god_file_run(4);
    run.row(4).status = "cancelled".into();

    let verdict = run.verdict();

    let god = resource(&verdict, "god.rs");
    assert_eq!(god.flow_items, 3);
    assert!(!god.break_down_first);
}

#[test]
fn a_file_with_large_edits_is_no_append_collision() {
    let mut run = run("edits");
    for seq in 1..=3 {
        run.plain(seq, &["lib.rs"], 0, (seq * 10, seq * 10 + 15));
        run.landed(
            seq,
            &[
                ("lib.rs", 40, 20),
                ("a.rs", 1, 0),
                ("b.rs", 1, 0),
                ("c.rs", 1, 0),
            ],
        );
    }

    let verdict = run.verdict();

    assert_eq!(
        tags(resource(&verdict, "lib.rs")),
        vec![ResourceCause::SharedEdit]
    );
}

fn contended_run(slug: &str, start: i64) -> RunSnapshot {
    let mut run = run(slug);
    run.snapshot.run.started_at = at(start);
    run.plain(1, &["lib.rs"], start, (start, start + 60));
    run.plain(2, &["lib.rs"], start, (start + 60, start + 90));
    run.snapshot
}

#[test]
fn project_scope_sums_a_resource_over_recent_runs_and_names_each_run() {
    let current = contended_run("now", 1000);
    let history = ProjectHistory {
        runs: vec![contended_run("before", 0)],
        ..ProjectHistory::default()
    };

    let project = plan_verdict(&current, &history, &params(BoardScope::Project, 20));
    let single = plan_verdict(&current, &history, &params(BoardScope::Run, 20));
    let capped = plan_verdict(&current, &history, &params(BoardScope::Project, 1));

    let lib = resource(&project, "lib.rs");
    assert_eq!(lib.wait_s, 2 * 3600);
    assert_eq!(lib.overlap_pairs, 2);
    assert_eq!(lib.runs, vec!["before", "now"]);
    assert_eq!(project.project_runs, 2);
    assert_eq!(
        project.verdict.text,
        "1 resource and 0 exclusive or shared-checkout tasks caused 2 h of false waiting across the last 2 runs of this project."
    );
    assert_eq!(resource(&single, "lib.rs").wait_s, 3600);
    assert_eq!(resource(&capped, "lib.rs").runs, vec!["now"]);
}

fn fan_out_run() -> Run {
    let mut run = run("fan");
    run.plain(1, &["src/"], 0, (0, 30));
    for (seq, name) in [(2, "alpha"), (3, "beta"), (4, "gamma")] {
        run.task(
            seq,
            &format!("Write skill {name}"),
            &["src/x.rs"],
            0,
            (30, 50),
        );
        run.block(seq, 1);
    }
    run.plain(5, &["src/x.rs"], 0, (50, 70));
    for seq in 2..=4 {
        run.block(5, seq);
    }
    run
}

#[test]
fn serial_chains_join_fan_out_groups_and_keep_the_more_specific_shared_path() {
    let verdict = fan_out_run().verdict();

    let chain = &verdict.chains[0];
    assert_eq!(chain.items, vec!["T-1", "G1", "T-5"]);
    assert_eq!(chain.links[0].shared_paths, vec!["src/x.rs"]);
    assert_eq!(chain.links[0].wait_s, 30 * 60);
    assert_eq!(chain.links[1].wait_s, 50 * 60);
    assert_eq!(chain.cost_s, 80 * 60);
}

#[test]
fn chains_sharing_no_path_count_as_plain_and_the_longest_chain_is_kept() {
    let mut run = run("plain");
    run.plain(1, &["a.rs"], 0, (0, 10));
    run.plain(2, &["b.rs"], 0, (10, 20));
    run.plain(3, &["c.rs"], 0, (20, 30));
    run.plain(4, &["d.rs"], 0, (0, 5));
    run.block(2, 1);
    run.block(3, 2);

    let verdict = run.verdict();

    assert!(verdict.chains.is_empty());
    assert_eq!(verdict.plain_chains, 1);
    assert_eq!(verdict.longest_chain, vec![run.id(1), run.id(2), run.id(3)]);
}

fn dense_dag(own: impl Fn(i64) -> String) -> Run {
    let mut run = run("dense");
    let width = 3;
    let layers = 12;
    for layer in 0..layers {
        for column in 0..width {
            let seq = layer * width + column + 1;
            run.plain(seq, &[&own(seq)], 0, (layer * 10, layer * 10 + 10));
            if layer > 0 {
                for blocker in 0..width {
                    run.block(seq, (layer - 1) * width + blocker + 1);
                }
            }
        }
    }
    run
}

#[test]
fn a_dense_dag_stops_at_the_expansion_cap_and_keeps_the_top_100_chains() {
    let run = dense_dag(|_| "x.rs".into());

    let verdict = run.verdict();

    assert_eq!(verdict.chains.len(), 100);
    assert_eq!(verdict.chains[99].id, "chain:99");
}

#[test]
fn a_dense_dag_of_531441_paths_counts_fewer_than_10000_plain_chains() {
    let run = dense_dag(|seq| format!("f{seq}.rs"));

    let verdict = run.verdict();

    assert!(verdict.chains.is_empty());
    assert!(
        (100..10_000).contains(&verdict.plain_chains),
        "{}",
        verdict.plain_chains
    );
}

fn treemap_run() -> Run {
    let mut run = run("map");
    let mut seq = 0;
    let mut own = |run: &mut Run, path: &str| {
        seq += 1;
        run.plain(seq, &[path], 0, (0, 10));
    };
    for i in 1..=16 {
        own(&mut run, &format!("skills/a{i:02}.md"));
    }
    for name in ["z1", "z2", "z3"] {
        own(&mut run, &format!("skills/{name}/graph/"));
    }
    own(&mut run, "skills/zz/one.txt");
    own(&mut run, "skills/zzz.json");
    run
}

#[test]
fn a_treemap_group_keeps_16_boxes_then_groups_by_shape_and_folds_the_rest() {
    let verdict = treemap_run().verdict();

    let skills = group(&verdict, "skills/");
    let kinds: Vec<BoxKind> = skills.boxes.iter().map(|b| b.kind).collect();
    assert_eq!(kinds.len(), 18);
    assert!(kinds[..16].iter().all(|k| *k == BoxKind::Resource));
    assert_eq!(skills.boxes[16].kind, BoxKind::Shape);
    assert_eq!(skills.boxes[16].path, "skills/*/graph/");
    assert_eq!(skills.boxes[16].members, 3);
    assert_eq!(skills.boxes[16].weight, 1);
    assert_eq!(skills.boxes[17].kind, BoxKind::Other);
    assert_eq!(skills.boxes[17].label, "+2 other paths");
    assert_eq!(skills.boxes[17].members, 2);
    assert_eq!(skills.boxes[17].weight, 1);
    assert_eq!(skills.weight, 18);
}

fn folding_run() -> Run {
    let mut run = run("fold");
    run.plain(1, &["src/lib.rs"], 0, (0, 60));
    run.plain(2, &["src/lib.rs"], 0, (60, 90));
    for (seq, file) in (3..).zip(["a", "b", "c", "d", "e"]) {
        run.plain(seq, &[&format!("src/{file}.rs")], 0, (0, 10));
    }
    for (seq, file) in (8..).zip(["a", "b", "c", "d"]) {
        run.plain(seq, &[&format!("docs/{file}.md")], 0, (0, 10));
    }
    run
}

#[test]
fn plan_folding_dims_quiet_groups_and_caps_the_fold_box_at_the_hot_weight() {
    let verdict = folding_run().verdict();

    let src = group(&verdict, "src/");
    assert_eq!(src.weight, 7);
    assert_eq!(src.folded.hot, vec!["src/lib.rs"]);
    let fold = src.folded.fold.as_ref().unwrap();
    assert_eq!((fold.weight, fold.count), (2.0, 5));
    assert_eq!(src.folded.weight, 4.0);
    assert_eq!(src.boxes[0].area, 2f64.sqrt());

    let docs = group(&verdict, "docs/");
    assert!(docs.folded.hot.is_empty());
    assert!((docs.folded.weight - 0.2).abs() < 1e-9);
}

fn live_mix_run() -> Run {
    let mut run = run("live");
    run.snapshot.run.status = "active".into();
    run.snapshot.run.ended_at = None;
    run.plain(1, &["src/lib.rs"], 0, (0, 10));
    run.plain(2, &["src/lib.rs"], 0, (10, 20));
    run.plain(3, &["src/lib.rs"], 0, (20, 30));
    let running = run.row(2);
    running.status = "running".into();
    running.finished_at = None;
    running.attempts = 2;
    let queued = run.row(3);
    queued.status = "queued".into();
    queued.finished_at = None;
    run
}

#[test]
fn a_map_box_carries_the_live_task_mix_and_the_share_of_tasks_with_a_friction_sign() {
    let verdict = live_mix_run().verdict();

    let lib = &group(&verdict, "src/").boxes[0];
    let mix: Vec<(TaskState, usize)> = lib.mix.iter().map(|(s, n)| (*s, *n)).collect();
    assert_eq!(
        mix,
        vec![
            (TaskState::Queued, 1),
            (TaskState::Running, 1),
            (TaskState::Done, 1)
        ]
    );
    assert!((lib.friction_share - 1.0 / 3.0).abs() < 1e-9);
}

#[test]
fn a_failed_step_event_is_a_friction_sign() {
    let mut run = live_mix_run();
    run.row(2).attempts = 1;
    run.snapshot.events.push(EventRow {
        event_id: 1,
        at: at(15),
        task_id: Some(run.id(3)),
        worker_id: None,
        kind: "step_failed".into(),
        text: "check".into(),
        mail_id: None,
    });

    let verdict = run.verdict();

    let lib = &group(&verdict, "src/").boxes[0];
    assert!((lib.friction_share - 1.0 / 3.0).abs() < 1e-9);
}

#[test]
fn a_resource_box_is_labelled_with_its_last_path_segment_and_keeps_its_full_path() {
    let verdict = treemap_run().verdict();

    let skills = group(&verdict, "skills/");
    assert_eq!(skills.boxes[0].label, "a01.md");
    assert_eq!(skills.boxes[0].path, "skills/a01.md");
}

#[test]
fn a_folder_box_is_labelled_with_its_last_folder_name() {
    let mut run = run("folder");
    run.plain(1, &["crates/horch/ui/"], 0, (0, 10));

    let verdict = run.verdict();

    assert_eq!(group(&verdict, "crates/").boxes[0].label, "ui/");
}

#[test]
fn a_project_scope_cause_names_no_chain_of_another_run() {
    let current = contended_run("now", 1000);
    let mut before = run("before");
    before.plain(1, &["lib.rs"], 0, (0, 30));
    before.plain(2, &["lib.rs"], 0, (30, 60));
    before.plain(3, &["lib.rs"], 0, (60, 100));
    before.block(2, 1);
    before.block(3, 2);
    let history = ProjectHistory {
        runs: vec![before.snapshot],
        ..ProjectHistory::default()
    };

    let project = plan_verdict(&current, &history, &params(BoardScope::Project, 20));

    let lib = resource(&project, "lib.rs");
    assert!(!tags(lib).contains(&ResourceCause::SerialChain), "{lib:?}");
    assert!(project.chains.is_empty());
}

#[test]
fn the_board_keeps_the_top_resources_and_counts_the_rest() {
    let mut run = run("many");
    for file in 0..30 {
        let seq = file * 2 + 1;
        let path = format!("src/f{file:02}.rs");
        run.plain(seq, &[&path], 0, (0, 10 + file));
        run.plain(seq + 1, &[&path], 0, (10 + file, 100));
    }

    let full = run.verdict();
    let board = on_the_board(full.clone());

    assert_eq!(full.resources.len(), 30);
    assert_eq!(board.resources_total, 30);
    assert_eq!(board.resources.len(), 20);
    assert_eq!(board.resources[..], full.resources[..20]);
    assert_eq!(board.resources[0].path, "src/f29.rs");
}

#[test]
fn project_scope_lists_a_god_test_file_that_no_task_declared_before_every_wait() {
    let mut run = run("waits");
    run.plain(1, &["src/lib.rs"], 0, (0, 30));
    run.plain(2, &["src/lib.rs"], 0, (30, 60));
    let changed_by = |git_task_branches| GitSignal {
        git_task_branches,
        exists_at_head: true,
        current_lines: Some(4441),
        ..GitSignal::default()
    };
    let mut history = ProjectHistory::default();
    history.god_files.git.status = GitSourceStatus::Available;
    history.god_files.git.files.extend([
        ("tests/taskledger.rs".to_string(), changed_by(8)),
        ("tests/quiet_table.rs".to_string(), changed_by(2)),
    ]);
    let paths = |scope| -> Vec<String> {
        let verdict = plan_verdict(&run.snapshot, &history, &params(scope, 20));
        verdict.resources.into_iter().map(|r| r.path).collect()
    };

    assert_eq!(
        paths(BoardScope::Project),
        ["tests/taskledger.rs", "src/lib.rs"]
    );
    assert_eq!(paths(BoardScope::Run), ["src/lib.rs"]);
}

fn one_wait_on_three_paths() -> Run {
    let mut run = run("union");
    let own = ["a.rs", "b.rs", "c.rs"];
    run.plain(1, &own, 0, (0, 60));
    run.row(1).parallel = false;
    run.plain(2, &own, 0, (60, 90));
    run
}

#[test]
fn the_verdict_total_counts_each_waiting_task_second_once_over_all_resources() {
    let verdict = one_wait_on_three_paths().verdict();

    assert_eq!(resource(&verdict, "a.rs").wait_s, 3600);
    assert_eq!(resource(&verdict, EXCLUSIVE).wait_s, 3600);
    assert_eq!(verdict.false_wait_s, 3600);
    assert_eq!(
        verdict.verdict.text,
        "3 resources and 1 exclusive or shared-checkout task caused 1 h of false waiting in this run."
    );
}

#[test]
fn a_short_false_wait_reads_in_minutes_not_in_tenths_of_an_hour() {
    let mut run = run("short");
    run.plain(1, &["lib.rs"], 0, (0, 2));
    run.plain(2, &["lib.rs"], 0, (2, 5));

    let verdict = run.verdict();

    assert_eq!(
        verdict.verdict.text,
        "1 resource and 0 exclusive or shared-checkout tasks caused 2 m of false waiting in this run."
    );
}

#[test]
fn cause_evidence_is_the_text_of_the_map_check() {
    let mut run = run("evidence");
    run.plain(1, &["src/lib.rs"], 0, (0, 60));
    run.plain(2, &["src/"], 0, (60, 90));
    run.plain(3, &["src/lib.rs"], 0, (90, 95));
    run.row(3).parallel = false;

    let verdict = run.verdict();

    let evidence = |path: &str| resource(&verdict, path).causes[0].evidence.clone();
    assert_eq!(evidence("src/lib.rs"), "2 owners");
    assert_eq!(evidence(EXCLUSIVE), "1 task");
    assert_eq!(verdict.false_wait_s, 150 * 60);
}

#[test]
fn a_root_file_is_drawn_in_the_root_group_and_not_in_its_own_column() {
    let mut run = run("root");
    run.plain(1, &["CHANGELOG.md"], 0, (0, 10));
    run.plain(2, &["justfile"], 0, (0, 10));
    run.plain(3, &["docs/a.md"], 0, (0, 10));

    let verdict = run.verdict();

    let keys: Vec<&str> = verdict.treemap.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, vec!["(root)", "docs/"]);
    let root: Vec<&str> = group(&verdict, "(root)")
        .boxes
        .iter()
        .map(|b| b.path.as_str())
        .collect();
    assert_eq!(root, vec!["CHANGELOG.md", "justfile"]);
}

#[test]
fn a_box_label_is_the_shortest_unique_suffix_of_its_path() {
    let mut run = run("labels");
    let paths = [
        "skills/a/graph/",
        "skills/b/graph/",
        "crates/a/graph/",
        "docs/readme.md",
    ];
    for (seq, path) in (1..).zip(paths) {
        run.plain(seq, &[path], 0, (0, 10));
    }

    let verdict = run.verdict();

    let label = |key: &str, path: &str| {
        group(&verdict, key)
            .boxes
            .iter()
            .find(|b| b.path == path)
            .map(|b| b.label.clone())
            .unwrap()
    };
    assert_eq!(label("skills/", "skills/a/graph/"), "skills/a/graph/");
    assert_eq!(label("skills/", "skills/b/graph/"), "b/graph/");
    assert_eq!(label("crates/", "crates/a/graph/"), "crates/a/graph/");
    assert_eq!(label("docs/", "docs/readme.md"), "readme.md");
}

#[test]
fn the_full_map_draws_every_resource_without_shape_or_other_boxes() {
    let run = treemap_run();

    let map = full_map(
        &run.snapshot,
        &ProjectHistory::default(),
        &params(BoardScope::Run, 20),
    );

    let skills = map.treemap.iter().find(|g| g.key == "skills/").unwrap();
    assert_eq!(skills.boxes.len(), 21);
    assert!(skills.boxes.iter().all(|b| b.kind == BoxKind::Resource));
    assert_eq!(skills.weight, 21);
}
