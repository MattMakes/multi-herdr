use std::path::Path;

use horch_core::clock::civil::{DateTime, Utc};
use horch_core::taskledger::facts::{self, RunFacts};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use serde_json::{json, Value};

const NOW: &str = "2030-01-01T11:20:00Z";

const PARENTS: &str = "
INSERT INTO projects (project_id, root, created_at) VALUES ('p', '/repo', '2030-01-01T09:00:00Z');
INSERT INTO runs (run_id, project_id, slug, status, started_at, remote, pr_number, auto_merge,
    merge_method, auto_spawn_paused, auto_spawn_paused_reason, pr_merged_at, pr_merge_commit)
    VALUES ('r1', 'p', 'board', 'active', '2030-01-01T10:00:00Z', 'origin', 12, 1, 'squash', 1,
        'replanning', '2030-01-01T11:10:00Z', 'c0ffee');
INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by, status,
    created_at, updated_at, finished_at, category)
    VALUES ('t1', 'r1', 1, 'Parser', 'a.md', 'dev', 'dev', 'done', '2030-01-01T10:00:00Z',
        '2030-01-01T10:50:00Z', '2030-01-01T10:50:00Z', 'rust');
INSERT INTO tasks (task_id, run_id, seq, title, task_file, primary_persona, claimable_by, status,
    created_at, updated_at, supersedes_task_id)
    VALUES ('t2', 'r1', 2, 'Parser again', 'b.md', 'dev', 'dev', 'queued', '2030-01-01T10:00:00Z',
        '2030-01-01T11:05:00Z', 't1');
INSERT INTO workers (worker_id, run_id, persona, role, host, status, task_id, attempt, claimed_at,
    requested_persona, substituted_from, substitution_reason)
    VALUES ('w1', 'r1', 'opus', 'opus-1', 'h', 'done', 't1', 1, '2030-01-01T10:10:00Z', 'dev',
        'dev', 'pool is exhausted');
INSERT INTO searches (search_id, run_id, task_id, worker_id, role, persona, kind, source,
    query_terms, query_sha256, at)
    VALUES (1, 'r1', 't1', 'w1', 'opus-1', 'opus', 'skill', 'skills_search', 4, 'abc',
        '2030-01-01T10:12:00Z');
INSERT INTO searches (search_id, run_id, kind, source, query_terms, query_sha256, at)
    VALUES (2, 'r1', 'teammate', 'teammates_search', 2, 'def', '2030-01-01T10:01:00Z');
";

