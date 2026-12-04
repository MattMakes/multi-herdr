import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "check_index.py")

GUIDE = "# CSS guides\n\n## css/{name}\n\nUse when: you need {name}.\n\nSee also: {see}\n"
INDEX = "# Index\n\n| id | Use when | File |\n| --- | --- | --- |\n{rows}"
ROW = "| `css/{name}` | you need {name}. | `css.md` |\n"


class CheckIndexTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = os.path.join(self.temp.name, "web-platform-guides")
        os.makedirs(os.path.join(self.root, "references"))
        self.write("SKILL.md", "# Skill\n")
        self.write("references/css.md", GUIDE.format(name="grid", see="css/grid"))
        self.write("references/index.md", INDEX.format(rows=ROW.format(name="grid")))

    def write(self, name, text):
        with open(os.path.join(self.root, name), "w", encoding="utf-8") as handle:
            handle.write(text)

    def run_script(self, *deny):
        return subprocess.run(
            [sys.executable, "-I", SCRIPT, "--root", self.root, *deny],
            capture_output=True,
            text=True,
        )

    def assert_fails(self, message, *deny):
        result = self.run_script(*deny)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(message, result.stdout)

    def test_agreement_passes(self):
        result = self.run_script("forbidden")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("css.md: 1", result.stdout)
        self.assertIn("total: 1", result.stdout)

    def test_id_in_files_only(self):
        self.write("references/index.md", INDEX.format(rows=""))
        self.assert_fails("css/grid: only in the category files")

    def test_id_in_index_only(self):
        rows = ROW.format(name="grid") + ROW.format(name="flex")
        self.write("references/index.md", INDEX.format(rows=rows))
        self.assert_fails("css/flex: only in index.md")

    def test_row_names_other_file(self):
        row = ROW.format(name="grid").replace("css.md", "html.md")
        self.write("references/index.md", INDEX.format(rows=row))
        self.assert_fails("css/grid: the row in index.md differs from the guide")

    def test_row_has_other_use_when(self):
        row = ROW.format(name="grid").replace("need", "want")
        self.write("references/index.md", INDEX.format(rows=row))
        self.assert_fails("css/grid: the row in index.md differs from the guide")

    def test_id_twice_in_files(self):
        self.write("references/html.md", GUIDE.format(name="grid", see="css/grid"))
        self.assert_fails("css/grid: 2 times in the category files")

    def test_id_twice_in_index(self):
        self.write("references/index.md", INDEX.format(rows=ROW.format(name="grid") * 2))
        self.assert_fails("css/grid: 2 times in index.md")

    def test_see_also_id_missing(self):
        self.write("references/css.md", GUIDE.format(name="grid", see="`css/grid`, `css/none`."))
        self.assert_fails("css.md: See also id does not exist: css/none")

    def test_heading_in_code_block_is_no_guide(self):
        text = GUIDE.format(name="grid", see="css/grid") + "\n```md\n## css/none\n```\n"
        self.write("references/css.md", text)
        self.assertEqual(self.run_script().returncode, 0)

    def test_npx_always_denied(self):
        self.write("SKILL.md", "Run npx here.\n")
        self.assert_fails("SKILL.md: holds denied text: npx")

    def test_denied_argument(self):
        text = GUIDE.format(name="grid", see="css/grid") + "\nFrom Some Vendor.\n"
        self.write("references/css.md", text)
        self.assert_fails("references/css.md: holds denied text: some vendor", "some vendor")

    def write_guide_beside_skill(self, text):
        os.mkdir(os.path.join(self.temp.name, "document"))
        self.write("../document/SKILL.md", "# Document\n")
        self.write("references/css.md", GUIDE.format(name="grid", see="css/grid") + text)

    def test_skill_name_in_backticks(self):
        self.write_guide_beside_skill("\nListen on `document` here.\n")
        self.assert_fails("references/css.md: names a skill in backticks: document")

    def test_skill_name_in_longer_code_passes(self):
        self.write_guide_beside_skill("\nListen on `window.document` here.\n")
        self.assertEqual(self.run_script().returncode, 0)


if __name__ == "__main__":
    unittest.main()
