from __future__ import annotations

import contextlib
import copy
import hashlib
import json
import os
import signal
import threading
import unittest
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind
from intakelib.recreate import authority, observe_compare, runner, state

PROBE = runner.probe_nested_sandbox()
DIRECT = PROBE["mode"] == "direct"
SEATBELT = DIRECT and PROBE["sandbox"] == "sandbox-exec"
NEEDS_SANDBOX = "the host has no usable OS sandbox for direct runs"
NEEDS_SEATBELT = "process sampling needs Seatbelt"
SH = "/bin/sh"
LEFT = "r-00000000000000aa"
RIGHT = "r-00000000000000bb"
DIGEST_A = "a" * 64
DIGEST_B = "b" * 64


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def stream(name: str, digest: str | None = DIGEST_A, **changes) -> dict:
    doc = {"path": f"{name}.log", "bytes": 3, "truncated": False, "tail": "ok\n", "redaction": "done",
           "normalized_sha256": digest}
    return {**doc, **changes}


def file_entry(path: str, digest: str = DIGEST_A, size: int = 3) -> dict:
    return {"path": path, "type": "file", "bytes": size, "normalized_sha256": digest}


def effects(*entries: dict, state_: str = "complete") -> dict:
    return {"wall_seconds": 0.25,
            "files": {"state": state_, "reason": None if state_ == "complete" else "a limit", "count": len(entries),
                      "entries": list(entries)},
            "processes": {"state": "sampled", "reason": None, "interval_ms": 50, "seen": 1, "names": ["sleep"]}}


def run_doc(task_id: str, run_id: str, **changes) -> dict:
    doc = {"run_id": run_id, "task_id": task_id, "mode": "direct", "plan": None, "plan_sha256": None,
           "argv": ["/bin/sh", "-c", "echo ok"], "workdir": "cwd", "sandbox": "sandbox-exec", "loopback_ports": [],
           "timeout_seconds": 10.0, "max_output_bytes": 1 << 20, "started": "2026-12-09T10:00:00.000Z",
           "ended": "2026-12-09T10:00:01.000Z", "status": "exited", "exit_code": 0,
           "stdout": stream("stdout"), "stderr": stream("stderr", sha(b"")),
           "cleanup": {"status": "clean", "signals": [], "swept": 0, "survivors": 0, "error": None},
           "effects": effects(file_entry("cwd/out.txt"))}
    return {**doc, **changes}


def sh_request(script: str, timeout: float = 20) -> runner.Request:
    return runner.make_request([SH, "-c", script], timeout, 1 << 20, [], None)


class CompareCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.c = state.create(self.state / "app-recreate").c
        self.t = state.load(str(self.c))

    def run_path(self, run_id: str) -> Path:
        return self.c / "runs" / run_id / "run.json"

    def store(self, run_id: str, doc) -> Path:
        return bind(self.c, self.run_path(run_id), doc)

    def store_pair(self, left: dict | None = None, right: dict | None = None) -> None:
        self.store(LEFT, left or run_doc(self.t.id, LEFT))
        self.store(RIGHT, right or run_doc(self.t.id, RIGHT))

    def compare(self, left: str = LEFT, right: str = RIGHT):
        return self.run_recreate("observe-compare", "--task", str(self.c), "--left", left, "--right", right)

    def compared(self, left: dict | None = None, right: dict | None = None) -> dict:
        self.store_pair(left, right)
        r = self.compare()
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def refused(self, *needles: str, left: str = LEFT, right: str = RIGHT) -> str:
        r = self.compare(left, right)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        for needle in needles:
            self.assertIn(needle, r.stderr)
        return r.stderr

    def with_right(self, **changes) -> dict:
        return self.compared(right=run_doc(self.t.id, RIGHT, **changes))

    def observe(self, script: str, timeout: float = 20) -> dict:
        code, record = runner.observe(self.t, sh_request(script, timeout), [])
        self.assertEqual(code, 0, record)
        self.assertEqual(self.schema_errors({k: v for k, v in record.items() if k != "run_dir"},
                                            "observation-run"), [])
        return record


def entries_by_path(record: dict) -> dict:
    return {e["path"]: e for e in record["effects"]["files"]["entries"]}


