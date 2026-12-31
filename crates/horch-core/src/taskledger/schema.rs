use std::path::{Path, PathBuf};

use crate::clock::civil::{NaiveDateTime, Utc};
use anyhow::{bail, Context, Result};
use rusqlite::Connection;

use super::model::*;
use super::step_back;
use super::store::begin_write;
use crate::workspace::paneshell::PaneShell;

struct Migration {
    adds: &'static str,
    apply: fn(&Connection) -> Result<()>,
    breaks_schema: bool,
    breaks_meaning: Option<&'static str>,
    #[cfg(test)]
    loosens_worker_check: bool,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        adds: "the gate defaults, the review loops and the polling indexes",
        apply: |conn| Ok(conn.execute_batch(V16)?),
        breaks_schema: false,
        breaks_meaning: Some(
            "an older horch ignores a review loop and starts the tasks that wait for it",
        ),
        #[cfg(test)]
        loosens_worker_check: false,
    },
    Migration {
        adds: "project roots and orchestrators without a run",
        apply: migrate_v17,
        breaks_schema: false,
        breaks_meaning: Some(
            "an older importer cannot map a worktree claim of a taskless orchestrator",
        ),
        #[cfg(test)]
        loosens_worker_check: true,
    },
];

const VERSION_BEFORE_THE_LIST: i64 = 15;

pub const VERSION: i64 = VERSION_BEFORE_THE_LIST + MIGRATIONS.len() as i64;

pub const FLOOR: i64 = version_of_the_last_break();

pub(super) const NO_FLOOR: i64 = 0;

const fn version_of_the_last_break() -> i64 {
    let mut listed = MIGRATIONS.len();
    while listed > 0 {
        let migration = &MIGRATIONS[listed - 1];
        if migration.breaks_schema || migration.breaks_meaning.is_some() {
            break;
        }
        listed -= 1;
    }
    VERSION_BEFORE_THE_LIST + listed as i64
}

fn native(expr: &str) -> String {
    format!("CHECK (origin = 'import' OR ({expr}))")
}

fn origin_columns() -> String {
    format!(
        "origin TEXT NOT NULL DEFAULT 'native' {},\n    import_raw_id INTEGER",
        Origin::check("origin")
    )
}

fn projects() -> String {
    r#"CREATE TABLE projects (
    project_id TEXT PRIMARY KEY,
    root TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);"#
    .to_string()
}

fn runs_table() -> String {
    let origin = origin_columns();
    format!(
        r#"CREATE TABLE runs (
    run_id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(project_id),
    slug TEXT NOT NULL,
    orchestrator_worker_id TEXT,
    workspace_id TEXT,
    base_branch TEXT,
    run_branch TEXT,
    remote TEXT,
    pr_number INTEGER,
    pr_url TEXT,
    finish_steps TEXT NOT NULL DEFAULT '[]',
    check_every_s INTEGER NOT NULL DEFAULT 600,
    stall_rounds INTEGER NOT NULL DEFAULT 3,
    heartbeat_every_s INTEGER NOT NULL DEFAULT 30,
    heartbeat_stale_s INTEGER NOT NULL DEFAULT 120,
    timer_tolerance_s INTEGER NOT NULL DEFAULT 60,
    watchdog_pid INTEGER,
    watchdog_started INTEGER,
    watchdog_checkin_at TEXT,
    status TEXT NOT NULL {run_status},
    {origin},
    started_at TEXT NOT NULL,
    ended_at TEXT
);"#,
        run_status = RunStatus::check("status"),
    )
}

const V1_WORKTREE_MODE: &str = "CHECK (worktree_mode IN ('shared', 'worktree'))";

fn tasks_table() -> String {
    let origin = origin_columns();
    format!(
        r#"CREATE TABLE tasks (
    task_id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    seq INTEGER NOT NULL,
    title TEXT NOT NULL,
    task_file TEXT,
    issue_url TEXT,
    spec_ref TEXT,
    primary_persona TEXT,
    fallback_persona TEXT,
    claimable_by TEXT,
    fallback_reason TEXT,
    phase TEXT,
    parallel INTEGER NOT NULL DEFAULT 1 CHECK (parallel IN (0, 1)),
    priority INTEGER NOT NULL DEFAULT 100,
    wave INTEGER,
    worktree_mode TEXT NOT NULL DEFAULT 'worktree' {worktree_mode},
    land_check TEXT,
    kind TEXT NOT NULL DEFAULT 'work' {task_kind},
    parent_task_id TEXT REFERENCES tasks(task_id),
    status TEXT NOT NULL {task_status},
    attempts INTEGER NOT NULL DEFAULT 0,
    current_worker_id TEXT,
    summary TEXT,
    {origin},
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    finished_at TEXT,
    UNIQUE (run_id, seq),
    {task_file_rule},
    {persona_rule},
    {claimable_rule}
);"#,
        worktree_mode = V1_WORKTREE_MODE,
        task_kind = TaskKind::check("kind"),
        task_status = TaskStatus::check("status"),
        task_file_rule = native("task_file IS NOT NULL"),
        persona_rule = native("primary_persona IS NOT NULL"),
        claimable_rule = native("claimable_by IS NOT NULL"),
    )
}

fn task_deps() -> String {
    r#"CREATE TABLE task_deps (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    blocked_by TEXT NOT NULL REFERENCES tasks(task_id),
    PRIMARY KEY (task_id, blocked_by),
    CHECK (task_id <> blocked_by)
);"#
    .to_string()
}

fn task_files() -> String {
    format!(
        r#"CREATE TABLE task_files (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    path TEXT NOT NULL,
    mode TEXT NOT NULL {file_mode},
    PRIMARY KEY (task_id, path, mode)
);"#,
        file_mode = FileMode::check("mode"),
    )
}

fn workers_table() -> String {
    let origin = origin_columns();
    format!(
        r#"CREATE TABLE workers (
    worker_id TEXT PRIMARY KEY,
    run_id TEXT REFERENCES runs(run_id),
    kind TEXT NOT NULL DEFAULT 'worker' {worker_kind},
    persona TEXT,
    role TEXT,
    harness TEXT,
    model TEXT,
    effort TEXT,
    host TEXT,
    workspace_id TEXT,
    pane_id TEXT,
    supervisor_pid INTEGER,
    supervisor_started INTEGER,
    agent_pid INTEGER,
    agent_started INTEGER,
    previous_worker_id TEXT REFERENCES workers(worker_id),
    resumed_from_session TEXT,
    session_id TEXT,
    transcript_path TEXT,
    legacy_record_id TEXT,
    last_checkin_at TEXT,
    last_progress_at TEXT,
    last_progress_source TEXT {progress_source},
    stall_rounds INTEGER NOT NULL DEFAULT 0,
    task_id TEXT REFERENCES tasks(task_id),
    attempt INTEGER,
    status TEXT NOT NULL {worker_status},
    exit_code INTEGER,
    end_reason TEXT,
    summary TEXT,
    {origin},
    spawned_at TEXT,
    started_at TEXT,
    claimed_at TEXT,
    ended_at TEXT,
    {worker_rule}
);

CREATE UNIQUE INDEX workers_one_working_per_task
    ON workers(task_id) WHERE status = 'working';"#,
        worker_kind = WorkerKind::check("kind"),
        progress_source = ProgressSource::check("last_progress_source"),
        worker_status = WorkerStatus::check("status"),
        worker_rule = native("run_id IS NOT NULL AND persona IS NOT NULL AND host IS NOT NULL"),
    )
}

fn checks_table() -> String {
    format!(
        r#"CREATE TABLE checks (
    check_id INTEGER PRIMARY KEY AUTOINCREMENT,
    worker_id TEXT NOT NULL REFERENCES workers(worker_id),
    at TEXT NOT NULL,
    elapsed_s INTEGER,
    checkin_age_s INTEGER,
    pid_alive INTEGER CHECK (pid_alive IN (0, 1)),
    herdr_status TEXT,
    herdr_seq INTEGER,
    transcript_bytes INTEGER,
    transcript_mtime TEXT,
    screen_timer_s INTEGER,
    timer_delta_s INTEGER,
    verdict TEXT NOT NULL {verdict},
    round INTEGER NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);"#,
        verdict = Verdict::check("verdict"),
    )
}

fn stops_table() -> String {
    format!(
        r#"CREATE TABLE stops (
    stop_id INTEGER PRIMARY KEY AUTOINCREMENT,
    worker_id TEXT NOT NULL REFERENCES workers(worker_id),
    requested_by TEXT NOT NULL {stop_requester},
    reason TEXT NOT NULL,
    target TEXT NOT NULL {stop_target},
    pid INTEGER,
    pid_started INTEGER,
    signal TEXT {stop_signal},
    pane_id TEXT,
    result TEXT NOT NULL {stop_result},
    at TEXT NOT NULL
);"#,
        stop_requester = StopRequester::check("requested_by"),
        stop_target = StopTarget::check("target"),
        stop_signal = StopSignal::check("signal"),
        stop_result = StopResult::check("result"),
    )
}

const V1_WORKTREE_STATUS: &str = "CHECK (status IN ('open', 'landing', 'landed', 'cleanup_failed', 'cleaned', 'unlanded', 'abandoned'))";

fn worktrees_table() -> String {
    let origin = origin_columns();
    format!(
        r#"CREATE TABLE worktrees (
    worktree_id TEXT PRIMARY KEY,
    task_id TEXT REFERENCES tasks(task_id),
    worker_id TEXT REFERENCES workers(worker_id),
    repo_root TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE,
    branch TEXT NOT NULL,
    base TEXT NOT NULL,
    base_commit TEXT,
    status TEXT NOT NULL {worktree_status},
    landed_commit TEXT,
    check_output_path TEXT,
    bytes_on_disk INTEGER,
    {origin},
    created_at TEXT NOT NULL,
    landed_at TEXT,
    cleaned_at TEXT,
    reason TEXT
);"#,
        worktree_status = V1_WORKTREE_STATUS,
    )
}

const V1_EVENT_KIND: &str = "CHECK (kind IN ('run_created', 'added', 'claimed', 'no_task', 'progress', 'note', 'question', 'blocked', 'answered', 'fallback', 'step_started', 'step_passed', 'step_failed', 'land_started', 'land_red', 'landed', 'pr_updated', 'cleaned', 'cleanup_failed', 'done', 'unlanded', 'reaped', 'requeued', 'stopped', 'session', 'exited', 'cancelled', 'verdict', 'woke', 'imported', 'reopened', 'dismissed'))";

fn events_table() -> String {
    format!(
        r#"CREATE TABLE events (
    event_id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    run_id TEXT,
    task_id TEXT,
    worker_id TEXT,
    actor TEXT NOT NULL {actor},
    kind TEXT NOT NULL {event_kind},
    text TEXT NOT NULL DEFAULT ''
);

CREATE INDEX events_by_task ON events(task_id, event_id);
CREATE INDEX events_by_worker ON events(worker_id, event_id);"#,
        actor = Actor::check("actor"),
        event_kind = V1_EVENT_KIND,
    )
}

fn task_steps() -> String {
    format!(
        r#"CREATE TABLE task_steps (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    worker_id TEXT NOT NULL REFERENCES workers(worker_id),
    seq INTEGER NOT NULL,
    name TEXT NOT NULL {step_name},
    status TEXT NOT NULL {step_status},
    rounds INTEGER NOT NULL DEFAULT 0,
    evidence_path TEXT,
    verdict TEXT,
    review_task_ids TEXT,
    judged_rev TEXT,
    started_at TEXT,
    ended_at TEXT,
    note TEXT,
    PRIMARY KEY (task_id, worker_id, seq)
);"#,
        step_name = V1_STEP_NAME,
        step_status = StepStatus::check("status"),
    )
}

const V1_STEP_NAME: &str = "CHECK (name IN ('check', 'code-sweep', 'complexity-sweep', 'recheck', 'land', 'pr', 'cleanup'))";

fn v8() -> String {
    let table = task_steps()
        .replace("CREATE TABLE task_steps (", "CREATE TABLE task_steps_v8 (")
        .replace(V1_STEP_NAME, &StepName::check("name"));
    format!(
        "{table}
INSERT INTO task_steps_v8 SELECT * FROM task_steps;
DROP TABLE task_steps;
ALTER TABLE task_steps_v8 RENAME TO task_steps;"
    )
}

fn import_raw() -> String {
    format!(
        r#"CREATE TABLE import_raw (
    raw_id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_kind TEXT NOT NULL {source_kind},
    source_path TEXT NOT NULL,
    source_key TEXT NOT NULL,
    raw_json TEXT NOT NULL,
    imported_at TEXT NOT NULL,
    mapped_to TEXT,
    map_error TEXT,
    UNIQUE (source_kind, source_key)
);"#,
        source_kind = SourceKind::check("source_kind"),
    )
}

fn import_findings() -> String {
    format!(
        r#"CREATE TABLE import_findings (
    finding_id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT REFERENCES projects(project_id),
    run_id TEXT REFERENCES runs(run_id),
    kind TEXT NOT NULL {finding_kind},
    task_id TEXT,
    worker_id TEXT,
    worktree_id TEXT,
    detail TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' {finding_status},
    decided_by TEXT,
    decided_at TEXT,
    decision_note TEXT,
    created_at TEXT NOT NULL
);"#,
        finding_kind = FindingKind::check("kind"),
        finding_status = FindingStatus::check("status"),
    )
}

fn v1() -> String {
    let tables = [
        projects(),
        runs_table(),
        tasks_table(),
        task_deps(),
        task_files(),
        workers_table(),
        checks_table(),
        stops_table(),
        worktrees_table(),
        events_table(),
        task_steps(),
        import_raw(),
        import_findings(),
    ];
    format!("\n{}\n", tables.join("\n\n"))
}