const CHILDREN: &[&str] = &[
    "INSERT INTO task_deps (task_id, blocked_by) VALUES ('t2', 't1')",
    "INSERT INTO task_files (task_id, path, mode) VALUES ('t1', 'src/parse', 'own')",
    "INSERT INTO task_files (task_id, path, mode) VALUES ('t1', 'src/lex.rs', 'own')",
    "INSERT INTO task_files (task_id, path, mode) VALUES ('t1', 'src/main.rs', 'do_not_touch')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind)
        VALUES (10, '2030-01-01T10:10:00Z', 'r1', 't1', 'w1', 'worker', 'claimed')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind, text, mail_id, from_role, to_role)
        VALUES (11, '2030-01-01T10:20:00Z', 'r1', 't1', 'w1', 'worker', 'blocked', 'BLOCKED: no key', 'aaaa1111', 'opus-1', 'orchestrator')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind, text, mail_id, from_role, to_role, ref_path)
        VALUES (12, '2030-01-01T10:22:00Z', 'r1', 't1', 'w1', 'worker', 'question', 'QUESTION: which one?', 'bbbb2222', 'opus-1', 'orchestrator', '/e/q.md')",
    "INSERT INTO events (event_id, at, run_id, worker_id, actor, kind, text, mail_id, from_role, to_role)
        VALUES (13, '2030-01-01T10:25:00Z', 'r1', NULL, 'orchestrator', 'answered', 'use this', 'aaaa1111', 'orchestrator', 'opus-1')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind)
        VALUES (14, '2030-01-01T10:40:00Z', 'r1', 't1', 'w1', 'horch', 'land_started')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind)
        VALUES (15, '2030-01-01T10:42:00Z', 'r1', 't1', 'w1', 'horch', 'land_red')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind)
        VALUES (16, '2030-01-01T10:44:00Z', 'r1', 't1', 'w1', 'horch', 'land_started')",
    "INSERT INTO events (event_id, at, run_id, task_id, worker_id, actor, kind)
        VALUES (17, '2030-01-01T10:50:00Z', 'r1', 't1', 'w1', 'worker', 'done')",
    "INSERT INTO events (event_id, at, run_id, task_id, actor, kind, text)
        VALUES (18, '2030-01-01T10:55:00Z', 'r1', 't2', 'orchestrator', 'blocked', 'T-2 is held by the operator')",
    "INSERT INTO events (event_id, at, run_id, task_id, actor, kind)
        VALUES (19, '2030-01-01T11:05:00Z', 'r1', 't2', 'orchestrator', 'requeued')",
    "INSERT INTO events (event_id, at, run_id, task_id, actor, kind, text)
        VALUES (20, '2030-01-01T11:06:00Z', 'r1', 't2', 'horch', 'auto_spawn_refused', 'pool pace 1.8')",
    "INSERT INTO task_waits (wait_id, run_id, task_id, reason, sub_reason, cause_ref, started_at, ended_at)
        VALUES (1, 'r1', 't2', 'blocked_by', NULL, 'T-1', '2030-01-01T10:00:00Z', '2030-01-01T10:50:00Z')",
    "INSERT INTO task_waits (wait_id, run_id, task_id, reason, sub_reason, cause_ref, started_at, ended_at)
        VALUES (2, 'r1', 't2', 'held', 'gate', 'ship it?', '2030-01-01T11:10:00Z', '2030-01-01T11:15:00Z')",
    "INSERT INTO task_waits (wait_id, run_id, task_id, reason, started_at)
        VALUES (3, 'r1', 't2', 'no_worker_spawned', '2030-01-01T11:15:00Z')",
    "INSERT INTO run_states (state_id, run_id, state, started_at, ended_at)
        VALUES (1, 'r1', 'working', '2030-01-01T10:00:00Z', '2030-01-01T10:50:00Z')",
    "INSERT INTO run_states (state_id, run_id, state, item_kind, item_ref, started_at, ended_at)
        VALUES (2, 'r1', 'waiting_on_operator', 'operator_hold', 'T-2', '2030-01-01T10:50:00Z', '2030-01-01T11:05:00Z')",
    "INSERT INTO run_states (state_id, run_id, state, started_at, ended_at)
        VALUES (3, 'r1', 'working', '2030-01-01T11:05:00Z', '2030-01-01T11:06:30Z')",
    "INSERT INTO run_states (state_id, run_id, state, item_kind, item_ref, started_at)
        VALUES (4, 'r1', 'waiting_on_orchestrator', 'startable_task', 'T-2', '2030-01-01T11:06:30Z')",
    "INSERT INTO task_conflicts (conflict_id, run_id, task_id, worker_id, target_branch, target_sha, files_json, at)
        VALUES (1, 'r1', 't1', 'w1', 'fleet/board', 'beef', '[\"src/z.rs\",\"src/a.rs\"]', '2030-01-01T10:42:00Z')",
    "INSERT INTO task_changed_files (task_id, worker_id, path) VALUES ('t1', 'w1', 'src/parse/mod.rs')",
    "INSERT INTO task_changed_files (task_id, worker_id, path) VALUES ('t1', 'w1', 'README.md')",
    "INSERT INTO compactions (compaction_id, run_id, task_id, worker_id, role, requested_at, completed_at,
        tokens_before, tokens_after, threshold, outcome)
        VALUES (1, 'r1', 't1', 'w1', 'opus-1', '2030-01-01T10:30:00Z', '2030-01-01T10:31:00Z', 200000, 30000, 180000, 'completed')",
    "INSERT INTO task_steps (task_id, worker_id, seq, name, status, rounds, answers_path)
        VALUES ('t1', 'w1', 1, 'check', 'passed', 1, NULL)",
    "INSERT INTO task_steps (task_id, worker_id, seq, name, status, rounds, answers_path)
        VALUES ('t1', 'w1', 2, 'code-sweep', 'passed', 2, '/e/answers.md')",
    "INSERT INTO run_files (file_id, run_id, task_id, kind, original_path, sha256, recorded_at)
        VALUES ('f1', 'r1', 't1', 'ticket', 'a.md', 'x1', '2030-01-01T10:00:00Z')",
    "INSERT INTO run_files (file_id, run_id, kind, original_path, sha256, recorded_at)
        VALUES ('f2', 'r1', 'spec', 'spec.md', 'x2', '2030-01-01T10:00:00Z')",
    "INSERT INTO run_files (file_id, run_id, kind, original_path, sha256, recorded_at)
        VALUES ('f3', 'r1', 'brief', 'brief.md', 'x3', '2030-01-01T10:00:01Z')",
    "INSERT INTO search_hits (search_id, rank, result_id, score, followed_at, followed_via)
        VALUES (1, 1, 'tdd', 0.123456, '2030-01-01T10:14:00Z', 'skills_read')",
    "INSERT INTO search_hits (search_id, rank, result_id, score) VALUES (1, 2, 'debug', 0.1)",
    "INSERT INTO search_hits (search_id, rank, result_id, score, followed_at, followed_via)
        VALUES (1, 3, 'check', 0.05, '2030-01-01T10:13:00Z', 'skill_step')",
    "INSERT INTO search_hits (search_id, rank, result_id, score, hit_class, in_start_together)
        VALUES (2, 1, 'dev', 0.9, 'eligible', 1)",
    "INSERT INTO run_merges (merge_id, run_id, pr_number, pr_tip_sha, outcome, conditions_json, merge_commit, actor, at)
        VALUES (1, 'r1', 12, 'beef', 'blocked', '[{\"name\":\"ci_green\",\"ok\":false}]', NULL, 'horch', '2030-01-01T11:00:00Z')",
    "INSERT INTO run_merges (merge_id, run_id, pr_number, pr_tip_sha, outcome, conditions_json, merge_commit, actor, at)
        VALUES (2, 'r1', 12, 'beef', 'merged', '[{\"name\":\"ci_green\",\"ok\":true}]', 'c0ffee', 'horch', '2030-01-01T11:10:00Z')",
];

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    (dir, store)
}