class CompareRecordTests(CompareCase):
    def test_two_equal_runs_give_an_equal_verdict_and_a_recorded_file(self) -> None:
        doc = self.compared()
        self.assertEqual(doc["verdict"], "equal")
        self.assertEqual({p["result"] for p in doc["parts"].values()}, {"equal"})
        path = self.c / "observe-compare" / f"{LEFT}.{RIGHT}.json"
        self.assertEqual(doc["record"], str(path))
        on_disk = json.loads(authority.check(self.t, path))
        self.assertEqual(on_disk, {k: v for k, v in doc.items() if k != "record"})
        self.assertEqual(self.schema_errors(on_disk, "observe-compare"), [])

    def test_the_record_binds_the_digest_of_each_run_record(self) -> None:
        doc = self.compared()
        for side, run_id in (("left", LEFT), ("right", RIGHT)):
            self.assertEqual(doc[side], {"run_id": run_id, "run_sha256": sha(self.run_path(run_id).read_bytes())})

    def test_another_exit_code_is_different(self) -> None:
        doc = self.with_right(exit_code=3)
        self.assertEqual(doc["verdict"], "different")
        self.assertEqual(doc["parts"]["exit"]["result"], "different")
        self.assertEqual(doc["parts"]["exit"]["right"], {"status": "exited", "exit_code": 3})

    def test_an_exit_against_a_timeout_is_different(self) -> None:
        doc = self.with_right(status="timeout", exit_code=-9)
        self.assertEqual(doc["parts"]["exit"]["result"], "different")

    def test_2_timeouts_are_not_comparable(self) -> None:
        doc = self.compared(run_doc(self.t.id, LEFT, status="timeout", exit_code=-9),
                            run_doc(self.t.id, RIGHT, status="timeout", exit_code=-9))
        self.assertEqual(doc["parts"]["exit"]["result"], "not_comparable")
        self.assertEqual(doc["parts"]["stdout"]["result"], "not_comparable")
        self.assertEqual(doc["verdict"], "not_comparable")

    def test_a_launch_error_is_not_comparable(self) -> None:
        doc = self.with_right(status="launch_error", exit_code=None)
        self.assertEqual(doc["parts"]["exit"]["result"], "not_comparable")
        self.assertIn("launch_error", doc["parts"]["exit"]["reason"])

    def test_another_output_digest_is_different(self) -> None:
        doc = self.with_right(stdout=stream("stdout", DIGEST_B))
        self.assertEqual(doc["parts"]["stdout"]["result"], "different")
        self.assertEqual(doc["parts"]["stdout"]["right"]["normalized_sha256"], DIGEST_B)

    def test_a_truncated_output_is_not_comparable(self) -> None:
        doc = self.with_right(stdout=stream("stdout", truncated=True))
        self.assertEqual(doc["parts"]["stdout"]["result"], "not_comparable")
        self.assertIn("truncated", doc["parts"]["stdout"]["reason"])

    def test_a_suppressed_output_is_not_comparable(self) -> None:
        doc = self.with_right(stderr=stream("stderr", None, redaction="suppressed", tail=""))
        self.assertEqual(doc["parts"]["stderr"]["result"], "not_comparable")

    def test_an_output_without_a_digest_is_not_comparable_and_never_equal(self) -> None:
        old = stream("stdout")
        del old["normalized_sha256"]
        doc = self.with_right(stdout=old)
        self.assertEqual(doc["parts"]["stdout"]["result"], "not_comparable")
        self.assertEqual(doc["verdict"], "not_comparable")

    def test_a_record_without_effects_is_not_comparable(self) -> None:
        old = run_doc(self.t.id, RIGHT)
        del old["effects"]
        doc = self.compared(right=old)
        self.assertEqual(doc["parts"]["files"]["result"], "not_comparable")
        self.assertEqual(doc["info"]["processes"]["right"], None)
        self.assertEqual(doc["verdict"], "not_comparable")

    def test_partial_file_effects_are_not_comparable(self) -> None:
        doc = self.with_right(effects=effects(file_entry("cwd/out.txt"), state_="partial"))
        self.assertEqual(doc["parts"]["files"]["result"], "not_comparable")
        self.assertIn("partial", doc["parts"]["files"]["reason"])

    def test_file_effects_name_each_added_removed_and_changed_path(self) -> None:
        right = effects(file_entry("cwd/out.txt", DIGEST_B), file_entry("tmp/new.txt"))
        left = effects(file_entry("cwd/out.txt"), file_entry("cwd/gone.txt"))
        files = self.compared(run_doc(self.t.id, LEFT, effects=left),
                              run_doc(self.t.id, RIGHT, effects=right))["parts"]["files"]
        self.assertEqual(files["result"], "different")
        self.assertEqual((files["only_left"], files["only_right"], files["changed"]),
                         (["cwd/gone.txt"], ["tmp/new.txt"], ["cwd/out.txt"]))

    def test_a_different_part_wins_over_a_part_that_is_not_comparable(self) -> None:
        doc = self.with_right(exit_code=1, stdout=stream("stdout", truncated=True))
        self.assertEqual(doc["verdict"], "different")

    def test_each_path_list_stops_at_its_limit_and_keeps_the_count(self) -> None:
        many = [file_entry(f"cwd/f{n:03}.txt") for n in range(observe_compare.LIST_LIMIT + 50)]
        doc = self.compared(run_doc(self.t.id, LEFT, effects=effects(*many)),
                            run_doc(self.t.id, RIGHT, effects=effects()))
        files = doc["parts"]["files"]
        self.assertEqual(len(files["only_left"]), observe_compare.LIST_LIMIT)
        self.assertEqual(files["counts"]["only_left"], observe_compare.LIST_LIMIT + 50)

    def test_wall_time_and_processes_are_information_only(self) -> None:
        changed = effects(file_entry("cwd/out.txt"))
        changed["wall_seconds"], changed["processes"]["names"] = 9.5, ["other"]
        doc = self.with_right(effects=changed)
        self.assertEqual(doc["verdict"], "equal")
        self.assertEqual(doc["info"]["wall_seconds"], {"left": 0.25, "right": 9.5})