const V2: &str = "CREATE TABLE worker_waits (
            worker_id TEXT NOT NULL REFERENCES workers(worker_id),
            kind TEXT NOT NULL CHECK(kind IN ('question','reviewers','background')),
            reason TEXT NOT NULL, started_at TEXT NOT NULL, deadline TEXT NOT NULL,
            task_ids TEXT NOT NULL DEFAULT '[]', PRIMARY KEY(worker_id,kind));
            CREATE TABLE worktree_modes (
                worktree_id TEXT PRIMARY KEY REFERENCES worktrees(worktree_id),
                run_id TEXT NOT NULL REFERENCES runs(run_id), name TEXT NOT NULL,
                scratch INTEGER NOT NULL DEFAULT 0 CHECK(scratch IN (0,1))); ";

const V3: &str = "ALTER TABLE runs ADD COLUMN max_attempts INTEGER NOT NULL DEFAULT 3;
             ALTER TABLE tasks ADD COLUMN held_reason TEXT;
             ALTER TABLE tasks ADD COLUMN attempt_floor INTEGER NOT NULL DEFAULT 0;";

const V4: &str = "ALTER TABLE runs ADD COLUMN watchdog_version TEXT;
             ALTER TABLE runs ADD COLUMN watchdog_exe TEXT;";

fn v5() -> String {
    let columns = "worktree_id, task_id, worker_id, repo_root, path, branch, base, base_commit, \
        status, landed_commit, check_output_path, bytes_on_disk, origin, import_raw_id, \
        created_at, landed_at, cleaned_at, reason";
    let table = worktrees_table()
        .replace("CREATE TABLE worktrees (", "CREATE TABLE worktrees_v5 (")
        .replace(V1_WORKTREE_STATUS, &WorktreeStatus::check("status"))
        .replace(
            "\n    reason TEXT\n);",
            &format!(
                "\n    reason TEXT,\n    archive_ref TEXT,\n    decision TEXT {},\n    decided_at TEXT,\n    bytes_freed INTEGER\n);",
                TriageDecision::check("decision")
            ),
        );
    format!(
        "{table}
INSERT INTO worktrees_v5 ({columns}) SELECT {columns} FROM worktrees;
DROP TABLE worktrees;
ALTER TABLE worktrees_v5 RENAME TO worktrees;"
    )
}

const V6: &str = "ALTER TABLE worktrees ADD COLUMN bytes INTEGER;
             ALTER TABLE worktrees ADD COLUMN bytes_measured_at TEXT;";

fn v7() -> String {
    format!(
        "ALTER TABLE tasks ADD COLUMN work_kind TEXT {work_kind};
ALTER TABLE tasks ADD COLUMN review_mode TEXT {review_mode};
ALTER TABLE tasks ADD COLUMN ticket_snapshot TEXT;
ALTER TABLE tasks ADD COLUMN ticket_sha TEXT;
ALTER TABLE tasks ADD COLUMN check_none INTEGER NOT NULL DEFAULT 0 CHECK (check_none IN (0, 1));
ALTER TABLE runs ADD COLUMN default_check TEXT;
ALTER TABLE runs ADD COLUMN pr_declined_reason TEXT;
ALTER TABLE runs ADD COLUMN orchestrator_stopped_at TEXT;
ALTER TABLE runs ADD COLUMN orchestrator_respawns INTEGER NOT NULL DEFAULT 0;
ALTER TABLE runs ADD COLUMN last_respawn_at TEXT;
ALTER TABLE workers ADD COLUMN handoff_path TEXT;
CREATE TABLE run_gates (
    gate_id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    tip_sha TEXT NOT NULL,
    command TEXT NOT NULL,
    exit_code INTEGER,
    log_path TEXT,
    started_at TEXT NOT NULL,
    ended_at TEXT
);
CREATE INDEX run_gates_by_tip ON run_gates(run_id, tip_sha);
CREATE TABLE outbox (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    event TEXT NOT NULL {event},
    key TEXT NOT NULL UNIQUE,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    delivered_at TEXT
);
CREATE INDEX outbox_undelivered ON outbox(created_at) WHERE delivered_at IS NULL;
ALTER TABLE workers ADD COLUMN target_task_id TEXT REFERENCES tasks(task_id);
CREATE TABLE session_records (
    record_id TEXT PRIMARY KEY,
    worker_id TEXT,
    project_root TEXT NOT NULL,
    slug TEXT NOT NULL,
    record_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX session_records_by_slug ON session_records(slug);",
        work_kind = WorkKind::check("work_kind"),
        review_mode = ReviewMode::check("review_mode"),
        event = OutboxEvent::check("event"),
    )
}

const V9: &str = "ALTER TABLE workers ADD COLUMN backend TEXT NOT NULL DEFAULT 'herdr' CHECK (backend IN ('herdr', 'hc'));";

const V10: &str = "ALTER TABLE tasks ADD COLUMN skills TEXT NOT NULL DEFAULT '[]';";

const V11: &str = "ALTER TABLE runs ADD COLUMN title TEXT;";

fn v12() -> String {
    format!(
        "CREATE TABLE skill_steps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    attempt INTEGER NOT NULL,
    worker_id TEXT,
    persona TEXT,
    skill_id TEXT NOT NULL,
    step_id TEXT NOT NULL,
    status TEXT NOT NULL {status},
    note TEXT,
    recorded_at TEXT NOT NULL
);
CREATE INDEX skill_steps_by_task ON skill_steps(task_id, skill_id, step_id);
CREATE INDEX skill_steps_by_step ON skill_steps(skill_id, step_id);",
        status = SkillStepStatus::check("status"),
    )
}

fn v13() -> String {
    format!(
        "ALTER TABLE tasks ADD COLUMN category TEXT {};",
        crate::skill_graph::Category::check("category")
    )
}

fn v14() -> String {
    [
        v14_events(),
        V14_COLUMNS.to_string(),
        v14_run_files(),
        v14_waits_and_states(),
        V14_LAND_EVIDENCE.to_string(),
        v14_compactions(),
        v14_searches(),
        v14_run_merges(),
    ]
    .join("\n")
}

fn v14_events() -> String {
    format!(
        "CREATE TABLE events_v14 (
    event_id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    run_id TEXT,
    task_id TEXT,
    worker_id TEXT,
    actor TEXT NOT NULL {actor},
    kind TEXT NOT NULL {kind},
    text TEXT NOT NULL DEFAULT '',
    mail_id TEXT,
    from_role TEXT,
    to_role TEXT,
    ref_path TEXT
);
INSERT INTO events_v14 (event_id, at, run_id, task_id, worker_id, actor, kind, text)
    SELECT event_id, at, run_id, task_id, worker_id, actor, kind, text FROM events ORDER BY event_id;
DROP TABLE events;
ALTER TABLE events_v14 RENAME TO events;
CREATE INDEX events_by_task ON events(task_id, event_id);
CREATE INDEX events_by_worker ON events(worker_id, event_id);
CREATE INDEX events_by_mail ON events(run_id, mail_id);",
        actor = Actor::check("actor"),
        kind = EventKind::check("kind"),
    )
}

const V14_COLUMNS: &str =
    "ALTER TABLE workers ADD COLUMN controller_worker_id TEXT REFERENCES workers(worker_id);
ALTER TABLE workers ADD COLUMN brief_path TEXT;
ALTER TABLE workers ADD COLUMN requested_persona TEXT;
ALTER TABLE workers ADD COLUMN substituted_from TEXT;
ALTER TABLE workers ADD COLUMN substitution_reason TEXT;
ALTER TABLE tasks ADD COLUMN supersedes_task_id TEXT REFERENCES tasks(task_id);
ALTER TABLE runs ADD COLUMN auto_spawn_paused INTEGER NOT NULL DEFAULT 0 CHECK (auto_spawn_paused IN (0, 1));
ALTER TABLE runs ADD COLUMN auto_spawn_paused_reason TEXT;
ALTER TABLE runs ADD COLUMN auto_merge INTEGER NOT NULL DEFAULT 0 CHECK (auto_merge IN (0, 1));
ALTER TABLE runs ADD COLUMN merge_method TEXT;
ALTER TABLE runs ADD COLUMN pr_merged_at TEXT;
ALTER TABLE runs ADD COLUMN pr_merge_commit TEXT;
ALTER TABLE outbox ADD COLUMN dropped_at TEXT;
ALTER TABLE task_steps ADD COLUMN answers_path TEXT;";

fn v14_run_files() -> String {
    format!(
        "CREATE TABLE run_files (
    file_id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    task_id TEXT REFERENCES tasks(task_id),
    worker_id TEXT REFERENCES workers(worker_id),
    kind TEXT NOT NULL {kind},
    original_path TEXT NOT NULL,
    evidence_path TEXT,
    sha256 TEXT NOT NULL,
    recorded_at TEXT NOT NULL
);
CREATE INDEX run_files_by_run ON run_files(run_id, kind);
CREATE INDEX run_files_by_task ON run_files(task_id, kind);",
        kind = RunFileKind::check("kind"),
    )
}

fn v14_waits_and_states() -> String {
    format!(
        "CREATE TABLE task_waits (
    wait_id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    reason TEXT NOT NULL {reason},
    sub_reason TEXT CHECK (reason <> '{refused}' OR sub_reason IS NULL OR {refusal}),
    cause_ref TEXT,
    started_at TEXT NOT NULL,
    ended_at TEXT
);
CREATE INDEX task_waits_open ON task_waits(run_id, task_id, ended_at);
CREATE TABLE run_states (
    state_id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    state TEXT NOT NULL {state},
    item_kind TEXT,
    item_ref TEXT,
    started_at TEXT NOT NULL,
    ended_at TEXT
);
CREATE INDEX run_states_open ON run_states(run_id, ended_at);",
        reason = TaskWaitReason::check("reason"),
        refused = TaskWaitReason::SpawnRefused,
        refusal = SpawnRefusalReason::check("sub_reason").trim_start_matches("CHECK "),
        state = RunActivityState::check("state"),
    )
}

const V14_LAND_EVIDENCE: &str = "CREATE TABLE task_conflicts (
    conflict_id INTEGER PRIMARY KEY,
    run_id TEXT,
    task_id TEXT,
    worker_id TEXT,
    target_branch TEXT,
    target_sha TEXT,
    files_json TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE TABLE task_changed_files (
    task_id TEXT NOT NULL,
    worker_id TEXT NOT NULL,
    path TEXT NOT NULL,
    PRIMARY KEY (task_id, worker_id, path)
);";

fn v14_compactions() -> String {
    format!(
        "CREATE TABLE compactions (
    compaction_id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL,
    task_id TEXT,
    worker_id TEXT NOT NULL REFERENCES workers(worker_id),
    role TEXT,
    requested_at TEXT,
    ready_at TEXT,
    completed_at TEXT,
    tokens_before INTEGER,
    tokens_after INTEGER,
    threshold INTEGER,
    handoff_evidence_path TEXT,
    outcome TEXT NOT NULL {outcome},
    note TEXT
);",
        outcome = CompactionOutcome::check("outcome"),
    )
}

fn v14_searches() -> String {
    format!(
        "CREATE TABLE searches (
    search_id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT REFERENCES runs(run_id),
    task_id TEXT REFERENCES tasks(task_id),
    worker_id TEXT REFERENCES workers(worker_id),
    role TEXT,
    persona TEXT,
    project TEXT,
    workspace TEXT,
    kind TEXT NOT NULL {kind},
    source TEXT NOT NULL {source},
    query_terms INTEGER NOT NULL,
    query_sha256 TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX searches_by_run ON searches(run_id, at);
CREATE INDEX searches_by_task ON searches(task_id, at);
CREATE INDEX searches_by_worker ON searches(worker_id, kind, at);
CREATE INDEX searches_by_kind ON searches(kind, at);
CREATE TABLE search_hits (
    search_id INTEGER NOT NULL REFERENCES searches(search_id),
    rank INTEGER NOT NULL,
    result_id TEXT NOT NULL,
    score REAL NOT NULL,
    hit_class TEXT {hit_class},
    in_start_together INTEGER NOT NULL DEFAULT 0 CHECK (in_start_together IN (0, 1)),
    followed_at TEXT,
    followed_via TEXT {followed_via},
    PRIMARY KEY (search_id, rank)
);
CREATE INDEX search_hits_by_result ON search_hits(result_id, search_id);
CREATE INDEX search_hits_by_search ON search_hits(search_id, result_id);",
        kind = SearchKind::check("kind"),
        source = SearchSource::check("source"),
        hit_class = SearchHitClass::check("hit_class"),
        followed_via = SearchFollowVia::check("followed_via"),
    )
}

fn v14_run_merges() -> String {
    format!(
        "CREATE TABLE run_merges (
    merge_id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    pr_number INTEGER,
    pr_tip_sha TEXT,
    outcome TEXT NOT NULL {outcome},
    conditions_json TEXT NOT NULL,
    merge_commit TEXT,
    actor TEXT NOT NULL {actor},
    at TEXT NOT NULL
);",
        outcome = MergeOutcome::check("outcome"),
        actor = Actor::check("actor"),
    )
}

fn v15() -> String {
    [
        v15_tasks(),
        V15_GROUP_WORKTREES.to_string(),
        v15_group_members(),
        V15_TASK_COMMITS.to_string(),
    ]
    .join("\n")
}

