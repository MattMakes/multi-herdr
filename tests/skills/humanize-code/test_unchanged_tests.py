from pathlib import Path
import tempfile
import unittest

from history_repo import git
from support import run_tool

LIB = """pub fn add(a: u32, b: u32) -> u32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds() {
        assert_eq!(add(1, 2), 3);
    }
}
"""

NEW_TEST = """    #[test]
    fn adds_zero() {
        assert_eq!(add(1, 0), 1);
    }
"""

BASE_FILES = {
    "src/lib.rs": LIB,
    "src/parse_test.rs": "fn parses() {}\n",
    "src/cli/tests.rs": "fn runs() {}\n",
    "tests/api.rs": "fn api() {}\n",
}


class VerifyTestsUnchangedTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        git(self.root, "init", "-q", "-b", "main")
        for path, text in BASE_FILES.items():
            self.write(path, text)
        git(self.root, "add", "-A")
        git(self.root, "commit", "-q", "-m", "base", step=1)

    def tearDown(self):
        self.temp.cleanup()

    def write(self, path, text):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)

    def verify(self):
        return run_tool("verify_tests_unchanged", "--repo", ".", "--base", "HEAD", cwd=self.root)

    def assert_refused(self, *paths):
        done = self.verify()
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertEqual(done.stdout.splitlines(), [f"changed test: {path}" for path in paths])

    def test_an_untouched_tree_passes(self):
        done = self.verify()
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_an_edited_file_under_tests_is_refused(self):
        self.write("tests/api.rs", "fn api() { assert!(true); }\n")
        self.assert_refused("tests/api.rs")

    def test_a_deleted_test_file_is_refused(self):
        (self.root / "src/parse_test.rs").unlink()
        self.assert_refused("src/parse_test.rs")

    def test_an_edited_tests_rs_file_is_refused(self):
        self.write("src/cli/tests.rs", "fn runs() { }\n")
        self.assert_refused("src/cli/tests.rs")

    def test_an_added_test_file_passes(self):
        self.write("tests/more.rs", "fn more() {}\n")
        git(self.root, "add", "tests/more.rs")
        done = self.verify()
        self.assertEqual(done.returncode, 0, done.stdout)

    def test_a_changed_line_inside_cfg_test_is_refused(self):
        self.write("src/lib.rs", LIB.replace("assert_eq!(add(1, 2), 3);", "assert!(true);"))
        self.assert_refused("src/lib.rs")

    def with_tests(self, *added, first=False):
        existing = LIB[LIB.index("    #[test]"):LIB.rindex("}\n")]
        parts = [*added, existing] if first else [existing, *added]
        return LIB[:LIB.index("    #[test]")] + "\n".join(parts) + "}\n"

    def assert_accepted(self):
        done = self.verify()
        self.assertEqual((done.returncode, done.stdout), (0, ""), done.stderr)

    def test_a_new_test_after_an_existing_test_passes(self):
        self.write("src/lib.rs", self.with_tests(NEW_TEST))
        self.assert_accepted()

    def test_2_new_tests_before_an_existing_test_pass(self):
        self.write("src/lib.rs", self.with_tests(NEW_TEST, NEW_TEST.replace("adds_zero", "adds_none"), first=True))
        self.assert_accepted()

    def test_a_new_test_in_an_existing_test_file_passes(self):
        self.write("tests/api.rs", "fn api() {}\n\n#[test]\nfn more() {\n    api();\n}\n")
        self.assert_accepted()

    def test_a_new_test_beside_a_changed_test_is_refused(self):
        self.write("src/lib.rs", self.with_tests(NEW_TEST).replace("add(1, 2), 3", "add(1, 2), 4"))
        self.assert_refused("src/lib.rs")

    def test_a_new_test_in_place_of_an_old_test_is_refused(self):
        self.write("src/lib.rs", LIB.replace("fn adds()", "fn adds_again()"))
        self.assert_refused("src/lib.rs")

    def test_an_ignore_mark_on_an_existing_test_is_refused(self):
        self.write("src/lib.rs", self.with_tests(NEW_TEST).replace("#[test]\n    fn adds()", "#[test]\n    #[ignore]\n    fn adds()"))
        self.assert_refused("src/lib.rs")

    def test_a_new_helper_in_a_test_module_is_refused(self):
        self.write("src/lib.rs", self.with_tests(NEW_TEST.replace("    #[test]\n", "")))
        self.assert_refused("src/lib.rs")

    def test_a_blank_line_inside_an_existing_test_is_refused(self):
        self.write("src/lib.rs", LIB.replace("    fn adds() {\n", "    fn adds() {\n\n"))
        self.assert_refused("src/lib.rs")

    def test_a_changed_line_outside_cfg_test_passes(self):
        self.write("src/lib.rs", LIB.replace("    a + b\n", "    b + a\n"))
        done = self.verify()
        self.assertEqual(done.returncode, 0, done.stdout)

    def test_an_unknown_base_is_a_usage_error(self):
        done = run_tool("verify_tests_unchanged", "--repo", ".", "--base", "no-such-ref", cwd=self.root)
        self.assertEqual(done.returncode, 2)
        self.assertEqual(len(done.stderr.splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
