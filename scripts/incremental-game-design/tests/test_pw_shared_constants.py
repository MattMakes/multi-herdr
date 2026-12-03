import ast
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPTS = Path(__file__).resolve().parents[3] / "skills" / "incremental-game-design" / "scripts"
sys.path.insert(0, str(SCRIPTS))

import pw_design  # noqa: E402
import pw_proof  # noqa: E402
import pw_rebalance  # noqa: E402
import pw_timing  # noqa: E402

SHARED = (
    (("pw_players", "PURCHASE_RATE_MAX"), ("pw_proof", "PURCHASE_RATE_MAX")),
    (("pw_rebalance", "GEN_VALUE"), ("pw_design", "GEN_VALUE")),
    (("pw_proof", "DIFF_LIMIT"), ("pw_rebalance", "DIFF_LIMIT")),
    (("pw_timing", "STAGE_SHARE"), ("pw_design", "UNLOCK_SHARE")),
)


def literal_names(module):
    tree = ast.parse((SCRIPTS / f"{module}.py").read_text())
    out = set()
    for node in tree.body:
        if isinstance(node, ast.Assign) and isinstance(node.value, (ast.Constant, ast.Tuple)):
            out |= {n.id for t in node.targets for n in ast.walk(t) if isinstance(n, ast.Name)}
    return out


class SharedConstantsTest(unittest.TestCase):
    def test_each_owner_holds_the_literal(self):
        for (module, name), _ in SHARED:
            self.assertIn(name, literal_names(module), f"{module}.{name}")

    def test_no_module_copies_a_literal(self):
        for owner, (module, name) in SHARED:
            self.assertNotIn(name, literal_names(module), f"{module}.{name} copies {owner[0]}.{owner[1]}")

    def test_rebalance_keeps_no_factor_tolerance(self):
        self.assertFalse(hasattr(pw_rebalance, "FACTOR_TOL"))

    def test_copies_read_the_owner(self):
        self.assertIs(pw_proof.PURCHASE_RATE_MAX, pw_proof.pw_players.PURCHASE_RATE_MAX)
        self.assertIs(pw_design.GEN_VALUE, pw_rebalance.GEN_VALUE)
        self.assertIs(pw_design.UNLOCK_SHARE, pw_timing.STAGE_SHARE)


if __name__ == "__main__":
    unittest.main()
