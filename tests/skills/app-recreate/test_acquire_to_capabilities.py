from __future__ import annotations

import hashlib
import io
import json
import os
import shutil
import stat
import subprocess
import sys
import tarfile
import time
import types
import unittest
import zipfile
from pathlib import Path
from unittest import mock

from base import APP_SKILL, INTAKE_SCRIPTS, RECREATE, SKILLS, RecreateTestCase, git_repo, write_files

from intakelib.recreate.capabilities import entry_targets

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
    "tests/test_auth.py": ("from src.auth.login import check_password\n\n\nclass User:\n"
                           "    def verify(self, secret):\n        return secret == 'ok'\n\n\n"
                           "def test_login():\n    assert check_password(User(), 'ok')\n"),
    "vendor/lib/pad.js": "module.exports = function pad(s) { return s; };\n",
    "vendor/lib/icon.png": PNG,
    "dist/bundle.min.js": "var a=1;\n",
    "config/settings.yaml": "theme: dark\n",
    "assets/logo.png": PNG,
    "assets/fonts/body.woff2": b"wOF2\x00\x01\x00\x00",
}


LONG_ROUTINE = ("def distinctName{i}Routine(a, b):\n    x = a + b * {i}\n    y = x - a / {i}\n"
                "    z = y * x + b - {i}\n    return x + y + z + {i}\n")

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
        self.assertNotIn("vendor/lib/icon.png", by_path)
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
        self.assertEqual(auth["unknowns"], [
            "The behavior rules are not authored: the behaviors list static evidence only.",
            "1 test file(s) match this capability by name only; no test assertion is tied to a behavior yet."])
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


def inventory(out: dict) -> dict:
    return json.loads((Path(out["task_dir"]) / "inventory.json").read_text(encoding="utf-8"))


def refusal(r) -> dict:
    return json.loads(r.stdout)


def quarantine_files(c: Path) -> list[Path]:
    return [p for p in (c / "quarantine").rglob("*") if p.is_file()]


def wait_for_zombie(pid: int, timeout: float = 10.0) -> None:
    deadline = time.monotonic() + timeout
    state = ""
    while time.monotonic() < deadline:
        state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
        if state.startswith("Z"):
            return
        time.sleep(0.02)
    raise AssertionError(f"pid {pid} is not a zombie after {timeout} s: last ps state {state!r}")


class RecordedPopen:
    def __init__(self) -> None:
        self.real = subprocess.Popen
        self.calls: list[list[str]] = []

    def __call__(self, args, *rest, **kwargs):
        self.calls.append([str(a) for a in args])
        return self.real(args, *rest, **kwargs)

    def git_actions(self) -> list[str]:
        out = []
        for call in self.calls:
            words = [w for w in call[1:] if not w.startswith("-") and "=" not in w]
            out.append(words[0] if words else "")
        return out