fn v15_tasks() -> String {
    let columns = "task_id, run_id, seq, title, task_file, issue_url, spec_ref, primary_persona, \
        fallback_persona, claimable_by, fallback_reason, phase, parallel, priority, wave, \
        worktree_mode, land_check, kind, parent_task_id, status, attempts, current_worker_id, \
        summary, origin, import_raw_id, created_at, updated_at, finished_at, held_reason, \
        attempt_floor, work_kind, review_mode, ticket_snapshot, ticket_sha, check_none, skills, \
        category, supersedes_task_id";
    let added = format!(
        "    held_reason TEXT,
    attempt_floor INTEGER NOT NULL DEFAULT 0,
    work_kind TEXT {work_kind},
    review_mode TEXT {review_mode},
    ticket_snapshot TEXT,
    ticket_sha TEXT,
    check_none INTEGER NOT NULL DEFAULT 0 CHECK (check_none IN (0, 1)),
    skills TEXT NOT NULL DEFAULT '[]',
    category TEXT {category},
    supersedes_task_id TEXT REFERENCES tasks(task_id),
    worktree_group TEXT,
    UNIQUE (run_id, seq),",
        work_kind = WorkKind::check("work_kind"),
        review_mode = ReviewMode::check("review_mode"),
        category = crate::skill_graph::Category::check("category"),
    );
    let table = tasks_table()
        .replace("CREATE TABLE tasks (", "CREATE TABLE tasks_v15 (")
        .replace(V1_WORKTREE_MODE, &WorktreeMode::check("worktree_mode"))
        .replace("    UNIQUE (run_id, seq),", &added);
    format!(
        "{table}
INSERT INTO tasks_v15 ({columns}) SELECT {columns} FROM tasks;
DROP TABLE tasks;
ALTER TABLE tasks_v15 RENAME TO tasks;"
    )
}

const V15_GROUP_WORKTREES: &str = "ALTER TABLE worktrees ADD COLUMN group_name TEXT;
CREATE UNIQUE INDEX worktrees_one_open_group ON worktrees(repo_root, branch)
    WHERE group_name IS NOT NULL AND status IN ('open', 'landing');";

fn v15_group_members() -> String {
    format!(
        "CREATE TABLE worktree_group_tasks (
    worktree_id TEXT NOT NULL REFERENCES worktrees(worktree_id),
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    worker_id TEXT,
    start_commit TEXT NOT NULL,
    member_status TEXT NOT NULL {member_status},
    ready_at TEXT,
    PRIMARY KEY (worktree_id, task_id)
);",
        member_status = GroupMemberStatus::check("member_status"),
    )
}

const V15_TASK_COMMITS: &str = "CREATE TABLE task_commits (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    worker_id TEXT NOT NULL,
    commit_sha TEXT NOT NULL,
    committed_at TEXT NOT NULL,
    PRIMARY KEY (task_id, commit_sha)
);";

const V16: &str = "CREATE TABLE IF NOT EXISTS task_gates (
    task_id TEXT PRIMARY KEY REFERENCES tasks(task_id),
    default_ans TEXT NOT NULL CHECK (default_ans IN ('yes','no')),
    timeout_s INTEGER NOT NULL CHECK (timeout_s BETWEEN 5 AND 3600),
    ready_at TEXT,
    asked_at TEXT,
    deadline_at TEXT,
    answer TEXT CHECK (answer IN ('yes','no')),
    answered_by TEXT CHECK (answered_by IN ('operator','default')),
    answered_at TEXT
);
CREATE TABLE IF NOT EXISTS task_loops (
    review_task_id TEXT PRIMARY KEY REFERENCES tasks(task_id),
    fix_phases TEXT NOT NULL,
    max_rounds INTEGER NOT NULL CHECK (max_rounds BETWEEN 1 AND 5),
    round INTEGER NOT NULL CHECK (round >= 1)
);
CREATE TABLE IF NOT EXISTS schema_moves (
    from_version INTEGER NOT NULL,
    to_version INTEGER NOT NULL,
    at_us INTEGER NOT NULL,
    live_processes TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS workers_by_run ON workers(run_id);
CREATE INDEX IF NOT EXISTS workers_by_task ON workers(task_id) WHERE task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS workers_by_target ON workers(target_task_id)
    WHERE target_task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS workers_by_role ON workers(workspace_id, role);
CREATE INDEX IF NOT EXISTS workers_by_status ON workers(status, spawned_at);
CREATE INDEX IF NOT EXISTS checks_by_worker ON checks(worker_id);
CREATE INDEX IF NOT EXISTS tasks_by_parent ON tasks(parent_task_id)
    WHERE parent_task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS worktrees_by_task ON worktrees(task_id) WHERE task_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS outbox_by_run ON outbox(run_id);";

const V16_WORKER_RULE: &str = "run_id IS NOT NULL AND persona IS NOT NULL AND host IS NOT NULL";
const V17_WORKER_RULE: &str =
    "(run_id IS NOT NULL OR kind = 'orchestrator') AND persona IS NOT NULL AND host IS NOT NULL";

fn v17_workers() -> String {
    let legacy = workers_table();
    let (table, unique_index) = legacy
        .split_once("\n\n")
        .expect("the version 1 workers table precedes its index");
    let fields = "handoff_path TEXT,
    target_task_id TEXT REFERENCES tasks(task_id),
    backend TEXT NOT NULL DEFAULT 'herdr' CHECK (backend IN ('herdr', 'hc')),
    controller_worker_id TEXT REFERENCES workers(worker_id),
    brief_path TEXT,
    requested_persona TEXT,
    substituted_from TEXT,
    substitution_reason TEXT,
    project_root TEXT,
    step_back_record_id TEXT";
    let old_rule = native(V16_WORKER_RULE);
    let rule = native(V17_WORKER_RULE);
    let table = table
        .replace("CREATE TABLE workers (", "CREATE TABLE workers_v17 (")
        .replace(&old_rule, &format!("{fields},\n    {rule}"));
    let columns = "rowid, worker_id, run_id, kind, persona, role, harness, model, effort, host,
        workspace_id, pane_id, supervisor_pid, supervisor_started, agent_pid, agent_started,
        previous_worker_id, resumed_from_session, session_id, transcript_path, legacy_record_id,
        last_checkin_at, last_progress_at, last_progress_source, stall_rounds, task_id, attempt,
        status, exit_code, end_reason, summary, origin, import_raw_id, spawned_at, started_at,
        claimed_at, ended_at, handoff_path, target_task_id, backend, controller_worker_id,
        brief_path, requested_persona, substituted_from, substitution_reason";
    format!(
        "{table}
INSERT INTO workers_v17 ({columns}) SELECT {columns} FROM workers;
DROP TABLE workers;
ALTER TABLE workers_v17 RENAME TO workers;
{unique_index}
CREATE INDEX workers_by_run ON workers(run_id);
CREATE INDEX workers_by_task ON workers(task_id) WHERE task_id IS NOT NULL;
CREATE INDEX workers_by_target ON workers(target_task_id) WHERE target_task_id IS NOT NULL;
CREATE INDEX workers_by_role ON workers(workspace_id, role);
CREATE INDEX workers_by_status ON workers(status, spawned_at);
CREATE INDEX IF NOT EXISTS workers_by_record ON workers(legacy_record_id) WHERE legacy_record_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS workers_by_project ON workers(project_root) WHERE kind = 'orchestrator';"
    )
}

fn migrate_v17(conn: &Connection) -> Result<()> {
    let already_rebuilt: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('workers') WHERE name = 'project_root')",
        [],
        |row| row.get(0),
    )?;
    if !already_rebuilt {
        conn.execute_batch(&v17_workers())
            .context("adding project roots to workers and allowing zero-run orchestrators")?;
    }
    conn.execute(
        "UPDATE workers SET project_root = (
            SELECT p.root FROM runs r JOIN projects p ON p.project_id = r.project_id
            WHERE r.run_id = workers.run_id
        ) WHERE project_root IS NULL AND run_id IS NOT NULL",
        [],
    )
    .context("backfilling worker project roots for schema 17")?;
    conn.execute(
        "UPDATE workers SET legacy_record_id = coalesce(legacy_record_id, step_back_record_id),
            step_back_record_id = NULL WHERE step_back_record_id IS NOT NULL",
        [],
    )
    .context("restoring worktree record links after a step back")?;
    require_whole_references(conn, 17)
}

pub fn migrate(conn: &mut Connection) -> Result<()> {
    migrate_guarded(conn, &|_, _| Ok(()))
}

pub type Guard<'a> = &'a dyn Fn(&Connection, i64) -> Result<()>;

pub fn migrate_guarded(conn: &mut Connection, guard: Guard) -> Result<()> {
    let seen: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if seen == VERSION || is_usable_newer(conn, seen)? {
        return Ok(());
    }
    if seen > VERSION {
        return Err(newer_schema(file_of(conn).as_deref(), seen));
    }
    let keys: bool = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    conn.pragma_update(None, "foreign_keys", false)?;
    let migrated = migrate_unchecked(conn, guard);
    conn.pragma_update(None, "foreign_keys", keys)?;
    migrated
}

fn stored_floor(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA application_id", [], |r| r.get(0))?)
}

pub fn is_usable_newer(conn: &Connection, version: i64) -> Result<bool> {
    let floor = stored_floor(conn)?;
    Ok(version > VERSION && floor != NO_FLOOR && floor <= VERSION)
}

pub(super) fn locks_its_users_out(conn: &Connection, from: i64) -> Result<bool> {
    let floor = stored_floor(conn)?;
    Ok((1..VERSION).contains(&from) && (floor == NO_FLOOR || floor < FLOOR))
}

fn file_of(conn: &Connection) -> Option<PathBuf> {
    conn.path().filter(|p| !p.is_empty()).map(PathBuf::from)
}

pub const BACKUPS_KEPT: usize = 3;

const STAMP_FORMAT: &str = "%Y%m%dT%H%M%SZ";
const TEMP_PREFIX: &str = ".ledger-backup.tmp-";

#[derive(Debug)]
pub struct Backup {
    pub path: PathBuf,
    pub version: i64,
    stamp: String,
    counter: u32,
}

impl Backup {
    fn parse(path: PathBuf) -> Option<Backup> {
        let name = path.file_name()?.to_str()?;
        let rest = name.strip_prefix("ledger.v")?.strip_suffix(".sqlite3")?;
        let (version, rest) = rest.split_once("-backup-")?;
        let (stamp, counter) = match rest.split_once('-') {
            Some((stamp, n)) => (stamp, canonical::<u32>(n).filter(|n| *n >= 2)?),
            None => (rest, 1),
        };
        NaiveDateTime::parse_from_str(stamp, STAMP_FORMAT).ok()?;
        Some(Backup {
            version: canonical(version)?,
            stamp: stamp.to_string(),
            counter,
            path,
        })
    }

    fn order(&self) -> (&str, i64, u32) {
        (&self.stamp, self.version, self.counter)
    }
}

fn canonical<N: std::str::FromStr + ToString>(text: &str) -> Option<N> {
    text.parse::<N>().ok().filter(|n| n.to_string() == text)
}

fn folder_of(file: &Path) -> &Path {
    file.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn names_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default()
}

pub fn backups_in(dir: &Path) -> Vec<Backup> {
    let mut found: Vec<Backup> = names_in(dir)
        .into_iter()
        .filter_map(Backup::parse)
        .collect();
    found.sort_by(|a, b| a.order().cmp(&b.order()));
    found
}

fn temp_name(pid: u32, start: Option<u64>, nonce: &str) -> String {
    let start = start.map_or("x".to_string(), |s| s.to_string());
    format!("{TEMP_PREFIX}{pid}-{start}-{nonce}")
}

fn temp_owner_gone(path: &Path) -> bool {
    let Some(rest) = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix(TEMP_PREFIX))
    else {
        return false;
    };
    let mut parts = rest.splitn(3, '-');
    let pid = parts.next().and_then(canonical::<u32>);
    let start = parts.next().map(|s| canonical::<u64>(s).ok_or(s));
    match (pid, start, parts.next()) {
        (Some(pid), Some(Ok(start)), Some(_)) => !crate::procid::alive(pid, Some(start)),
        (Some(pid), Some(Err("x")), Some(_)) => !crate::procid::alive(pid, None),
        _ => false,
    }
}

fn remove_dead_temps(dir: &Path) {
    for path in names_in(dir).into_iter().filter(|p| temp_owner_gone(p)) {
        let _ = std::fs::remove_file(path);
    }
}

fn free_name(dir: &Path, from: i64, stamp: &str) -> PathBuf {
    let mut copy = dir.join(format!("ledger.v{from}-backup-{stamp}.sqlite3"));
    let mut n = 2;
    while copy.symlink_metadata().is_ok() {
        copy = dir.join(format!("ledger.v{from}-backup-{stamp}-{n}.sqlite3"));
        n += 1;
    }
    copy
}

fn check_backup(path: &Path, version: i64) -> Result<()> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    anyhow::ensure!(check == "ok", "quick_check says {check}");
    let seen: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    anyhow::ensure!(
        seen == version,
        "it is schema version {seen}, not {version}"
    );
    Ok(())
}

fn write_checked(file: &Path, tmp: &Path, from: i64) -> Result<()> {
    let source = Connection::open(file)
        .with_context(|| format!("opening {} for a backup", file.display()))?;
    source.busy_timeout(super::store::BUSY_TIMEOUT)?;
    source.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
    drop(source);
    check_backup(tmp, from)?;
    std::fs::File::open(tmp)?.sync_all()?;
    Ok(())
}

fn publish(tmp: &Path, copy: &Path) -> Result<()> {
    std::fs::rename(tmp, copy)?;
    crate::fsx::sync_dir(folder_of(copy))?;
    Ok(())
}

fn prune(dir: &Path, keep: &Path) {
    let older: Vec<Backup> = backups_in(dir)
        .into_iter()
        .filter(|b| b.path != keep)
        .collect();
    let extra = older.len().saturating_sub(BACKUPS_KEPT.saturating_sub(1));
    for old in &older[..extra] {
        let _ = std::fs::remove_file(&old.path);
    }
}