fn recorded_run<'a>(children: impl Iterator<Item = &'a &'a str>) -> (tempfile::TempDir, Store) {
    let (dir, store) = store();
    store.conn().execute_batch(PARENTS).unwrap();
    for sql in children {
        store
            .conn()
            .execute(sql, [])
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    (dir, store)
}

fn at(stamp: &str) -> DateTime<Utc> {
    horch_core::clock::parse(stamp).unwrap()
}

fn facts_of(store: &Store) -> RunFacts {
    facts::load_run_facts(store.conn(), "r1", at(NOW)).unwrap()
}

fn recorded_json() -> Value {
    let (_dir, store) = recorded_run(CHILDREN.iter());
    serde_json::to_value(facts_of(&store)).unwrap()
}

fn column(rows: &Value, key: &str) -> Vec<Value> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|row| row[key].clone())
        .collect()
}

#[test]
fn the_header_holds_the_run_metadata_and_the_elapsed_time() {
    let facts = recorded_json();
    assert_eq!(facts["schema_version"], 1);
    assert_eq!(facts["generated_at"], NOW);
    assert_eq!(
        facts["run"],
        json!({
            "run_id": "r1", "slug": "board", "status": "active", "remote": "origin",
            "local_only": false, "auto_spawn_paused": true,
            "auto_spawn_paused_reason": "replanning", "auto_merge": true,
            "merge_method": "squash", "pr_number": 12, "pr_merged_at": "2030-01-01T11:10:00Z",
            "pr_merge_commit": "c0ffee", "elapsed_s": 4800
        })
    );
}

#[test]
fn hours_by_state_sum_every_span_and_the_open_one_up_to_now() {
    let states = &recorded_json()["run_states"];
    assert_eq!(states["recorded"], true);
    assert_eq!(states["current_state"], "waiting_on_orchestrator");
    assert_eq!(
        states["current_item"],
        json!({"kind": "startable_task", "ref": "T-2"})
    );
    assert_eq!(
        states["totals_s"],
        json!({
            "working": 3090, "waiting_on_operator": 900, "waiting_on_orchestrator": 810,
            "waiting_on_capacity": 0, "waiting_on_dependency": 0, "finished_but_not_closed": 0
        })
    );
    assert_eq!(column(&states["spans"], "state_id"), [1, 2, 3, 4]);
}