class GitAcquisitionTest(RecreateTestCase):
    def test_git_checkout_runs_no_filter_of_the_operator_config(self):
        marker = self.tmp / "filter-ran"
        probe = self.tmp / "probe.sh"
        probe.write_text(f"#!/bin/sh\ntouch '{marker}'\nexec cat\n", encoding="utf-8")
        probe.chmod(0o755)
        (self.home / ".gitconfig").write_text(
            f"[filter \"probe\"]\n\tsmudge = {probe}\n\trequired = false\n", encoding="utf-8")
        repo = self.tmp / "filtered"
        git_repo(repo, {".gitattributes": "*.py filter=probe\n", "main.py": "print(1)\n"})
        out = self.ok("acquire", repo.as_uri())
        self.assertFalse(marker.exists())
        q = Path(out["task_dir"]) / "quarantine" / "src"
        self.assertEqual((q / "main.py").read_text(encoding="utf-8"), "print(1)\n")

    def test_git_admits_tree_entries_before_any_blob_is_written(self):
        from intakelib.acquire import Caps, Refused
        from intakelib.recreate import acquire_app

        repo = self.tmp / "big"
        git_repo(repo, {"main.py": "print(1)\n", "big.bin": os.urandom(256 * 1024)})
        src = acquire_app.parse(repo.as_uri(), None)
        recorder = RecordedPopen()
        q = self.tmp / "q"
        q.mkdir()
        with mock.patch("subprocess.Popen", recorder):
            with self.assertRaises(Refused) as caught:
                acquire_app.fetch(src, q, Caps(total_bytes=10 ** 7, files=100, file_bytes=64 * 1024, depth=8))
        self.assertEqual(caught.exception.rule, "ACQ-04")
        self.assertNotIn("checkout", recorder.git_actions())
        self.assertNotIn("clone", recorder.git_actions())
        self.assertIn("fetch", recorder.git_actions())
        self.assertNotIn("cat-file", recorder.git_actions())
        self.assertFalse((q / "src").exists())

    def test_git_transfer_over_the_total_cap_is_refused(self):
        repo = self.tmp / "heavy"
        git_repo(repo, {"main.py": "print(1)\n", "blob.bin": os.urandom(2 * 1024 * 1024)})
        r = self.run_recreate("acquire", repo.as_uri(), "--max-total-bytes", str(512 * 1024))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-04")
        self.assertIn("git transfer", r.stderr)
        self.assertEqual(quarantine_files(Path(refusal(r)["task_dir"])), [])

    def test_a_ref_selects_a_branch_a_tag_or_a_commit(self):
        from base import git
        repo = self.tmp / "refs"
        first = git_repo(repo, {"main.py": "print(1)\n"})
        git(repo, "tag", "v1")
        git(repo, "checkout", "--quiet", "-b", "next")
        (repo / "main.py").write_text("print(2)\n", encoding="utf-8")
        git(repo, "commit", "--quiet", "--all", "--message", "next")
        second = git(repo, "rev-parse", "HEAD")
        for ref, commit, text in (("main", first, "print(1)\n"), ("v1", first, "print(1)\n"),
                                  ("next", second, "print(2)\n"), (first, first, "print(1)\n")):
            with self.subTest(ref=ref):
                out = self.ok("acquire", repo.as_uri(), "--ref", ref)
                self.assertEqual(inventory(out)["source"]["commit"], commit)
                q = Path(out["task_dir"]) / "quarantine" / "src"
                self.assertEqual((q / "main.py").read_text(encoding="utf-8"), text)

    def fake_git(self, body: str) -> types.SimpleNamespace:
        repo = self.tmp / "fake-repo"
        repo.mkdir()
        script = self.tmp / "fake-git.sh"
        script.write_text("#!/bin/sh\n" + body, encoding="utf-8")
        script.chmod(0o755)
        return types.SimpleNamespace(repo=repo, env={"PATH": os.environ.get("PATH", "/usr/bin:/bin")},
                                     argv=lambda args: [str(script), str(repo), str(self.tmp)])

    def test_a_git_transfer_cannot_write_a_file_over_the_cap(self):
        from intakelib.acquire import Refused
        from intakelib.recreate import acquire_app

        git = self.fake_git('head -c 1048576 /dev/zero > "$1/pack"\nsleep 30\n')
        with self.assertRaises(Refused) as caught:
            acquire_app._transfer(git, ["clone"], None, 256 * 1024)
        self.assertEqual(caught.exception.rule, "ACQ-04")
        self.assertLessEqual((git.repo / "pack").stat().st_size, 256 * 1024 + 1)

    def test_a_stopped_git_transfer_stops_its_child_processes(self):
        from intakelib.acquire import Refused
        from intakelib.recreate import acquire_app

        git = self.fake_git('sleep 60 &\necho $! > "$2/child"\n'
                            'for i in 1 2 3 4 5 6 7 8; do head -c 65536 /dev/zero > "$1/part$i"; done\nsleep 60\n')
        with self.assertRaises(Refused) as caught:
            acquire_app._transfer(git, ["clone"], None, 256 * 1024)
        self.assertEqual(caught.exception.rule, "ACQ-04")
        child = int((self.tmp / "child").read_text(encoding="utf-8"))
        deadline = time.monotonic() + 10
        while self.alive(child) and time.monotonic() < deadline:
            time.sleep(0.05)
        self.assertFalse(self.alive(child))

    def test_stopping_a_group_whose_only_member_is_an_unreaped_zombie_is_not_a_failure(self):
        from intakelib.recreate import acquire_app

        proc = subprocess.Popen(["/usr/bin/true"], process_group=0)
        wait_for_zombie(proc.pid)
        acquire_app._stop_group(proc)
        self.assertEqual(proc.returncode, 0)

    def test_stopping_a_live_group_ends_it(self):
        from intakelib.recreate import acquire_app

        proc = subprocess.Popen(["/bin/sleep", "60"], process_group=0)
        acquire_app._stop_group(proc)
        self.assertEqual(proc.returncode, -9)

    def test_a_refused_signal_to_a_leader_that_ends_a_moment_later_is_not_a_failure(self):
        from intakelib.recreate import acquire_app

        proc = subprocess.Popen(["/bin/sleep", "0.5"], process_group=0)
        self.addCleanup(proc.wait)
        with mock.patch.object(acquire_app.os, "killpg", side_effect=PermissionError(1, "Operation not permitted")):
            acquire_app._stop_group(proc)
        self.assertEqual(proc.returncode, 0)

    def test_a_refused_signal_to_a_group_with_a_live_leader_is_raised(self):
        from intakelib.recreate import acquire_app

        proc = subprocess.Popen(["/bin/sleep", "60"], process_group=0)
        self.addCleanup(proc.wait)
        self.addCleanup(proc.kill)
        with mock.patch.object(acquire_app.os, "killpg", side_effect=PermissionError(1, "Operation not permitted")):
            with self.assertRaises(PermissionError):
                acquire_app._stop_group(proc)

    def test_a_git_temp_file_that_vanishes_during_the_size_poll_is_not_a_failure(self):
        from intakelib.recreate import acquire_app

        git = self.fake_git('touch "$1/tmp_obj_x"\ni=0\n'
                            'while [ -e "$1/tmp_obj_x" ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done\n'
                            '[ ! -e "$1/tmp_obj_x" ]\n')
        real_lstat = Path.lstat

        def renamed_after_listing(path, *args, **kwargs):
            if path.name == "tmp_obj_x":
                path.unlink(missing_ok=True)
            return real_lstat(path, *args, **kwargs)

        with mock.patch.object(Path, "lstat", renamed_after_listing):
            acquire_app._transfer(git, ["fetch"], None, 256 * 1024)
        self.assertFalse((git.repo / "tmp_obj_x").exists())

    def test_a_git_fetch_starts_no_detached_maintenance_in_the_staging_repo(self):
        from intakelib.recreate import acquire_app

        repo = self.tmp / "maintained"
        first = git_repo(repo, {"main.py": "print(1)\n"})
        src = acquire_app.parse(repo.as_uri(), first)
        git = acquire_app._Git(src, self.tmp / "staging")
        trace = self.tmp / "trace.txt"
        git.env["GIT_TRACE2"] = str(trace)
        self.assertEqual(acquire_app.clone(src, git, 10 ** 7), first)
        lines = trace.read_text(encoding="utf-8").splitlines()
        self.assertTrue([line for line in lines if "cmd_name fetch" in line])
        self.assertEqual([line for line in lines if "cmd_name maintenance" in line], [])

    @staticmethod
    def alive(pid: int) -> bool:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        return True

    def test_git_tree_records_are_admitted_while_they_stream(self):
        from intakelib.acquire import Caps, Refused
        from intakelib.recreate import acquire_app

        git = self.fake_git('i=0\nwhile [ $i -lt 20000 ]; do printf "100644 blob %040d       9\\tf$i.py\\000" 0; '
                            'i=$((i+1)); done\ntouch "$2/done"\n')
        with self.assertRaises(Refused) as caught:
            acquire_app.tree_entries(git, "HEAD", Caps(total_bytes=10 ** 9, files=50, file_bytes=10 ** 6, depth=8))
        self.assertEqual(caught.exception.rule, "ACQ-04")
        self.assertFalse((self.tmp / "done").exists())

    def test_a_stalled_git_tree_read_stops_at_the_deadline(self):
        from intakelib.acquire import Caps, Refused
        from intakelib.recreate import acquire_app

        git = self.fake_git("sleep 60\n")
        started = time.monotonic()
        with mock.patch.object(acquire_app, "GIT_TIMEOUT", 1), self.assertRaises(Refused) as caught:
            acquire_app.tree_entries(git, "HEAD", Caps(total_bytes=10 ** 9, files=50, file_bytes=10 ** 6, depth=8))
        self.assertEqual(caught.exception.rule, "ACQ-04")
        self.assertLess(time.monotonic() - started, 30)

    def test_a_stalled_git_blob_read_stops_at_the_deadline(self):
        from intakelib.acquire import Caps, Refused
        from intakelib.recreate import acquire_app

        git = self.fake_git("sleep 60\n")
        q = self.tmp / "q"
        q.mkdir()
        entry = acquire_app.TreeEntry("100644", "0" * 40, 9, "main.py")
        started = time.monotonic()
        with mock.patch.object(acquire_app, "GIT_TIMEOUT", 1), self.assertRaises(Refused) as caught:
            acquire_app.materialize(git, [entry], q, Caps(total_bytes=10 ** 9, files=50, file_bytes=10 ** 6, depth=8))
        self.assertEqual(caught.exception.rule, "ACQ-04")
        self.assertLess(time.monotonic() - started, 30)

    def test_a_sha256_git_repository_is_acquired(self):
        from base import git
        repo = self.tmp / "sha256"
        repo.mkdir()
        git(repo, "init", "--quiet", "--object-format=sha256", "--initial-branch=main")
        write_files(repo, {"main.py": "def sha256RepositoryRoutine():\n    return 1\n"})
        git(repo, "add", "--all")
        git(repo, "commit", "--quiet", "--message", "fixture")
        commit = git(repo, "rev-parse", "HEAD")
        out = self.ok("acquire", repo.as_uri())
        self.assertEqual(inventory(out)["source"]["commit"], commit)
        q = Path(out["task_dir"]) / "quarantine" / "src"
        self.assertIn("sha256RepositoryRoutine", (q / "main.py").read_text(encoding="utf-8"))

    def test_a_sha256_git_repository_with_an_unborn_head_is_acquired_at_its_ref(self):
        from base import git
        repo = self.tmp / "sha256-unborn"
        repo.mkdir()
        git(repo, "init", "--quiet", "--object-format=sha256", "--initial-branch=release")
        write_files(repo, {"main.py": "def unbornHeadRoutine():\n    return 1\n"})
        git(repo, "add", "--all")
        git(repo, "commit", "--quiet", "--message", "fixture")
        commit = git(repo, "rev-parse", "HEAD")
        git(repo, "symbolic-ref", "HEAD", "refs/heads/unborn")
        out = self.ok("acquire", repo.as_uri(), "--ref", "release")
        self.assertEqual(inventory(out)["source"]["commit"], commit)
        q = Path(out["task_dir"]) / "quarantine" / "src"
        self.assertIn("unbornHeadRoutine", (q / "main.py").read_text(encoding="utf-8"))

    def test_a_raw_commit_id_of_a_remote_with_an_unborn_head_names_the_limit(self):
        from base import git
        repo = self.tmp / "sha256-unborn-raw"
        repo.mkdir()
        git(repo, "init", "--quiet", "--object-format=sha256", "--initial-branch=release")
        write_files(repo, {"main.py": "def unbornRawRoutine():\n    return 1\n"})
        git(repo, "add", "--all")
        git(repo, "commit", "--quiet", "--message", "fixture")
        commit = git(repo, "rev-parse", "HEAD")
        git(repo, "symbolic-ref", "HEAD", "refs/heads/unborn")
        r = self.run_recreate("acquire", repo.as_uri(), "--ref", commit)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("a raw commit ID is not supported for a remote with no commit on HEAD; "
                      "use a branch or tag name", r.stderr)

    def test_git_symlink_is_skipped_like_a_local_symlink(self):
        repo = self.tmp / "linked"
        git_repo(repo, {"main.py": "print(1)\n"})
        os.symlink("main.py", repo / "alias.py")
        from base import git
        git(repo, "add", "alias.py")
        git(repo, "commit", "--quiet", "--message", "alias")
        via_git = inventory(self.ok("acquire", repo.as_uri()))
        self.assertEqual([f["path"] for f in via_git["files"]], ["main.py"])
        self.assertEqual(via_git["coverage"]["skipped"], [{"rule": "ACQ-02", "path": "alias.py"}])
        via_folder = inventory(self.ok("acquire", str(repo)))
        self.assertEqual(via_git["tree_sha256"], via_folder["tree_sha256"])


    def linked_repo(self, name: str, target: str) -> Path:
        from base import git
        repo = self.tmp / name
        git_repo(repo, {"main.py": "print(1)\n"})
        git(repo, "update-index", "--add", "--cacheinfo", f"160000,{target},lib/sub")
        git(repo, "commit", "--quiet", "--message", "link")
        return repo

    def test_a_git_link_without_gitmodules_is_a_submodule_gap(self):
        one = inventory(self.ok("acquire", self.linked_repo("one", "1" * 40).as_uri()))
        two = inventory(self.ok("acquire", self.linked_repo("two", "2" * 40).as_uri()))
        self.assertFalse(one["coverage"]["complete"])
        self.assertEqual(one["coverage"]["submodules"], ["lib/sub"])
        self.assertRegex(one["tree_sha256"] or "", r"^[0-9a-f]{64}$")
        self.assertRegex(two["tree_sha256"] or "", r"^[0-9a-f]{64}$")
        self.assertNotEqual(one["tree_sha256"], two["tree_sha256"])


