import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from script_page import unpack_script

TOOL = unpack_script("isolated-experiment-runs", "remove-containers")
SKILL_CONTAINER = "a" * 64
USER_CONTAINER = "b" * 64
FAKE_DOCKER = """#!/bin/sh
echo "$@" >> "$FAKE_DIR/calls"
last=
for argument in "$@"; do last=$argument; done
case "$1" in
  ps)
    if [ -e "$FAKE_DIR/engine-down" ]; then echo "no engine" >&2; exit 1; fi
    cat "$FAKE_DIR"/containers/* 2>/dev/null
    exit 0 ;;
  stop) exit 0 ;;
  rm)
    if [ -e "$FAKE_DIR/rm-fails" ]; then echo "rm failed" >&2; exit 1; fi
    rm "$FAKE_DIR/containers/$last" ;;
  *) exit 64 ;;
esac
"""


class RemoveContainers(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name)
        self.records = self.root / "records"
        self.containers = self.root / "containers"
        self.records.mkdir()
        self.containers.mkdir()
        fake = self.root / "docker"
        fake.write_text(FAKE_DOCKER, encoding="utf-8")
        fake.chmod(0o755)
        self.start(SKILL_CONTAINER, "research-plants-s1")
        self.start(USER_CONTAINER, "my-notebook")
        (self.records / "plants-s1.cid").write_text(SKILL_CONTAINER, encoding="utf-8")

    def start(self, container, name):
        (self.containers / container).write_text(f"{container} {name}\n", encoding="utf-8")

    def tool(self):
        path = str(self.root) + os.pathsep + os.environ["PATH"]
        return subprocess.run(
            [sys.executable, TOOL, str(self.records), "--experiment", "plants"],
            capture_output=True,
            text=True,
            env={**os.environ, "PATH": path, "FAKE_DIR": str(self.root)},
        )

    def left(self):
        return sorted(path.name for path in self.containers.iterdir())

    def calls(self, action):
        lines = (self.root / "calls").read_text(encoding="utf-8").splitlines()
        return [line for line in lines if line.startswith(action + " ")]

    def test_user_container_with_the_same_image_label_stays(self):
        result = self.tool()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.left(), [USER_CONTAINER])
        self.assertEqual(self.calls("stop"), [f"stop {SKILL_CONTAINER}"])
        self.assertEqual(self.calls("rm"), [f"rm --volumes {SKILL_CONTAINER}"])
        self.assertIn("removed: research-plants-s1", result.stdout)
        self.assertIn("left alone, not started by this skill: my-notebook", result.stdout)

    def test_second_cleanup_removes_nothing(self):
        self.tool()
        result = self.tool()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.left(), [USER_CONTAINER])
        self.assertEqual(len(self.calls("rm")), 1)

    def test_no_id_file_means_no_removal(self):
        (self.records / "plants-s1.cid").unlink()
        self.assertEqual(self.tool().returncode, 0)
        self.assertEqual(self.left(), [SKILL_CONTAINER, USER_CONTAINER])

    def test_id_file_without_a_full_id_is_refused(self):
        for text in ("", "a", "my-notebook", "--all"):
            with self.subTest(text=text):
                (self.records / "plants-s1.cid").write_text(text, encoding="utf-8")
                result = self.tool()
                self.assertEqual(result.returncode, 2)
                self.assertIn("plants-s1.cid", result.stderr)
                self.assertEqual(self.left(), [SKILL_CONTAINER, USER_CONTAINER])

    def test_failed_removal_is_reported(self):
        (self.root / "rm-fails").touch()
        result = self.tool()
        self.assertEqual(result.returncode, 1)
        self.assertIn("still there: research-plants-s1", result.stderr)

    def test_silent_engine_is_an_error(self):
        (self.root / "engine-down").touch()
        result = self.tool()
        self.assertEqual(result.returncode, 2)
        self.assertIn("no engine", result.stderr)


if __name__ == "__main__":
    unittest.main()