#[test]
fn a_finished_task_splits_its_time_into_ready_work_and_landing() {
    let task = &recorded_json()["tasks"][0];
    assert_eq!(
        [
            &task["dep_wait_s"],
            &task["ready_wait_s"],
            &task["work_s"],
            &task["landing_s"]
        ],
        [0, 600, 1920, 480]
    );
}

#[test]
fn held_time_is_neither_dependency_wait_nor_ready_wait() {
    let task = &recorded_json()["tasks"][1];
    assert_eq!(task["dep_wait_s"], 3000);
    assert_eq!(
        task["ready_wait_s"], 900,
        "30 min since T-1 ended, less a 10 min hold and a 5 min gate"
    );
    assert_eq!([&task["work_s"], &task["landing_s"]], [0, 0]);
}

#[test]
fn a_question_pairs_with_the_answer_of_its_mail_id_or_stays_open() {
    let task = &recorded_json()["tasks"][0];
    assert_eq!(
        task["questions"],
        json!({"recorded": true, "rows": [
            {"mail_id": "aaaa1111", "kind": "blocked", "from_role": "opus-1",
             "asked_at": "2030-01-01T10:20:00Z", "answered_at": "2030-01-01T10:25:00Z",
             "wait_s": 300, "open": false, "question_event_id": 11, "answer_event_id": 13},
            {"mail_id": "bbbb2222", "kind": "question", "from_role": "opus-1",
             "asked_at": "2030-01-01T10:22:00Z", "answered_at": null,
             "wait_s": null, "open": true, "question_event_id": 12, "answer_event_id": null}
        ]})
    );
    assert_eq!(
        task["open_question_s"], 1800,
        "overlapping questions count once, up to the end of the task"
    );
}

#[test]
fn a_blocked_message_is_a_question_and_not_a_hold() {
    let facts = recorded_json();
    let (worker, held) = (&facts["tasks"][0], &facts["tasks"][1]);
    assert_eq!(
        worker["work_s"], 1920,
        "the BLOCKED: message at 10:20 does not stop the work"
    );
    assert_eq!(
        column(&worker["questions"]["rows"], "kind"),
        ["blocked", "question"]
    );
    assert_eq!(
        held["questions"],
        json!({"recorded": false, "rows": []}),
        "a hold has no mail id and asks nothing"
    );
}

#[test]
fn messages_keep_their_full_text_sender_and_spool_path() {
    let messages = &recorded_json()["tasks"][0]["messages"];
    assert_eq!(column(&messages["rows"], "event_id"), [11, 12]);
    let question = &messages["rows"][1];
    assert_eq!(question["text"], "QUESTION: which one?");
    assert_eq!(
        [
            &question["from_role"],
            &question["to_role"],
            &question["ref_path"]
        ],
        ["opus-1", "orchestrator", "/e/q.md"]
    );
}

#[test]
fn changed_files_name_the_edits_outside_own_and_the_own_paths_left_alone() {
    let task = &recorded_json()["tasks"][0];
    assert_eq!(task["own_paths"], json!(["src/lex.rs", "src/parse"]));
    assert_eq!(
        task["changed_files"],
        json!({
            "recorded": true,
            "files": ["README.md", "src/parse/mod.rs"],
            "outside_own": ["README.md"],
            "own_unused": ["src/lex.rs"]
        })
    );
}