fn backup(file: &Path, from: i64) -> Result<PathBuf> {
    let dir = folder_of(file);
    remove_dead_temps(dir);
    let stamp = Utc::now().format(STAMP_FORMAT).to_string();
    let copy = free_name(dir, from, &stamp);
    let pid = std::process::id();
    let nonce = crate::ids::Uuid::new_v4().simple();
    let tmp = dir.join(temp_name(pid, crate::procid::start_time(pid), &nonce[..12]));
    let written = write_checked(file, &tmp, from).and_then(|()| publish(&tmp, &copy));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.with_context(|| format!("writing the ledger backup {}", copy.display()))?;
    prune(dir, &copy);
    Ok(copy)
}

fn restore_hint(ledger: &Path) -> String {
    let dir = folder_of(ledger);
    let fallback = "Run horch self-update, or use the horch that migrated the file.";
    let mut skipped: Option<String> = None;
    let candidates: Vec<Backup> = backups_in(dir)
        .into_iter()
        .rev()
        .filter(|b| b.version <= VERSION)
        .collect();
    for b in &candidates {
        match check_backup(&b.path, b.version) {
            Ok(()) => return offer(&b.path, ledger, skipped.as_deref()),
            Err(e) => {
                skipped.get_or_insert(format!(
                    " The newer backup {} is not offered: {e:#}.",
                    b.path.display()
                ));
            }
        }
    }
    match candidates.is_empty() {
        true => fallback.to_string(),
        false => format!(
            "{fallback} No backup in {} opens and passes the check.",
            dir.display()
        ),
    }
}

fn offer(backup: &Path, ledger: &Path, skipped: Option<&str>) -> String {
    let quoted = |path: String| PaneShell::Posix.quote(&path);
    let file = ledger.display();
    format!(
        "Run horch self-update, or stop every fleet and every horch process, remove the -wal and \
         -shm files of the ledger and copy the backup {} over the ledger \
         (rows written after the backup are lost): `cp {} {new} && rm -f {} {} && mv {new} {}`.{}",
        backup.display(),
        quoted(backup.display().to_string()),
        quoted(format!("{file}-wal")),
        quoted(format!("{file}-shm")),
        quoted(file.to_string()),
        skipped.unwrap_or(""),
        new = quoted(format!("{file}.restored")),
    )
}

fn newer_schema(file: Option<&Path>, current: i64) -> anyhow::Error {
    let what = match file {
        Some(f) => format!("the task ledger {}", f.display()),
        None => "the task ledger".to_string(),
    };
    let todo = match file {
        Some(f) => restore_hint(f),
        None => "Run horch self-update, or use the horch that migrated the file.".to_string(),
    };
    anyhow::anyhow!(
        "{what} is schema version {current} and this horch knows only up to {VERSION}: \
         a newer or development horch migrated the file.\n{todo}"
    )
}

fn migrate_unchecked(conn: &mut Connection, guard: Guard) -> Result<()> {
    let file = file_of(conn);
    let tx = begin_write(conn)?;
    let current: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current == VERSION || is_usable_newer(&tx, current)? {
        return Ok(());
    }
    if current > VERSION {
        drop(tx);
        return Err(newer_schema(file.as_deref(), current));
    }
    if current > 0 {
        step_back::refuse_a_leftover_process(&tx, current)?;
        guard(&tx, current)?;
        if let Some(file) = &file {
            backup(file, current)?;
        }
    }
    if current < 1 {
        tx.execute_batch(&v1())
            .context("creating the task ledger tables")?;
    }
    for (version, sql) in [(2, V2), (3, V3), (4, V4)] {
        if current < version {
            tx.execute_batch(sql)?;
        }
    }
    if current < 5 {
        tx.execute_batch(&v5())
            .context("adding the worktree triage columns")?;
        require_whole_references(&tx, 5)?;
    }
    if current < 6 {
        tx.execute_batch(V6)?;
    }
    if current < 7 {
        tx.execute_batch(&v7())
            .context("adding the trace-fixes columns and tables")?;
    }
    if current < 8 {
        tx.execute_batch(&v8())
            .context("adding the comment-sweep finish step")?;
    }
    if current < 9 {
        tx.execute_batch(V9)
            .context("adding the worker pane host backend")?;
    }
    if current < 10 {
        tx.execute_batch(V10)
            .context("adding the skills of a task")?;
    }
    if current < 11 {
        tx.execute_batch(V11).context("adding the title of a run")?;
    }
    if current < 12 {
        tx.execute_batch(&v12())
            .context("adding the skill step reports")?;
    }
    if current < 13 {
        tx.execute_batch(&v13())
            .context("adding the category of a task")?;
    }
    if current < 14 {
        tx.execute_batch(&v14())
            .context("adding the run-facts columns and tables")?;
    }
    if current < 15 {
        tx.execute_batch(&v15())
            .context("adding the shared worktree groups")?;
        require_whole_references(&tx, 15)?;
    }
    for (version, migration) in (VERSION_BEFORE_THE_LIST + 1..).zip(MIGRATIONS) {
        if current < version {
            (migration.apply)(&tx).with_context(|| format!("adding {}", migration.adds))?;
            if migration.breaks_schema {
                require_whole_references(&tx, version)?;
            }
        }
    }
    step_back::record_upgrade(&tx, current)?;
    tx.pragma_update(None, "user_version", VERSION)?;
    tx.pragma_update(None, "application_id", FLOOR)?;
    tx.commit()?;
    Ok(())
}

fn require_whole_references(conn: &Connection, version: i64) -> Result<()> {
    let broken: i64 = conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
        r.get(0)
    })?;
    if broken > 0 {
        bail!("the version {version} migration left {broken} rows with a broken reference");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv1a(text: &str) -> u64 {
        text.bytes().fold(0xcbf29ce484222325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
    }

    #[test]
    fn v1_text_is_pinned() {
        let sql = v1();
        assert_eq!((sql.len(), fnv1a(&sql)), (8616, 949560913304565573));
    }

    fn old_ledger_with_worker(path: &Path, version: i64) -> Connection {
        super::v7_tests::file_at(path, version);
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "INSERT INTO runs (run_id, project_id, slug, status, started_at)
                VALUES ('r1', 'p', 's', 'active', 'now');
             INSERT INTO workers (worker_id, run_id, persona, host, status, backend, session_id)
                VALUES ('w1', 'r1', 'dev', 'h', 'working', 'hc', 'sid-1');
             UPDATE runs SET orchestrator_worker_id = 'w1' WHERE run_id = 'r1';",
        )
        .unwrap();
        conn
    }

    fn existing_worker_values(conn: &Connection) -> Vec<rusqlite::types::Value> {
        conn.query_row("SELECT * FROM workers WHERE worker_id = 'w1'", [], |row| {
            (0..row.as_ref().column_count())
                .map(|i| row.get(i))
                .collect()
        })
        .unwrap()
    }

    fn insert_zero_run(conn: &Connection, id: &str, kind: &str) -> rusqlite::Result<usize> {
        conn.execute(
            "INSERT INTO workers (worker_id, kind, persona, host, status, project_root)
                VALUES (?1, ?2, 'dev', 'h', 'working', '/repo')",
            [id, kind],
        )
    }

    #[test]
    fn v17_allows_zero_run_orchestrator_and_preserves_existing_rows() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = old_ledger_with_worker(&dir.path().join("ledger.sqlite3"), 16);
        let mut expected = existing_worker_values(&conn);
        expected.push(rusqlite::types::Value::Text("/r".into()));
        expected.push(rusqlite::types::Value::Null);

        migrate(&mut conn).unwrap();

        assert_eq!(existing_worker_values(&conn), expected);
        insert_zero_run(&conn, "o1", "orchestrator").unwrap();
        assert_eq!(
            insert_zero_run(&conn, "w2", "worker")
                .unwrap_err()
                .sqlite_error()
                .unwrap()
                .extended_code
                .get(),
            rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        );
    }

    const WORKER_INSERT: &str = "INSERT INTO workers
        (worker_id, origin, kind, run_id, persona, host, status)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'working')";

    fn check_worker_shapes(conn: &Connection, accepts_new_shape: bool) {
        for origin in ["native", "import"] {
            for kind in ["worker", "orchestrator"] {
                for fields in 0..8 {
                    let id = format!("{origin}-{kind}-{fields}");
                    let run = (fields & 1 != 0).then_some("r1");
                    let persona = (fields & 2 != 0).then_some("dev");
                    let host = (fields & 4 != 0).then_some("h");
                    let accepted = origin == "import"
                        || fields == 7
                        || (accepts_new_shape && kind == "orchestrator" && fields == 6);
                    let inserted = conn.execute(
                        WORKER_INSERT,
                        (id.as_str(), origin, kind, run, persona, host),
                    );
                    assert_eq!(inserted.is_ok(), accepted, "{id}: {inserted:?}");
                }
            }
        }
    }

    #[test]
    fn v17_loosens_only_the_run_requirement_of_native_orchestrators() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = old_ledger_with_worker(&dir.path().join("ledger.sqlite3"), 16);
        check_worker_shapes(&conn, false);
        migrate(&mut conn).unwrap();
        assert_eq!(stored_floor(&conn).unwrap(), 17);
        conn.execute("DELETE FROM workers WHERE worker_id <> 'w1'", [])
            .unwrap();
        check_worker_shapes(&conn, true);
    }

    #[test]
    fn v17_reupgrade_restores_record_links_and_project_roots_after_schema_15_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        let mut conn = old_ledger_with_worker(&path, 15);
        migrate(&mut conn).unwrap();
        insert_zero_run(&conn, "o1", "orchestrator").unwrap();
        conn.execute(
            "UPDATE workers SET legacy_record_id = 'orchestrator-record' WHERE worker_id = 'o1'",
            [],
        )
        .unwrap();

        let mut rollback = step_back::StepBack::open(&path).unwrap();
        assert!(matches!(
            rollback.apply(dir.path(), None).unwrap(),
            step_back::Outcome::Applied { parked_records: 1 }
        ));
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            15
        );
        assert_eq!(
            record_links(&conn),
            (None, Some("orchestrator-record".into()))
        );
        let legacy_claim_lookup = conn.query_row(
            "SELECT task_id FROM workers WHERE legacy_record_id = 'orchestrator-record'",
            [],
            |row| row.get::<_, String>(0),
        );
        assert!(matches!(
            legacy_claim_lookup,
            Err(rusqlite::Error::QueryReturnedNoRows)
        ));
        conn.execute_batch(
            "INSERT INTO workers (worker_id, run_id, persona, host, status)
                VALUES ('w2', 'r1', 'dev', 'h', 'working');
             UPDATE schema_moves SET at_us = 1 WHERE from_version = 17 AND to_version = 15;",
        )
        .unwrap();
        migrate(&mut conn).unwrap();

        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            17
        );
        for (id, root) in [("w1", "/r"), ("o1", "/repo"), ("w2", "/r")] {
            let worker = crate::taskledger::workers::get(&conn, id).unwrap();
            assert_eq!(worker.project_root.as_deref(), Some(root), "{id}");
        }
        assert_eq!(
            record_links(&conn),
            (Some("orchestrator-record".into()), None)
        );
    }

    fn record_links(conn: &Connection) -> (Option<String>, Option<String>) {
        conn.query_row(
            "SELECT legacy_record_id, step_back_record_id FROM workers WHERE worker_id = 'o1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn migrate_empty_database_reaches_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
    }

    fn version_3_ledger() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&v1()).unwrap();
        conn.execute_batch(V2).unwrap();
        conn.execute_batch(V3).unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
        conn.execute_batch(
            "INSERT INTO projects VALUES ('p', '/r', 'now');
             INSERT INTO runs (run_id, project_id, slug, status, started_at, watchdog_pid)
                VALUES ('r1', 'p', 's', 'active', 'now', 77);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn migrate_from_version_3_adds_the_watchdog_columns_and_keeps_rows() {
        let mut conn = version_3_ledger();
        assert!(conn.prepare("SELECT watchdog_version FROM runs").is_err());
        migrate(&mut conn).unwrap();
        let (pid, version, exe): (i64, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT watchdog_pid, watchdog_version, watchdog_exe FROM runs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((pid, version, exe), (77, None, None));
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, VERSION);
        migrate(&mut conn).unwrap();
    }

    #[test]
    fn hcb_03_migrate_from_version_7_adds_backend_and_keeps_rows() {
        for start_version in [7_i64, 8_i64] {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch(&v1()).unwrap();
            for sql in [V2, V3, V4] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute_batch(&v5()).unwrap();
            conn.execute_batch(V6).unwrap();
            conn.execute_batch(&v7()).unwrap();
            if start_version >= 8 {
                conn.execute_batch(&v8()).unwrap();
            }
            conn.pragma_update(None, "user_version", start_version)
                .unwrap();
            conn.execute_batch(
                "INSERT INTO projects VALUES ('p', '/r', 'now');
                 INSERT INTO runs (run_id, project_id, slug, status, started_at)
                    VALUES ('r1', 'p', 's', 'active', 'now');
                 INSERT INTO workers (worker_id, run_id, persona, host, workspace_id, pane_id, status)
                    VALUES ('w1', 'r1', 'opus', 'h', 'ws1', 'p1', 'working');",
            )
            .unwrap();
            let mut conn = conn;
            assert!(conn.prepare("SELECT backend FROM workers").is_err());

            migrate(&mut conn).unwrap();

            let v: i64 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(v, VERSION);
            let row = crate::taskledger::workers::get(&conn, "w1").unwrap();
            assert_eq!(row.workspace_id.as_deref(), Some("ws1"));
            assert_eq!(row.pane_id.as_deref(), Some("p1"));
            assert_eq!(row.backend, crate::runtime::Backend::Herdr);

            conn.execute(
                "UPDATE workers SET backend = 'hc' WHERE worker_id = 'w1'",
                [],
            )
            .unwrap();
            let updated = crate::taskledger::workers::get(&conn, "w1").unwrap();
            assert_eq!(updated.backend, crate::runtime::Backend::Hc);
            assert!(
                conn.execute(
                    "UPDATE workers SET backend = 'tmux' WHERE worker_id = 'w1'",
                    []
                )
                .is_err(),
                "CHECK rejects unknown backend"
            );
        }
    }
}