class ArchiveBoundsTest(RecreateTestCase):
    def test_tar_extended_metadata_counts_against_the_total_cap(self):
        archive = self.tmp / "pax.tar"
        with tarfile.open(archive, "w", format=tarfile.PAX_FORMAT) as tf:
            info = tarfile.TarInfo("main.py")
            data = b"print(1)\n"
            info.size = len(data)
            info.pax_headers = {"comment": "x" * (2 * 1024 * 1024)}
            tf.addfile(info, io.BytesIO(data))
        r = self.run_recreate("acquire", str(archive), "--max-total-bytes", str(1024 * 1024))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertIn(refusal(r)["refused"], ("ACQ-01", "ACQ-04"))
        self.assertEqual(quarantine_files(Path(refusal(r)["task_dir"])), [])

    def test_many_small_tar_metadata_entries_count_against_one_budget(self):
        archive = self.tmp / "many-pax.tar"
        with tarfile.open(archive, "w", format=tarfile.PAX_FORMAT) as tf:
            for i in range(3):
                info = tarfile.TarInfo(f"m{i}.py")
                data = b"print(1)\n"
                info.size = len(data)
                info.pax_headers = {"comment": "x" * (600 * 1024)}
                tf.addfile(info, io.BytesIO(data))
        r = self.run_recreate("acquire", str(archive), "--max-files", "10")
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-04")
        self.assertIn("metadata", r.stderr)

    def test_zip_central_records_are_counted_before_the_zip_library_reads_them(self):
        from intakelib.acquire import Caps, Refused
        from intakelib.recreate import acquire_app

        archive = self.tmp / "lying.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            for i in range(20):
                zf.writestr(f"f{i}.py", "x = 1\n")
        raw = bytearray(archive.read_bytes())
        end = raw.rfind(b"PK\x05\x06")
        raw[end + 8:end + 12] = (1).to_bytes(2, "little") * 2
        archive.write_bytes(bytes(raw))
        caps = Caps(total_bytes=10 ** 6, files=10, file_bytes=10 ** 5, depth=8)
        with mock.patch.object(acquire_app.zipfile, "ZipFile", side_effect=AssertionError("parsed")):
            with self.assertRaises(Refused) as caught:
                acquire_app.extract_archive(archive, self.tmp / "out", caps)
        self.assertEqual(caught.exception.rule, "ACQ-04")

    def test_tar_directory_entries_count_against_the_entry_cap(self):
        archive = self.tmp / "dirs.tar"
        with tarfile.open(archive, "w") as tf:
            for i in range(20):
                info = tarfile.TarInfo(f"d{i}")
                info.type = tarfile.DIRTYPE
                tf.addfile(info)
        r = self.run_recreate("acquire", str(archive), "--max-files", "10")
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-04")

    def test_zip_directory_entries_count_against_the_entry_cap(self):
        archive = self.tmp / "dirs.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            for i in range(20):
                zf.writestr(f"d{i}/", "")
        r = self.run_recreate("acquire", str(archive), "--max-files", "10")
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-04")

    def test_an_encrypted_zip_entry_is_refused(self):
        archive = self.tmp / "locked.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            zf.writestr("main.py", "print(1)\n")
        raw = bytearray(archive.read_bytes())
        raw[6] |= 1
        central = raw.rfind(b"PK\x01\x02")
        raw[central + 8] |= 1
        archive.write_bytes(bytes(raw))
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-01")

    def test_archives_keep_empty_folders_like_a_local_folder(self):
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        (folder / "data").mkdir()
        tar_path, zip_path = self.tmp / "app.tar", self.tmp / "app.zip"
        with tarfile.open(tar_path, "w") as tf:
            tf.add(folder / "data", arcname="data")
            tf.add(folder / "main.py", arcname="main.py")
        with zipfile.ZipFile(zip_path, "w") as zf:
            zf.writestr("data/", "")
            zf.writestr("main.py", "print(1)\n")
        digests = {inventory(self.ok("acquire", str(p)))["tree_sha256"] for p in (folder, tar_path, zip_path)}
        self.assertEqual(len(digests), 1)
        self.assertRegex(digests.pop() or "", r"^[0-9a-f]{64}$")

    def test_the_archive_digest_names_the_bytes_that_were_extracted(self):
        from intakelib.acquire import Caps
        from intakelib.recreate import acquire_app

        archive, other = self.tmp / "app.zip", self.tmp / "other.zip"
        for path, text in ((archive, "print(1)\n"), (other, "print(2)\n")):
            with zipfile.ZipFile(path, "w") as zf:
                zf.writestr("main.py", text)
        first_bytes = archive.read_bytes()
        first = hashlib.sha256(first_bytes).hexdigest()
        extract = acquire_app.extract_archive
        for change in (lambda: shutil.copyfile(other, archive), archive.unlink):
            with self.subTest(change=change):
                def changed(*args, change=change):
                    extract(*args)
                    change()
                q = self.tmp / f"q{len(list(self.tmp.glob('q*')))}"
                q.mkdir()
                src = acquire_app.parse(str(archive), None)
                with mock.patch.object(acquire_app, "extract_archive", changed):
                    fetched = acquire_app.fetch(src, q, Caps(total_bytes=10 ** 6, files=10, file_bytes=10 ** 5, depth=8))
                self.assertEqual(fetched.archive_sha256, first)
                self.assertEqual((q / "src" / "main.py").read_text(encoding="utf-8"), "print(1)\n")
                self.assertEqual(sorted(p.name for p in q.iterdir()), ["src"])
                archive.write_bytes(first_bytes)

    def test_an_unsupported_zip_compression_is_a_refusal(self):
        archive = self.tmp / "ppmd.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            zf.writestr("main.py", "print(1)\n")
        raw = bytearray(archive.read_bytes())
        raw[8:10] = (98).to_bytes(2, "little")
        central = raw.rfind(b"PK\x01\x02")
        raw[central + 10:central + 12] = (98).to_bytes(2, "little")
        archive.write_bytes(bytes(raw))
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-01")
        self.assertNotIn("Traceback", r.stderr)

    def preamble_zip(self, name: str, zip64: bool) -> Path:
        body = io.BytesIO()
        with mock.patch.object(zipfile, "ZIP_FILECOUNT_LIMIT", 0 if zip64 else zipfile.ZIP_FILECOUNT_LIMIT):
            with zipfile.ZipFile(body, "w", zipfile.ZIP_DEFLATED) as zf:
                zf.writestr("app/main.py", "def preambleArchiveRoutine():\n    return 1\n")
                zf.writestr("app/util.py", "x = 2\n")
        archive = self.tmp / name
        archive.write_bytes(b"#!/bin/sh\necho a plain text preamble\nexit 0\n" + body.getvalue())
        with zipfile.ZipFile(archive) as zf:
            self.assertEqual(sorted(zf.namelist()), ["app/main.py", "app/util.py"])
        return archive

    def test_a_zip_with_a_preamble_is_acquired(self):
        for zip64 in (False, True):
            with self.subTest(zip64=zip64):
                archive = self.preamble_zip(f"preamble-{zip64}.zip", zip64)
                if zip64:
                    self.assertIn(b"PK\x06\x06", archive.read_bytes())
                out = self.ok("acquire", str(archive))
                q = Path(out["task_dir"]) / "quarantine" / "src"
                self.assertIn("preambleArchiveRoutine", (q / "app" / "main.py").read_text(encoding="utf-8"))
                self.assertEqual(inventory(out)["totals"]["files"], 2)

    def test_a_zip_directory_that_claims_more_bytes_than_precede_it_is_refused(self):
        archive = self.tmp / "short.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            zf.writestr("main.py", "print(1)\n")
        raw = bytearray(archive.read_bytes())
        end = raw.rfind(b"PK\x05\x06")
        raw[end + 12:end + 16] = (end + 1).to_bytes(4, "little")
        archive.write_bytes(bytes(raw))
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-01")

    def test_a_damaged_deflate_stream_is_a_refusal(self):
        archive = self.tmp / "damaged.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
            zf.writestr("main.py", "def damagedDeflateRoutine():\n    return 1\n" * 50)
        raw = bytearray(archive.read_bytes())
        start = 30 + int.from_bytes(raw[26:28], "little") + int.from_bytes(raw[28:30], "little")
        raw[start] = 0xFF
        archive.write_bytes(bytes(raw))
        r = self.run_recreate("acquire", str(archive))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(refusal(r)["refused"], "ACQ-01")
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(quarantine_files(Path(refusal(r)["task_dir"])), [])

    def test_a_deeply_nested_manifest_is_a_manifest_error(self):
        deep = "[" * 200_000 + "]" * 200_000
        folder = write_files(self.tmp / "deep", {"main.py": "print(1)\n", "package.json": deep,
                                                 "composer.json": deep})
        r = self.run_recreate("acquire", str(folder))
        self.assertEqual(r.returncode, 0, r.stderr)
        inv = inventory(json.loads(r.stdout))
        self.assertEqual([e["path"] for e in inv["coverage"]["manifest_errors"]], ["composer.json", "package.json"])
        c = Path(json.loads(r.stdout)["task_dir"])
        r = self.run_recreate("capabilities", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)


