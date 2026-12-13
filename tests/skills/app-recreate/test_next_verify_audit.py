from __future__ import annotations

import json
import os
from pathlib import Path

from base import bind, shared_state
from intakelib.recreate import app_domain, app_roles, gate2, state
from test_parallel_roles import CART, RECEIPT, SCAFFOLD, STOCK, WAVE, ParallelRolesTest, write

T0, T1, T2, T3 = ("2026-12-07T10:00:00+00:00", "2026-12-07T11:00:00+00:00", "2026-12-07T12:00:00+00:00",
                  "2026-12-07T13:00:00+00:00")


class Gate2NextCase(ParallelRolesTest):
    def setUp(self) -> None:
        super().setUp()
        self.clock(T0)

    def clock(self, when: str) -> None:
        os.environ["SKILL_INTAKE_NOW"] = when

    def fixes(self, unit: str) -> Path:
        entry = {"file": f"units/{unit}/out/src/main.py", "lines": [1, 2], "check_kind": "line-run",
                 "rule_id": "CT-LINE-RUN"}
        return bind(self.c, self.k / "units" / unit / "fixes.json", {"unit": unit, "fixes": [entry]})

    def fix_action(self, unit: str) -> dict:
        return {"actor": "controller", "step": "spawn-writer-fix", "unit": unit, "wave": WAVE[unit],
                "argv": ["recreate", "spawn", "writer", "--task", str(self.c), "--unit", unit, "--fix"],
                "title": f"Title {unit}"}

    def rewrite(self, unit: str) -> Path:
        path = self.out(unit)
        path.write_text(f"def run():\n    value = '{unit}'\n    return value\n", encoding="utf-8")
        return path

    @shared_state
    def fix_unit(self, unit: str) -> None:
        start = self.spawn("writer", "--unit", unit, "--fix")
        self.settle_ok(start, [self.rewrite(unit), self.report(unit, "writer")])

    @shared_state
    def scaffold_passed(self) -> None:
        self.ready_for_writers()
        self.write_scaffold()
        self.review_scaffold("pass")
        self.clock(T1)
        self.record(SCAFFOLD, "passed", T1)
        self.clock(T2)

    @shared_state
    def all_reviewed(self) -> None:
        self.scaffold_passed()
        for unit in (CART, STOCK):
            self.write_unit(unit)
            self.review_unit(unit, "pass")
        self.record(CART, "passed", T2)
        self.write_unit(RECEIPT)
        self.review_unit(RECEIPT, "pass")