#[cfg(test)]
mod v5_tests {
    use super::*;

    fn version_4_file(path: &std::path::Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(&v1()).unwrap();
        for sql in [V2, V3, V4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        conn.execute_batch(
            "INSERT INTO projects VALUES ('p', '/r', 'now');
             INSERT INTO runs (run_id, project_id, slug, status, started_at) VALUES ('r1', 'p', 's', 'active', 'now');
             INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, created_at, reason, bytes_on_disk)
                VALUES ('wt1', '/r', '/r/.worktrees/a', 'a', 'main', 'unlanded', 'then', 'check red', 99);
             INSERT INTO worktree_modes (worktree_id, run_id, name, scratch) VALUES ('wt1', 'r1', 'a', 0);",
        )
        .unwrap();
    }

    #[test]
    fn migrate_from_version_4_keeps_rows_and_adds_the_triage_words_and_columns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        version_4_file(&path);
        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, VERSION);
        let kept: (String, String, i64, Option<String>) = conn
            .query_row(
                "SELECT status, reason, bytes_on_disk, decision FROM worktrees WHERE worktree_id = 'wt1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(kept, ("unlanded".into(), "check red".into(), 99, None));
        conn.execute(
            "UPDATE worktrees SET status = 'archived', decision = 'ARCHIVE', archive_ref = 'refs/horch/archive/a',
                decided_at = 'now', bytes_freed = 99 WHERE worktree_id = 'wt1'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE worktrees SET status = 'trashed' WHERE worktree_id = 'wt1'",
            [],
        )
        .unwrap();
        assert!(conn
            .execute(
                "UPDATE worktrees SET status = 'lost' WHERE worktree_id = 'wt1'",
                []
            )
            .is_err());
        assert!(conn
            .execute(
                "UPDATE worktrees SET decision = 'MAYBE' WHERE worktree_id = 'wt1'",
                []
            )
            .is_err());
        let fk: i64 = conn
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(fk, 0);
        assert!(conn
            .execute(
                "INSERT INTO worktree_modes (worktree_id, run_id, name) VALUES ('nope', 'r1', 'x')",
                []
            )
            .is_err());
        drop(store);
        crate::taskledger::Store::open(&path).unwrap();
    }
}

#[cfg(test)]
mod v6_tests {
    use super::*;

    fn version_5_file(path: &std::path::Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(&v1()).unwrap();
        for sql in [V2, V3, V4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(&v5()).unwrap();
        conn.pragma_update(None, "user_version", 5).unwrap();
        conn.execute_batch(
            "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, created_at, reason, bytes_on_disk, decision)
                VALUES ('wt1', '/r', '/r/.worktrees/a', 'a', 'main', 'unlanded', 'then', 'check red', 99, 'KEEP');",
        )
        .unwrap();
    }

    #[test]
    fn migrate_from_version_5_keeps_rows_and_adds_the_measured_bytes_columns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        version_5_file(&path);
        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, VERSION);
        let kept: (String, i64, Option<String>, Option<i64>, Option<String>) = conn
            .query_row(
                "SELECT reason, bytes_on_disk, decision, bytes, bytes_measured_at FROM worktrees WHERE worktree_id = 'wt1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            kept,
            ("check red".into(), 99, Some("KEEP".into()), None, None)
        );
        conn.execute(
            "UPDATE worktrees SET bytes = 5, bytes_measured_at = 'now' WHERE worktree_id = 'wt1'",
            [],
        )
        .unwrap();
        drop(store);
        let store = crate::taskledger::Store::open(&path).unwrap();
        let bytes: i64 = store
            .conn()
            .query_row("SELECT bytes FROM worktrees", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bytes, 5);
    }
}

#[cfg(test)]
mod v7_tests {
    use super::*;
    use rusqlite::types::Value;

    fn version_6_file(path: &std::path::Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(&v1()).unwrap();
        for sql in [V2, V3, V4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(&v5()).unwrap();
        conn.execute_batch(V6).unwrap();
        conn.pragma_update(None, "user_version", 6).unwrap();
        conn.execute_batch(
            "INSERT INTO projects VALUES ('p', '/r', 'now');
             INSERT INTO runs (run_id, project_id, slug, workspace_id, orchestrator_worker_id, status, started_at)
                VALUES ('r1', 'p', 's', 'ws1', 'o1', 'active', 'now');
             INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by, status,
                    held_reason, created_at, updated_at)
                VALUES ('t1', 'r1', 1, 'a', 'a.md', 'opus', 'opus', 'queued', '2 attempts failed', 'now', 'now'),
                       ('t2', 'r1', 2, 'b', 'b.md', 'opus', 'opus', 'running', NULL, 'now', 'now');
             INSERT INTO task_deps VALUES ('t2', 't1');
             INSERT INTO task_files VALUES ('t1', 'src/a.rs', 'own');
             INSERT INTO workers (worker_id, run_id, persona, host, task_id, status, end_reason)
                VALUES ('w1', 'r1', 'opus', 'h', 't1', 'stopped', 'reaped');
             INSERT INTO checks (worker_id, at, verdict, round) VALUES ('w1', 'now', 'progress', 1);
             INSERT INTO stops (worker_id, requested_by, reason, target, result, at)
                VALUES ('w1', 'watchdog', 'stall', 'agent', 'sent', 'now');
             INSERT INTO worktrees (worktree_id, task_id, worker_id, repo_root, path, branch, base, status,
                    created_at, decision, bytes, bytes_measured_at)
                VALUES ('wt1', 't1', 'w1', '/r', '/r/.worktrees/a', 'a', 'main', 'unlanded', 'then', 'KEEP', 5, 'now');
             INSERT INTO events (at, run_id, task_id, actor, kind, text) VALUES ('now', 'r1', 't1', 'horch', 'added', 'x');
             INSERT INTO task_steps (task_id, worker_id, seq, name, status) VALUES ('t1', 'w1', 1, 'check', 'passed');
             INSERT INTO import_raw (source_kind, source_path, source_key, raw_json, imported_at)
                VALUES ('pending_mail', '/m', 'k', '{}', 'now');
             INSERT INTO import_findings (kind, detail, created_at) VALUES ('disk_heavy', 'd', 'now');
             INSERT INTO worker_waits VALUES ('w1', 'question', 'q', 'now', 'later', '[]');
             INSERT INTO worktree_modes VALUES ('wt1', 'r1', 'a', 0);",
        )
        .unwrap();
    }

    pub(super) type Dump = Vec<(String, Vec<String>, Vec<Vec<Value>>)>;

    pub(super) fn dump(conn: &Connection, only: Option<&Dump>) -> Dump {
        let tables: Vec<String> = match only {
            Some(d) => d.iter().map(|(t, _, _)| t.clone()).collect(),
            None => conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap(),
        };
        tables
            .into_iter()
            .map(|table| {
                let columns: Vec<String> = match only {
                    Some(d) => d.iter().find(|(t, _, _)| *t == table).unwrap().1.clone(),
                    None => conn
                        .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
                        .unwrap()
                        .query_map([&table], |r| r.get(0))
                        .unwrap()
                        .collect::<rusqlite::Result<_>>()
                        .unwrap(),
                };
                let list = columns.join(", ");
                let sql = format!("SELECT {list} FROM {table} ORDER BY {list}");
                let rows = conn
                    .prepare(&sql)
                    .unwrap()
                    .query_map([], |r| {
                        (0..columns.len()).map(|i| r.get::<_, Value>(i)).collect()
                    })
                    .unwrap()
                    .collect::<rusqlite::Result<_>>()
                    .unwrap();
                (table, columns, rows)
            })
            .collect()
    }

    #[test]
    fn trf_01_migration_keeps_every_row_and_defaults_the_new_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        version_6_file(&path);
        let before = {
            let conn = Connection::open(&path).unwrap();
            dump(&conn, None)
        };
        assert_eq!(before.len(), 15);
        assert!(
            before
                .iter()
                .all(|(t, _, rows)| !rows.is_empty() || t == "sqlite_sequence"),
            "every table holds a row: {before:?}"
        );

        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, VERSION);
        assert_eq!(dump(conn, Some(&before)), before, "no row changed");

        type TaskRow = (
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            i64,
        );
        let task: Vec<TaskRow> = conn
            .prepare(
                "SELECT work_kind, review_mode, ticket_snapshot, ticket_sha, check_none FROM tasks",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(task, vec![(None, None, None, None, 0); 2]);
        let run: (Option<String>, Option<String>, Option<String>, i64, Option<String>) = conn
            .query_row(
                "SELECT default_check, pr_declined_reason, orchestrator_stopped_at, orchestrator_respawns, last_respawn_at FROM runs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(run, (None, None, None, 0, None));
        let handoff: Option<String> = conn
            .query_row("SELECT handoff_path FROM workers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(handoff, None);
        for table in ["run_gates", "outbox"] {
            let n: i64 = conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table} starts empty");
        }

        conn.execute(
            "UPDATE tasks SET work_kind = ?1, review_mode = ?2, held_reason = ?3 WHERE task_id = 't1'",
            [WorkKind::Security.as_str(), ReviewMode::NoReview.as_str(), HeldReason::Unlanded.as_str()],
        )
        .unwrap();
        assert!(conn
            .execute("UPDATE tasks SET work_kind = 'chore'", [])
            .is_err());
        assert!(conn
            .execute("UPDATE tasks SET review_mode = 'some'", [])
            .is_err());
        assert!(conn.execute("UPDATE tasks SET check_none = 2", []).is_err());
        conn.execute(
            "UPDATE workers SET end_reason = ?1, handoff_path = 'h.md'",
            [EndReason::HandedOff.as_str()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO run_gates (run_id, tip_sha, command, exit_code, log_path, started_at, ended_at)
                VALUES ('r1', 'abc', 'just gate', 0, '/l', 'now', 'now')",
            [],
        )
        .unwrap();
        let wake = "INSERT INTO outbox (id, run_id, event, key, text, created_at) VALUES (?1, 'r1', ?2, 'r1:settled:run', 'x', 'now')";
        conn.execute(wake, ["u1", OutboxEvent::Settled.as_str()])
            .unwrap();
        assert!(
            conn.execute(wake, ["u2", "settled"]).is_err(),
            "key is unique"
        );
        assert!(conn
            .execute("INSERT INTO outbox (id, run_id, event, key, text, created_at) VALUES ('u3', 'r1', 'woke', 'k3', 'x', 'now')", [])
            .is_err());
        assert!(conn
            .execute("INSERT INTO outbox (id, run_id, event, key, text, created_at) VALUES ('u4', 'nope', 'held', 'k4', 'x', 'now')", [])
            .is_err(), "run_id must name a run");
        drop(store);
        let store = crate::taskledger::Store::open(&path).unwrap();
        let n: i64 = store
            .conn()
            .query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    pub(super) fn file_at(path: &std::path::Path, version: i64) {
        let conn = Connection::open(path).unwrap();
        let steps = [
            v1(),
            V2.into(),
            V3.into(),
            V4.into(),
            v5(),
            V6.into(),
            v7(),
            v8(),
            V9.into(),
            V10.into(),
            V11.into(),
            v12(),
            v13(),
            v14(),
            v15(),
        ];
        assert_eq!(steps.len() as i64, VERSION_BEFORE_THE_LIST);
        for sql in steps.into_iter().take(version as usize) {
            conn.execute_batch(&sql).unwrap();
        }
        for migration in MIGRATIONS
            .iter()
            .take((version - VERSION_BEFORE_THE_LIST).max(0) as usize)
        {
            (migration.apply)(&conn).unwrap();
        }
        conn.execute("INSERT INTO projects VALUES ('p', '/r', 'now')", [])
            .unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
    }

    fn schema_text(conn: &Connection) -> Vec<(String, String, Option<String>)> {
        conn.prepare("SELECT type, name, sql FROM sqlite_master ORDER BY type, name")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn cms_07_migration_keeps_the_step_rows_and_takes_the_comment_sweep_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        version_6_file(&path);
        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let old: (String, String) = conn
            .query_row("SELECT name, status FROM task_steps", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(old, ("check".to_string(), "passed".to_string()));
        conn.execute(
            "INSERT INTO task_steps (task_id, worker_id, seq, name, status)
             VALUES ('t1', 'w1', 2, 'comment-sweep', 'pending')",
            [],
        )
        .unwrap();
        assert!(conn
            .execute(
                "INSERT INTO task_steps (task_id, worker_id, seq, name, status)
                 VALUES ('t1', 'w1', 3, 'no-such-step', 'pending')",
                [],
            )
            .is_err());
    }

    #[test]
    fn trf_48_every_old_version_migrates_to_current() {
        let fresh_dir = tempfile::tempdir().unwrap();
        let fresh = crate::taskledger::Store::open(&fresh_dir.path().join("l.sqlite3")).unwrap();
        let want = schema_text(fresh.conn());
        for version in 1..VERSION {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ledger.sqlite3");
            file_at(&path, version);
            let store = crate::taskledger::Store::open(&path)
                .unwrap_or_else(|e| panic!("version {version}: {e:#}"));
            let v: i64 = store
                .conn()
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(v, VERSION, "version {version}");
            assert_eq!(schema_text(store.conn()), want, "version {version}");
            let rows: i64 = store
                .conn()
                .query_row("SELECT count(*) FROM projects", [], |r| r.get(0))
                .unwrap();
            assert_eq!(rows, 1, "version {version}");
            let copies = backups_in(dir.path());
            assert_eq!(copies.len(), 1, "version {version}: {copies:?}");
            let name = copies[0]
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            assert!(
                name.starts_with(&format!("ledger.v{version}-backup-")),
                "{name}"
            );
        }
    }
}

#[cfg(test)]
mod category_tests {
    use super::v7_tests::file_at;
    use super::*;

    fn version_12_file_with_a_task(path: &std::path::Path) {
        file_at(path, 12);
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "INSERT INTO runs (run_id, project_id, slug, status, started_at)
                VALUES ('r1', 'p', 's', 'active', 'now');
             INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona,
                claimable_by, status, created_at, updated_at)
                VALUES ('t1', 'r1', 1, 'old', 'a.md', 'dev', 'dev', 'queued', 'now', 'now');",
        )
        .unwrap();
    }

    fn set_category(conn: &Connection, word: &str) -> rusqlite::Result<usize> {
        conn.execute(
            "UPDATE tasks SET category = ?1 WHERE task_id = 't1'",
            [word],
        )
    }

    #[test]
    fn fu_b04_version_12_migrates_with_a_checked_nullable_category() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        version_12_file_with_a_task(&path);
        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let old: Option<String> = conn
            .query_row("SELECT category FROM tasks WHERE task_id = 't1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(old, None);
        for c in crate::skill_graph::Category::ALL {
            assert_eq!(set_category(conn, c.as_str()).unwrap(), 1, "{c}");
        }
        assert!(set_category(conn, "cooking").is_err());
    }

    #[test]
    fn fu_b04_a_fresh_ledger_refuses_an_unknown_category() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'tasks'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            sql.contains(&crate::skill_graph::Category::check("category")),
            "{sql}"
        );
    }
}