class LocalAcquisitionTest(RecreateTestCase):
    def test_growth_after_stat_cannot_pass_the_total_cap(self):
        from intakelib.acquire import Caps, Refused
        from intakelib.recreate import acquire_app

        folder = write_files(self.tmp / "grow", {"a.py": "x" * 4000, "b.py": "y" * 4000})
        real = os.lstat

        def small(path, *rest, **kwargs):
            st = real(path, *rest, **kwargs)
            if str(path).endswith(".py"):
                return os.stat_result((st.st_mode, st.st_ino, st.st_dev, st.st_nlink, st.st_uid, st.st_gid, 10,
                                       st.st_atime, st.st_mtime, st.st_ctime))
            return st

        q = self.tmp / "q"
        q.mkdir()
        src = acquire_app.parse(str(folder), None)
        with mock.patch("os.lstat", small):
            with self.assertRaises(Refused) as caught:
                acquire_app.fetch(src, q, Caps(total_bytes=5000, files=10, file_bytes=10_000, depth=8))
        self.assertEqual(caught.exception.rule, "ACQ-04")

    def test_a_bad_asset_name_leaves_no_artifact_and_no_source(self):
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n", "img\nname.png": PNG})
        r = self.run_recreate("acquire", str(folder))
        self.assertEqual(r.returncode, 1, r.stderr)
        c = self.state / "app-recreate" / "contaminated"
        task_dir = next(c.iterdir())
        self.assertFalse((task_dir / "inventory.json").exists())
        self.assertFalse((task_dir / "asset-manifest.json").exists())
        self.assertEqual(quarantine_files(task_dir), [])
        self.assertEqual(json.loads((task_dir / "task.json").read_text())["phase"], "failed")

    def test_a_truncated_image_header_records_no_dimensions(self):
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n", "a.gif": b"GIF89a",
                                                "b.png": PNG[:16] + bytes(8)})
        c = Path(self.ok("acquire", str(folder))["task_dir"])
        assets = {a["path"]: a for a in json.loads((c / "asset-manifest.json").read_text())["assets"]}
        self.assertEqual(assets["a.gif"]["constraints"], {"format": "gif"})
        self.assertEqual(assets["b.png"]["constraints"], {"format": "png"})

    def test_a_linked_side_folder_of_the_base_is_refused(self):
        base = self.tmp / "base"
        outside = self.tmp / "outside"
        outside.mkdir()
        base.mkdir()
        os.symlink(outside, base / "clean")
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        r = self.run_recreate("acquire", str(folder), "--base", str(base))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertEqual(list(outside.iterdir()), [])


