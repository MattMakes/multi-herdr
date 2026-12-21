PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE projects (
    project_id TEXT PRIMARY KEY,
    root TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);
INSERT INTO projects VALUES('7dcf49ec-70a5-4cb3-9426-f6c4e8cac671','/repo','2029-12-30T00:00:00Z');
CREATE TABLE runs (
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
    status TEXT NOT NULL CHECK (status IN ('active', 'done', 'abandoned')),
    origin TEXT NOT NULL DEFAULT 'native' CHECK (origin IN ('native', 'import')),
    import_raw_id INTEGER,
    started_at TEXT NOT NULL,
    ended_at TEXT
, max_attempts INTEGER NOT NULL DEFAULT 3, watchdog_version TEXT, watchdog_exe TEXT, default_check TEXT, pr_declined_reason TEXT, orchestrator_stopped_at TEXT, orchestrator_respawns INTEGER NOT NULL DEFAULT 0, last_respawn_at TEXT, title TEXT);
INSERT INTO runs VALUES('b393c905-3ac5-4556-937f-c88ebf5732d7','7dcf49ec-70a5-4cb3-9426-f6c4e8cac671','board','a59b4fd7-1410-4c83-998c-d1dc78c5d86b',NULL,NULL,NULL,NULL,NULL,NULL,'["check","comment-sweep","complexity-sweep","land","pr","cleanup"]',600,3,30,120,60,NULL,NULL,NULL,'active','native',NULL,'2029-12-30T00:00:00Z',NULL,3,NULL,NULL,NULL,NULL,NULL,0,NULL,NULL);
CREATE TABLE tasks (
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
    worktree_mode TEXT NOT NULL DEFAULT 'worktree' CHECK (worktree_mode IN ('shared', 'worktree')),
    land_check TEXT,
    kind TEXT NOT NULL DEFAULT 'work' CHECK (kind IN ('work', 'review')),
    parent_task_id TEXT REFERENCES tasks(task_id),
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'landing', 'done', 'cancelled')),
    attempts INTEGER NOT NULL DEFAULT 0,
    current_worker_id TEXT,
    summary TEXT,
    origin TEXT NOT NULL DEFAULT 'native' CHECK (origin IN ('native', 'import')),
    import_raw_id INTEGER,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    finished_at TEXT, held_reason TEXT, attempt_floor INTEGER NOT NULL DEFAULT 0, work_kind TEXT CHECK (work_kind IN ('feature', 'quality', 'refactor', 'security', 'docs', 'report')), review_mode TEXT CHECK (review_mode IN ('none', 'light', 'full')), ticket_snapshot TEXT, ticket_sha TEXT, check_none INTEGER NOT NULL DEFAULT 0 CHECK (check_none IN (0, 1)), skills TEXT NOT NULL DEFAULT '[]', category TEXT CHECK (category IN ('godot', 'unreal', 'blender', 'apple', 'video', 'ddd', 'rust', 'backend', 'web', 'design', 'art', 'game-design', 'audio', 'product', 'fleet', 'general')),
    UNIQUE (run_id, seq),
    CHECK (origin = 'import' OR (task_file IS NOT NULL)),
    CHECK (origin = 'import' OR (primary_persona IS NOT NULL)),
    CHECK (origin = 'import' OR (claimable_by IS NOT NULL))
);
INSERT INTO tasks VALUES('20584e7d-7a4d-4ef3-a9bd-7a6ef575722b','b393c905-3ac5-4556-937f-c88ebf5732d7',1,'alpha','tickets/alpha.md',NULL,NULL,'dev',NULL,'dev',NULL,NULL,1,100,NULL,'worktree',NULL,'work',NULL,'queued',0,NULL,NULL,'native',NULL,'2029-12-30T00:00:00Z','2029-12-30T00:00:00Z',NULL,NULL,0,NULL,NULL,NULL,NULL,0,'[]',NULL);
CREATE TABLE task_deps (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    blocked_by TEXT NOT NULL REFERENCES tasks(task_id),
    PRIMARY KEY (task_id, blocked_by),
    CHECK (task_id <> blocked_by)
);
CREATE TABLE task_files (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    path TEXT NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('own', 'do_not_touch')),
    PRIMARY KEY (task_id, path, mode)
);
CREATE TABLE workers (
    worker_id TEXT PRIMARY KEY,
    run_id TEXT REFERENCES runs(run_id),
    kind TEXT NOT NULL DEFAULT 'worker' CHECK (kind IN ('worker', 'orchestrator')),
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
    last_progress_source TEXT CHECK (last_progress_source IN ('agent', 'transcript', 'herdr_state', 'screen_timer')),
    stall_rounds INTEGER NOT NULL DEFAULT 0,
    task_id TEXT REFERENCES tasks(task_id),
    attempt INTEGER,
    status TEXT NOT NULL CHECK (status IN ('spawning', 'starting', 'claiming', 'working', 'done', 'no_task', 'incomplete', 'stopped', 'launch_failed')),
    exit_code INTEGER,
    end_reason TEXT,
    summary TEXT,
    origin TEXT NOT NULL DEFAULT 'native' CHECK (origin IN ('native', 'import')),
    import_raw_id INTEGER,
    spawned_at TEXT,
    started_at TEXT,
    claimed_at TEXT,
    ended_at TEXT, handoff_path TEXT, target_task_id TEXT REFERENCES tasks(task_id), backend TEXT NOT NULL DEFAULT 'herdr' CHECK (backend IN ('herdr', 'hc')),
    CHECK (origin = 'import' OR (run_id IS NOT NULL AND persona IS NOT NULL AND host IS NOT NULL))
);
INSERT INTO workers VALUES('a59b4fd7-1410-4c83-998c-d1dc78c5d86b','b393c905-3ac5-4556-937f-c88ebf5732d7','orchestrator','orchestrator','orchestrator',NULL,NULL,NULL,'local',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,NULL,NULL,'working',NULL,NULL,NULL,'native',NULL,'2029-12-30T00:00:00Z','2029-12-30T00:00:00Z',NULL,NULL,NULL,NULL,'herdr');
CREATE TABLE checks (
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
    verdict TEXT NOT NULL CHECK (verdict IN ('progress', 'proxy_checkin', 'suspect', 'no_progress', 'dead')),
    round INTEGER NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE stops (
    stop_id INTEGER PRIMARY KEY AUTOINCREMENT,
    worker_id TEXT NOT NULL REFERENCES workers(worker_id),
    requested_by TEXT NOT NULL CHECK (requested_by IN ('orchestrator', 'watchdog', 'self', 'operator')),
    reason TEXT NOT NULL,
    target TEXT NOT NULL CHECK (target IN ('agent', 'supervisor', 'pane')),
    pid INTEGER,
    pid_started INTEGER,
    signal TEXT CHECK (signal IN ('TERM', 'KILL')),
    pane_id TEXT,
    result TEXT NOT NULL CHECK (result IN ('sent', 'already_gone', 'not_same_process', 'refused_other_host', 'pane_closed', 'error')),
    at TEXT NOT NULL
);
CREATE TABLE events (
    event_id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL,
    run_id TEXT,
    task_id TEXT,
    worker_id TEXT,
    actor TEXT NOT NULL CHECK (actor IN ('orchestrator', 'worker', 'supervisor', 'watchdog', 'horch', 'operator')),
    kind TEXT NOT NULL CHECK (kind IN ('run_created', 'added', 'claimed', 'no_task', 'progress', 'note', 'question', 'blocked', 'answered', 'fallback', 'step_started', 'step_passed', 'step_failed', 'land_started', 'land_red', 'landed', 'pr_updated', 'cleaned', 'cleanup_failed', 'done', 'unlanded', 'reaped', 'requeued', 'stopped', 'session', 'exited', 'cancelled', 'verdict', 'woke', 'imported', 'reopened', 'dismissed')),
    text TEXT NOT NULL DEFAULT ''
);
INSERT INTO events VALUES(1,'2029-12-30T00:00:00Z','b393c905-3ac5-4556-937f-c88ebf5732d7',NULL,NULL,'orchestrator','run_created','Run board created. Run branch: (none).');
INSERT INTO events VALUES(2,'2029-12-30T00:00:00Z','b393c905-3ac5-4556-937f-c88ebf5732d7','20584e7d-7a4d-4ef3-a9bd-7a6ef575722b',NULL,'orchestrator','added','T-1 queued for dev: alpha.');
CREATE TABLE import_raw (
    raw_id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('session_ledger', 'worktree_claims', 'pending_mail')),
    source_path TEXT NOT NULL,
    source_key TEXT NOT NULL,
    raw_json TEXT NOT NULL,
    imported_at TEXT NOT NULL,
    mapped_to TEXT,
    map_error TEXT,
    UNIQUE (source_kind, source_key)
);
CREATE TABLE import_findings (
    finding_id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT REFERENCES projects(project_id),
    run_id TEXT REFERENCES runs(run_id),
    kind TEXT NOT NULL CHECK (kind IN ('worktree_unlanded', 'worktree_orphan', 'done_not_landed', 'ended_without_done', 'dirty_worktree', 'disk_heavy', 'task_cancelled_open_worktree', 'reaped_never_finished')),
    task_id TEXT,
    worker_id TEXT,
    worktree_id TEXT,
    detail TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'requeued', 'dismissed')),
    decided_by TEXT,
    decided_at TEXT,
    decision_note TEXT,
    created_at TEXT NOT NULL
);
CREATE TABLE worker_waits (
            worker_id TEXT NOT NULL REFERENCES workers(worker_id),
            kind TEXT NOT NULL CHECK(kind IN ('question','reviewers','background')),
            reason TEXT NOT NULL, started_at TEXT NOT NULL, deadline TEXT NOT NULL,
            task_ids TEXT NOT NULL DEFAULT '[]', PRIMARY KEY(worker_id,kind));
