from pathlib import Path
import re
import unittest

from support import REPO

SKILL = REPO / "skills/humanize-code"
SOURCES = SKILL / "references/sources.md"
MARKS = {"read", "cited from memory", "not verified", "findings only", "unsourced"}
DELTA_COUNT = 61
NUMBER = re.compile(r"\b\d+(?:\.\d+)?%|\b0\.\d+\b")


def table_rows(text, heading):
    start = text.index(heading)
    rows = []
    for line in text[start:].splitlines()[1:]:
        if line.startswith("#"):
            break
        if line.startswith("| ") and not line.startswith("| id ") and not line.startswith("|---"):
            rows.append([cell.strip() for cell in line.strip("|").split(" | ")])
    return rows


def cited_numbers():
    texts = [SKILL / "SKILL.md", *sorted((SKILL / "references").glob("*.md"))]
    return {(path.name, number) for path in texts if path != SOURCES for number in NUMBER.findall(path.read_text())}


class SourcesTest(unittest.TestCase):
    def setUp(self):
        self.text = SOURCES.read_text()
        self.deltas = table_rows(self.text, "## Research deltas")
        self.numbers = table_rows(self.text, "## Numbers in the references")

    def test_each_research_delta_has_1_row(self):
        self.assertEqual([row[0] for row in self.deltas], [f"D{n}" for n in range(1, DELTA_COUNT + 1)])

    def test_each_row_has_a_source_and_a_known_mark(self):
        for row in self.deltas + self.numbers:
            self.assertTrue(row[-2], row)
            self.assertIn(row[-1], MARKS, row)

    def test_each_percentage_and_ratio_in_the_references_has_a_number_row(self):
        listed = {number for row in self.numbers for number in NUMBER.findall(row[1])}
        missing = sorted((name, number) for name, number in cited_numbers() if number not in listed)
        self.assertEqual(missing, [])

    def test_the_hist_count_is_the_14_divergent_change_instances_of_the_report(self):
        measurements = (SKILL / "references/measurements.md").read_text()
        config = (SKILL / "scripts/config.py").read_text()
        for text in (measurements, config):
            self.assertNotIn("18 instances", text)
            self.assertIn("on 14 Divergent Change instances", text)


if __name__ == "__main__":
    unittest.main()