GPL = ("GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n\nThis program is free software: you can redistribute "
       "it under the terms of the GNU General Public License.\n")


class InventoryTest(RecreateTestCase):
    def acquired(self, files: dict) -> dict:
        folder = write_files(self.tmp / "app", files)
        return inventory(self.ok("acquire", str(folder)))

    def prints(self, files: dict, *args: str) -> dict:
        folder = write_files(self.tmp / "app", files)
        c = Path(self.ok("acquire", str(folder), *args)["task_dir"])
        return json.loads((c / "fingerprints.json").read_text(encoding="utf-8"))

    def test_generated_code_is_fingerprinted_and_omissions_are_recorded(self):
        prints = self.prints({"dist/app.min.js": "function computeHiddenLedgerTotal(a){return a}\n",
                              "vendor/lib/pad.js": "function padLeftVendorString(s){return s}\n",
                              "src/big.py": "def oversizedPrivateRoutine():\n    return 1\n" + "#" * 400 + "\n",
                              "src/ok.py": "def smallVisibleRoutine():\n    return 2\n"},
                             "--max-read-bytes", "200")
        self.assertIn("computeHiddenLedgerTotal", prints["identifiers"])
        self.assertNotIn("padLeftVendorString", prints["identifiers"])
        cov = prints["coverage"]
        self.assertIn("dist/app.min.js", cov["fingerprinted"])
        self.assertEqual(cov["omitted"], [{"path": "src/big.py", "reason": "unread"},
                                          {"path": "vendor/lib/pad.js", "reason": "vendor"}])
        self.assertFalse(cov["complete"])
        self.assertFalse(cov["truncated"])

    def test_code_is_fingerprinted_whatever_its_name_suggests(self):
        folder = write_files(self.tmp / "named", {
            "LICENSE": MIT, "src/license_manager.py": "def checkLicenseSeatQuota():\n    return 1\n",
            "src/notice_board.py": "def renderNoticeBoardItems():\n    return 2\n",
            "build.gradle.kts": "fun configureHiddenBuildStep() {}\n"})
        c = Path(self.ok("acquire", str(folder))["task_dir"])
        prints = json.loads((c / "fingerprints.json").read_text(encoding="utf-8"))
        for name in ("checkLicenseSeatQuota", "renderNoticeBoardItems", "configureHiddenBuildStep"):
            self.assertIn(name, prints["identifiers"])
        inv = json.loads((c / "inventory.json").read_text(encoding="utf-8"))
        roles = {f["path"]: f["role"] for f in inv["files"]}
        self.assertEqual((roles["src/license_manager.py"], roles["src/notice_board.py"]), ("source", "source"))
        self.assertEqual((inv["licence"]["class"], inv["licence"]["flag"]), ("permissive", None))
        self.assertTrue(prints["coverage"]["complete"])

    def test_a_declared_runnable_file_without_a_code_suffix_is_fingerprinted(self):
        prints = self.prints({
            "package.json": json.dumps({"name": "example", "bin": {"example": "bin/example"}, "main": "lib/start"}),
            "bin/example": "#!/usr/bin/env node\nfunction renderHiddenExampleBanner() { return 1; }\n",
            "lib/start": "function startHiddenExampleServer() { return 2; }\n",
            "notes/plain": "function notADeclaredEntryRoutine() { return 3; }\n"})
        for name in ("renderHiddenExampleBanner", "startHiddenExampleServer"):
            self.assertIn(name, prints["identifiers"])
        self.assertNotIn("notADeclaredEntryRoutine", prints["identifiers"])
        self.assertIn("bin/example", prints["coverage"]["fingerprinted"])
        self.assertTrue(prints["coverage"]["complete"])

    def test_a_declared_runnable_file_that_cannot_be_read_makes_coverage_partial(self):
        prints = self.prints({"package.json": json.dumps({"name": "example", "bin": {"example": "bin/example"}}),
                              "bin/example": "#!/bin/sh\n" + "#" * 400 + "\n"}, "--max-read-bytes", "300")
        self.assertIn({"path": "bin/example", "reason": "unread"}, prints["coverage"]["omitted"])
        self.assertFalse(prints["coverage"]["complete"])

    def test_an_entry_manifest_without_its_declarations_makes_coverage_partial(self):
        declared = json.dumps({"name": "example", "bin": {"example": "bin/example"}, "description": "x" * 400})
        for label, manifest in (("over the read cap", declared), ("not valid JSON", "{\"bin\": ")):
            with self.subTest(label):
                prints = self.prints({"package.json": manifest,
                                      "bin/example": "#!/usr/bin/env node\nfunction hiddenBannerRoutine() {}\n"},
                                     "--max-read-bytes", "300")
                self.assertNotIn("hiddenBannerRoutine", prints["identifiers"])
                self.assertIn({"path": "package.json", "reason": "entry_manifest_unread"},
                              prints["coverage"]["omitted"])
                self.assertFalse(prints["coverage"]["complete"])

    def test_a_lone_surrogate_in_fingerprinted_text_is_replaced(self):
        from intakelib.recreate import acquire_app

        prints = acquire_app.Fingerprints()
        prints.add("bundle.js#src/a.js", "function keepSurrogateNeighbour() { return '\ud800'; }\n", 52)
        doc = prints.as_json()
        self.assertIn("keepSurrogateNeighbour", doc["identifiers"])
        json.dumps(doc, ensure_ascii=False).encode("utf-8")
        self.assertEqual(doc["coverage"]["fingerprinted"], ["bundle.js#src/a.js"])

    def test_xml_dependency_fields_are_read_in_any_order(self):
        inv = self.acquired({
            "main.py": "print(1)\n",
            "pom.xml": ('<project xmlns="http://maven.apache.org/POM/4.0.0"><dependencies><dependency>'
                        "<artifactId>ledger</artifactId><groupId>org.acme</groupId><version>2.0.1</version>"
                        "</dependency><dependency><groupId>org.acme</groupId><artifactId>audit</artifactId>"
                        "</dependency></dependencies></project>\n"),
            "dotnet/Shop.csproj": ('<Project><ItemGroup><PackageReference Version="4.5.6" Include="Acme.Pay" />'
                                   '<PackageReference Include="Acme.Log"><Version>1.0.0</Version></PackageReference>'
                                   "</ItemGroup></Project>\n")})
        rows = {(d["ecosystem"], d["name"], d["spec"]) for d in inv["dependencies"]}
        self.assertEqual(rows, {("maven", "org.acme:ledger", "2.0.1"), ("maven", "org.acme:audit", ""),
                                ("nuget", "Acme.Pay", "4.5.6"), ("nuget", "Acme.Log", "1.0.0")})
        self.assertTrue(inv["coverage"]["complete"])

    def test_fingerprint_memory_is_bounded_and_the_bound_is_reported(self):
        from intakelib.acquire import Skipped
        from intakelib.recreate import acquire_app

        folder = write_files(self.tmp / "many", {f"m{i}.py": f"def distinctName{i}Routine():\n    return {i}\n"
                                                 for i in range(30)})
        with mock.patch.object(acquire_app, "MAX_IDENTIFIERS", 5), mock.patch.object(acquire_app, "MAX_SHINGLES", 5):
            prints = acquire_app.scan_tree(folder, Skipped(), 1 << 20, entry_targets)["fingerprints"]
        self.assertLessEqual(len(prints["identifiers"]), 5)
        self.assertLessEqual(len(prints["shingles"]), 5)
        self.assertTrue(prints["coverage"]["truncated"])
        self.assertFalse(prints["coverage"]["complete"])

    def test_a_shingle_cap_alone_truncates_at_exactly_the_cap(self):
        from intakelib.acquire import Skipped
        from intakelib.recreate import acquire_app

        folder = write_files(self.tmp / "many", {f"m{i}.py": LONG_ROUTINE.format(i=i) for i in range(30)})
        with mock.patch.object(acquire_app, "MAX_SHINGLES", 3):
            prints = acquire_app.scan_tree(folder, Skipped(), 1 << 20, entry_targets)["fingerprints"]
        self.assertEqual(len(prints["shingles"]), 3)
        self.assertIn("distinctName29Routine", prints["identifiers"])
        self.assertTrue(prints["coverage"]["truncated"])

    def test_fingerprint_bytes_have_one_budget(self):
        from intakelib.acquire import Skipped
        from intakelib.recreate import acquire_app

        folder = write_files(self.tmp / "many", {f"m{i}.py": LONG_ROUTINE.format(i=i) for i in range(30)})
        with mock.patch.object(acquire_app, "MAX_FINGERPRINT_BYTES", 200):
            prints = acquire_app.scan_tree(folder, Skipped(), 1 << 20, entry_targets)["fingerprints"]
        used = sum(len(s.encode()) for s in prints["identifiers"] + prints["shingles"])
        self.assertGreater(used, 0)
        self.assertLessEqual(used, 200)
        self.assertTrue(prints["coverage"]["truncated"])

    def test_code_over_the_gate2_read_limit_is_an_omission(self):
        from intakelib.acquire import Skipped
        from intakelib.recreate import acquire_app, gate2

        big = LONG_ROUTINE.format(i=1)
        folder = write_files(self.tmp / "limit", {"big.py": big, "small.py": "def smallRoutine():\n    return 2\n"})
        with mock.patch.object(gate2, "REFERENCE_LIMIT", len(big.encode()) - 1):
            prints = acquire_app.scan_tree(folder, Skipped(), 1 << 20, entry_targets)["fingerprints"]
        self.assertEqual(prints["coverage"]["omitted"], [{"path": "big.py", "reason": "over_reference_limit"}])
        self.assertEqual(prints["coverage"]["fingerprinted"], ["small.py"])
        self.assertFalse(prints["coverage"]["complete"])
        self.assertNotIn("distinctName1Routine", prints["identifiers"])

    def test_code_over_the_fingerprint_text_budget_is_refused_with_a_message(self):
        folder = write_files(self.tmp / "many", {f"m{i}.py": LONG_ROUTINE.format(i=i) for i in range(30)})
        shim = write_files(self.tmp / "shim", {"patched.py": (
            "import runpy, sys\n"
            f"sys.path.insert(0, {str(INTAKE_SCRIPTS)!r})\n"
            "from intakelib.recreate import acquire_app\n"
            "acquire_app.MAX_TOKEN_TEXT = 500\n"
            f"runpy.run_path({str(RECREATE)!r}, run_name='__main__')\n")}) / "patched.py"
        r = self.run_recreate("acquire", str(folder), script=shim)
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertIn("ACQ-04", r.stderr)
        self.assertIn("500", r.stderr)
        self.assertFalse((Path(json.loads(r.stdout)["task_dir"]) / "inventory.json").exists())

    def test_a_compound_declaration_takes_the_class_of_its_operators(self):
        cases = {"MIT AND GPL-3.0-only": ("copyleft", "copyleft"),
                 "(MIT OR GPL-3.0-only)": ("permissive", None),
                 "MIT AND LicenseRef-Acme": ("none", "unknown-licence"),
                 "Apache-2.0 WITH LLVM-exception": ("permissive", None),
                 "MIT AND (": ("none", "unknown-licence"),
                 "MIT-Acme-Internal": ("none", "unknown-licence"),
                 "GPLv3-custom": ("none", "unknown-licence"),
                 "Apache-2.0 WITH Acme-anything": ("none", "unknown-licence"),
                 "GPL-3.0-or-later": ("copyleft", "copyleft"),
                 "bsd-3-clause OR MIT-0": ("permissive", None)}
        for value, (cls, flag) in cases.items():
            with self.subTest(value=value):
                lic = self.acquired({"main.py": "print(1)\n",
                                     "package.json": json.dumps({"name": "x", "license": value})})["licence"]
                self.assertEqual((lic["class"], lic["flag"]), (cls, flag))
                self.assertEqual(lic["files"][0]["spdx"], value)
            shutil.rmtree(self.tmp / "app")

    def test_vendored_licences_and_manifests_are_scanned(self):
        inv = self.acquired({"main.py": "print(1)\n", "LICENSE": MIT, "vendor/lib/LICENSE": GPL,
                             "vendor/lib/package.json": json.dumps({"name": "lib", "dependencies": {"leftpad": "1"}}),
                             "vendor/lib/NOTICE": "Includes software by Fixture.\n"})
        self.assertEqual(inv["licence"]["class"], "copyleft")
        self.assertIn("vendor/lib/LICENSE", [f["path"] for f in inv["licence"]["files"]])
        self.assertIn("vendor/lib/NOTICE", inv["licence"]["notices"])
        self.assertIn(("vendor/lib/package.json", "leftpad"), {(d["manifest"], d["name"]) for d in inv["dependencies"]})
        self.assertEqual(next(f for f in inv["files"] if f["path"] == "vendor/lib/LICENSE")["role"], "vendor")

    def test_a_broken_manifest_makes_coverage_partial(self):
        inv = self.acquired({"main.py": "print(1)\n", "package.json": "{not json", "Cargo.toml": "[package\n"})
        self.assertFalse(inv["coverage"]["complete"])
        self.assertEqual([e["path"] for e in inv["coverage"]["manifest_errors"]], ["Cargo.toml", "package.json"])
        self.assertEqual(self.schema_errors(inv, "app-inventory"), [])

    def test_a_broken_xml_manifest_makes_coverage_partial(self):
        entity = '<?xml version="1.0"?><!DOCTYPE p [<!ENTITY a "aaaa">]><Project>&a;</Project>\n'
        inv = self.acquired({"main.py": "print(1)\n", "pom.xml": "<project><dependencies>\n",
                             "dotnet/Shop.csproj": entity, "ok/Good.csproj": "<Project></Project>\n"})
        self.assertFalse(inv["coverage"]["complete"])
        self.assertEqual([e["path"] for e in inv["coverage"]["manifest_errors"]], ["dotnet/Shop.csproj", "pom.xml"])

    def test_every_manifest_is_listed_whatever_its_role(self):
        inv = self.acquired({"main.py": "print(1)\n", "vendor/lib/package.json": json.dumps({"name": "lib"}),
                             "dist/package.json": json.dumps({"name": "built"}), "package.json": "{}"})
        self.assertEqual(inv["manifests"], ["dist/package.json", "package.json", "vendor/lib/package.json"])
        roles = {f["path"]: f["role"] for f in inv["files"]}
        self.assertEqual((roles["vendor/lib/package.json"], roles["dist/package.json"]), ("vendor", "generated"))

    def test_a_large_manifest_keeps_its_licence(self):
        body = json.dumps({"name": "x", "description": "d" * (300 * 1024), "license": "GPL-3.0-only"})
        inv = self.acquired({"main.py": "print(1)\n", "package.json": body})
        self.assertEqual(inv["licence"]["class"], "copyleft")


