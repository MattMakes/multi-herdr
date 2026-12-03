import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "skills" / "incremental-game-design" / "scripts"))

import pw_proof  # noqa: E402


def short_run():
    return dict(T_X=1e-300, V=1e6, alpha=3.0, f_open=0.5, f_closed=0.2, p=1.5)


class IdleTermsTest(unittest.TestCase):
    def test_overflow_names_its_cause(self):
        x = short_run()
        pw_proof.idle_terms(x)
        self.assertIsNone(x["kappa"])
        reason = pw_proof.not_computed(pw_proof.missing(x, ("kappa", "T_X", "p")))["reason"]
        self.assertIn("overflow", reason)
        self.assertNotIn("it needs T_X and f", reason)

    def test_finite_kappa_is_set(self):
        x = dict(short_run(), T_X=600.0, V=120.0)
        pw_proof.idle_terms(x)
        self.assertAlmostEqual(x["kappa"], 0.5 * 3.0 * 0.2 ** 2)
        self.assertEqual(pw_proof.missing(x, ("kappa",)), [])


if __name__ == "__main__":
    unittest.main()