#[cfg(test)]
mod v14_tests {
    use super::v7_tests::file_at;
    use super::*;

    fn version_13_file_with_rows(path: &Path) {
        file_at(path, 13);
        Connection::open(path)
            .unwrap()
            .execute_batch(
                "INSERT INTO runs (run_id, project_id, slug, status, started_at)
                    VALUES ('r1', 'p', 's', 'active', 'now');
                 INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona,
                    claimable_by, status, created_at, updated_at)
                    VALUES ('t1', 'r1', 1, 'old', 'a.md', 'dev', 'dev', 'queued', 'now', 'now');
                 INSERT INTO workers (worker_id, run_id, persona, host, status)
                    VALUES ('w1', 'r1', 'dev', 'h', 'working');
                 INSERT INTO outbox (id, run_id, event, key, text, created_at)
                    VALUES ('o1', 'r1', 'held', 'k1', 'x', 'now');
                 INSERT INTO task_steps (task_id, worker_id, seq, name, status)
                    VALUES ('t1', 'w1', 1, 'check', 'passed');
                 INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind, text)
                    VALUES (3, 'then', 'r1', 't1', 'w1', 'horch', 'dismissed', 'first'),
                           (9, 'now', 'r1', NULL, NULL, 'operator', 'note', 'last');",
            )
            .unwrap();
    }

    fn migrated() -> (tempfile::TempDir, crate::taskledger::Store) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        version_13_file_with_rows(&path);
        let store = crate::taskledger::Store::open(&path).unwrap();
        (dir, store)
    }

    fn columns(conn: &Connection, table: &str) -> Vec<String> {
        conn.prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
            .unwrap()
            .query_map([table], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn indexes(conn: &Connection, table: &str) -> Vec<String> {
        let mut found: Vec<String> = conn
            .prepare(
                "SELECT (SELECT group_concat(name, ', ') FROM pragma_index_info(l.name))
                   FROM pragma_index_list(?1) l WHERE l.origin = 'c'",
            )
            .unwrap()
            .query_map([table], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        found.sort();
        found
    }

    const NEW_TABLES: &[(&str, &str, &[&str])] = &[
        (
            "run_files",
            "file_id, run_id, task_id, worker_id, kind, original_path, evidence_path, sha256, recorded_at",
            &["run_id, kind", "task_id, kind"],
        ),
        (
            "task_waits",
            "wait_id, run_id, task_id, reason, sub_reason, cause_ref, started_at, ended_at",
            &["run_id, task_id, ended_at"],
        ),
        (
            "run_states",
            "state_id, run_id, state, item_kind, item_ref, started_at, ended_at",
            &["run_id, ended_at"],
        ),
        (
            "task_conflicts",
            "conflict_id, run_id, task_id, worker_id, target_branch, target_sha, files_json, at",
            &[],
        ),
        ("task_changed_files", "task_id, worker_id, path", &[]),
        (
            "compactions",
            "compaction_id, run_id, task_id, worker_id, role, requested_at, ready_at, completed_at, \
             tokens_before, tokens_after, threshold, handoff_evidence_path, outcome, note",
            &[],
        ),
        (
            "searches",
            "search_id, run_id, task_id, worker_id, role, persona, project, workspace, kind, source, \
             query_terms, query_sha256, at",
            &["kind, at", "run_id, at", "task_id, at", "worker_id, kind, at"],
        ),
        (
            "search_hits",
            "search_id, rank, result_id, score, hit_class, in_start_together, followed_at, followed_via",
            &["result_id, search_id", "search_id, result_id"],
        ),
        (
            "run_merges",
            "merge_id, run_id, pr_number, pr_tip_sha, outcome, conditions_json, merge_commit, actor, at",
            &[],
        ),
    ];

    #[test]
    fn version_13_migrates_to_14_with_every_new_table_and_index() {
        let (_dir, store) = migrated();
        for (table, want, want_indexes) in NEW_TABLES {
            assert_eq!(columns(store.conn(), table).join(", "), *want, "{table}");
            assert_eq!(indexes(store.conn(), table), *want_indexes, "{table}");
        }
        assert_eq!(
            indexes(store.conn(), "events"),
            [
                "run_id, mail_id",
                "task_id, event_id",
                "worker_id, event_id"
            ]
        );
    }

    #[test]
    fn version_13_rows_read_back_with_the_defaults_of_the_new_columns() {
        let (_dir, store) = migrated();
        let conn = store.conn();
        let run = crate::taskledger::runs::get(conn, "r1").unwrap();
        assert!(!run.auto_spawn_paused && !run.auto_merge);
        assert_eq!(
            [
                run.auto_spawn_paused_reason,
                run.merge_method,
                run.pr_merged_at,
                run.pr_merge_commit
            ],
            [None, None, None, None]
        );
        let task = crate::taskledger::tasks::get(conn, "t1").unwrap();
        assert_eq!(task.supersedes_task_id, None);
        let worker = crate::taskledger::workers::get(conn, "w1").unwrap();
        assert_eq!(
            [
                worker.controller_worker_id,
                worker.brief_path,
                worker.requested_persona,
                worker.substituted_from,
                worker.substitution_reason
            ],
            [None, None, None, None, None]
        );
        let kept: (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT (SELECT dropped_at FROM outbox), (SELECT answers_path FROM task_steps)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(kept, (None, None));
    }

    #[test]
    fn version_13_events_keep_their_rows_and_ids_and_take_the_new_kinds() {
        let (_dir, store) = migrated();
        let conn = store.conn();
        let kept: Vec<String> = conn
            .prepare(
                "SELECT concat_ws('|', event_id, at, run_id, task_id, worker_id, actor, kind, text,
                    mail_id, from_role, to_role, ref_path) FROM events ORDER BY event_id",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            kept,
            [
                "3|then|r1|t1|w1|horch|dismissed|first",
                "9|now|r1|operator|note|last"
            ]
        );
        let insert =
            "INSERT INTO events (at, run_id, actor, kind, mail_id, from_role, to_role, ref_path)
                      VALUES ('now', 'r1', 'horch', ?1, 'm', 'a', 'b', '/f')";
        for kind in [
            EventKind::AutoSpawned,
            EventKind::AutoSpawnRefused,
            EventKind::PrMerged,
        ] {
            conn.execute(insert, [kind.as_str()]).unwrap();
        }
        assert_eq!(conn.last_insert_rowid(), 12);
        assert!(conn.execute(insert, ["no_such_kind"]).is_err());
    }

    #[test]
    fn the_new_tables_refuse_a_word_that_is_not_in_the_enum() {
        let (_dir, store) = migrated();
        let conn = store.conn();
        conn.execute_batch(
            "INSERT INTO searches (search_id, kind, source, query_terms, query_sha256, at)
                VALUES (1, 'skill', 'skills_search', 2, 'x', 'now');",
        )
        .unwrap();
        let cases = [
            ("INSERT INTO run_files VALUES ('f', 'r1', NULL, NULL, ?1, '/a', NULL, 'x', 'now')", "spool", "brief"),
            ("INSERT INTO task_waits (run_id, task_id, reason, started_at) VALUES ('r1', 't1', ?1, 'now')", "waiting", "held"),
            ("INSERT INTO task_waits (run_id, task_id, reason, sub_reason, started_at) VALUES ('r1', 't1', 'spawn_refused', ?1, 'now')", "tired", "pool_pace"),
            ("INSERT INTO run_states (run_id, state, started_at) VALUES ('r1', ?1, 'now')", "idle", "working"),
            ("INSERT INTO compactions (run_id, worker_id, outcome) VALUES ('r1', 'w1', ?1)", "lost", "ready"),
            ("INSERT INTO run_merges (run_id, outcome, conditions_json, actor, at) VALUES ('r1', ?1, '[]', 'horch', 'now')", "maybe", "blocked"),
            ("INSERT INTO run_merges (run_id, outcome, conditions_json, actor, at) VALUES ('r1', 'failed', '[]', ?1, 'now')", "nobody", "operator"),
            ("INSERT INTO searches (kind, source, query_terms, query_sha256, at) VALUES (?1, 'map_selector', 1, 'x', 'now')", "book", "teammate"),
            ("INSERT INTO searches (kind, source, query_terms, query_sha256, at) VALUES ('skill', ?1, 1, 'x', 'now')", "web", "claim_load_first"),
            ("INSERT INTO search_hits (search_id, rank, result_id, score, hit_class) VALUES (1, 1, 'a', 0.5, ?1)", "best", "related"),
            ("INSERT INTO search_hits (search_id, rank, result_id, score, followed_via) VALUES (1, 2, 'b', 0.5, ?1)", "luck", "skill_step"),
        ];
        for (sql, unknown, known) in cases {
            assert!(conn.execute(sql, [unknown]).is_err(), "{unknown}: {sql}");
            conn.execute(sql, [known])
                .unwrap_or_else(|e| panic!("{known}: {sql}: {e}"));
        }
    }

    #[test]
    fn a_held_wait_takes_a_sub_reason_that_is_no_spawn_refusal() {
        let (_dir, store) = migrated();
        store
            .conn()
            .execute(
                "INSERT INTO task_waits (run_id, task_id, reason, sub_reason, started_at)
                 VALUES ('r1', 't1', 'held', 'unlanded', 'now')",
                [],
            )
            .unwrap();
    }
}

#[cfg(test)]
mod v15_tests {
    use super::v7_tests::{dump, file_at};
    use super::*;
    use rusqlite::types::Value;

    const ROWS: &str = "INSERT INTO runs (run_id, project_id, slug, status, started_at)
            VALUES ('r1', 'p', 's', 'active', 'now');
         INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by,
                status, created_at, updated_at)
            VALUES ('t1', 'r1', 1, 'first', 'a.md', 'dev', 'dev', 'done', 'now', 'now');
         INSERT INTO tasks VALUES ('t2', 'r1', 2, 'second', 'b.md', 'url', 'spec', 'dev', 'opus',
            'opus', 'busy', 'build', 0, 7, 3, 'shared', 'just check', 'review', 't1', 'queued', 2,
            'w1', 'half', 'native', 11, 'c', 'u', 'f', 'held', 1, 'security', 'full', 'text', 'sha',
            1, '[\"tdd\"]', 'rust', 't1');
         INSERT INTO task_deps VALUES ('t2', 't1');
         INSERT INTO task_files VALUES ('t2', 'src/a.rs', 'own');
         INSERT INTO workers (worker_id, run_id, persona, host, task_id, status)
            VALUES ('w1', 'r1', 'dev', 'h', 't2', 'working');
         INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, created_at)
            VALUES ('wt1', 't2', '/r', '/r/.worktrees/a', 'a', 'main', 'open', 'now');";

    fn version_14_file() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        file_at(&path, 14);
        Connection::open(&path)
            .unwrap()
            .execute_batch(ROWS)
            .unwrap();
        (dir, path)
    }

    fn full_task_values(conn: &Connection) -> Vec<Value> {
        conn.query_row("SELECT * FROM tasks WHERE task_id = 't2'", [], |r| {
            (0..r.as_ref().column_count()).map(|i| r.get(i)).collect()
        })
        .unwrap()
    }

    #[test]
    fn migrate_from_version_14_keeps_every_row_and_every_task_column() {
        let (_dir, path) = version_14_file();
        let old = Connection::open(&path).unwrap();
        assert!(!full_task_values(&old).contains(&Value::Null));
        let before = dump(&old, None);
        drop(old);

        let store = crate::taskledger::Store::open(&path).unwrap();

        assert_eq!(dump(store.conn(), Some(&before)), before);
        let task = crate::taskledger::tasks::get(store.conn(), "t2").unwrap();
        assert_eq!(task.worktree_group, None);
    }

    #[test]
    fn migrate_from_version_14_keeps_the_references_to_a_task() {
        let (_dir, path) = version_14_file();
        let store = crate::taskledger::Store::open(&path).unwrap();
        for sql in [
            "INSERT INTO task_files VALUES ('gone', 'src/b.rs', 'own')",
            "UPDATE tasks SET parent_task_id = 'gone'",
            "UPDATE tasks SET supersedes_task_id = 'gone'",
            "DELETE FROM tasks WHERE task_id = 't1'",
        ] {
            assert!(store.conn().execute(sql, []).is_err(), "{sql}");
        }
    }

    #[test]
    fn version_15_takes_the_group_words_and_no_other() {
        let (_dir, path) = version_14_file();
        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let mode = "UPDATE tasks SET worktree_mode = ?1, worktree_group = 'g'";
        assert_eq!(conn.execute(mode, ["group"]).unwrap(), 2);
        assert!(conn.execute(mode, ["pair"]).is_err());
        let member = "INSERT INTO worktree_group_tasks VALUES ('wt1', 't2', 'w1', 'sha', ?1, NULL)
                      ON CONFLICT DO UPDATE SET member_status = excluded.member_status";
        for status in GroupMemberStatus::ALL {
            assert_eq!(conn.execute(member, [status.as_str()]).unwrap(), 1);
        }
        assert!(conn.execute(member, ["queued"]).is_err());
    }

    #[test]
    fn version_15_takes_1_open_group_worktree_for_each_branch() {
        let (_dir, path) = version_14_file();
        let store = crate::taskledger::Store::open(&path).unwrap();
        let conn = store.conn();
        let insert = "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status,
                          created_at, group_name)
                      VALUES (?1, '/r', '/r/.worktrees/' || ?1, 'run-G-g', 'run', 'open', 'now', 'g')";
        conn.execute(insert, ["g1"]).unwrap();
        assert!(conn.execute(insert, ["g2"]).is_err());
        conn.execute(
            "UPDATE worktrees SET status = 'cleaned' WHERE worktree_id = 'g1'",
            [],
        )
        .unwrap();
        conn.execute(insert, ["g2"]).unwrap();
    }

    #[test]
    fn schema_16_upgrades_a_version_15_ledger() {
        let (dir, path) = version_14_file();
        let old = Connection::open(&path).unwrap();
        old.pragma_update(None, "foreign_keys", false).unwrap();
        old.execute_batch(&v15()).unwrap();
        old.pragma_update(None, "user_version", 15).unwrap();
        let before = dump(&old, None);
        drop(old);

        let store = crate::taskledger::Store::open(&path).unwrap();

        assert_eq!(dump(store.conn(), Some(&before)), before);
        let backups: Vec<i64> = backups_in(dir.path()).iter().map(|b| b.version).collect();
        assert_eq!(backups, [15]);
        for table in ["task_gates", "task_loops"] {
            let rows: i64 = store
                .conn()
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(rows, 0, "{table}");
        }
    }

    #[test]
    fn schema_16_has_both_tables() {
        let (_dir, path) = version_14_file();
        let store = crate::taskledger::Store::open(&path).unwrap();
        let accepts = |sql: &str| store.conn().execute(sql, []).is_ok();
        for refused in [
            "INSERT INTO task_gates (task_id, default_ans, timeout_s) VALUES ('t1', 'maybe', 30)",
            "INSERT INTO task_gates (task_id, default_ans, timeout_s) VALUES ('t1', 'yes', 4)",
            "INSERT INTO task_gates (task_id, default_ans, timeout_s) VALUES ('t1', 'yes', 3601)",
            "INSERT INTO task_gates (task_id, default_ans, timeout_s) VALUES ('gone', 'yes', 30)",
            "INSERT INTO task_loops VALUES ('t1', '[\"04\"]', 0, 1)",
            "INSERT INTO task_loops VALUES ('t1', '[\"04\"]', 6, 1)",
            "INSERT INTO task_loops VALUES ('t1', '[\"04\"]', 3, 0)",
            "INSERT INTO task_loops VALUES ('gone', '[\"04\"]', 3, 1)",
        ] {
            assert!(!accepts(refused), "{refused}");
        }
        assert!(accepts(
            "INSERT INTO task_gates (task_id, default_ans, timeout_s) VALUES ('t1', 'yes', 30)"
        ));
        assert!(!accepts("UPDATE task_gates SET answer = 'maybe'"));
        assert!(!accepts("UPDATE task_gates SET answered_by = 'watchdog'"));
        assert!(accepts(
            "UPDATE task_gates SET answer = 'no', answered_by = 'default'"
        ));
        assert!(accepts(
            "INSERT INTO task_loops VALUES ('t1', '[\"04\"]', 3, 1)"
        ));
    }

    #[test]
    fn a_second_upgrade_to_schema_16_keeps_the_schema_of_the_first() {
        let (_dir, path) = version_14_file();
        let schema_of = |conn: &Connection| -> Vec<(String, Option<String>)> {
            let sql = "SELECT name, sql FROM sqlite_master ORDER BY name";
            let mut objects = conn.prepare(sql).unwrap();
            let objects = objects.query_map([], |r| Ok((r.get(0)?, r.get(1)?)));
            objects.unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        let first = crate::taskledger::Store::open(&path).unwrap();
        let after_the_first = schema_of(first.conn());
        let back_to_15 = first.conn().pragma_update(None, "user_version", 15);
        back_to_15.unwrap();
        drop(first);

        let second = crate::taskledger::Store::open(&path).unwrap();

        assert_eq!(schema_of(second.conn()), after_the_first);
    }

    #[test]
    fn a_task_records_a_commit_1_time() {
        let (_dir, path) = version_14_file();
        let store = crate::taskledger::Store::open(&path).unwrap();
        let insert = "INSERT INTO task_commits VALUES (?1, 'w1', 'sha', 'now')";
        store.conn().execute(insert, ["t2"]).unwrap();
        assert!(store.conn().execute(insert, ["t2"]).is_err());
        assert!(store.conn().execute(insert, ["gone"]).is_err());
    }
}

