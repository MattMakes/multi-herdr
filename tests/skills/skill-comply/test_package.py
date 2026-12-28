import re
import unittest

from support import SKILL
from comply_lib.target import content_digest, front_matter_fields

GRAPH = (SKILL / "graph/logic.yaml").read_text(encoding="utf-8")


class PackageTest(unittest.TestCase):
    def test_the_description_is_in_the_limit_and_names_the_3_uses(self):
        description = front_matter_fields((SKILL / "SKILL.md").read_text(encoding="utf-8"))["description"]
        self.assertLessEqual(len(description), 300)
        for use in ("asks if agents follow", "after you add or change one", "repeated quality check"):
            self.assertIn(use, description)

    def test_the_graph_describes_the_current_content(self):
        self.assertIn(f'source_digest: "{content_digest(SKILL)}"\n', GRAPH)

    def test_each_source_of_the_graph_is_a_section_that_exists(self):
        sources = re.findall(r"source: \{file: ([\w./-]+), section: ([^}]+)\}", GRAPH)
        self.assertGreater(len(sources), 10)
        for file, section in sources:
            with self.subTest(section):
                self.assertRegex((SKILL / file).read_text(encoding="utf-8"), rf"(?m)^#+ {re.escape(section)}$")


if __name__ == "__main__":
    unittest.main()
