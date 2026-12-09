from __future__ import annotations

import errno
import hashlib
import json
import os
import shlex
import stat
import unittest
from pathlib import Path
from unittest import mock

from test_e2e_pipeline import PipelineCase, read, spec, write

from intakelib import domain
from intakelib.task import TaskError
from intakelib.recreate import app_domain, app_roles, authority, state

PANE = {"HORCH_ROLE": "app-recreator", "HORCH_RECORD_ID": "rec-1", "HERDR_PANE_ID": "p1"}
UNIT = "u-0ca100000001"
GATE_RECORDS = ("C/inventory.json", "C/fingerprints.json", "C/asset-manifest.json", "C/capabilities.json",
                "C/graph.json", "C/gate1-packet.json", "C/asset-slots.json", "K/handoff/package.json",
                "K/context.json", "K/contract-record.json")


def mode(path: Path) -> int:
    return stat.S_IMODE(path.stat().st_mode)


class AuthorityCase(PipelineCase):
    def setUp(self) -> None:
        super().setUp()
        self.task = state.load(str(self.c))
        self.a = state.authority_root(self.task)
        self.o = state.operator_root(self.task)

    def tamper(self, path: Path, change) -> None:
        data = read(path)
        change(data)
        write(path, data)

    def refused(self, r, *words: str) -> None:
        self.assertNotEqual(r.returncode, 0, r.stdout + r.stderr)
        for word in words:
            self.assertIn(word, r.stdout + r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def decision_file(self) -> Path:
        return write(self.tmp / "decision.json", {
            "proceed": True, "target_language": "python", "destination_path": str(self.dest),
            "dependency_policy": "stdlib-only",
            "packet_sha256": hashlib.sha256((self.c / "gate1-packet.json").read_bytes()).hexdigest(),
            "capabilities": {"cart": "build", "receipts": "build", "reports": "later", "admin": "never"}})

    def triaged(self) -> None:
        for stage in ("capabilities", "graph", "triage"):
            self.must(stage)

    def gate_records(self) -> tuple[str, ...]:
        return (*GATE_RECORDS, *(f"K/handoff/{self.unit(cap)}/spec.json" for cap in ("cart", "receipts")))


class TestLayout(AuthorityCase):
    def test_acquire_makes_a_private_authority_root_and_no_operator_root(self) -> None:
        self.assertEqual(self.a, self.c.parent.parent / "authority" / self.c.name)
        self.assertEqual(mode(self.a), 0o700)
        self.assertFalse(self.o.exists())
        self.assertTrue({"C/inventory.json", "C/fingerprints.json"} <= set(authority.recorded(self.task)))

    def test_the_decision_is_in_o_and_every_gate_record_has_a_digest_in_a(self) -> None:
        self.select()
        self.hand_off()
        self.assertTrue((self.o / "gate1-decision.json").is_file())
        self.assertFalse((self.c / "gate1-decision.json").exists())
        self.assertEqual(mode(self.o), 0o700)
        missing = [rel for rel in self.gate_records() if rel not in authority.recorded(self.task)]
        self.assertEqual(missing, [])

    def test_role_ledger_and_snapshots_are_in_a(self) -> None:
        self.assertEqual(app_roles.log_path(self.task).parent, self.a)
        self.assertEqual(app_roles.snapshot_path(self.task, f"writer-1@{UNIT}").parent, self.a / "snapshots")

    def test_a_record_and_its_check_return_the_same_bytes(self) -> None:
        path = self.c / "units" / UNIT / "verify.json"
        authority.record(self.task, path, {"unit_id": UNIT})
        self.assertEqual(json.loads(authority.check(self.task, path)), {"unit_id": UNIT})
        authority.record(self.task, path, None)
        self.assertFalse(path.exists())
        self.assertNotIn(f"C/units/{UNIT}/verify.json", authority.recorded(self.task))

    def test_a_path_outside_the_side_roots_is_refused(self) -> None:
        for path in (self.tmp / "x.json", self.c / "units" / ".." / ".." / "x.json"):
            with self.assertRaises(authority.AuthorityRefused):
                authority.record(self.task, path, {})

    def test_a_redirected_parent_folder_is_refused_before_any_read_write_or_removal(self) -> None:
        folder = self.c / "units" / UNIT
        path = folder / "verify.json"
        authority.record(self.task, path, {"unit_id": UNIT})
        body = path.read_bytes()
        outside = self.tmp / "redirected"
        folder.rename(outside)
        folder.symlink_to(outside)
        self.assertEqual((outside / "verify.json").read_bytes(), body)
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(self.task, path)
        with self.assertRaises(authority.AuthorityRefused):
            authority.record(self.task, path, {"unit_id": "changed"})
        with self.assertRaises(authority.AuthorityRefused):
            authority.record(self.task, path, None)
        with self.assertRaises(authority.AuthorityRefused):
            authority.record(self.task, folder / "new" / "x.json", {})
        self.assertEqual(sorted(p.name for p in outside.iterdir()), ["verify.json"])
        self.assertEqual((outside / "verify.json").read_bytes(), body)

    def test_trusted_returns_the_bytes_it_checked_and_their_object(self) -> None:
        path = self.c / "units" / UNIT / "verify.json"
        authority.record(self.task, path, {"unit_id": UNIT})
        got = authority.trusted(self.task, path)
        self.assertEqual(got.body, path.read_bytes())
        self.assertEqual(got.doc, {"unit_id": UNIT})
        self.assertEqual(got.sha256, hashlib.sha256(got.body).hexdigest())
        for body in (b"[1]", b'{"a": 1, "a": 2}', b"{", b"[" * 100_000):
            with self.subTest(body=body[:12]):
                authority.record(self.task, path, body)
                with self.assertRaises(authority.AuthorityRefused):
                    authority.trusted(self.task, path)

    def interrupted(self, path: Path, data, stop: int) -> None:
        real, calls = os.replace, []

        def replace(*args, **kwargs) -> None:
            calls.append(args)
            if len(calls) == stop:
                raise OSError(errno.EIO, os.strerror(errno.EIO))
            real(*args, **kwargs)

        with mock.patch.object(authority.os, "replace", replace):
            with self.assertRaises(OSError):
                authority.record(self.task, path, data)

    def test_a_stop_between_the_writes_of_a_record_leaves_a_file_that_a_retry_reads(self) -> None:
        path = self.c / "units" / UNIT / "verify.json"
        old, new = {"unit_id": UNIT, "n": 1}, {"unit_id": UNIT, "n": 2}
        for stop in (1, 2, 3):
            with self.subTest(stop=stop):
                authority.record(self.task, path, old)
                self.interrupted(path, new, stop)
                read_back = json.loads(authority.check(self.task, path, retry=True))
                self.assertIn(read_back, (old, new))
                self.assertEqual(authority.record(self.task, path, new),
                                 hashlib.sha256(path.read_bytes()).hexdigest())
                self.assertEqual(json.loads(authority.check(self.task, path)), new)

    def test_a_gate_reader_refuses_an_interrupted_record_and_names_the_retry(self) -> None:
        path = self.c / "units" / UNIT / "verify.json"
        authority.record(self.task, path, {"unit_id": UNIT, "n": 1})
        self.interrupted(path, {"unit_id": UNIT, "n": 2}, 2)
        for reader in (authority.check, authority.trusted):
            with self.subTest(reader.__name__):
                with self.assertRaises(authority.AuthorityRefused) as caught:
                    reader(self.task, path)
                self.assertIn("interrupted", str(caught.exception))
                self.assertIn("run again the recreate step that writes it", str(caught.exception))

    def test_a_stop_between_the_removals_of_a_withdrawal_leaves_no_trusted_old_bytes(self) -> None:
        path = self.k / "standin" / "bundle.json"
        authority.record(self.task, path, {"schema": "old"})
        body = path.read_bytes()
        real, calls = os.unlink, []

        def unlink(*args, **kwargs) -> None:
            calls.append(args)
            if len(calls) == 2:
                raise OSError(errno.EIO, os.strerror(errno.EIO))
            real(*args, **kwargs)

        with mock.patch.object(authority.os, "unlink", unlink):
            with self.assertRaises(OSError):
                authority.record(self.task, path, None)
        path.write_bytes(body)
        for reader in (authority.check, authority.trusted):
            with self.subTest(reader.__name__):
                with self.assertRaises(authority.AuthorityRefused) as caught:
                    reader(self.task, path)
                self.assertIn("has no record in the authority root", str(caught.exception))
        self.assertNotIn("K/standin/bundle.json", authority.recorded(self.task))

    def test_a_record_larger_than_the_reader_limit_keeps_the_last_trusted_file(self) -> None:
        path = self.c / "units" / UNIT / "verify.json"
        authority.record(self.task, path, {"unit_id": UNIT, "pad": "x" * 512})
        body = path.read_bytes()
        with mock.patch.object(authority, "MAX_BYTES", len(body) + 8):
            with self.assertRaises(authority.AuthorityRefused) as caught:
                authority.record(self.task, path, {"unit_id": UNIT, "pad": "x" * 576})
            self.assertIn("larger than", str(caught.exception))
            self.assertEqual(authority.check(self.task, path), body)

    def test_a_redirected_ancestor_of_a_trust_root_is_refused(self) -> None:
        state.private_root(self.o)
        write(self.o / "gate1-decision.json", {"proceed": False})
        path = self.c / "units" / UNIT / "verify.json"
        authority.record(self.task, path, {"unit_id": UNIT})
        base = self.task.base
        for name in ("operator", "authority", "contaminated"):
            with self.subTest(name):
                moved = self.tmp / f"restored-{name}"
                (base / name).rename(moved)
                (base / name).symlink_to(moved)
                self.addCleanup(self.restore, base / name, moved)
                with self.assertRaises(authority.AuthorityRefused):
                    authority.trusted(self.task, self.o / "gate1-decision.json" if name == "operator" else path)
                self.restore(base / name, moved)

    @staticmethod
    def restore(link: Path, moved: Path) -> None:
        if link.is_symlink():
            link.unlink()
            moved.rename(link)

    def test_a_state_base_inside_a_static_read_root_of_the_runner_is_refused(self) -> None:
        from intakelib.recreate import runner

        static = self.tmp / "static-root"
        static.mkdir()
        for name in ("MAC_READ", "LINUX_READ"):
            with self.subTest(name), mock.patch.object(runner, name, (str(static),)):
                with self.assertRaises(TaskError) as caught:
                    state.create(static / "state")
                self.assertIn("read root", str(caught.exception))
                self.assertFalse((static / "state").exists())

    def test_a_read_fault_on_the_clean_id_secret_is_a_refusal(self) -> None:
        self.assertEqual(len(state._base_secret(self.task)), state.SECRET_BYTES)
        secret = self.a.parent / state.BASE_SECRET

        class Faulty:
            def __init__(self, fd: int, mode: str) -> None:
                self.fd = fd

            def __enter__(self):
                return self

            def __exit__(self, *exc) -> None:
                os.close(self.fd)

            def fileno(self) -> int:
                return self.fd

            def read(self, size: int) -> bytes:
                raise OSError(errno.EIO, os.strerror(errno.EIO))

        with mock.patch.object(state.os, "fdopen", Faulty):
            with self.assertRaises(TaskError) as caught:
                state._read_secret(secret)
        self.assertIn("cannot read the clean id secret", str(caught.exception))

    def test_trusted_reads_the_operator_root_without_a_record_and_without_a_symlink(self) -> None:
        state.private_root(self.o)
        path = write(self.o / "gate1-decision.json", {"proceed": False})
        self.assertEqual(authority.trusted(self.task, path).doc, {"proceed": False})
        path.unlink()
        path.symlink_to(write(self.tmp / "elsewhere.json", {"proceed": True}))
        with self.assertRaises(authority.AuthorityRefused):
            authority.trusted(self.task, path)


class TestGateRefusals(AuthorityCase):
    def test_a_decision_in_a_fleet_pane_is_refused_with_the_operator_command(self) -> None:
        self.triaged()
        decision = self.decision_file()
        for extra in (PANE, {**PANE, "SKILL_INTAKE_MODE": "plain"}, {"HORCH_ROLE": "app-recreator"}):
            r = self.run_recreate("gate1", "--task", str(self.c), "--decision", str(decision), env=extra)
            self.assertEqual(r.returncode, 2, r.stderr)
            command = f"recreate gate1 --task {shlex.quote(str(self.c))} --decision {shlex.quote(str(decision))}"
            self.assertIn(command, r.stderr)
            self.assertIn("operator", r.stderr)
        self.assertFalse(self.o.exists())
        self.assertFalse((self.c / "gate1-decision.json").exists())

    def test_the_check_still_runs_in_a_fleet_pane(self) -> None:
        self.select()
        r = self.run_recreate("gate1", "--task", str(self.c), "--check", env=PANE)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_a_decision_written_in_c_does_not_approve_gate1(self) -> None:
        self.triaged()
        write(self.c / "gate1-decision.json", {"proceed": True, "capabilities": {"cart": "build"}})
        self.refused(self.cli("gate1", "--check"), "not approved")

    def test_a_changed_packet_is_refused_by_gate1(self) -> None:
        self.triaged()
        self.tamper(self.c / "gate1-packet.json", lambda p: p["security"].update(acknowledge=[]))
        self.refused(self.cli("gate1", "--decision", str(self.decision_file())), "C/gate1-packet.json")
        self.assertFalse(self.o.exists())

    def test_a_changed_fingerprint_file_is_refused_by_scan(self) -> None:
        self.select()
        cart = self.unit("cart")
        draft = write(self.d / "drafts" / cart / "spec.json", spec("cart", cart, [], 0))
        write(self.c / "fingerprints.json", {"identifiers": [], "shingles": []})
        self.refused(self.cli("scan", str(draft)), "C/fingerprints.json")

    def test_a_changed_handed_off_spec_is_refused_by_contract(self) -> None:
        self.select()
        self.hand_off()
        cart = self.unit("cart")
        spec_path = self.k / "handoff" / cart / "spec.json"
        self.tamper(spec_path, lambda s: s.update(behaviors=s["behaviors"][:0]))
        body = spec_path.read_bytes()
        digest = hashlib.sha256(body).hexdigest()
        self.tamper(self.k / "handoff" / "package.json",
                    lambda p: [i.update(sha256=digest, bytes=len(body)) for i in p["items"] if i["unit_id"] == cart])
        self.refused(self.cli("contract"), "K/handoff/")

    def test_a_changed_contract_is_refused_by_the_writer_brief(self) -> None:
        self.select()
        self.hand_off()
        self.tamper(self.k / "contract.json", lambda c: c["commands"].update(test=[["true"]]))
        self.refused(self.cli("brief", "writer", "--unit", "scaffold"), "K/contract.json")

    def test_a_changed_verify_record_is_refused_by_export(self) -> None:
        self.ready({"cart": "failed"})
        cart = self.unit("cart")
        self.tamper(self.c / "units" / cart / "verify.json", lambda v: v.update(status="passed"))
        self.refused(self.export(), f"C/units/{cart}/verify.json")
        self.assertFalse(self.dest.exists())

    def test_a_changed_spec_is_an_integrity_failure_at_export(self) -> None:
        self.ready()
        cart = self.unit("cart")
        self.tamper(self.k / "handoff" / cart / "spec.json", lambda s: s.update(title="Changed"))
        r = self.export()
        self.assertEqual(r.returncode, 5, r.stdout + r.stderr)
        self.refused(r, f"K/handoff/{cart}/spec.json")
        self.assertFalse(self.dest.exists())

    def test_a_verify_record_with_no_authority_record_is_refused(self) -> None:
        self.ready()
        receipts = self.unit("receipts")
        authority_entry = self.a / "digests" / "C" / "units" / receipts / "verify.json.json"
        authority_entry.unlink()
        self.refused(self.export(), f"C/units/{receipts}/verify.json")


class TestRoleWrites(AuthorityCase):
    def worker(self) -> dict:
        cart = self.unit("cart")
        return {"id": f"writer-1@{cart}", "role": "writer", "unit": cart, "run_id": None,
                "status_file": str(self.k / "units" / cart / "status" / "writer-1.json")}

    def incidents(self, before: dict) -> list[dict]:
        return app_domain.check(self.task, self.worker(), [], before, domain.take(self.task))

    def handed_off(self) -> None:
        self.select()
        self.hand_off()

    def test_a_role_write_to_a_gate_record_is_a_task_incident(self) -> None:
        self.handed_off()
        before = domain.take(self.task)
        self.tamper(self.k / "handoff" / "package.json", lambda p: p.update(items=[]))
        found = self.incidents(before)
        self.assertEqual(len(found), 1)
        self.assertIn("K/handoff/package.json", found[0]["notes"])
        self.assertTrue((self.c / "contaminated" / "incidents" / f"{found[0]['incident_id']}.json").is_file())

    def test_a_gate_record_changed_before_the_role_started_is_still_an_incident(self) -> None:
        self.handed_off()
        self.tamper(self.k / "context.json", lambda c: c.update(waves=[]))
        found = self.incidents(domain.take(self.task))
        self.assertEqual(len(found), 1)
        self.assertIn("K/context.json", found[0]["notes"])

    def test_a_new_file_at_a_gate_record_path_is_an_incident(self) -> None:
        self.handed_off()
        before = domain.take(self.task)
        cart = self.unit("cart")
        write(self.c / "units" / cart / "verify.json", {"unit_id": cart, "status": "passed", "files": []})
        found = self.incidents(before)
        self.assertEqual(len(found), 1)
        self.assertIn(f"C/units/{cart}/verify.json", found[0]["notes"])

    def test_a_tool_write_during_a_role_is_not_an_incident(self) -> None:
        self.handed_off()
        before = domain.take(self.task)
        cart = self.unit("cart")
        authority.record(self.task, self.c / "units" / cart / "verify.json", {"unit_id": cart})
        authority.record(self.task, self.k / "units" / cart / "fixes.json", {"unit": cart, "fixes": []})
        self.assertEqual(self.incidents(before), [])

    def test_no_gate_record_is_a_controller_write(self) -> None:
        trusted = [rel for rel in (*GATE_RECORDS, f"K/handoff/{UNIT}/spec.json", "C/gate1-decision.json",
                                   f"C/units/{UNIT}/verify.json", f"K/units/{UNIT}/fixes.json", "C/roles.jsonl",
                                   "C/snapshots/w.json")
                   if app_domain.matches_any(rel, app_domain.CONTROLLER + app_domain.ADDED_ONLY)]
        self.assertEqual(trusted, [])


if __name__ == "__main__":
    unittest.main()
