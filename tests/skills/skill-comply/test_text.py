import os
import subprocess
import sys
import unittest
from unittest import mock

from support import SKILL, TempCase
from comply_lib import text as text_module
from comply_lib.text import ComplyError, Names, head_tail, own_names, parse_json, read_text, redact, strip_fence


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


class PrivateNameTest(unittest.TestCase):
    NAMES = Names(("alice",), ("Alice Example",), ("alices-mac.local", "alices-mac"))

    def clean(self, value):
        return redact(value, "/home/alice", self.NAMES)

    def test_replaces_the_login_name_in_the_owner_column_of_a_list(self):
        self.assertEqual(self.clean("-rw-r--r--@ 1 alice wheel 14 a.md"), "-rw-r--r--@ 1 [user] wheel 14 a.md")

    def test_replaces_each_name_in_each_place_of_a_nested_value(self):
        value = {"alice": ["by alice  example", {"at": "alice@Alices-Mac ~ %"}], "dir": "-home-alice-repo", "log": "run_alice.log"}
        self.assertEqual(self.clean(value), {"[user]": ["by [name]", {"at": "[user]@[host] ~ %"}], "dir": "-home-[user]-repo", "log": "run_[user].log"})

    def test_replaces_an_email_address_and_keeps_an_address_of_nobody(self):
        self.assertEqual(self.clean("Alice Example <alice.x+y@mail.example.co>"), "[name] <[email]>")
        for kept in ("sandbox@example.invalid", "a@example.com", "git@github.com:o/r.git", "react@18.2.0", "actions/checkout@v4", "@media print"):
            with self.subTest(kept):
                self.assertEqual(self.clean(kept), kept)

    def test_a_longer_word_that_holds_the_login_name_stays(self):
        for kept in ("malice", "alices", "Alice in the task text"):
            with self.subTest(kept):
                self.assertEqual(self.clean(kept), kept)

    def test_a_root_home_still_hides_the_names(self):
        self.assertEqual(redact("/etc/hosts of alice", "/", self.NAMES), "/etc/hosts of [user]")

    def test_the_names_come_from_the_account_and_the_computer(self):
        account = mock.Mock(pw_name="bob", pw_gecos="Bob Example,Room 1,,")
        with mock.patch.object(text_module.pwd, "getpwuid", return_value=account), mock.patch.object(text_module.socket, "gethostname", return_value="bobs-mac.lan"), \
                mock.patch.dict(os.environ, {"LOGNAME": "bobby", "USER": "bobby"}):
            self.assertEqual(own_names(), Names(("bob", "bobby"), ("Bob Example",), ("bobs-mac.lan", "bobs-mac")))
            self.assertEqual(redact("bob, bobby, Bob Example, bobs-mac"), "[user], [user], [name], [host]")

    def test_a_name_that_says_nothing_about_a_person_stays(self):
        account = mock.Mock(pw_name="root", pw_gecos="System Administrator")
        with mock.patch.object(text_module.pwd, "getpwuid", return_value=account), mock.patch.object(text_module.socket, "gethostname", return_value="localhost"), \
                mock.patch.dict(os.environ, {"LOGNAME": "runner", "USER": "runner"}):
            self.assertEqual(own_names(), Names())
            self.assertEqual(redact("the root cause on localhost"), "the root cause on localhost")

    def test_an_account_with_no_entry_still_gives_the_other_names(self):
        with mock.patch.object(text_module.pwd, "getpwuid", side_effect=KeyError("uid not found")), mock.patch.dict(os.environ, {"LOGNAME": "bobby", "USER": "bobby"}):
            self.assertEqual(own_names().logins, ("bobby",))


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
