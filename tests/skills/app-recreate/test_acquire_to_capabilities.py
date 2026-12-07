from __future__ import annotations

import io
import json
import os
import shutil
import stat
import tarfile
import unittest
import zipfile
from pathlib import Path

from base import APP_SKILL, SKILLS, RecreateTestCase, git_repo, write_files

PNG = (
    b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + (16).to_bytes(4, "big") + (8).to_bytes(4, "big")
    + b"\x08\x06\x00\x00\x00" + b"\x00\x00\x00\x00"
)
SECRET = "s3cretpass"
MIT = (
    "MIT License\n\nCopyright (c) 2026 Fixture\n\nPermission is hereby granted, free of charge, to any person "
    "obtaining a copy of this software.\n"
)

APP = {
    "README.md": "# Widgets\n\nA small widget shop.\n",
    "LICENSE": MIT,
    "NOTICE": "Widgets\nThis product includes software developed by Fixture.\n",
    "package.json": json.dumps({
        "name": "widgets", "license": "MIT",
        "dependencies": {"left-pad": "1.3.0",
                         "widget-core": f"git+https://deploy:{SECRET}@code.example.invalid/acme/core.git"},
        "devDependencies": {"jest": "^29.0.0"},
    }, indent=2),
    "pyproject.toml": "[project]\nname = \"widgets\"\nlicense = \"MIT\"\ndependencies = [\"requests>=2.31\"]\n",
    "services/api/go.mod": "module example.invalid/api\n\ngo 1.22\n\nrequire (\n\tgithub.com/acme/router v1.2.3\n)\n",
    "services/api/main.go": "package main\n\nfunc main() {}\n",
    "pom.xml": (
        "<project><dependencies><dependency><groupId>org.acme</groupId><artifactId>ledger</artifactId>"
        "<version>2.0.1</version></dependency></dependencies></project>\n"
    ),
    "app/build.gradle": "dependencies {\n    implementation 'com.acme:charts:3.1.0'\n}\n",
    "widgets.gemspec": "Gem::Specification.new do |s|\n  s.add_dependency 'rack', '~> 3.0'\nend\n",
    "dotnet/Shop.csproj": '<Project><ItemGroup><PackageReference Include="Acme.Pay" Version="4.5.6" /></ItemGroup></Project>\n',
    "Package.swift": '.package(url: "https://code.example.invalid/acme/kit.git", from: "1.0.0")\n',
    "composer.json": json.dumps({"require": {"acme/mailer": "^2.0"}}),
    "src/auth/login.py": "def check_password(user, secret):\n    return user.verify(secret)\n",
    "src/auth/session.py": "class SessionStore:\n    def open(self, user):\n        return {'user': user}\n",
    "src/billing/invoice.py": "def total_with_tax(lines, rate):\n    return sum(lines) * (1 + rate)\n",
    "src/billing/receipt.js": "export function renderReceipt(total) {\n  return `<img src=\"logo.png\">${total}`;\n}\n",
    "tests/test_auth.py": "from src.auth.login import check_password\n\ndef test_login():\n    assert check_password\n",
    "vendor/lib/pad.js": "module.exports = function pad(s) { return s; };\n",
    "dist/bundle.min.js": "var a=1;\n",
    "config/settings.yaml": "theme: dark\n",
    "assets/logo.png": PNG,
    "assets/fonts/body.woff2": b"wOF2\x00\x01\x00\x00",
}


