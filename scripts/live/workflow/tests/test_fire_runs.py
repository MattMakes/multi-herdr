import contextlib
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from ledger import Ledger
from player import Player

SCHEMA = """
CREATE TABLE runs (run_id TEXT, run_branch TEXT, started_at TEXT);
CREATE TABLE tasks (task_id TEXT, run_id TEXT, seq INTEGER, status TEXT, phase TEXT);
CREATE TABLE workers (worker_id TEXT, run_id TEXT, kind TEXT, status TEXT, task_id TEXT, spawned_at TEXT);
CREATE TABLE events (actor TEXT, kind TEXT, mail_id TEXT, worker_id TEXT);
CREATE TABLE task_waits (task_id TEXT, reason TEXT, sub_reason TEXT, ended_at TEXT);
"""
FIRE_RUN = ("fire", "fleet/dodge", "2026-12-29T07:00:00Z")
LATER_FIRE_RUN = ("fire-2", "fleet/dodge-2", "2026-12-29T08:00:00Z")
STEWARD_RUN = ("steward", "fleet/parked-worktrees-1", "2026-12-29T15:00:00Z")
PHASE_TASK = ("t1", "fire", 1, "done", "wf-godot-game/05")
SWEEP_TASK = ("t2", "fire", 2, "done", None)
STEWARD_TASK = ("s1", "steward", 1, "running", None)
STEWARD_WORKER = ("w-steward", "steward", "worker", "working", "s1", "2026-12-29T15:00:00Z")
QUOTA_HOLD = ("t1", "spawn_refused", "usage_limit", None)


class FireRunsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.db = Path(folder.name) / "ledger.sqlite3"

    def ledger_of(self, runs=(), tasks=(), workers=(), task_waits=()) -> Ledger:
        tables = {"runs": runs, "tasks": tasks, "workers": workers, "task_waits": task_waits}
        with contextlib.closing(sqlite3.connect(self.db)) as ledger:
            ledger.executescript(SCHEMA)
            for table, rows in tables.items():
                for row in rows:
                    ledger.execute(f"INSERT INTO {table} VALUES ({', '.join('?' * len(row))})", row)
            ledger.commit()
        return Ledger(self.db)

    def after_the_restart(self, **more) -> Ledger:
        tasks = (PHASE_TASK, SWEEP_TASK, STEWARD_TASK)
        return self.ledger_of(runs=(FIRE_RUN, STEWARD_RUN), tasks=tasks, **more)

    def test_the_run_of_the_fire_is_the_run_with_workflow_phases(self):
        self.assertEqual(self.after_the_restart().run()["run_branch"], "fleet/dodge")

    def test_the_tasks_of_the_fire_are_the_tasks_of_that_run(self):
        names = [task["task_id"] for task in self.after_the_restart().tasks()]
        self.assertEqual(sorted(names), ["t1", "t2"])

    def test_an_open_task_of_another_run_leaves_the_fire_finished(self):
        self.assertTrue(self.after_the_restart().is_finished())

    def test_a_live_worker_of_another_run_is_no_work_of_the_fire(self):
        self.assertEqual(self.after_the_restart(workers=(STEWARD_WORKER,)).at_work(), set())

    def test_a_live_worker_of_another_run_does_not_hide_a_quota_hold(self):
        ledger = self.after_the_restart(workers=(STEWARD_WORKER,), task_waits=(QUOTA_HOLD,))
        self.assertEqual(ledger.held_by_quota(), ["t1"])

    def test_a_quota_wait_of_another_run_is_no_hold_of_the_fire(self):
        waiting = ("s1", "spawn_refused", "pool_pace", None)
        self.assertEqual(self.after_the_restart(task_waits=(waiting,)).held_by_quota(), [])

    def test_the_board_is_clean_when_the_runs_of_the_fire_are_clean(self):
        asked = []
        status = lambda *command: asked.append(command[-1]) or SimpleNamespace(returncode=int(command[-1] != "fire"))
        player = SimpleNamespace(ledger=self.after_the_restart(), host=SimpleNamespace(horch=status))
        self.assertTrue(Player.board_is_clean(player))
        self.assertEqual(asked, ["fire"])

    def test_before_the_first_phase_the_run_of_the_fire_is_the_oldest_run(self):
        ledger = self.ledger_of(runs=(STEWARD_RUN, FIRE_RUN), tasks=(STEWARD_TASK,))
        self.assertEqual(ledger.run()["run_id"], "fire")
        self.assertEqual(ledger.tasks(), [])

    def test_a_workflow_over_2_runs_keeps_the_tasks_of_both(self):
        later = ("t3", "fire-2", 1, "running", "wf-godot-game/09")
        ledger = self.ledger_of(runs=(FIRE_RUN, LATER_FIRE_RUN, STEWARD_RUN), tasks=(PHASE_TASK, later, STEWARD_TASK))
        self.assertEqual(ledger.run()["run_id"], "fire-2")
        self.assertEqual(sorted(task["task_id"] for task in ledger.tasks()), ["t1", "t3"])


if __name__ == "__main__":
    unittest.main()
