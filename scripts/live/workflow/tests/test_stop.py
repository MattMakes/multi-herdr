import contextlib
import io
import json
import os
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import fire
from host import Host
from ledger import Ledger
from runfolder import RunFolder

SCHEMA = """
CREATE TABLE runs (run_id TEXT, status TEXT);
CREATE TABLE workers (worker_id TEXT, run_id TEXT, kind TEXT, status TEXT, spawned_at TEXT);
"""
RUNS = (("fire", "active"), ("steward", "active"), ("old", "closed"))
WORKER = ("w1", "fire", "worker", "working", "2026-12-30T09:42:00Z")


def pause_of(run_id: str) -> tuple:
    return ("ledger", "auto-spawn", "pause", "--run", run_id, "--reason", "the fire ended")


class StopWorkersTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.db = Path(folder.name) / "ledger.sqlite3"
        self.asked = []
        self.host = Host(SimpleNamespace(), {"HORCH_HERDR_BIN": "herdr"})
        self.host.horch = lambda *command: self.asked.append(command)

    def test_no_worker_can_start_while_the_script_stops_the_workers(self):
        with contextlib.closing(sqlite3.connect(self.db)) as ledger:
            ledger.executescript(SCHEMA)
            ledger.executemany("INSERT INTO runs VALUES (?, ?)", RUNS)
            ledger.execute("INSERT INTO workers VALUES (?, ?, ?, ?, ?)", WORKER)
            ledger.commit()

        self.host.stop_workers(Ledger(self.db))

        stopped = ("ledger", "stop", "w1", "--run", "fire", "--reason", "the fire ended")
        self.assertEqual(self.asked, [pause_of("fire"), pause_of("steward"), ("fleet", "stop"), stopped])

    def test_a_ledger_that_cannot_be_read_still_gets_the_fleet_stop(self):
        self.db.write_text("this is no database, and it is long enough to have a bad header\n" * 4)

        with self.assertRaises(sqlite3.DatabaseError):
            self.host.stop_workers(Ledger(self.db))

        self.assertEqual(self.asked, [("fleet", "stop")])


HORCH_WITH_A_COST = """#!/bin/sh
echo '{"rows": [{"record_id": "r1", "cost": 1.5}]}'
"""


class StoppedRecordTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.base = Path(folder.name)

    def stage_of_a_started_run(self) -> fire.Stage:
        run = RunFolder(base=self.base, state=self.base / "state", session="unit")
        for made in (run.logs, run.project, run.horch.parent):
            made.mkdir(parents=True, exist_ok=True)
        run.horch.write_text(HORCH_WITH_A_COST)
        run.horch.chmod(0o755)
        return fire.Stage(run, dict(os.environ), {})

    def test_a_fire_stopped_by_hand_saves_the_cost_of_its_sessions(self):
        job = fire.Job(SimpleNamespace(evidence=self.base / "evidence"), SimpleNamespace(workflow="wf-x", trial=False))
        facts = {"outcome": fire.STOPPED_BY_HAND, "started": "2026-12-30T09:23:30Z"}

        with contextlib.redirect_stdout(io.StringIO()):
            fire.record_stopped(job, self.stage_of_a_started_run(), facts)

        saved = json.loads((self.base / "cost/report.json").read_text())
        self.assertEqual([row["cost"] for row in saved["rows"]], [1.5])


if __name__ == "__main__":
    unittest.main()