class AcquireToCapabilitiesTest(RecreateTestCase):
    def acquire_fixture(self) -> tuple[Path, str]:
        repo = self.tmp / "fixture-app"
        commit = git_repo(repo, APP)
        out = self.ok("acquire", repo.as_uri())
        return Path(out["task_dir"]), commit

    def test_git_repo_goes_from_acquire_to_a_valid_capability_list(self):
        c, commit = self.acquire_fixture()
        base = self.state / "app-recreate"
        self.assertEqual(c.parent, base / "contaminated")
        self.assertNotIn("fixture", c.name)
        q = c / "quarantine" / "src"
        self.assertFalse((q / ".git").exists())
        self.assertTrue((q / "src" / "auth" / "login.py").is_file())

        inv = json.loads((c / "inventory.json").read_text())
        self.assertEqual(self.schema_errors(inv, "app-inventory"), [])
        self.assertEqual(inv["source"]["kind"], "git")
        self.assertEqual(inv["source"]["commit"], commit)
        self.assertRegex(inv["tree_sha256"], r"^[0-9a-f]{64}$")
        self.assertTrue(inv["coverage"]["complete"])
        roles = {f["path"]: (f["role"], f["language"]) for f in inv["files"]}
        self.assertEqual(roles["src/auth/login.py"], ("source", "python"))
        self.assertEqual(roles["src/billing/receipt.js"], ("source", "javascript"))
        self.assertEqual(roles["tests/test_auth.py"][0], "test")
        self.assertEqual(roles["package.json"][0], "manifest")
        self.assertEqual(roles["vendor/lib/pad.js"][0], "vendor")
        self.assertEqual(roles["dist/bundle.min.js"][0], "generated")
        self.assertEqual(roles["config/settings.yaml"][0], "config")
        self.assertEqual(roles["assets/logo.png"][0], "asset")
        self.assertEqual(inv["primary_language"], "python")

        self.assertEqual(len(inv["manifests"]), 9)
        deps = {(d["ecosystem"], d["name"]) for d in inv["dependencies"]}
        for dep in [("npm", "left-pad"), ("npm", "jest"), ("pypi", "requests"), ("go", "github.com/acme/router"),
                    ("maven", "org.acme:ledger"), ("gradle", "com.acme:charts"), ("gem", "rack"),
                    ("nuget", "Acme.Pay"), ("swift", "https://code.example.invalid/acme/kit.git"),
                    ("composer", "acme/mailer")]:
            self.assertIn(dep, deps)
        self.assertNotIn(SECRET, (c / "inventory.json").read_text())
        core = next(d for d in inv["dependencies"] if d["name"] == "widget-core")
        self.assertEqual(core["spec"], "git+https://code.example.invalid/acme/core.git")

        lic = inv["licence"]
        self.assertEqual((lic["class"], lic["spdx"], lic["flag"]), ("permissive", "MIT", None))
        self.assertIn("LICENSE", [f["path"] for f in lic["files"]])
        self.assertEqual(lic["notices"], ["NOTICE"])

        assets = json.loads((c / "asset-manifest.json").read_text())
        self.assertEqual(self.schema_errors(assets, "asset-manifest"), [])
        by_path = {a["path"]: a for a in assets["assets"]}
        self.assertEqual(by_path["assets/logo.png"]["kind"], "image")
        self.assertEqual(by_path["assets/logo.png"]["constraints"], {"format": "png", "width": 16, "height": 8})
        self.assertEqual(by_path["assets/fonts/body.woff2"]["kind"], "font")
        self.assertNotIn("vendor/lib/pad.js", by_path)
        self.assertNotIn("LICENSE", by_path)
        for side in ("drafts", "clean"):
            files = [p for p in (base / side / c.name).rglob("*") if p.is_file()]
            self.assertEqual(files, [], side)

        prints = json.loads((c / "fingerprints.json").read_text())
        self.assertIn("check_password", prints["identifiers"])
        self.assertTrue(prints["shingles"])

        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        caps = json.loads(r.stdout)
        self.assertEqual(json.loads((c / "capabilities.json").read_text()), caps)
        self.assertEqual(self.schema_errors(caps, "capability-list"), [])
        self.assertIn("capabilities", r.stderr)
        self.assertEqual(caps["target"]["kind"], "repo")
        self.assertEqual(caps["target"]["source"]["commit"], commit)
        self.assertEqual(caps["target"]["tree_sha256"], inv["tree_sha256"])
        self.assertEqual(caps["licence"], inv["licence"])
        self.assertEqual(caps["asset_manifest"], "asset-manifest.json")
        self.assertTrue(caps["unknowns"])
        ids = [cap["capability_id"] for cap in caps["capabilities"]]
        self.assertEqual(ids, sorted(ids))
        self.assertIn("auth", ids)
        self.assertIn("billing", ids)
        for cap in caps["capabilities"]:
            self.assertEqual(cap["decision"], "pending")
            self.assertTrue(cap["behaviors"], cap["capability_id"])
            self.assertTrue(cap["acceptance_criteria"], cap["capability_id"])
        auth = next(cap for cap in caps["capabilities"] if cap["capability_id"] == "auth")
        self.assertEqual(auth["evidence_files"], ["src/auth/login.py", "src/auth/session.py", "tests/test_auth.py"])
        self.assertEqual(auth["unknowns"], [])
        billing = next(cap for cap in caps["capabilities"] if cap["capability_id"] == "billing")
        self.assertEqual(billing["asset_slots"], ["image/assets/logo.png"])
        self.assertTrue(billing["unknowns"])
        flat = json.dumps(caps["capabilities"])
        self.assertNotIn("vendor/", flat)
        self.assertNotIn("dist/", flat)

        again = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual(again.stdout, r.stdout)

    def test_side_roots_are_private_and_hold_the_unit_folders(self):
        c, _ = self.acquire_fixture()
        base = c.parent.parent
        for side in ("contaminated", "drafts", "clean"):
            root = base / side / c.name
            self.assertEqual(stat.S_IMODE(root.stat().st_mode), 0o700, side)
            self.assertTrue((root / "units").is_dir(), side)
        self.assertTrue((c / "runs").is_dir())
        task = json.loads((c / "task.json").read_text())
        self.assertEqual(task["skill"], "app-recreate")
        self.assertEqual(task["phase"], "acquired")

    def test_local_folder_without_skill_md_skips_symlinks(self):
        src = write_files(self.tmp / "local-app", {"main.py": "print(1)\n", "lib/util.py": "X = 1\n"})
        os.symlink("main.py", src / "alias.py")
        out = self.ok("acquire", str(src))
        inv = json.loads((Path(out["task_dir"]) / "inventory.json").read_text())
        self.assertEqual(inv["source"]["kind"], "local")
        self.assertIsNone(inv["source"]["commit"])
        self.assertEqual([f["path"] for f in inv["files"]], ["lib/util.py", "main.py"])
        self.assertEqual(inv["coverage"]["skipped"], [{"rule": "ACQ-02", "path": "alias.py"}])
        self.assertTrue(inv["coverage"]["complete"])
        self.assertRegex(inv["tree_sha256"], r"^[0-9a-f]{64}$")

    def test_tree_digest_follows_content(self):
        a = write_files(self.tmp / "a", {"main.py": "print(1)\n"})
        b = write_files(self.tmp / "b", {"main.py": "print(2)\n"})
        digests = []
        for src in (a, a, b):
            out = self.ok("acquire", str(src))
            digests.append(json.loads((Path(out["task_dir"]) / "inventory.json").read_text())["tree_sha256"])
        self.assertEqual(digests[0], digests[1])
        self.assertNotEqual(digests[0], digests[2])

    def test_read_cap_omits_the_digest_and_marks_coverage_partial(self):
        src = write_files(self.tmp / "big-app", {"main.py": "print('a long line of code')\n", "a.py": "x=1\n"})
        out = self.ok("acquire", str(src), "--max-read-bytes", "10")
        inv = json.loads((Path(out["task_dir"]) / "inventory.json").read_text())
        self.assertIsNone(inv["tree_sha256"])
        self.assertFalse(inv["coverage"]["complete"])
        self.assertEqual(inv["coverage"]["unread"], ["main.py"])
        self.assertEqual(self.schema_errors(inv, "app-inventory"), [])

    def test_file_count_cap_refuses_and_leaves_no_source(self):
        src = write_files(self.tmp / "many", {f"f{i}.py": "x=1\n" for i in range(5)})
        r = self.run_recreate("acquire", str(src), "--max-files", "3")
        self.assertEqual(r.returncode, 3, r.stderr)
        c = Path(json.loads(r.stdout)["task_dir"])
        self.assertEqual(json.loads(r.stdout)["refused"], "ACQ-04")
        self.assertEqual([p for p in (c / "quarantine").rglob("*") if p.is_file()], [])
        self.assertFalse((c / "inventory.json").exists())

    def test_zip_archive_records_its_digest(self):
        archive = self.tmp / "app.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            zf.writestr("app/main.py", "print(1)\n")
        out = self.ok("acquire", str(archive))
        c = Path(out["task_dir"])
        inv = json.loads((c / "inventory.json").read_text())
        self.assertEqual(inv["source"]["kind"], "archive")
        self.assertRegex(inv["source"]["archive_sha256"], r"^[0-9a-f]{64}$")
        self.assertTrue((c / "quarantine" / "src" / "app" / "main.py").is_file())

    def test_tar_gz_archive_is_extracted(self):
        archive = self.tmp / "app.tgz"
        self.write_tar(archive, "w:gz", {"pkg/main.py": b"print(1)\n"})
        out = self.ok("acquire", str(archive))
        inv = json.loads((Path(out["task_dir"]) / "inventory.json").read_text())
        self.assertEqual([f["path"] for f in inv["files"]], ["pkg/main.py"])

    def test_tar_path_traversal_is_refused(self):
        archive = self.tmp / "evil.tar"
        self.write_tar(archive, "w", {"ok.py": b"x=1\n", "../escape.py": b"x=2\n"})
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(json.loads(r.stdout)["refused"], "ACQ-01")
        self.assertFalse((self.tmp / "escape.py").exists())
        c = Path(json.loads(r.stdout)["task_dir"])
        self.assertEqual([p for p in (c / "quarantine").rglob("*") if p.is_file()], [])

    def test_tar_symlink_is_refused(self):
        archive = self.tmp / "link.tar"
        with tarfile.open(archive, "w") as tf:
            info = tarfile.TarInfo("link")
            info.type = tarfile.SYMTYPE
            info.linkname = "/etc/passwd"
            tf.addfile(info)
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)

    def test_compression_bomb_is_refused(self):
        archive = self.tmp / "bomb.tar.gz"
        self.write_tar(archive, "w:gz", {"zeros.bin": b"\0" * (3 * 1024 * 1024)})
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(json.loads(r.stdout)["refused"], "ACQ-01")

    def test_fleet_mode_refuses_base_and_uses_the_fixed_base(self):
        src = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        fleet = {"SKILL_INTAKE_MODE": "fleet"}
        r = self.run_recreate("acquire", str(src), "--base", str(self.tmp / "b"), env=fleet)
        self.assertEqual(r.returncode, 2)
        self.assertIn("fleet", r.stderr)
        out = self.ok("acquire", str(src), env=fleet)
        self.assertEqual(Path(out["task_dir"]).parent, self.home / ".local" / "state" / "app-recreate" / "contaminated")

    def test_base_in_agent_config_is_refused(self):
        src = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        r = self.run_recreate("acquire", str(src), "--base", str(self.home / ".claude" / "state"))
        self.assertEqual(r.returncode, 2)
        self.assertIn(".claude", r.stderr)

    def test_bad_input_exits_2(self):
        self.assertEqual(self.run_recreate("acquire", str(self.tmp / "missing")).returncode, 2)
        self.assertEqual(self.run_recreate("acquire", "ftp://code.example.invalid/x").returncode, 2)
        self.assertEqual(self.run_recreate("capabilities", "--task", str(self.tmp)).returncode, 2)
        self.assertEqual(self.run_recreate().returncode, 2)

    def test_capabilities_refuses_a_skill_intake_task(self):
        src = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        c = Path(self.ok("acquire", str(src))["task_dir"])
        task = json.loads((c / "task.json").read_text())
        task.pop("skill")
        (c / "task.json").write_text(json.dumps(task))
        r = self.run_recreate("capabilities", "--task", str(c))
        self.assertEqual(r.returncode, 2)

    def test_launcher_works_from_a_materialized_bundle(self):
        bundle = self.tmp / "bundle" / "skills"
        bundle.mkdir(parents=True)
        for name in ("app-recreate", "skill-intake"):
            shutil.copytree(SKILLS / name, bundle / name)
        src = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        r = self.run_recreate("acquire", str(src), script=bundle / "app-recreate" / "scripts" / "recreate.py")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([p for p in bundle.rglob("*") if p.name == "__pycache__" or p.suffix == ".pyc"], [])

    def test_skill_md_fits_the_budget(self):
        self.assertLessEqual((APP_SKILL / "SKILL.md").stat().st_size, 12 * 1024)

    @staticmethod
    def write_tar(path: Path, mode: str, files: dict[str, bytes]) -> None:
        with tarfile.open(path, mode) as tf:
            for name, data in files.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                tf.addfile(info, io.BytesIO(data))


if __name__ == "__main__":
    unittest.main()