class CompareRefusalTests(CompareCase):
    def test_the_same_run_on_both_sides_is_refused(self) -> None:
        self.store_pair()
        self.refused("2 different runs", right=LEFT)

    def test_a_run_id_that_is_not_a_run_id_is_refused(self) -> None:
        self.store_pair()
        self.refused("not a run id", right="../runs/r-00000000000000bb")

    def test_a_missing_run_is_refused(self) -> None:
        self.store(LEFT, run_doc(self.t.id, LEFT))
        self.refused("no record")
        self.assertFalse((self.c / "observe-compare").exists())

    def test_a_run_record_changed_after_its_authority_entry_is_refused(self) -> None:
        self.store_pair()
        path = self.run_path(RIGHT)
        path.write_text(json.dumps(run_doc(self.t.id, RIGHT, exit_code=0)) + " ")
        self.refused("changed after")
        self.assertFalse((self.c / "observe-compare").exists())

    def test_an_interrupted_run_record_is_refused(self) -> None:
        self.store_pair()
        entry = state.authority_root(self.t) / "digests" / "C" / "runs" / RIGHT / "run.json.json"
        doc = json.loads(entry.read_text())
        entry.write_text(json.dumps({**doc, "previous": DIGEST_A}))
        self.refused("interrupted")

    def test_a_damaged_run_record_is_refused(self) -> None:
        self.store(LEFT, run_doc(self.t.id, LEFT))
        self.store(RIGHT, b'{"run_id": ')
        self.refused("not valid JSON")

    def test_a_run_record_that_fails_its_schema_is_refused(self) -> None:
        self.store_pair(right=run_doc(self.t.id, RIGHT, status="maybe"))
        self.refused("observation-run.schema.json")

    def test_a_deep_run_record_is_refused_before_the_schema(self) -> None:
        deep: dict = {}
        for _ in range(200):
            deep = {"x": deep}
        self.store_pair(right=run_doc(self.t.id, RIGHT, effects=deep))
        self.refused("nests")

    def test_an_oversized_run_record_is_refused(self) -> None:
        self.store(LEFT, run_doc(self.t.id, LEFT))
        self.store(RIGHT, b" " * (observe_compare.RUN_LIMIT + 1) + b"{}")
        self.refused("larger than")

    def test_a_run_record_of_another_task_is_refused(self) -> None:
        self.store_pair(right=run_doc("20261209-000000-abcdef", RIGHT))
        self.refused("another task")

    def test_a_run_record_under_another_run_id_is_refused(self) -> None:
        self.store_pair(right=run_doc(self.t.id, LEFT))
        self.refused("another run")


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class RunEffectTests(CompareCase):
    def test_files_in_cwd_and_tmp_are_recorded_with_size_and_digest(self) -> None:
        record = self.observe('mkdir cwd_sub; printf abc > cwd_sub/a.txt; printf hello > "$TMPDIR/b.txt"')
        files = record["effects"]["files"]
        self.assertEqual(files["state"], "complete")
        found = entries_by_path(record)
        self.assertEqual(found["cwd/cwd_sub"]["type"], "dir")
        self.assertEqual(found["cwd/cwd_sub/a.txt"], file_entry("cwd/cwd_sub/a.txt", sha(b"abc"), 3))
        self.assertEqual(found["tmp/b.txt"], file_entry("tmp/b.txt", sha(b"hello"), 5))

    def test_a_symlink_is_recorded_and_not_followed(self) -> None:
        record = self.observe("ln -s /etc/hosts link")
        self.assertEqual(entries_by_path(record)["cwd/link"],
                         {"path": "cwd/link", "type": "symlink", "bytes": 10, "normalized_sha256": sha(b"/etc/hosts")})

    def test_the_run_folder_and_the_run_id_are_normalized(self) -> None:
        record = self.observe('pwd > where.txt; echo "$APP_RECREATE_RUN_ID" > "id-$APP_RECREATE_RUN_ID"; pwd')
        found = entries_by_path(record)
        self.assertEqual(found["cwd/where.txt"]["normalized_sha256"], sha(b"<run>/cwd\n"))
        self.assertEqual(found["cwd/id-<run-id>"]["normalized_sha256"], sha(b"<run-id>\n"))
        self.assertEqual(record["stdout"]["normalized_sha256"], sha(b"<run>/cwd\n"))

    def test_a_name_with_a_newline_a_backslash_and_a_control_byte_is_escaped(self) -> None:
        record = self.observe("printf x > \"$(printf 'a\\nb\\\\c\\001')\"")
        self.assertIn("cwd/a\\x0ab\\\\c\\x01", entries_by_path(record))

    def test_a_name_that_is_not_utf8_is_escaped(self) -> None:
        self.assertEqual(runner._escaped(b"cwd/a\xffb"), "cwd/a\\xffb")

    def test_a_file_with_2_links_gets_no_digest_and_a_partial_state(self) -> None:
        record = self.observe("printf x > a; ln a b")
        files = record["effects"]["files"]
        self.assertEqual(files["state"], "partial")
        self.assertIsNone(entries_by_path(record)["cwd/a"]["normalized_sha256"])

    def test_the_entry_limit_makes_the_walk_partial(self) -> None:
        with mock.patch.object(runner, "MAX_ENTRIES", 3):
            record = self.observe("touch a b c d e")
        files = record["effects"]["files"]
        self.assertEqual((files["state"], files["count"]), ("partial", 3))
        self.assertIn("3 entries", files["reason"])

    def test_the_depth_limit_makes_the_walk_partial(self) -> None:
        with mock.patch.object(runner, "MAX_DEPTH", 1):
            record = self.observe("mkdir -p a/b/c; touch a/b/c/deep")
        self.assertEqual(record["effects"]["files"]["state"], "partial")
        self.assertNotIn("cwd/a/b/c/deep", entries_by_path(record))

    def test_the_file_digest_limit_makes_the_walk_partial(self) -> None:
        with mock.patch.object(runner, "FILE_LIMIT", 4):
            record = self.observe("printf 12345 > big; printf 1 > small")
        found = entries_by_path(record)
        self.assertIsNone(found["cwd/big"]["normalized_sha256"])
        self.assertEqual(found["cwd/small"]["normalized_sha256"], sha(b"1"))
        self.assertEqual(record["effects"]["files"]["state"], "partial")

    def test_the_digest_budget_makes_the_walk_partial(self) -> None:
        with mock.patch.object(runner, "DIGEST_BUDGET", 6):
            record = self.observe("printf 1234 > a; printf 1234 > b")
        digests = [e["normalized_sha256"] for e in record["effects"]["files"]["entries"]]
        self.assertEqual((digests.count(None), digests.count(sha(b"1234"))), (1, 1))
        self.assertEqual(record["effects"]["files"]["state"], "partial")

    def test_a_failed_cleanup_leaves_the_files_unknown(self) -> None:
        failed = {"status": "failed", "signals": [], "swept": 0, "survivors": 1, "error": None}
        with mock.patch.object(runner, "teardown", return_value=failed):
            code, record = runner.observe(self.t, sh_request("touch a"), [])
        self.assertEqual(code, 1)
        files = record["effects"]["files"]
        self.assertEqual((files["state"], files["entries"]), ("unknown", []))
        self.assertIn("still", files["reason"])

    def test_wall_time_covers_the_run(self) -> None:
        wall = self.observe("/bin/sleep 0.3")["effects"]["wall_seconds"]
        self.assertGreaterEqual(wall, 0.3)
        self.assertLess(wall, 20)

    def test_a_secret_in_a_file_name_is_redacted_and_the_walk_is_partial(self) -> None:
        secret = "fixture-secret-value-1234"
        code, record = runner.observe(self.t, sh_request(f"touch {secret}"), [secret])
        self.assertNotIn(secret, json.dumps(record))
        self.assertEqual(record["effects"]["files"]["state"], "partial")


