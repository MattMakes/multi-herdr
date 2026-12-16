import ast
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPTS = HERE.parent
sys.path.insert(0, str(SCRIPTS))

import pw_design
import pw_players
import pw_proof
import pw_rebalance
import pw_timing


def top_level_value(module, name):
    tree = ast.parse((SCRIPTS / f"{module}.py").read_text())
    for node in tree.body:
        if isinstance(node, ast.Assign):
            names = [t.id for t in node.targets if isinstance(t, ast.Name)]
            if name in names:
                return node.value
    return None


class SharedConstantsTest(unittest.TestCase):
    def assert_reads_owner(self, module, name, owner):
        value = top_level_value(module, name)
        self.assertIsInstance(value, ast.Attribute, f"{module}.{name} must read {owner}")
        self.assertEqual(value.value.id + "." + value.attr, owner)

    def test_copies_read_the_owner(self):
        self.assert_reads_owner("pw_proof", "PURCHASE_RATE_MAX", "pw_players.PURCHASE_RATE_MAX")
        self.assert_reads_owner("pw_rebalance", "DIFF_LIMIT", "pw_proof.DIFF_LIMIT")
        self.assert_reads_owner("pw_design", "GEN_VALUE", "rb.GEN_VALUE")
        self.assert_reads_owner("pw_design", "UNLOCK_SHARE", "pw_timing.STAGE_SHARE")

    def test_values_match_the_owner(self):
        self.assertEqual(pw_proof.PURCHASE_RATE_MAX, pw_players.PURCHASE_RATE_MAX)
        self.assertEqual(pw_rebalance.DIFF_LIMIT, pw_proof.DIFF_LIMIT)
        self.assertEqual(pw_design.GEN_VALUE, pw_rebalance.GEN_VALUE)
        self.assertEqual(pw_design.UNLOCK_SHARE, pw_timing.STAGE_SHARE)

    def test_rebalance_keeps_no_factor_tolerance(self):
        self.assertFalse(hasattr(pw_rebalance, "FACTOR_TOL"))


class DisabledRepairTest(unittest.TestCase):
    def test_timing_has_no_repair(self):
        self.assertFalse(hasattr(pw_timing, "REPAIR_ROUNDS"))
        self.assertFalse(hasattr(pw_timing, "repair_round"))

    def test_rebalance_has_no_repair_helpers(self):
        for name in ("content_slots", "freeze_some", "freeze_one", "repair_moves", "worst_gap", "move_into", "try_move"):
            self.assertFalse(hasattr(pw_rebalance, name), name)


class IdleOverflowTest(unittest.TestCase):
    def terms(self, **kw):
        x = dict(T_X=10.0, f_open=0.5, f_closed=0.5, alpha=2.0, V=1.0)
        x.update(kw)
        pw_proof.idle_terms(x)
        return x

    def test_finite_kappa_is_set(self):
        x = self.terms()
        self.assertAlmostEqual(x["kappa"], 0.1)
        self.assertEqual(pw_proof.missing(x, ("kappa",)), [])

    def test_overflow_names_its_cause(self):
        x = self.terms(T_X=1.0, alpha=3.0, V=1e200)
        self.assertIsNone(x["kappa"])
        self.assertEqual(pw_proof.missing(x, ("kappa",)), ["kappa_overflow"])
        self.assertIn("overflows", pw_proof.INPUT_TEXT["kappa_overflow"])


if __name__ == "__main__":
    unittest.main()