#[cfg(test)]
mod backup_tests {
    use super::v7_tests::file_at;
    use super::*;

    fn listed(dir: &Path) -> Vec<String> {
        backups_in(dir)
            .iter()
            .map(|b| b.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn backup_at(dir: &Path, name: &str, version: i64) {
        file_at(&dir.join(name), version);
    }

    fn user_version(path: &Path) -> i64 {
        Connection::open(path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    fn ledger_at(dir: &Path, version: i64) -> PathBuf {
        let path = dir.join("ledger.sqlite3");
        file_at(&path, version);
        path
    }

    fn newer_ledger(dir: &Path) -> PathBuf {
        let path = ledger_at(dir, VERSION);
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", VERSION + 1)
            .unwrap();
        path
    }

    fn hint(path: &Path) -> String {
        let mut conn = Connection::open(path).unwrap();
        format!("{:#}", migrate(&mut conn).unwrap_err())
    }

    fn temp_of(dir: &Path, start: u64) -> PathBuf {
        let pid = std::process::id();
        let path = dir.join(format!(".ledger-backup.tmp-{pid}-{start}-0123456789ab"));
        std::fs::write(&path, b"SQLite format 3\0partial").unwrap();
        path
    }

    fn own_start() -> u64 {
        crate::procid::start_time(std::process::id()).unwrap()
    }

    #[test]
    fn a_migration_from_12_keeps_its_own_backup_beside_v7_v8_v9() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v7-backup-20261001T000000Z.sqlite3", 7);
        backup_at(dir.path(), "ledger.v8-backup-20261101T000000Z.sqlite3", 8);
        backup_at(dir.path(), "ledger.v9-backup-20261120T000000Z.sqlite3", 9);
        let path = ledger_at(dir.path(), 12);

        crate::taskledger::Store::open(&path).unwrap();

        let names = listed(dir.path());
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(
            &names[..2],
            [
                "ledger.v8-backup-20261101T000000Z.sqlite3",
                "ledger.v9-backup-20261120T000000Z.sqlite3"
            ]
        );
        assert!(names[2].starts_with("ledger.v12-backup-"), "{names:?}");
        assert_eq!(user_version(&dir.path().join(&names[2])), 12);
    }

    #[test]
    fn a_migration_from_13_keeps_its_own_backup_and_the_2_newest_others() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v9-backup-20261001T000000Z.sqlite3", 9);
        backup_at(dir.path(), "ledger.v11-backup-20261101T000000Z.sqlite3", 11);
        backup_at(dir.path(), "ledger.v12-backup-20261120T000000Z.sqlite3", 12);

        crate::taskledger::Store::open(&ledger_at(dir.path(), 13)).unwrap();

        let names = listed(dir.path());
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(
            &names[..2],
            [
                "ledger.v11-backup-20261101T000000Z.sqlite3",
                "ledger.v12-backup-20261120T000000Z.sqlite3"
            ]
        );
        assert_eq!(user_version(&dir.path().join(&names[2])), 13);
    }

    #[test]
    fn a_newer_stamp_wins_over_a_higher_version() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v12-backup-20261120T000000Z.sqlite3", 12);
        backup_at(dir.path(), "ledger.v9-backup-20261001T000000Z.sqlite3", 9);
        backup_at(dir.path(), "ledger.v11-backup-20261201T000000Z.sqlite3", 11);
        assert_eq!(
            listed(dir.path()),
            [
                "ledger.v9-backup-20261001T000000Z.sqlite3",
                "ledger.v12-backup-20261120T000000Z.sqlite3",
                "ledger.v11-backup-20261201T000000Z.sqlite3",
            ]
        );
        let text = hint(&newer_ledger(dir.path()));
        assert!(
            text.contains("ledger.v11-backup-20261201T000000Z.sqlite3"),
            "{text}"
        );
        assert_eq!(text.lines().count(), 2, "{text}");
    }

    #[test]
    fn in_the_same_second_the_counter_orders_after_the_plain_stamp() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(
            dir.path(),
            "ledger.v12-backup-20261201T000000Z-3.sqlite3",
            12,
        );
        backup_at(
            dir.path(),
            "ledger.v12-backup-20261201T000000Z-2.sqlite3",
            12,
        );
        backup_at(dir.path(), "ledger.v12-backup-20261201T000000Z.sqlite3", 12);
        assert_eq!(
            listed(dir.path()),
            [
                "ledger.v12-backup-20261201T000000Z.sqlite3",
                "ledger.v12-backup-20261201T000000Z-2.sqlite3",
                "ledger.v12-backup-20261201T000000Z-3.sqlite3",
            ]
        );
        let text = hint(&newer_ledger(dir.path()));
        assert!(text.contains("20261201T000000Z-3.sqlite3"), "{text}");
    }

    #[test]
    fn a_second_backup_in_the_same_second_takes_the_next_counter() {
        let dir = tempfile::tempdir().unwrap();
        let stamp = "20261201T000000Z";
        let first = free_name(dir.path(), 12, stamp);
        std::fs::write(&first, b"").unwrap();
        let second = free_name(dir.path(), 12, stamp);
        std::fs::write(&second, b"").unwrap();
        let third = free_name(dir.path(), 12, stamp);
        assert_eq!(
            [&first, &second, &third].map(|p| p.file_name().unwrap().to_owned()),
            [
                "ledger.v12-backup-20261201T000000Z.sqlite3",
                "ledger.v12-backup-20261201T000000Z-2.sqlite3",
                "ledger.v12-backup-20261201T000000Z-3.sqlite3",
            ]
            .map(std::ffi::OsString::from)
        );
    }

    #[test]
    fn a_name_that_does_not_parse_is_never_deleted_and_never_offered() {
        let dir = tempfile::tempdir().unwrap();
        let odd = [
            "ledger.v12-backup-latest.sqlite3",
            "ledger.v12-backup-20261399T000000Z.sqlite3",
            "ledger.v012-backup-20261201T000000Z.sqlite3",
            "ledger.v12-backup-20261201T000000Z-1.sqlite3",
            "ledger.v12-backup-20261201T000000Z-02.sqlite3",
        ];
        for name in odd {
            backup_at(dir.path(), name, 12);
        }
        assert_eq!(listed(dir.path()), Vec::<String>::new());
        let text = hint(&newer_ledger(dir.path()));
        assert!(!text.contains("backup"), "{text}");
        std::fs::remove_file(dir.path().join("ledger.sqlite3")).unwrap();
        for stamp in ["20260101", "20260201", "20260301"] {
            backup_at(
                dir.path(),
                &format!("ledger.v11-backup-{stamp}T000000Z.sqlite3"),
                11,
            );
        }
        crate::taskledger::Store::open(&ledger_at(dir.path(), 12)).unwrap();
        for name in odd {
            assert!(dir.path().join(name).exists(), "{name}");
        }
    }

    #[test]
    fn a_newer_schema_is_refused_without_the_write_lock() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v12-backup-20261201T000000Z.sqlite3", 12);
        let path = newer_ledger(dir.path());
        let writer = Connection::open(&path).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();

        let text = hint(&path);