#[test]
fn lineage_and_landing_evidence_of_a_task_are_listed() {
    let facts = recorded_json();
    let (old, new) = (&facts["tasks"][0], &facts["tasks"][1]);
    assert_eq!(new["supersedes_task_id"], "t1");
    assert_eq!(column(&old["replacements"]["rows"], "short"), ["T-2"]);
    assert_eq!(
        old["substitutions"]["rows"],
        json!([{"worker_id": "w1", "role": "opus-1", "persona": "opus",
            "requested_persona": "dev", "substituted_from": "dev", "reason": "pool is exhausted"}])
    );
    assert_eq!(
        old["conflicts"]["rows"][0]["files"],
        json!(["src/a.rs", "src/z.rs"])
    );
    assert_eq!(old["compactions"]["rows"][0]["tokens_after"], 30000);
    assert_eq!(
        column(&old["steps"], "answers_path"),
        [json!(null), json!("/e/answers.md")]
    );
    assert_eq!(column(&old["files"]["rows"], "kind"), ["ticket"]);
}

fn substitutions_of_a_late_claim(worker_columns: &str, worker_values: &str) -> Value {
    let (_dir, store) = recorded_run(CHILDREN.iter());
    store
        .conn()
        .execute_batch(&format!(
            "UPDATE tasks SET fallback_persona = 'opus', claimable_by = 'opus',
                fallback_reason = 'dev is out of usage' WHERE task_id = 't2';
             INSERT INTO workers (worker_id, run_id, persona, role, host, status, task_id, attempt)
                VALUES ('w2', 'r1', 'dev', 'dev-1', 'h', 'stopped', 't2', 1);
             INSERT INTO workers (worker_id, run_id, persona, role, host, status, task_id, attempt{worker_columns})
                VALUES ('w3', 'r1', 'opus', 'opus-2', 'h', 'working', 't2', 2{worker_values});"
        ))
        .unwrap();
    serde_json::to_value(&facts_of(&store).tasks[1].substitutions).unwrap()
}

#[test]
fn a_worker_that_took_its_task_after_the_spawn_shows_the_fallback_reason_of_the_task() {
    let known_at_spawn = (
        ", requested_persona, substituted_from",
        ", 'dev', 'dev'",
        json!("dev"),
    );
    let unknown_at_spawn = ("", "", json!(null));
    for (columns, values, requested) in [known_at_spawn, unknown_at_spawn] {
        assert_eq!(
            substitutions_of_a_late_claim(columns, values),
            json!({"recorded": true, "rows": [{"worker_id": "w3", "role": "opus-2",
                "persona": "opus", "requested_persona": requested, "substituted_from": "dev",
                "reason": "dev is out of usage"}]}),
            "{columns}"
        );
    }
}

#[test]
fn a_task_lists_its_wait_spans_by_start_time() {
    let task = &recorded_json()["tasks"][1];
    assert_eq!(task["wait_spans"]["recorded"], true);
    assert_eq!(
        column(&task["wait_spans"]["spans"], "reason"),
        ["blocked_by", "held", "no_worker_spawned"]
    );
}

#[test]
fn searches_are_in_time_order_with_rounded_scores_and_the_chosen_ids_by_rank() {
    let facts = recorded_json();
    let rows = &facts["searches"]["rows"];
    assert_eq!(column(rows, "search_id"), [2, 1]);
    assert_eq!(column(&rows[1]["hits"], "score"), [0.1235, 0.1, 0.05]);
    assert_eq!(rows[1]["chosen_ids"], json!(["tdd", "check"]));
    assert_eq!(rows[0]["chosen_ids"], json!([]));
    assert_eq!(rows[0]["hits"][0]["in_start_together"], true);
    assert_eq!(
        column(&facts["tasks"][0]["searches"]["rows"], "search_id"),
        [1]
    );
}

#[test]
fn run_files_auto_spawns_and_merge_checks_are_at_the_run_level() {
    let facts = recorded_json();
    assert_eq!(
        column(&facts["run_files"]["rows"], "original_path"),
        ["brief.md", "spec.md"]
    );
    assert_eq!(
        column(&facts["auto_spawns"]["rows"], "text"),
        ["pool pace 1.8"]
    );
    let merges = &facts["auto_merge"]["rows"];
    assert_eq!(column(merges, "outcome"), ["blocked", "merged"]);
    assert_eq!(
        merges[0]["conditions"],
        json!([{"name": "ci_green", "ok": false}])
    );
}

#[test]
fn the_same_rows_give_the_same_bytes_in_any_insert_order() {
    let (_a, first) = recorded_run(CHILDREN.iter());
    let (_b, second) = recorded_run(CHILDREN.iter().rev());
    let (first, second) = (facts_of(&first), facts_of(&second));
    assert_eq!(
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap()
    );
    assert_eq!(facts::render_text(&first), facts::render_text(&second));
}