@unittest.skipUnless(SEATBELT, NEEDS_SEATBELT)
class ProcessSampleTests(CompareCase):
    def test_a_child_process_is_counted_with_its_name(self) -> None:
        named = runner.Sampler._name

        def end_once_named(sampler: runner.Sampler, pid: int) -> None:
            named(sampler, pid)
            if b"sleep" in sampler.names.get(pid, set()):
                with contextlib.suppress(ProcessLookupError):
                    os.kill(pid, signal.SIGTERM)

        with mock.patch.object(runner.Sampler, "_name", end_once_named):
            processes = self.observe("/bin/sleep 30; echo done", 60)["effects"]["processes"]
        self.assertEqual(processes["state"], "sampled")
        self.assertGreaterEqual(processes["seen"], 1)
        self.assertIn("sleep", processes["names"])

    def test_a_run_with_no_child_sees_none(self) -> None:
        processes = self.observe("echo x")["effects"]["processes"]
        self.assertEqual((processes["state"], processes["seen"]), ("sampled", 0))

    def test_a_failed_pid_list_leaves_the_processes_unknown(self) -> None:
        real = runner._all_pids
        sampler_fails = lambda: None if threading.current_thread() is not threading.main_thread() else real()
        with mock.patch.object(runner, "_all_pids", sampler_fails):
            processes = self.observe("/bin/sleep 0.2")["effects"]["processes"]
        self.assertEqual((processes["state"], processes["seen"]), ("unknown", None))
        self.assertIn("process list", processes["reason"])

    def test_a_sampler_error_leaves_the_processes_unknown(self) -> None:
        def fail_and_end(pid: int) -> bytes:
            with contextlib.suppress(ProcessLookupError):
                os.kill(pid, signal.SIGTERM)
            raise OSError("fixture failure")

        with mock.patch.object(runner, "_proc_name", fail_and_end):
            processes = self.observe("/bin/sleep 30; echo done", 60)["effects"]["processes"]
        self.assertEqual(processes["state"], "unknown")
        self.assertIn("fixture failure", processes["reason"])


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class BwrapSampleTests(CompareCase):
    def test_a_bwrap_run_records_its_processes_as_unknown(self) -> None:
        with mock.patch.multiple(runner, sandbox_kind=mock.DEFAULT, _preflight=mock.DEFAULT, _wrap=mock.DEFAULT) as m:
            m["sandbox_kind"].return_value, m["_preflight"].return_value, m["_wrap"].return_value = "bwrap", None, []
            code, record = runner.observe(self.t, sh_request("touch a"), [])
        processes = record["effects"]["processes"]
        self.assertEqual((processes["state"], processes["seen"]), ("unknown", None))
        self.assertIn("Seatbelt", processes["reason"])


