from __future__ import annotations

import json
import re
import sys
from re import _parser as parser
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


def shipped() -> list[tuple[str, str]]:
    found = []
    for path in sorted(SCHEMAS.glob("*.schema.json")):
        doc = json.loads(path.read_text(encoding="utf-8"))
        found += [(f"{path.name}{where}", p) for where, p in patterns(doc)]
    return found


def member(items) -> str:
    if items[0][0] == parser.NEGATE:
        return "a"
    op, av = items[0]
    return chr(av[0] if op == parser.RANGE else av)


def repeats(av) -> list[str]:
    return [s * n for s in witnesses(av[2]) for n in sorted({av[0], max(av[0], 1)})]


def options(op, av) -> list[str]:
    if op == parser.LITERAL:
        return [chr(av)]
    if op == parser.IN:
        return [member(av)]
    if op in (parser.MAX_REPEAT, parser.MIN_REPEAT):
        return repeats(av)
    if op == parser.SUBPATTERN:
        return witnesses(av[3])
    if op == parser.BRANCH:
        return [w for alternative in av[1] for w in witnesses(alternative)]
    return ["a"] if op in (parser.ANY, parser.NOT_LITERAL) else [""]


def witnesses(items) -> list[str]:
    found = [""]
    for op, av in items:
        found = [head + tail for head in found for tail in options(op, av)]
    return found


def broken(sample: str) -> list[str]:
    return [sample[:i] + c + sample[i:] for i in range(len(sample) + 1) for c in "\n\r"]


def report(unit: str) -> dict:
    return {"role": "writer", "unit": unit, "spec_id": "spec-cart", "status": "complete",
            "changed_files": [f"units/{UNIT}/out/cart.py"],
            "verification": [{"argv": ["python3", "-m", "unittest"], "exit_code": 0}]}


class SchemaPatternTest(RecreateTestCase):
    def test_no_schema_pattern_ends_with_a_plain_dollar(self) -> None:
        self.assertEqual([f"{where}: {p}" for where, p in shipped() if p.endswith("$")], [])

    def test_each_guarded_pattern_keeps_a_witness_and_refuses_it_with_a_final_newline(self) -> None:
        guarded = [(where, p) for where, p in shipped() if p.endswith(GUARD)]
        self.assertGreater(len(guarded), 60)
        for where, p in guarded:
            for sample in witnesses(parser.parse(p)):
                with self.subTest(where=where, pattern=p, sample=sample):
                    self.assertIsNotNone(re.search(p, sample))
                    self.assertIsNone(re.search(p, sample + "\n"))
                    self.assertIsNotNone(re.search(p[:-len(GUARD)] + "$", sample + "\n"))

    def test_no_schema_pattern_accepts_a_newline_or_a_carriage_return_at_any_place(self) -> None:
        for where, p in shipped():
            for sample in witnesses(parser.parse(p)):
                with self.subTest(where=where, pattern=p, sample=sample):
                    self.assertIsNotNone(re.search(p, sample))
                    self.assertEqual([b for b in broken(sample) if re.search(p, b)], [])

    def test_the_unit_report_refuses_a_clean_id_with_a_final_newline(self) -> None:
        self.assertEqual(self.schema_errors(report(UNIT), "unit-report"), [])
        self.assertNotEqual(self.schema_errors(report(UNIT + "\n"), "unit-report"), [])

    def test_the_unit_report_refuses_a_changed_file_with_a_final_newline(self) -> None:
        doc = dict(report(UNIT), changed_files=[f"units/{UNIT}/out/cart.py\n"])
        self.assertNotEqual(self.schema_errors(doc, "unit-report"), [])


if __name__ == "__main__":
    unittest.main()
