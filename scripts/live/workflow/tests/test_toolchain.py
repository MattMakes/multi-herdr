import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from runfolder import Busy, Places, absent_program, engine

UNINSTALLED = "#!/bin/sh\necho 'Status: uninstalled'\n"
INSTALLED = "#!/bin/sh\necho 'Status: installed'\n"
UNREAL_GAME = ["unreal", "xcode", "metal-toolchain"]
APPLE_APP = ["xcode"]


class MetalToolchainTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        developer_dir = mock.patch.dict(os.environ, {"DEVELOPER_DIR": str(self.root / "xcode")})
        developer_dir.start()
        self.addCleanup(developer_dir.stop)

    def program(self, name: str, text: str) -> None:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        path.chmod(0o755)

    def absent_on(self, system: str, xcodebuild: str) -> str:
        self.program("bin/uname", f"#!/bin/sh\necho {system}\n")
        self.program("xcode/usr/bin/xcodebuild", xcodebuild)
        return absent_program(["metal-toolchain"], f"{self.root / 'bin'}{os.pathsep}/usr/bin{os.pathsep}/bin")

    def test_a_mac_without_the_metal_toolchain_cannot_fire_an_unreal_workflow(self):
        self.assertEqual(self.absent_on("Darwin", UNINSTALLED), "metal-toolchain")

    def test_a_mac_with_the_metal_toolchain_in_xcode_can(self):
        self.assertEqual(self.absent_on("Darwin", INSTALLED), "")

    def test_another_system_needs_no_metal_toolchain(self):
        self.assertEqual(self.absent_on("Linux", UNINSTALLED), "")


class EngineLockTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.places = Places(root=root, main=root, fixtures=root, scratch=root, evidence=root, stubbed=True)

    def refusal_beside(self, first: list, second: list) -> str:
        with engine(self.places, "wf-first", "first.md", first):
            try:
                with engine(self.places, "wf-second", "second.md", second):
                    return ""
            except Busy as fault:
                return str(fault)

    def test_an_unreal_fire_starts_beside_an_apple_fire(self):
        self.assertEqual(self.refusal_beside(APPLE_APP, UNREAL_GAME), "")

    def test_an_apple_fire_starts_beside_an_unreal_fire(self):
        self.assertEqual(self.refusal_beside(UNREAL_GAME, APPLE_APP), "")

    def test_2_unreal_fires_exclude_each_other(self):
        self.assertIn("unreal engine lock", self.refusal_beside(UNREAL_GAME, UNREAL_GAME))

    def test_2_apple_fires_exclude_each_other(self):
        self.assertIn("xcode engine lock", self.refusal_beside(APPLE_APP, APPLE_APP))


if __name__ == "__main__":
    unittest.main()
