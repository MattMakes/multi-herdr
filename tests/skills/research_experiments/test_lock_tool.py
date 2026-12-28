import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile

from script_page import unpack_script

TOOL = unpack_script("isolated-experiment-runs", "lock-tool")
SUM = "a" * 64


class LockTool(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = holder.name

    def save(self, name, text):
        path = os.path.join(self.root, name)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        return path

    def tool(self, *args):
        return subprocess.run(
            [sys.executable, TOOL, *args], capture_output=True, text=True
        )

    def check(self, text, name="requirements.txt"):
        return self.tool("check", self.save(name, text))

    def test_complete_lock_passes(self):
        text = (
            "# made by hand\n"
            f"numpy==1.26.4 \\\n    --hash=sha256:{SUM} \\\n    --hash=sha256:{SUM}\n"
            f"tomli==2.0.1 ; python_version < '3.11' --hash=sha256:{SUM}\n"
        )
        result = self.check(text)
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("complete, sha256", result.stdout)

    def test_names_only_fail_one_by_one(self):
        result = self.check("numpy\npandas\nscipy\n")
        self.assertEqual(result.returncode, 1)
        for name in ("numpy", "pandas", "scipy"):
            self.assertIn(f"no exact version with SHA-256: {name}", result.stdout)

    def test_weak_entries_fail(self):
        for text in (
            "",
            "numpy==1.26.4\n",
            f"numpy>=1.26 --hash=sha256:{SUM}\n",
            f"numpy==1.* --hash=sha256:{SUM}\n",
            f"numpy @ https://example.org/n.whl --hash=sha256:{SUM}\n",
            f"-r other.txt\nnumpy==1.0 --hash=sha256:{SUM}\n",
            f"a-b==1 --hash=sha256:{SUM}\nA_b==2 --hash=sha256:{SUM}\n",
        ):
            with self.subTest(text=text):
                self.assertEqual(self.check(text).returncode, 1)

    def test_npm_lock_needs_integrity(self):
        entry = {
            "version": "1.0.0",
            "resolved": "https://registry.npmjs.org/a/-/a-1.0.0.tgz",
            "integrity": "sha512-abc",
        }
        lock = {"packages": {"": {}, "node_modules/a": entry}}
        good = self.check(json.dumps(lock), "package-lock.json")
        self.assertEqual(good.returncode, 0, good.stdout)
        del entry["integrity"]
        bad = self.check(json.dumps(lock), "package-lock.json")
        self.assertIn("node_modules/a", bad.stdout)
        self.assertEqual(bad.returncode, 1)

    def wheels(self):
        folder = os.path.join(self.root, "resolve")
        os.mkdir(folder)
        for name in ("zeta", "alpha"):
            path = os.path.join(folder, f"{name}-1.2-py3-none-any.whl")
            with zipfile.ZipFile(path, "w") as archive:
                metadata = f"Name: {name}\nVersion: 1.2\n"
                archive.writestr(f"{name}-1.2.dist-info/METADATA", metadata)
        return folder, self.save("requested.txt", "Zeta>=1\n")

    def test_wheels_become_a_lock_that_passes(self):
        lock = os.path.join(self.root, "new.txt")
        result = self.tool("from-wheels", *self.wheels(), lock)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("direct: zeta==1.2", result.stdout.splitlines())
        self.assertIn("indirect: alpha==1.2", result.stdout.splitlines())
        self.assertEqual(self.tool("check", lock).returncode, 0)

    def test_other_file_type_writes_no_lock(self):
        folder, requested = self.wheels()
        self.save("resolve/beta-1.2.tar.gz", "x")
        lock = os.path.join(self.root, "new.txt")
        result = self.tool("from-wheels", folder, requested, lock)
        self.assertEqual(result.returncode, 1)
        self.assertIn("not a usable wheel: beta-1.2.tar.gz", result.stdout)
        self.assertFalse(os.path.exists(lock))


if __name__ == "__main__":
    unittest.main()