class TaskRecordTest(RecreateTestCase):
    ORIGIN = "https://shop.example.invalid"

    def recorded_phase(self, c: Path) -> str:
        from intakelib.recreate import authority, state
        t = state.load(str(c))
        return json.loads(authority.check(t, c / "task.json"))["phase"]

    def task_dir(self, r: subprocess.CompletedProcess) -> Path:
        return Path(json.loads(r.stdout)["task_dir"])

    def test_each_source_kind_records_the_task_file(self):
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        archive = self.tmp / "app.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            zf.writestr("app/main.py", "print(1)\n")
        git_repo(self.tmp / "repo", {"main.py": "print(1)\n"})
        for source in ([str(folder)], [str(archive)], [(self.tmp / "repo").as_uri()],
                       [self.ORIGIN, "--web", "--allow-origin", self.ORIGIN]):
            r = self.run_recreate("acquire", *source)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(self.recorded_phase(self.task_dir(r)), "acquired", source)

    def test_a_refused_source_records_the_task_file(self):
        src = write_files(self.tmp / "many", {f"f{i}.py": "x=1\n" for i in range(5)})
        r = self.run_recreate("acquire", str(src), "--max-files", "3")
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual(self.recorded_phase(self.task_dir(r)), "refused")

    def test_a_failed_acquisition_records_the_task_file(self):
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n", "img\nname.png": PNG})
        self.assertEqual(self.run_recreate("acquire", str(folder)).returncode, 1)
        task_dir = next((self.state / "app-recreate" / "contaminated").iterdir())
        self.assertEqual(self.recorded_phase(task_dir), "failed")

    def test_an_unexpected_fetch_error_records_a_failed_task_and_no_source(self):
        from intakelib.acquire import Caps
        from intakelib.recreate import acquire_app, cmd_acquire, state
        from intakelib.task import TaskError

        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        src = acquire_app.parse(str(folder), None)
        t = state.create(self.state / "app-recreate")
        cmd_acquire.record_task(t)
        caps = Caps(total_bytes=10 ** 6, files=10, file_bytes=10 ** 5, depth=8)
        for error in (subprocess.TimeoutExpired(["git"], 1), ValueError("bad record"), EOFError()):
            with self.subTest(error=type(error).__name__):
                with mock.patch.object(acquire_app, "fetch", side_effect=error), self.assertRaises(TaskError):
                    cmd_acquire._fetch(t, src, caps)
                self.assertEqual(self.recorded_phase(t.c), "failed")
                self.assertEqual(quarantine_files(t.c), [])

    def test_a_fetch_error_names_the_full_path_of_the_missing_file(self):
        from intakelib.acquire import Caps
        from intakelib.recreate import acquire_app, cmd_acquire, state
        from intakelib.task import TaskError

        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        src = acquire_app.parse(str(folder), None)
        t = state.create(self.state / "app-recreate")
        cmd_acquire.record_task(t)
        caps = Caps(total_bytes=10 ** 6, files=10, file_bytes=10 ** 5, depth=8)
        rel = "quarantine/.staging/repo/.git/objects/b9/" + "d" * 120 + "/tmp_obj_Kx9a2b"
        missing = FileNotFoundError(2, "No such file or directory", str(t.c / rel))
        with mock.patch.object(acquire_app, "fetch", side_effect=missing), self.assertRaises(TaskError) as caught:
            cmd_acquire._fetch(t, src, caps)
        message = str(caught.exception)
        self.assertIn(rel, message)
        self.assertIn(str(t.c), message)
        self.assertNotIn("[cut]", message)

    def test_capabilities_records_the_task_file_again(self):
        folder = write_files(self.tmp / "app", {"main.py": "print(1)\n"})
        c = Path(self.ok("acquire", str(folder))["task_dir"])
        r = self.run_recreate("capabilities", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.recorded_phase(c), "capabilities")