        assert!(text.contains("copy the backup"), "{text}");
    }

    fn ledger_of_a_killed_horch(dir: &Path) -> PathBuf {
        let live = tempfile::tempdir().unwrap();
        let source = newer_ledger(live.path());
        let conn = Connection::open(&source).unwrap();
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .unwrap();
        conn.execute_batch(
            "CREATE TABLE later (n INTEGER);
             INSERT INTO later SELECT value FROM json_each('[1,2,3]');",
        )
        .unwrap();
        for name in ["ledger.sqlite3", "ledger.sqlite3-wal", "ledger.sqlite3-shm"] {
            std::fs::copy(live.path().join(name), dir.join(name)).unwrap();
        }
        dir.join("ledger.sqlite3")
    }

    #[cfg(unix)]
    #[test]
    fn the_printed_steps_restore_a_ledger_that_has_a_live_write_log() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("it's a folder");
        std::fs::create_dir(&folder).unwrap();
        let backup = "ledger.v12-backup-20261201T000000Z.sqlite3";
        backup_at(&folder, backup, 12);
        let path = ledger_of_a_killed_horch(&folder);
        let text = hint(&ledger_of_a_killed_horch(&folder));

        ledger_of_a_killed_horch(&folder);
        run_the_steps_of(&text);

        check_backup(&path, 12).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_forgotten_process_cannot_write_into_the_ledger_that_the_printed_steps_restore() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v15-backup-20261201T000000Z.sqlite3", 15);
        let path = newer_ledger(dir.path());
        let text = hint(&path);
        let forgotten = Connection::open(&path).unwrap();
        forgotten
            .query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .unwrap();
        forgotten
            .execute_batch("CREATE TABLE later (n INTEGER)")
            .unwrap();

        run_the_steps_of(&text);
        drop(forgotten);

        check_backup(&path, 15).unwrap();
    }

    #[cfg(unix)]
    fn run_the_steps_of(text: &str) {
        let steps = text.split('`').nth(1).unwrap_or_else(|| panic!("{text}"));
        let ran = std::process::Command::new("sh")
            .args(["-c", steps])
            .status()
            .unwrap();
        assert!(ran.success(), "{steps}");
    }

    #[test]
    fn the_hint_skips_a_broken_newest_backup_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v11-backup-20261101T000000Z.sqlite3", 11);
        let broken = "ledger.v12-backup-20261201T000000Z.sqlite3";
        std::fs::write(dir.path().join(broken), b"SQLite format 3\0cut").unwrap();
        let text = hint(&newer_ledger(dir.path()));
        assert!(
            text.contains("copy the backup")
                && text.contains("ledger.v11-backup-20261101T000000Z.sqlite3"),
            "{text}"
        );
        assert!(
            text.contains(broken) && text.contains("not offered"),
            "{text}"
        );

        std::fs::remove_file(
            dir.path()
                .join("ledger.v11-backup-20261101T000000Z.sqlite3"),
        )
        .unwrap();
        let text = hint(&dir.path().join("ledger.sqlite3"));
        assert!(!text.contains("copy the backup"), "{text}");
        assert!(text.contains("No backup in"), "{text}");
    }

    #[test]
    fn the_hint_skips_a_backup_whose_version_is_not_its_name() {
        let dir = tempfile::tempdir().unwrap();
        backup_at(dir.path(), "ledger.v11-backup-20261101T000000Z.sqlite3", 11);
        backup_at(dir.path(), "ledger.v12-backup-20261201T000000Z.sqlite3", 10);
        let text = hint(&newer_ledger(dir.path()));
        assert!(text.contains("copy the backup"), "{text}");
        assert!(
            text.contains("ledger.v11-backup-20261101T000000Z.sqlite3"),
            "{text}"
        );
    }

    #[test]
    fn a_kill_between_write_and_rename_leaves_no_offered_backup_and_is_cleaned() {
        let dir = tempfile::tempdir().unwrap();
        let dead = temp_of(dir.path(), own_start() + 1);
        let live = temp_of(dir.path(), own_start());
        assert_eq!(listed(dir.path()), Vec::<String>::new());
        let text = hint(&newer_ledger(dir.path()));
        assert!(!text.contains("copy the backup"), "{text}");

        std::fs::remove_file(dir.path().join("ledger.sqlite3")).unwrap();
        crate::taskledger::Store::open(&ledger_at(dir.path(), 12)).unwrap();
        assert!(!dead.exists(), "the temporary file of a dead process stays");
        assert!(
            live.exists(),
            "the temporary file of a live process is gone"
        );
        let names = listed(dir.path());
        assert_eq!(names.len(), 1, "{names:?}");
        assert_eq!(user_version(&dir.path().join(&names[0])), 12);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_backup_stops_the_migration_and_leaves_the_ledger() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = ledger_at(dir.path(), 12);
        let before = std::fs::read(&path).unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
        let mut conn = Connection::open(&path).unwrap();
        let failed = migrate(&mut conn);
        drop(conn);
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let text = format!("{:#}", failed.unwrap_err());
        assert!(text.contains("backup"), "{text}");
        assert_eq!(user_version(&path), 12);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["ledger.sqlite3"]);
    }

    #[test]
    fn two_migrations_at_once_write_1_whole_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = ledger_at(dir.path(), 12);
        Connection::open(&path)
            .unwrap()
            .query_row("PRAGMA journal_mode = WAL", [], |r| r.get::<_, String>(0))
            .unwrap();
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|s| {
            let runs: Vec<_> = (0..2)
                .map(|_| {
                    s.spawn(|| {
                        let mut conn = Connection::open(&path).unwrap();
                        conn.busy_timeout(crate::taskledger::store::BUSY_TIMEOUT)
                            .unwrap();
                        start.wait();
                        migrate(&mut conn)
                    })
                })
                .collect();
            for run in runs {
                run.join().unwrap().unwrap();
            }
        });
        assert_eq!(user_version(&path), VERSION);
        let names = listed(dir.path());
        assert_eq!(names.len(), 1, "{names:?}");
        assert_eq!(user_version(&dir.path().join(&names[0])), 12);
        let temps = std::fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with('.')
            })
            .count();
        assert_eq!(temps, 0);
    }
}

#[cfg(test)]
mod break_tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    struct Shape {
        tables: BTreeMap<String, Table>,
        rules: BTreeSet<(String, String)>,
    }

    struct Table {
        definition: String,
        required: BTreeSet<String>,
    }

    fn shape(conn: &Connection) -> Shape {
        let pairs = |sql: &str| -> Vec<(String, String)> {
            let mut stmt = conn.prepare(sql).unwrap();
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)));
            rows.unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        let mut tables: BTreeMap<String, Table> =
            pairs("SELECT name, sql FROM sqlite_master WHERE type = 'table'")
                .into_iter()
                .map(|(name, sql)| {
                    let table = Table {
                        definition: definition(&sql),
                        required: BTreeSet::new(),
                    };
                    (name, table)
                })
                .collect();
        for (table, column) in pairs(
            "SELECT m.name, c.name FROM sqlite_master m, pragma_table_info(m.name) c
             WHERE m.type = 'table' AND c.\"notnull\" AND c.dflt_value IS NULL",
        ) {
            tables.get_mut(&table).unwrap().required.insert(column);
        }
        let rules = pairs(
            "SELECT tbl_name, sql FROM sqlite_master
             WHERE type = 'trigger' OR (type = 'index' AND sql LIKE 'CREATE UNIQUE %')",
        );
        Shape {
            tables,
            rules: rules.into_iter().collect(),
        }
    }

    fn definition(create_table: &str) -> String {
        let (_, columns) = create_table.split_once('(').unwrap();
        let (columns, _) = columns.rsplit_once(')').unwrap();
        squash_whitespace(columns)
    }

    fn squash_whitespace(sql: &str) -> String {
        sql.split_whitespace().collect()
    }

    fn remove_worker_check(shape: &mut Shape, rule: &str) {
        let workers = shape.tables.get_mut("workers").unwrap();
        let check = format!(",{}", squash_whitespace(&native(rule)));
        let prefix = workers.definition.strip_suffix(&check).unwrap();
        workers.definition.truncate(prefix.len());
    }

    fn breaks(before: &Shape, after: &Shape) -> Vec<String> {
        let mut found: Vec<String> = before
            .tables
            .iter()
            .filter_map(|(name, old)| Some((name, table_break(old, after.tables.get(name))?)))
            .map(|(name, what)| format!("table {name}: {what}"))
            .collect();
        found.extend(
            before
                .rules
                .symmetric_difference(&after.rules)
                .filter(|(table, _)| before.tables.contains_key(table))
                .map(|(table, sql)| {
                    format!("table {table}: another trigger or unique index: {sql}")
                }),
        );
        found
    }

    fn table_break(old: &Table, new: Option<&Table>) -> Option<String> {
        let Some(new) = new else {
            return Some("it is gone or has another name".into());
        };
        let Some(added) = new.definition.strip_prefix(&old.definition) else {
            return Some("a column or a rule that it had is changed or gone".into());
        };
        let has_new_rule = [",CHECK(", ",CONSTRAINT", ",UNIQUE(", ",FOREIGNKEY("]
            .iter()
            .any(|rule| added.to_uppercase().contains(rule));
        if has_new_rule || !(added.is_empty() || added.starts_with(',')) {
            return Some("it has a new rule for a column that it had".into());
        }
        let column = new.required.difference(&old.required).next()?;
        Some(format!(
            "the new column {column} is NOT NULL without a default"
        ))
    }

    fn wrong_mark(migration: &Migration, found: &[String]) -> Option<String> {
        match (migration.breaks_schema, found.is_empty()) {
            (false, false) => Some(format!(
                "an older horch cannot use the ledger after this migration. Set breaks_schema: \
                 true, or only add tables and columns with a default:\n{}",
                found.join("\n")
            )),
            (true, true) => Some(
                "this migration only adds to the schema, so it holds updates back for no reason. \
                 Set breaks_schema: false. If an older horch must not use the rows, give the \
                 reason in breaks_meaning"
                    .into(),
            ),
            _ => None,
        }
    }

    #[test]
    fn every_listed_migration_says_whether_an_older_horch_can_use_the_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.sqlite3");
        super::v7_tests::file_at(&path, VERSION_BEFORE_THE_LIST);
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "foreign_keys", false).unwrap();
        for migration in MIGRATIONS {
            let mut before = shape(&conn);
            (migration.apply)(&conn).unwrap();
            let mut after = shape(&conn);
            if migration.loosens_worker_check {
                remove_worker_check(&mut before, V16_WORKER_RULE);
                remove_worker_check(&mut after, V17_WORKER_RULE);
            }
            let wrong = wrong_mark(migration, &breaks(&before, &after));
            assert_eq!(wrong, None, "the migration that adds {}", migration.adds);
        }
    }

    const EXAMPLE: &str = "CREATE TABLE parents (id INTEGER PRIMARY KEY);
        CREATE TABLE rows (id INTEGER PRIMARY KEY, word TEXT CHECK (word IN ('a','b')), note TEXT);
        CREATE UNIQUE INDEX one_note ON rows(note);";

    fn breaks_of(sql: &str) -> Vec<String> {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(EXAMPLE).unwrap();
        let before = shape(&conn);
        conn.execute_batch(sql).unwrap();
        breaks(&before, &shape(&conn))
    }

    fn rebuilt_as(columns: &str) -> String {
        format!(
            "CREATE TABLE new ({columns}); DROP TABLE rows; ALTER TABLE new RENAME TO rows;
             CREATE UNIQUE INDEX one_note ON rows(note);"
        )
    }

    #[test]
    fn a_change_that_an_older_horch_cannot_work_with_is_found() {
        let word = "word TEXT CHECK (word IN ('a','b'))";
        for sql in [
            "DROP TABLE parents".to_string(),
            "ALTER TABLE parents RENAME TO elders".to_string(),
            "ALTER TABLE rows DROP COLUMN word".to_string(),
            "ALTER TABLE rows RENAME COLUMN word TO term".to_string(),
            rebuilt_as(&format!("id INTEGER PRIMARY KEY, {word}, note BLOB")),
            rebuilt_as(&format!("id INTEGER PRIMARY KEY, {word}, note TEXT NOT NULL")),
            rebuilt_as("id INTEGER PRIMARY KEY, word TEXT CHECK (word IN ('a','b','c')), note TEXT"),
            rebuilt_as(&format!("id INTEGER PRIMARY KEY, {word}, note TEXT UNIQUE")),
            rebuilt_as(&format!("id INTEGER PRIMARY KEY, {word}, note TEXT, UNIQUE (word)")),
            rebuilt_as(&format!("id INTEGER PRIMARY KEY, {word}, note TEXT, CHECK (note <> '')")),
            rebuilt_as(&format!(
                "id INTEGER PRIMARY KEY, {word}, note TEXT, FOREIGN KEY (note) REFERENCES parents(id)"
            )),
            rebuilt_as(&format!(
                "id INTEGER PRIMARY KEY, {word}, note TEXT REFERENCES parents(id)"
            )),
            rebuilt_as(&format!(
                "id INTEGER PRIMARY KEY, {word}, note TEXT, size INTEGER NOT NULL"
            )),
            "CREATE UNIQUE INDEX one_word ON rows(word)".to_string(),
            "DROP INDEX one_note".to_string(),
            "CREATE TRIGGER t AFTER INSERT ON rows BEGIN DELETE FROM parents; END".to_string(),
        ] {
            assert_eq!(breaks_of(&sql).len(), 1, "{sql}: {:?}", breaks_of(&sql));
        }
    }

    #[test]
    fn a_change_that_only_adds_breaks_nothing() {
        let adds = "ALTER TABLE rows ADD COLUMN size INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE rows ADD COLUMN parent INTEGER REFERENCES parents(id);
            ALTER TABLE rows ADD COLUMN kind TEXT CHECK (kind IN ('x','y'));
            CREATE INDEX rows_by_word ON rows(word);
            CREATE TABLE more (id INTEGER PRIMARY KEY, word TEXT NOT NULL UNIQUE);
            CREATE UNIQUE INDEX one_more ON more(word);
            CREATE TRIGGER t AFTER INSERT ON more BEGIN DELETE FROM parents; END;";
        assert_eq!(breaks_of(adds), Vec::<String>::new());
    }

    #[test]
    fn a_wrong_mark_is_named_in_both_directions() {
        let marked = |breaks_schema| Migration {
            adds: "an example",
            apply: |_| Ok(()),
            breaks_schema,
            breaks_meaning: None,
            loosens_worker_check: false,
        };
        let found = ["table rows: it is gone".to_string()];
        let missed = wrong_mark(&marked(false), &found).unwrap();
        assert!(missed.contains("breaks_schema: true"), "{missed}");
        assert!(missed.contains(&found[0]), "{missed}");
        let needless = wrong_mark(&marked(true), &[]).unwrap();
        assert!(needless.contains("breaks_meaning"), "{needless}");
        assert_eq!(wrong_mark(&marked(true), &found), None);
        assert_eq!(wrong_mark(&marked(false), &[]), None);
    }
}
