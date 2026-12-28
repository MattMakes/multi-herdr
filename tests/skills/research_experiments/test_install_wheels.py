import hashlib
import io
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile

from script_page import unpack_script

TOOL = unpack_script("isolated-experiment-runs", "install-wheels")
FILES = {
    "plant/__init__.py": "def main():\n    print('grown')\n",
    "plant-1.0.dist-info/METADATA": "Name: plant\nVersion: 1.0\n",
    "plant-1.0.dist-info/entry_points.txt": "[console_scripts]\ngrow = plant:main\n",
    "plant-1.0.data/purelib/extra.py": "x = 1\n",
    "plant-1.0.data/scripts/water": "#!python\nprint('wet')\n",
}
BACKEND = """
import zipfile
def build_wheel(folder, config_settings=None, metadata_directory=None):
    with zipfile.ZipFile(folder + "/seed-1.0-py3-none-any.whl", "w") as archive:
        archive.write("seed.py")
    return "seed-1.0-py3-none-any.whl"
"""
PROJECT = '[build-system]\nrequires = []\nbuild-backend = "maker"\nbackend-path = ["."]\n'


def digest(path):
    with open(path, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


class InstallWheels(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = holder.name
        self.downloads = self.path("downloads")
        self.deps = self.path("deps")
        os.mkdir(self.downloads)
        os.mkdir(self.deps)

    def path(self, *parts):
        return os.path.join(self.root, *parts)

    def wheel(self, files):
        path = os.path.join(self.downloads, "plant-1.0-py3-none-any.whl")
        with zipfile.ZipFile(path, "w") as archive:
            for name, text in files.items():
                archive.writestr(name, text)
        return digest(path)

    def tool(self, *args):
        return subprocess.run(
            [sys.executable, TOOL, *args], capture_output=True, text=True
        )

    def locked(self, text):
        lock = self.path("requirements.txt")
        with open(lock, "w", encoding="utf-8") as handle:
            handle.write(text)
        return self.tool("locked", lock, self.downloads, self.deps)

    def refuse(self, reason, result):
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn(reason, result.stderr)
        self.assertEqual(os.listdir(self.deps), [])

    def start(self, *args):
        env = {**os.environ, "PYTHONPATH": self.deps}
        result = subprocess.run(
            [sys.executable, *args], capture_output=True, text=True, env=env
        )
        return result.stdout.strip()

    def test_locked_wheel_can_be_imported_and_started(self):
        result = self.locked(f"Plant==1.0 \\\n    --hash=sha256:{self.wheel(FILES)}\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.start("-c", "import extra; print(extra.x)"), "1")
        self.assertEqual(self.start(os.path.join(self.deps, "bin", "grow")), "grown")
        water = os.path.join(self.deps, "bin", "water")
        self.assertEqual(self.start(water), "wet")
        self.assertTrue(os.access(water, os.X_OK))

    def test_wrong_sum_writes_nothing(self):
        self.wheel(FILES)
        self.refuse("checksum mismatch", self.locked(f"plant==1.0 --hash=sha256:{'0' * 64}\n"))

    def test_lock_and_downloads_must_agree(self):
        good = f"--hash=sha256:{self.wheel(FILES)}"
        self.refuse("no wheel for: soil", self.locked(f"plant==1.0 {good}\nsoil==2 {good}\n"))
        self.refuse("not a wheel from the lock", self.locked(f"soil==2 {good}\n"))
        self.refuse("incomplete lock line", self.locked("plant==1.0\n"))

    def test_package_for_another_platform_may_be_absent(self):
        good = f"--hash=sha256:{self.wheel(FILES)}"
        lock = f"plant==1.0 {good}\nsoil==2 ; sys_platform == 'win32' {good}\n"
        self.assertEqual(self.locked(lock).returncode, 0)

    def test_path_that_leaves_the_folder_is_refused(self):
        for name in ("../evil.py", "/evil.py", "plant-1.0.data/purelib/../../evil.py"):
            with self.subTest(name=name):
                value = self.wheel({"fine.py": "", name: "x"})
                self.refuse("unsafe path", self.locked(f"plant==1.0 --hash=sha256:{value}\n"))
                self.assertFalse(os.path.exists(self.path("evil.py")))

    def test_source_archive_is_checked_then_built(self):
        archive = self.path("seed-1.0.tar.gz")
        files = {"seed.py": "y = 2\n", "maker.py": BACKEND, "pyproject.toml": PROJECT}
        with tarfile.open(archive, "w:gz") as bundle:
            for name, text in files.items():
                item = tarfile.TarInfo("seed-1.0/" + name)
                item.size = len(text)
                item.mtime = 1_700_000_000
                bundle.addfile(item, io.BytesIO(text.encode()))
        self.refuse("checksum mismatch", self.tool("source", archive, "0" * 64, self.deps))
        result = self.tool("source", archive, digest(archive), self.deps)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.start("-c", "import seed; print(seed.y)"), "2")


if __name__ == "__main__":
    unittest.main()