class VerifyStepTest(Gate2NextCase):
    def test_a_reviewed_unit_gets_an_operator_verify_step_first(self) -> None:
        self.ready_for_writers()
        self.write_scaffold()
        self.review_scaffold("pass")
        self.assertEqual(self.next_actions(), [self.verify_step(SCAFFOLD)])
        self.assertEqual(self.unit_states()[SCAFFOLD], "reviewed")

    def test_status_and_next_list_the_same_steps(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        expected = [self.verify_step(CART), self.spawn_action("writer", STOCK)]
        self.assertEqual(self.next_actions(), expected)
        self.assertEqual(self.status()["next"], expected)

    def test_a_passed_unit_has_no_step_and_its_dependents_continue(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "passed", T3)
        self.assertEqual(self.unit_states()[CART], "passed")
        self.assertEqual(self.next_actions(), [self.spawn_action("writer", STOCK), self.spawn_action("writer", RECEIPT)])

    def test_an_unverified_unit_goes_back_to_the_operator(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "unverified", T3)
        self.assertEqual(self.unit_states()[CART], "unverified")
        self.assertIn(self.verify_step(CART), self.next_actions())

    def test_a_scaffold_change_needs_a_new_review_and_makes_unit_records_stale(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "passed", T3)
        self.assertEqual(self.unit_states()[CART], "passed")
        (self.k / "out" / "src" / "app.py").write_text("def main():\n    return 1\n", encoding="utf-8")
        states = self.unit_states()
        self.assertEqual((states[SCAFFOLD], states[CART]), ("written", "written"))
        actions = self.next_actions()
        self.assertIn(self.scaffold_action("reviewer"), actions)
        self.assertNotIn(self.verify_step(SCAFFOLD), actions)


class FreshnessTest(Gate2NextCase):
    @shared_state
    def passed_cart(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "passed", T3)
        self.assertEqual(self.unit_states()[CART], "passed")

    def rebind(self, path: Path) -> None:
        bind(self.c, path, path.read_bytes())

    def test_a_new_handoff_of_the_spec_makes_the_record_stale(self) -> None:
        self.passed_cart()
        self.rebind(self.k / "handoff" / CART / "spec.json")
        self.assertEqual(self.unit_states()[CART], "reviewed")
        self.assertIn(self.verify_step(CART), self.next_actions())

    def test_a_removed_input_record_makes_the_pass_stale(self) -> None:
        self.passed_cart()
        entry = state.authority_root(self.task) / "digests" / "K" / "contract-record.json.json"
        entry.unlink()
        self.assertFalse(app_roles.fresh_record(self.task, CART, [SCAFFOLD]))
        self.assertNotEqual(self.unit_states()[CART], "passed")

    def test_a_pass_is_current_only_while_each_upstream_pass_is_current(self) -> None:
        self.passed_cart()
        layer = {CART: [SCAFFOLD], SCAFFOLD: []}
        self.assertTrue(app_roles.current_pass(self.task, CART, layer))
        folder = app_domain.incident_folders(self.task, SCAFFOLD)[0]
        write(folder / "inc-0badf00d.json", {"incident_id": "inc-0badf00d"})
        self.assertTrue(gate2.Passes(self.task, layer).own(CART))
        self.assertFalse(app_roles.current_pass(self.task, CART, layer))
        self.assertFalse(gate2.Passes(self.task, layer).own(SCAFFOLD))

    def test_a_new_contract_record_makes_every_record_stale(self) -> None:
        self.passed_cart()
        self.rebind(self.k / "contract-record.json")
        states = self.unit_states()
        self.assertEqual((states[SCAFFOLD], states[CART]), ("reviewed", "reviewed"))

    def test_a_review_in_the_same_second_as_verify_makes_the_record_stale(self) -> None:
        self.passed_cart()
        self.review_unit(CART, "pass")
        self.assertEqual(self.unit_states()[CART], "reviewed")
        self.assertIn(self.verify_step(CART), self.next_actions())

    def assert_receipt_waits(self) -> None:
        self.assertFalse(app_roles.current_pass(self.task, CART, {CART: [SCAFFOLD], SCAFFOLD: []}))
        r = self.cli("spawn", "writer", "--unit", RECEIPT, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(f"upstream unit {CART}", r.stderr)

    def test_a_later_reviewer_error_ends_the_pass_for_each_consumer(self) -> None:
        self.passed_cart()
        self.assertTrue(app_roles.current_pass(self.task, CART, {CART: [SCAFFOLD], SCAFFOLD: []}))
        again = self.spawn("reviewer", "--unit", CART)
        self.assertEqual(self.settle(again, [], status="error").returncode, 0)
        self.assertNotEqual(self.unit_states()[CART], "passed")
        self.assert_receipt_waits()

    def test_a_mode_change_ends_the_pass_for_each_consumer(self) -> None:
        self.passed_cart()
        os.chmod(self.k / "units" / CART / "out" / "src" / "main.py", 0o755)
        self.assertNotEqual(self.unit_states()[CART], "passed")
        self.assert_receipt_waits()

    def test_an_unreadable_file_ends_the_pass_for_each_consumer(self) -> None:
        self.passed_cart()
        path = self.k / "units" / CART / "out" / "src" / "main.py"
        os.chmod(path, 0)
        self.addCleanup(os.chmod, path, 0o644)
        self.assertNotEqual(self.unit_states()[CART], "passed")
        self.assert_receipt_waits()

    def test_an_upstream_edit_reopens_the_pass_of_its_dependent(self) -> None:
        self.passed_cart()
        self.write_unit(RECEIPT)
        self.review_unit(RECEIPT, "pass")
        self.clock("2026-12-07T14:00:00+00:00")
        self.record(RECEIPT, "passed", "2026-12-07T14:00:00+00:00")
        self.assertEqual(self.unit_states()[RECEIPT], "passed")
        self.rewrite(CART)
        states = self.unit_states()
        self.assertNotEqual(states[CART], "passed")
        self.assertNotEqual(states[RECEIPT], "passed")


class DependencyTest(Gate2NextCase):
    def test_a_dependent_starts_only_after_its_upstream_passed_gate2(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.assertEqual(self.unit_states()[CART], "reviewed")
        self.assertNotIn(self.spawn_action("writer", RECEIPT), self.next_actions())
        r = self.cli("spawn", "writer", "--unit", RECEIPT, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(f"upstream unit {CART} has not passed GATE 2", r.stderr)
        self.clock(T3)
        self.record(CART, "passed", T3)
        self.assertIn(self.spawn_action("writer", RECEIPT), self.next_actions())
        self.spawn("writer", "--unit", RECEIPT)

    def test_an_upstream_change_stops_its_dependent(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "passed", T3)
        self.write_unit(RECEIPT)
        self.review_unit(RECEIPT, "pass")
        self.record(RECEIPT, "passed", T3)
        self.assertEqual(self.unit_states()[RECEIPT], "passed")
        self.record(CART, "needs-fix", T3, fix_iterations=1)
        self.fixes(CART)
        states = self.unit_states()
        self.assertEqual((states[CART], states[RECEIPT]), ("needs-fix", "reviewed"))
        actions = self.next_actions()
        self.assertIn(self.fix_action(CART), actions)
        self.assertEqual([a for a in actions if a["unit"] == RECEIPT], [])
        r = self.cli("spawn", "reviewer", "--unit", RECEIPT, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)


class FixLoopTest(Gate2NextCase):
    def needs_fix(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "needs-fix", T3, fix_iterations=1)
        self.fixes(CART)

    def test_needs_fix_lists_the_fix_writer_then_a_reviewer_then_verify(self) -> None:
        self.needs_fix()
        self.assertEqual(self.unit_states()[CART], "needs-fix")
        self.assertIn(self.fix_action(CART), self.next_actions())
        self.clock("2026-12-07T14:00:00+00:00")
        self.fix_unit(CART)
        self.assertIn(self.spawn_action("reviewer", CART), self.next_actions())
        self.review_unit(CART, "pass")
        self.assertIn(self.verify_step(CART), self.next_actions())
        self.assertEqual(self.unit_states()[CART], "reviewed")

    def test_a_failed_review_after_a_fix_gets_its_own_rounds(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "fail")
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "needs-fix", T3, fix_iterations=1)
        self.fixes(CART)
        self.clock("2026-12-07T14:00:00+00:00")
        self.fix_unit(CART)
        self.review_unit(CART, "fail")
        self.review_unit(CART, "fail")
        self.assertEqual(self.unit_states()[CART], "review-failed")
        self.assertIn(self.spawn_action("reviewer", CART), self.next_actions())

    def test_a_fix_writer_that_stopped_is_listed_again_with_the_fix_list(self) -> None:
        self.needs_fix()
        start = self.spawn("writer", "--unit", CART, "--fix")
        r = self.settle(start, [], status="error")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(self.fix_action(CART), self.next_actions())

    def test_a_reviewer_that_writes_no_new_review_does_not_settle(self) -> None:
        self.needs_fix()
        self.fix_unit(CART)
        reviewer = self.spawn("reviewer", "--unit", CART)
        r = self.settle(reviewer, [])
        self.assertEqual(r.returncode, 12, r.stderr)
        self.assertIn(f"K/units/{CART}/review.json was not written by this role", r.stderr)
        self.assertEqual(self.unit_states()[CART], "written")
        self.assertIn(self.spawn_action("reviewer", CART), self.next_actions())

    def test_a_review_changed_after_its_role_ended_is_not_used(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "fail")
        self.report(CART, "reviewer", "pass")
        self.assertEqual(self.unit_states()[CART], "written")
        self.assertNotIn(self.verify_step(CART), self.next_actions())

    def test_an_output_changed_after_the_review_needs_a_new_review(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.assertIn(self.verify_step(CART), self.next_actions())
        self.rewrite(CART)
        self.assertEqual(self.unit_states()[CART], "written")
        actions = self.next_actions()
        self.assertIn(self.spawn_action("reviewer", CART), actions)
        self.assertNotIn(self.verify_step(CART), actions)

    def test_a_fix_list_with_a_parent_segment_is_refused(self) -> None:
        self.needs_fix()
        entry = {"file": f"units/{CART}/out/../report.json", "lines": [1, 2], "check_kind": "line-run",
                 "rule_id": "CT-LINE-RUN"}
        bind(self.c, self.k / "units" / CART / "fixes.json", {"unit": CART, "fixes": [entry]})
        r = self.cli("spawn", "writer", "--unit", CART, "--fix", "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(f"K/units/{CART}/fixes.json", r.stderr)

    def test_a_fix_entry_needs_exactly_2_ordered_line_numbers(self) -> None:
        self.needs_fix()
        before = self.spawn_calls()
        for lines in ([1, 2, 3], [5, 4], [True, 2]):
            with self.subTest(lines=lines):
                entry = {"file": f"units/{CART}/out/app.py", "lines": lines, "check_kind": "line-run",
                         "rule_id": "CT-LINE-RUN"}
                bind(self.c, self.k / "units" / CART / "fixes.json", {"unit": CART, "fixes": [entry]})
                r = self.cli("spawn", "writer", "--unit", CART, "--fix", "--task", self.c)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn(f"K/units/{CART}/fixes.json", r.stderr)
        self.assertEqual(self.spawn_calls(), before)

    def test_needs_fix_without_a_fix_list_lists_a_plain_writer(self) -> None:
        self.needs_fix()
        (self.k / "units" / CART / "fixes.json").unlink()
        actions = self.next_actions()
        self.assertIn(self.spawn_action("writer", CART), actions)
        self.assertNotIn(self.fix_action(CART), actions)

    def test_a_failed_unit_stops_and_blocks_its_dependents(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "failed", T3, fix_iterations=3)
        states = self.unit_states()
        self.assertEqual((states[CART], states[RECEIPT]), ("failed", "blocked"))
        self.assertEqual([a for a in self.next_actions() if a["unit"] in (CART, RECEIPT)], [])

    def test_a_blocked_record_wins_over_the_unit_stage(self) -> None:
        self.scaffold_passed()
        self.record(RECEIPT, "blocked", T2)
        self.assertEqual(self.unit_states()[RECEIPT], "blocked")


class ReviewBindingTest(Gate2NextCase):
    def revise_spec(self, unit: str) -> None:
        draft = self.write_draft(unit, "pending")
        spec = json.loads(draft.read_text(encoding="utf-8"))
        spec["behaviors"][0]["then"] = "the tool shows the sum, and a zero for an empty order"
        write(draft, spec)
        self.scan(unit)
        sanitizer = self.spawn("sanitizer", "--unit", unit)
        spec["review"]["status"] = "approved"
        self.settle_ok(sanitizer, [write(draft, spec)])
        self.hand_off(unit)

    def test_a_revised_spec_needs_a_new_review(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        review = (self.k / "units" / CART / "review.json").read_bytes()
        self.assertTrue(app_roles.review_bound(self.task, CART, review))
        self.revise_spec(CART)
        self.assertFalse(app_roles.review_bound(self.task, CART, review))
        self.record_contract([CART, STOCK, RECEIPT])
        self.assertEqual(self.unit_states()[CART], "written")
        self.assertEqual(self.next_actions(), [self.scaffold_action("reviewer")])
        self.scaffold_passed()
        self.assertIn(self.spawn_action("reviewer", CART), self.next_actions())

    def test_a_changed_upstream_or_scaffold_needs_a_new_review(self) -> None:
        self.scaffold_passed()
        self.pass_unit(CART)
        self.write_unit(RECEIPT)
        self.review_unit(RECEIPT, "pass")
        review = (self.k / "units" / RECEIPT / "review.json").read_bytes()
        self.assertTrue(app_roles.review_bound(self.task, RECEIPT, review))
        self.rewrite(CART)
        self.assertFalse(app_roles.review_bound(self.task, RECEIPT, review))
        self.out(CART)
        self.assertTrue(app_roles.review_bound(self.task, RECEIPT, review))
        (self.k / "out" / "src" / "app.py").write_text("def main():\n    return 1\n", encoding="utf-8")
        self.assertFalse(app_roles.review_bound(self.task, RECEIPT, review))

    def test_a_later_reviewer_error_unbinds_the_earlier_review(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        review = (self.k / "units" / CART / "review.json").read_bytes()
        again = self.spawn("reviewer", "--unit", CART)
        self.assertEqual(self.settle(again, [], status="error").returncode, 0)
        self.assertFalse(app_roles.review_bound(self.task, CART, review))
        self.assertEqual(self.unit_states()[CART], "written")


class ReplayGapTest(Gate2NextCase):
    def unverified(self, scenarios: list[dict]) -> None:
        doc = {"unit_id": CART, "status": "unverified", "files": self.file_rows(CART), "task_id": self.task.id,
               "verified": T3, "fix_iterations": 0, "max_fix_iterations": 3, "blocked_by": [], "reasons": [],
               "checks": [{"check": "standin-replay", "status": "unverified", "fixable": False, "notes": [],
                           "scenarios": scenarios}]}
        bind(self.c, self.c / "units" / CART / "verify.json", doc)

    def test_the_verify_step_lists_each_missing_replay_step(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.unverified([{"scenario_id": "scenario-1", "status": "incomplete", "missing": [2, 4],
                          "missing_count": 2, "excluded": 3, "gaps": []},
                         {"scenario_id": "scenario-2", "status": "passed", "missing": [], "missing_count": 0,
                          "excluded": 1, "gaps": []}])
        self.assertEqual(self.unit_states()[CART], "unverified")
        step = next(a for a in self.next_actions() if a["step"] == "verify" and a["unit"] == CART)
        self.assertEqual(step["missing"], [{"scenario_id": "scenario-1", "step": 2, "reason": None,
                                            "close": "record the scenario again, then rebuild the stand-in"},
                                           {"scenario_id": "scenario-1", "step": 4, "reason": None,
                                            "close": "record the scenario again, then rebuild the stand-in"}])

    def replay_status(self, counts: dict) -> dict:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.unverified([])
        path = self.c / "units" / CART / "verify.json"
        doc = json.loads(path.read_text(encoding="utf-8"))
        doc["checks"][0]["counts"] = counts
        bind(self.c, path, doc)
        return next(u for u in self.status()["units"] if u["unit"] == CART)

    def test_the_unit_row_shows_the_page_checks_and_a_failed_fidelity(self) -> None:
        row = self.replay_status({"pages_checked": 2, "pages_missing": 1, "endpoints": 3, "endpoints_measured": 2,
                                  "endpoints_failed": 1})
        self.assertEqual(row["replay"], {"pages_checked": 2, "pages_missing": 1, "fidelity": "failed"})

    def test_the_unit_row_shows_a_measured_fidelity(self) -> None:
        row = self.replay_status({"pages_checked": 0, "pages_missing": 0, "endpoints": 3, "endpoints_measured": 2,
                                  "endpoints_failed": 0})
        self.assertEqual(row["replay"]["fidelity"], "measured")

    def test_the_unit_row_shows_a_fidelity_that_is_not_measured(self) -> None:
        row = self.replay_status({"pages_checked": 0, "pages_missing": 0, "endpoints": 3, "endpoints_measured": 0,
                                  "endpoints_failed": 0})
        self.assertEqual(row["replay"]["fidelity"], "not measured")

    def test_a_record_without_the_replay_counts_shows_no_replay_row(self) -> None:
        row = self.replay_status({"passed": 1})
        self.assertNotIn("replay", row)


class DependencyClashTest(Gate2NextCase):
    def test_an_upstream_role_waits_while_a_dependent_reads_its_output(self) -> None:
        self.scaffold_passed()
        self.write_unit(CART)
        self.review_unit(CART, "pass")
        self.clock(T3)
        self.record(CART, "passed", T3)
        receipt = self.spawn("writer", "--unit", RECEIPT)
        for role in ("writer", "reviewer"):
            r = self.cli("spawn", role, "--unit", CART, "--task", self.c)
            self.assertEqual(r.returncode, 14, r.stderr)
            self.assertIn(receipt["id"], r.stderr)
        self.spawn("writer", "--unit", STOCK)
        self.settle_ok(receipt, [self.out(RECEIPT), self.report(RECEIPT, "writer")])
        cart = self.spawn("reviewer", "--unit", CART)
        r = self.cli("spawn", "reviewer", "--unit", RECEIPT, "--task", self.c)
        self.assertEqual(r.returncode, 14, r.stderr)
        self.assertIn(cart["id"], r.stderr)


class CleanInputTest(Gate2NextCase):
    def test_a_changed_context_refuses_each_clean_role(self) -> None:
        self.scaffold_passed()
        context = self.k / "context.json"
        context.write_bytes(context.read_bytes().replace(b"python", b"rust", 1))
        before = self.spawn_calls()
        for flags in (("writer", "--unit", CART), ("writer", "--unit", SCAFFOLD), ("writer",)):
            r = self.cli("spawn", *flags, "--task", self.c)
            self.assertEqual(r.returncode, 2, (flags, r.stderr))
            self.assertRegex(r.stderr, r"K/con(text|tract)\.json")
        self.assertEqual(self.spawn_calls(), before)
        context.unlink()
        r = self.cli("spawn", "writer", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)

    def test_a_sanitizer_needs_a_passed_scan_of_the_current_draft(self) -> None:
        analyst = self.spawn("analyst", "--unit", CART)
        self.settle_ok(analyst, [self.write_draft(CART, "pending")])
        scan = self.action("scan", CART, "scan", "--task", str(self.c), str(self.draft_path(CART)))
        self.assertEqual(self.next_actions()[0], scan)
        r = self.cli("spawn", "sanitizer", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("scan", r.stderr)
        self.scan(CART)
        sanitizer = self.spawn("sanitizer", "--unit", CART)
        changed = self.draft_path(CART).read_text(encoding="utf-8").replace("Order totals", "Order sums")
        self.draft_path(CART).write_text(changed, encoding="utf-8")
        self.assertEqual(self.settle(sanitizer, [self.draft_path(CART)], status="error").returncode, 0)
        self.assertEqual(self.next_actions()[0], scan)
        r = self.cli("spawn", "sanitizer", "--unit", CART, "--task", self.c)
        self.assertEqual(r.returncode, 2, r.stderr)