CREATE TABLE worktree_modes (
                worktree_id TEXT PRIMARY KEY REFERENCES worktrees(worktree_id),
                run_id TEXT NOT NULL REFERENCES runs(run_id), name TEXT NOT NULL,
                scratch INTEGER NOT NULL DEFAULT 0 CHECK(scratch IN (0,1)));
CREATE TABLE IF NOT EXISTS "worktrees" (
    worktree_id TEXT PRIMARY KEY,
    task_id TEXT REFERENCES tasks(task_id),
    worker_id TEXT REFERENCES workers(worker_id),
    repo_root TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE,
    branch TEXT NOT NULL,
    base TEXT NOT NULL,
    base_commit TEXT,
    status TEXT NOT NULL CHECK (status IN ('open', 'landing', 'landed', 'cleanup_failed', 'cleaned', 'unlanded', 'abandoned', 'archived', 'trashed')),
    landed_commit TEXT,
    check_output_path TEXT,
    bytes_on_disk INTEGER,
    origin TEXT NOT NULL DEFAULT 'native' CHECK (origin IN ('native', 'import')),
    import_raw_id INTEGER,
    created_at TEXT NOT NULL,
    landed_at TEXT,
    cleaned_at TEXT,
    reason TEXT,
    archive_ref TEXT,
    decision TEXT CHECK (decision IN ('LAND', 'PR', 'FINISH', 'ARCHIVE', 'KEEP', 'DELETE')),
    decided_at TEXT,
    bytes_freed INTEGER
, bytes INTEGER, bytes_measured_at TEXT);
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
CREATE TABLE outbox (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(run_id),
    event TEXT NOT NULL CHECK (event IN ('startable', 'settled', 'reaped', 'held', 'cancelled', 'reviews-in', 'no-task', 'unclaimed-spawn', 'orchestrator-respawned', 'question')),
    key TEXT NOT NULL UNIQUE,
    text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    delivered_at TEXT
);
CREATE TABLE session_records (
    record_id TEXT PRIMARY KEY,
    worker_id TEXT,
    project_root TEXT NOT NULL,
    slug TEXT NOT NULL,
    record_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS "task_steps" (
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    worker_id TEXT NOT NULL REFERENCES workers(worker_id),
    seq INTEGER NOT NULL,
    name TEXT NOT NULL CHECK (name IN ('check', 'comment-sweep', 'code-sweep', 'complexity-sweep', 'recheck', 'land', 'pr', 'cleanup')),
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'passed', 'failed', 'not_applicable')),
    rounds INTEGER NOT NULL DEFAULT 0,
    evidence_path TEXT,
    verdict TEXT,
    review_task_ids TEXT,
    judged_rev TEXT,
    started_at TEXT,
    ended_at TEXT,
    note TEXT,
    PRIMARY KEY (task_id, worker_id, seq)
);
CREATE TABLE skill_steps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL REFERENCES tasks(task_id),
    attempt INTEGER NOT NULL,
    worker_id TEXT,
    persona TEXT,
    skill_id TEXT NOT NULL,
    step_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('done', 'skipped', 'blocked')),
    note TEXT,
    recorded_at TEXT NOT NULL
);
INSERT INTO sqlite_sequence VALUES('events',2);
CREATE UNIQUE INDEX workers_one_working_per_task
    ON workers(task_id) WHERE status = 'working';
CREATE INDEX events_by_task ON events(task_id, event_id);
CREATE INDEX events_by_worker ON events(worker_id, event_id);
CREATE INDEX run_gates_by_tip ON run_gates(run_id, tip_sha);
CREATE INDEX outbox_undelivered ON outbox(created_at) WHERE delivered_at IS NULL;
CREATE INDEX session_records_by_slug ON session_records(slug);
CREATE INDEX skill_steps_by_task ON skill_steps(task_id, skill_id, step_id);
CREATE INDEX skill_steps_by_step ON skill_steps(skill_id, step_id);
COMMIT;
PRAGMA user_version = 13;
