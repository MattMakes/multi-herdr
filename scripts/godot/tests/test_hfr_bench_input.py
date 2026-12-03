"""Tests for bad input to hfr_bench.py. Run: python3 -m unittest discover -s scripts/godot/tests"""

import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[3] / "skills" / "godot-hfr-hunt" / "scripts" / "hfr_bench.py"


def bench_module():
    spec = importlib.util.spec_from_file_location("hfr_bench", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    previous, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = previous
    return module


class HfrBenchBadInputTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name).resolve()

    def tearDown(self):
        self.tmp.cleanup()

    def load_take(self, **fields):
        path = self.root / "take.json"
        path.write_text(json.dumps({"schema_version": 1, "frames": [{"frame_ms": 3.0}], **fields}))
        return bench_module().load(path)

    def test_a_take_whose_validity_is_not_an_object_is_rejected(self):
        self.assertEqual(self.load_take(validity=[]), (None, "bad take file"))

    def test_a_take_whose_provenance_is_not_an_object_is_rejected(self):
        self.assertEqual(self.load_take(provenance="metal"), (None, "bad take file"))

    def test_an_export_that_does_not_quit_is_stopped(self):
        export = self.root / "hang"
        export.write_text("#!/bin/sh\nexec sleep 30\n")
        export.chmod(0o755)
        bench = bench_module()
        bench.TAKE_TIMEOUT_S = 0.5
        doc, err = bench.run_take(str(export), "city", self.root / "take.json")
        self.assertIsNone(doc)
        self.assertEqual(err, "export did not quit in 0.5 s")

    def test_compare_help_describes_each_option(self):
        r = subprocess.run([sys.executable, str(SCRIPT), "compare", "--help"],
                           capture_output=True, text=True, timeout=60, check=False)
        for words in ("baseline export", "candidate export", "scenario name", "folder for", "pairs", "budget"):
            self.assertIn(words, " ".join(r.stdout.split()))


if __name__ == "__main__":
    unittest.main()