SYNTHETIC = {"ANTHROPIC" + "_API_KEY": "synthetic", "RECREATE_PROBE_API_KEY": "synthetic", "RECREATE_PROBE_SECRET_TOKEN": "synthetic"}
SPY_WARM = (
    "import json, os, subprocess, sys\n"
    "seen = []\n"
    "class Spy(subprocess.Popen):\n"
    "    def __init__(self, *args, **kwargs):\n"
    "        env = kwargs.get('env')\n"
    "        seen.append(sorted(os.environ if env is None else env))\n"
    "        super().__init__(*args, **kwargs)\n"
    "subprocess.Popen = Spy\n"
    "sys.path.insert(0, sys.argv[1])\n"
    "import base\n"
    "print(json.dumps({'parent': sorted(os.environ), 'children': seen}))\n"
)
SPY_RUN = (
    "import json, os, sys\n"
    "sys.path.insert(0, sys.argv[1])\n"
    "import base\n"
    "case = base.RecreateTestCase()\n"
    "case.setUp()\n"
    "try:\n"
    "    script = case.tmp / 'names.py'\n"
    "    script.write_text('import json, os\\nprint(json.dumps(sorted(os.environ)))\\n')\n"
    "    r = case.run_recreate(script=script)\n"
    "finally:\n"
    "    case.doCleanups()\n"
    "print(json.dumps({'parent': sorted(os.environ), 'children': [json.loads(r.stdout)]}))\n"
)


