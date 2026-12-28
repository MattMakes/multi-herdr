import os
import subprocess
import sys
import unittest

from support import SKILL, TempCase
from comply_lib.text import ComplyError, head_tail, parse_json, read_text, redact, strip_fence


class RedactTest(unittest.TestCase):
    HOME = "/home/alice"

    def test_replaces_the_home_folder_in_nested_values_and_keys(self):
        value = {"/home/alice/a": ["see /home/alice/b", {"k": "file:///home/alice"}], "n": 3}
        self.assertEqual(redact(value, self.HOME), {"~/a": ["see ~/b", {"k": "file://~"}], "n": 3})

    def test_keeps_a_sibling_folder_and_a_longer_path(self):
        for text in ("/home/alice-old/x", "/backup/home/alice/x", "/home/alice.bak"):
            self.assertEqual(redact(text, self.HOME), text)

    def test_replaces_a_home_path_at_the_end_of_a_sentence(self):
        self.assertEqual(redact("It is in /home/alice.", self.HOME), "It is in ~.")

    def test_numbers_keys_that_become_equal(self):
        self.assertEqual(redact({"~/a": 1, "/home/alice/a": 2}, self.HOME), {"~/a": 1, "~/a#2": 2})

    def test_a_root_home_changes_nothing(self):
        self.assertEqual(redact("/etc/hosts", "/"), "/etc/hosts")

    def test_a_cut_after_redaction_leaves_no_half_home_path(self):
        text = "x" * 4977 + " /home/alice/secret/" + "y" * 200
        cut = head_tail(redact(text, self.HOME), 5000, 0)
        self.assertEqual(cut[4977:4988], " ~/secret/y")
        self.assertNotIn("/home", cut)


class HeadTailTest(unittest.TestCase):
    def test_keeps_the_end_of_a_long_output(self):
        cut = head_tail("a" * 5000 + "3 failed", 10, 8)
        self.assertTrue(cut.startswith("a" * 10))
        self.assertTrue(cut.endswith("3 failed"))
        self.assertLess(len(cut), 80)

    def test_returns_a_short_text_unchanged(self):
        self.assertEqual(head_tail("short", 3, 3), "short")


class ParseJsonTest(unittest.TestCase):
    def test_a_repeated_key_names_the_key_the_line_and_the_column(self):
        with self.assertRaises(ComplyError) as caught:
            parse_json('{"a": {"b": 1},\n "c": 2,\n  "a": 3}', "spec.yaml")
        self.assertRegex(str(caught.exception), r"spec\.yaml.*'a'.*line 3.*column 3")

    def test_the_same_key_in_2_objects_is_accepted(self):
        self.assertEqual(parse_json('[{"a": 1}, {"a": "x: {\\"a\\": 1"}]', "x")[1]["a"], 'x: {"a": 1')

    def test_a_key_of_the_outer_object_is_accepted_in_an_inner_object(self):
        self.assertEqual(parse_json('{"a": {"a": 1}}', "x"), {"a": {"a": 1}})

    def test_refuses_nan(self):
        with self.assertRaises(ComplyError):
            parse_json('{"a": NaN}', "x")

    def test_removes_a_code_fence(self):
        self.assertEqual(strip_fence('```json\n{"a": 1}\n```\n'), '{"a": 1}')

    def test_keeps_a_fence_inside_the_document(self):
        text = '{"a": "x",\n"b": "```"}'
        self.assertEqual(strip_fence(text), text)
        self.assertEqual(strip_fence(f"```\n{text}\n```"), text)


class Utf8Test(TempCase):
    def test_bytes_that_are_not_utf8_name_the_file(self):
        path = self.tmp / "bad.yaml"
        path.write_bytes(b"\xff\xfe")
        with self.assertRaisesRegex(ComplyError, "bad.yaml"):
            read_text(path)

    def test_an_ascii_locale_changes_nothing(self):
        path = self.write("text.md", "été 日本")
        code = (
            "import sys; sys.dont_write_bytecode = True; sys.path.insert(0, sys.argv[1]);"
            "from comply_lib.text import read_text, write_new;"
            "from pathlib import Path;"
            "write_new(Path(sys.argv[3]), read_text(Path(sys.argv[2])))"
        )
        env = {**os.environ, "LC_ALL": "C", "LANG": "C", "PYTHONUTF8": "0", "PYTHONCOERCECLOCALE": "0"}
        subprocess.run([sys.executable, "-c", code, str(SKILL / "scripts"), str(path), str(self.tmp / "copy.md")], env=env, check=True)
        self.assertEqual((self.tmp / "copy.md").read_bytes(), path.read_bytes())


if __name__ == "__main__":
    unittest.main()
