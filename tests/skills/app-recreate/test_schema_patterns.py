from __future__ import annotations

import json
import re
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import APP_SKILL, RecreateTestCase  # noqa: E402

SCHEMAS = APP_SKILL / "schemas"
GUARD = "$(?!\\n)"
UNIT = "u-0123456789ab"


def patterns(node, where: str = ""):
    if isinstance(node, dict):
        for key, value in node.items():
            if key == "pattern" and isinstance(value, str):
                yield where, value
            else:
                yield from patterns(value, f"{where}/{key}")
    elif isinstance(node, list):
        for n, value in enumerate(node):
            yield from patterns(value, f"{where}/{n}")


def open_ended(pattern: str) -> bool:
    return pattern.endswith("$") and not pattern.endswith(GUARD)


def report(unit: str) -> dict:
    return {"role": "writer", "unit": unit, "spec_id": "spec-cart", "status": "complete",
            "changed_files": [f"units/{UNIT}/out/cart.py"],
            "verification": [{"argv": ["python3", "-m", "unittest"], "exit_code": 0}]}


class SchemaPatternTest(RecreateTestCase):
    def test_no_schema_pattern_accepts_a_final_newline(self) -> None:
        found = []
        for path in sorted(SCHEMAS.glob("*.schema.json")):
            doc = json.loads(path.read_text(encoding="utf-8"))
            found += [f"{path.name}{where}: {p}" for where, p in patterns(doc) if open_ended(p)]
        self.assertEqual(found, [])

    def test_each_guarded_pattern_refuses_a_final_newline_and_keeps_its_match(self) -> None:
        self.assertIsNone(re.search("^u-[0-9a-f]{12}" + GUARD, UNIT + "\n"))
        self.assertIsNotNone(re.search("^u-[0-9a-f]{12}" + GUARD, UNIT))
        self.assertIsNone(re.search("^[^\\n\\r]*" + GUARD, "line\n"))

    def test_the_unit_report_refuses_a_clean_id_with_a_final_newline(self) -> None:
        self.assertEqual(self.schema_errors(report(UNIT), "unit-report"), [])
        self.assertNotEqual(self.schema_errors(report(UNIT + "\n"), "unit-report"), [])

    def test_the_unit_report_refuses_a_changed_file_with_a_final_newline(self) -> None:
        doc = dict(report(UNIT), changed_files=[f"units/{UNIT}/out/cart.py\n"])
        self.assertNotEqual(self.schema_errors(doc, "unit-report"), [])


if __name__ == "__main__":
    unittest.main()