class GuardedEnviron(dict):
    def __getitem__(self, key):
        if key in SYNTHETIC:
            raise AssertionError("the harness read the value of an API key")
        return super().__getitem__(key)

    def get(self, key, default=None):
        return self[key] if key in self else default

    def items(self):
        raise AssertionError("the harness read every value")

    def values(self):
        raise AssertionError("the harness read every value")

    def copy(self):
        raise AssertionError("the harness copied every value")


class HarnessEnvironmentTest(unittest.TestCase):
    PROBE = "RECREATE_PROBE_API_KEY"
    longMessage = False

    def test_the_harness_reads_names_before_values(self):
        import base

        folder = Path(self.enterContext(base.tempfile.TemporaryDirectory()))
        guarded = GuardedEnviron({"PATH": os.defpath, "HOME": str(folder), "LANG": "C", **SYNTHETIC})
        with mock.patch.object(os, "environ", guarded):
            kept = set(base.allowed_values())
            base.git(folder, "init", "--quiet")
        self.assertTrue(kept == {"HOME", "LANG", "PATH"}, "the filter kept a wrong set of names")
        self.assertTrue((folder / ".git").is_dir(), "git init made no repository")

    def names_seen(self, code: str) -> dict:
        import base

        env = {**base.allowed_values(), **SYNTHETIC}
        r = subprocess.run([sys.executable, "-B", "-c", code, str(Path(base.__file__).parent)],
                           env=env, capture_output=True, text=True, timeout=120)
        self.assertTrue(r.returncode == 0, "the spy process failed")
        seen = json.loads(r.stdout.splitlines()[-1])
        self.assertTrue(set(SYNTHETIC) <= set(seen["parent"]), "the spy process lost a synthetic name")
        self.assertTrue(seen["children"], "the spy saw no child process")
        return seen

    def assert_no_credential_name(self, names: list[str]) -> None:
        self.assertTrue(set(SYNTHETIC).isdisjoint(names), "a child got a credential name")
        self.assertTrue("PATH" in names, "a child lost PATH")

    def test_the_warm_child_gets_no_api_key_name(self):
        for names in self.names_seen(SPY_WARM)["children"]:
            self.assert_no_credential_name(names)

    def test_a_recreate_child_gets_no_api_key_name(self):
        self.assert_no_credential_name(self.names_seen(SPY_RUN)["children"][0])

    def test_the_harness_never_reads_an_api_key_value(self):
        os.environ[self.PROBE] = "synthetic"
        self.addCleanup(os.environ.pop, self.PROBE, None)
        case = RecreateTestCase()
        case.setUp()
        try:
            self.assertFalse(self.PROBE in case._saved_env, "the saved environment holds a credential name")
            self.assertFalse(self.PROBE in case.child_env(), "the child environment holds a credential name")
        finally:
            case.doCleanups()
        self.assertTrue(os.environ.get(self.PROBE) == "synthetic", "the cleanup changed a credential variable")


if __name__ == "__main__":
    unittest.main()
