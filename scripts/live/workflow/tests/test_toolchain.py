import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from runfolder import absent_program

UNINSTALLED = "#!/bin/sh\necho 'Status: uninstalled'\n"
INSTALLED = "#!/bin/sh\necho 'Status: installed'\n"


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


if __name__ == "__main__":
    unittest.main()