#[test]
fn text_shows_the_recorded_facts() {
    let (_dir, store) = recorded_run(CHILDREN.iter());
    let text = facts::render_text(&facts_of(&store));
    for line in [
        "Run board (r1): active, elapsed 4800 s.",
        "Run state: waiting_on_orchestrator (startable_task T-2)",
        "  waiting_on_operator 900 s",
        "T-1 done [rust]: Parser",
        "  Time: dependency wait 0 s, ready wait 600 s, work 1920 s, landing 480 s, open questions 1800 s",
        "    #aaaa1111 blocked from opus-1: answered after 300 s",
        "    #bbbb2222 question from opus-1: open",
        "    outside Own: README.md",
        "    unchanged Own: src/lex.rs",
        "  Supersedes: T-1",
        "  2030-01-01T10:12:00Z skill skills_search: 4 terms, 3 hits, chosen tdd, check",
    ] {
        assert!(text.lines().any(|l| l == line), "no line {line:?} in:\n{text}");
    }
}

fn run_without_records() -> (tempfile::TempDir, Store, String) {
    let (dir, mut store) = store();
    let run = store
        .immediate(|tx| {
            let new = NewRun {
                slug: "old".into(),
                ..Default::default()
            };
            let run = runs::create(tx, Path::new("/repo"), &new)?;
            let task = NewTask::work("Old task", "old.md", "dev");
            tasks::add(tx, &run, &task, Actor::Orchestrator)?;
            Ok(run)
        })
        .unwrap();
    (dir, store, run.run_id)
}

#[test]
fn a_run_without_the_new_records_says_not_recorded_for_every_family() {
    let (_dir, store, run_id) = run_without_records();
    let facts = facts::load_run_facts(store.conn(), &run_id, Utc::now()).unwrap();
    let text = facts::render_text(&facts);
    let facts = serde_json::to_value(facts).unwrap();
    let none = json!({"recorded": false, "rows": []});
    for family in ["searches", "run_files", "auto_spawns", "auto_merge"] {
        assert_eq!(facts[family], none, "{family}");
    }
    assert_eq!(
        facts["run_states"],
        json!({"recorded": false, "current_state": null, "current_item": null,
            "totals_s": null, "spans": []})
    );
    let task = &facts["tasks"][0];
    for family in [
        "messages",
        "questions",
        "compactions",
        "replacements",
        "substitutions",
        "conflicts",
        "searches",
        "files",
    ] {
        assert_eq!(task[family], none, "{family}");
    }
    assert_eq!(task["wait_spans"], json!({"recorded": false, "spans": []}));
    assert_eq!(
        task["changed_files"],
        json!({"recorded": false, "files": [], "outside_own": [], "own_unused": []})
    );
    assert_eq!(task["open_question_s"], Value::Null);
    for label in [
        "Run state",
        "Searches",
        "Run files",
        "Auto spawns",
        "Merge checks",
        "  Wait spans",
        "  Messages",
        "  Questions",
        "  Compactions",
        "  Replaced by",
        "  Substitutions",
        "  Conflicts",
        "  Changed files",
        "  Searches",
        "  Files",
    ] {
        let line = format!("{label}: not recorded");
        assert!(text.lines().any(|l| l == line), "no {line:?} in:\n{text}");
    }
}

#[test]
fn a_finished_task_with_no_claim_event_has_no_time_split() {
    let (_dir, store) = recorded_run(CHILDREN.iter().filter(|sql| !sql.contains("'claimed'")));
    let task = serde_json::to_value(&facts_of(&store).tasks[0]).unwrap();
    for part in ["dep_wait_s", "ready_wait_s", "work_s", "landing_s"] {
        assert_eq!(task[part], Value::Null, "{part}");
    }
}

#[test]
fn an_unknown_run_is_an_error_that_names_it() {
    let (_dir, store) = store();
    let refused = facts::load_run_facts(store.conn(), "nope", at(NOW)).unwrap_err();
    assert!(format!("{refused:#}").contains("nope"), "{refused:#}");
}