@unittest.skipUnless(DIRECT, NEEDS_SANDBOX)
class EndToEndTests(CompareCase):
    def run_id(self, script: str) -> str:
        return self.observe(script)["run_id"]

    def compare_runs(self, left: str, right: str) -> dict:
        r = self.compare(left, right)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def test_2_runs_of_one_program_are_equal(self) -> None:
        script = 'pwd > where.txt; printf "x\\n"'
        doc = self.compare_runs(self.run_id(script), self.run_id(script))
        self.assertEqual(doc["verdict"], "equal", json.dumps(doc["parts"], indent=2))

    def test_a_run_that_writes_another_file_is_different(self) -> None:
        doc = self.compare_runs(self.run_id("printf a > out"), self.run_id("printf b > out"))
        self.assertEqual(doc["verdict"], "different")
        self.assertEqual(doc["parts"]["files"]["changed"], ["cwd/out"])


class RunRecordFieldTests(CompareCase):
    def test_a_run_record_without_effects_still_passes_its_schema(self) -> None:
        old = copy.deepcopy(run_doc(self.t.id, LEFT))
        del old["effects"]
        del old["stdout"]["normalized_sha256"]
        self.assertEqual(self.schema_errors(old, "observation-run"), [])

    def test_a_file_path_with_a_newline_fails_the_schema(self) -> None:
        doc = run_doc(self.t.id, LEFT, effects=effects(file_entry("cwd/a\nb")))
        self.assertNotEqual(self.schema_errors(doc, "observation-run"), [])

    def test_compare_of_a_missing_task_folder_is_a_caller_mistake(self) -> None:
        r = self.run_recreate("observe-compare", "--task", str(self.tmp / "nowhere"), "--left", LEFT,
                              "--right", RIGHT)
        self.assertEqual(r.returncode, 2)
        self.assertFalse(os.path.exists(self.tmp / "nowhere"))


if __name__ == "__main__":
    unittest.main()
