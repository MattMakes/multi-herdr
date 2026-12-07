"""Tests for assets/starter.html."""

import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from functools import partial
from pathlib import Path
from unittest.mock import patch

SKILL = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(SKILL / "scripts"))
import check_page  # noqa: E402

STARTER = SKILL / "assets" / "starter.html"

def rule_body(css, selector):
    hit = re.search(r"(?:^|[\s}])" + re.escape(selector) + r"\s*\{([^}]*)\}",
                    css)
    return hit.group(1) if hit else None


def chrome_cannot_run(chrome):
    """Reason the found Chrome cannot run, or None when --version exits 0."""
    argv, timeout = check_page.one_shot([chrome, "--version"])
    try:
        done = subprocess.run(argv, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL, timeout=timeout,
                              check=False)
    except (OSError, subprocess.TimeoutExpired) as err:
        return f"{chrome} --version failed: {err}"
    if done.returncode != 0:
        return f"{chrome} --version exited {done.returncode}"
    return None


def page_sizes_in_pdf(data):
    boxes = re.findall(rb"/MediaBox\s*\[\s*([\d.\s]+)\]", data)
    return [tuple(round(float(v) / 72, 2) for v in box.split()[2:4])
            for box in boxes]


class Starter(unittest.TestCase):
    def setUp(self):
        self.text = STARTER.read_text(encoding="utf-8")
        self.code = re.sub(r"<!--.*?-->", "", self.text, flags=re.S)
        self.css = re.search(r"<style>(.*)</style>", self.code, re.S).group(1)

    def test_checker_passes(self):
        self.assertEqual(check_page.check_page(self.text), ([], (17.0, 11.0), 0))

    def test_file_level_rules(self):
        page = rule_body(self.css, "@page")
        self.assertRegex(page, r"size:\s*var\(--sheet-w\)\s+var\(--sheet-h\)")
        self.assertRegex(page, r"margin:\s*0")
        self.assertRegex(rule_body(self.css, "html"), r"overflow:\s*auto")
        self.assertNotRegex(self.code, r"(?i)<script|<link")
        self.assertNotRegex(self.code, r"(?i)https?://|@import|url\(")
        surface = re.search(r'<main class="sheet"[^>]*>', self.code).group(0)
        self.assertEqual(surface, '<main class="sheet">')

    def test_size_only_on_root(self):
        self.assertEqual(len(re.findall(r"--sheet-[wh]:\s*[\d.]+in",
                                        self.text)), 2)
        sheet = rule_body(self.css, ".sheet")
        self.assertIn("width: var(--sheet-w)", sheet)
        self.assertIn("height: var(--sheet-h)", sheet)

    def test_print_drops_the_desk(self):
        printed = re.search(r"@media print\s*\{(.*)\}\s*$", self.css, re.S)
        self.assertIsNotNone(printed)
        body = printed.group(1)
        for needed in ("background: none", "padding: 0", "box-shadow: none"):
            self.assertIn(needed, body)

    def test_levels_and_voices(self):
        self.assertRegex(rule_body(self.css, ".far"), r"font-size:\s*28pt")
        self.assertRegex(rule_body(self.css, ".far"), r"font-weight:\s*700")
        self.assertRegex(rule_body(self.css, ".near"), r"font-size:\s*11pt")
        self.assertRegex(rule_body(self.css, ".fine"), r"font-size:\s*7pt")
        self.assertIn("italic", rule_body(self.css, ".flavor"))
        self.assertIn("normal", rule_body(self.css, ".mechanic"))
        self.assertIn("italic", rule_body(self.css, ".tuning"))
        self.assertIn("monospace", rule_body(self.css, ".math"))

    def test_tokens(self):
        root = rule_body(self.css, ":root")
        for token in ("--c-text", "--c-sheet", "--c-line", "--c-hot",
                      "--c-fill-a", "--c-fill-b", "--c-fill-c"):
            self.assertIn(token + ":", root)

    def test_head_comment_and_placeholders(self):
        head = self.text.split("</head>")[0]
        self.assertIn("<!--", head)
        self.assertIn("only place", head)
        self.assertIn('class="headline far"', self.text)
        self.assertIn("only then write any text", self.text)
        self.assertRegex(self.text,
                         r'class="dateline">\w+ · \d{4}-\d{2}-\d{2}<')

    def test_shared_names_are_defined(self):
        skill_md = (SKILL / "SKILL.md").read_text(encoding="utf-8")
        for name in (check_page.SIZE_W, check_page.SIZE_H):
            self.assertIn(name + ":", rule_body(self.css, ":root"))
            self.assertIn(f"`{name}`", skill_md)
        self.assertIn(f'<{check_page.SURFACE_TAG} class="'
                      f'{check_page.SURFACE_CLASS}">', self.code)
        parts = (SKILL / "references" / "drawing-parts.md").read_text(
            encoding="utf-8")
        for cls in (check_page.NOTE_CLASS, "plate", "key", "pointer", "edge",
                    "fine", "flavor", "mechanic", "tuning"):
            self.assertIsNotNone(rule_body(self.css, "." + cls), cls)
            self.assertRegex(parts, r'class="[^"]*\b' + cls + r'\b', cls)

    def test_new_size_prints_at_that_size(self):
        bigger = (self.text.replace("--sheet-w: 17in", "--sheet-w: 30in")
                  .replace("--sheet-h: 11in", "--sheet-h: 20in"))
        self.assertEqual(check_page.check_page(bigger), ([], (30.0, 20.0), 0))
        chrome = check_page.find_chrome()
        if chrome is None:
            self.skipTest("no headless Chrome on this machine")
        broken = chrome_cannot_run(chrome)
        if broken:
            self.skipTest(broken)
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "big.html"
            pdf = Path(tmp) / "big.pdf"
            source.write_text(bigger, encoding="utf-8")
            argv, timeout = check_page.one_shot(
                [chrome, "--headless", "--no-pdf-header-footer",
                 f"--print-to-pdf={pdf}", source.as_uri()])
            check_page.run_one_shot(argv, timeout, check=True)
            self.assertEqual(page_sizes_in_pdf(pdf.read_bytes()), [(30.0, 20.0)])


FAKE_CHROME = """#!/bin/sh
for arg in "$@"; do
  case "$arg" in --screenshot=*) /usr/bin/touch "${arg#--screenshot=}" ;; esac
done
echo "$@" > "$(/usr/bin/dirname "$0")/chrome.log"
"""

FAKE_HORCH = """#!/bin/sh
echo "$@" > "$(/usr/bin/dirname "$0")/horch.log"
shift 3
exec "$@"
"""

OLD_HORCH = """#!/bin/sh
exit 2
"""

SHELL_HORCH = """#!/bin/sh
here="$(/usr/bin/dirname "$0")"
echo "$@" >> "$here/horch.log"
if [ "$1 $2" = "browser binary" ]; then echo "$here/headless-shell"; exit 0; fi
shift 3
exec "$@"
"""

FAILING_HORCH = """#!/bin/sh
echo "cannot install the headless shell" >&2
exit 1
"""


def write_stub(folder, name, body):
    stub = folder / name
    stub.write_text(body, encoding="utf-8")
    stub.chmod(0o755)
    return stub


def stub_path(test):
    tmp = tempfile.TemporaryDirectory()
    test.addCleanup(tmp.cleanup)
    folder = Path(tmp.name) / "bin"
    folder.mkdir()
    test.addCleanup(os.environ.__setitem__, "PATH", os.environ["PATH"])
    os.environ["PATH"] = str(folder)
    return folder


def start_when_ready(folder, original, *args, **kwargs):
    proc = original(*args, **kwargs)
    (folder / "wrapper-pid").write_text(str(proc.pid))
    deadline = time.monotonic() + 5
    while not (folder / "ready").exists() and time.monotonic() < deadline:
        time.sleep(0.01)
    if not (folder / "ready").exists():
        proc.kill()
        proc.wait()
        raise RuntimeError("child did not start")
    return proc


def stop_pid(path):
    if path.exists():
        try:
            os.kill(int(path.read_text()), signal.SIGKILL)
        except ProcessLookupError:
            pass


class ChromeProbe(unittest.TestCase):
    def setUp(self):
        self.bin = stub_path(self)

    def test_a_probe_with_horch_runs_behind_run_exclusive(self):
        write_stub(self.bin, "horch", FAKE_HORCH)
        self.assertIsNone(chrome_cannot_run("/usr/bin/true"))
        self.assertEqual((self.bin / "horch.log").read_text().split(),
                         ["browser", "run-exclusive", "--", "/usr/bin/true",
                          "--version"])

    def test_a_horch_without_run_exclusive_fails_the_probe(self):
        write_stub(self.bin, "horch", OLD_HORCH)
        self.assertEqual(chrome_cannot_run("/usr/bin/true"),
                         "/usr/bin/true --version exited 2")

    def test_a_chrome_that_exits_0_can_run(self):
        self.assertIsNone(chrome_cannot_run("/usr/bin/true"))

    def test_a_chrome_that_exits_1_cannot_run(self):
        self.assertEqual(chrome_cannot_run("/usr/bin/false"),
                         "/usr/bin/false --version exited 1")

    def test_a_missing_chrome_cannot_run(self):
        reason = chrome_cannot_run("/nonexistent/chrome")
        self.assertTrue(reason.startswith("/nonexistent/chrome --version failed:"),
                        reason)


class ExclusivePreview(unittest.TestCase):
    def setUp(self):
        self.bin = stub_path(self)
        self.chrome = write_stub(self.bin, "chrome", FAKE_CHROME)
        self.page = self.bin / "page.html"
        self.page.write_text("<main class=sheet></main>", encoding="utf-8")
        self.png = self.bin / "out.png"

    def preview(self):
        return check_page.make_preview(self.page, self.png, (17.0, 11.0))

    def test_horch_on_path_wraps_chrome_in_run_exclusive(self):
        write_stub(self.bin, "horch", FAKE_HORCH)
        self.assertEqual(self.preview(), f"preview: {self.png.resolve()}")
        horch_args = (self.bin / "horch.log").read_text().split()
        self.assertEqual(horch_args[:4],
                         ["browser", "run-exclusive", "--", str(self.chrome)])
        self.assertIn("--disable-features=MacAppCodeSignClone", horch_args)
        self.assertTrue((self.bin / "chrome.log").exists())

    def test_no_horch_runs_chrome_directly(self):
        self.assertEqual(self.preview(), f"preview: {self.png.resolve()}")
        self.assertFalse((self.bin / "horch.log").exists())
        self.assertIn("--headless", (self.bin / "chrome.log").read_text())

    def test_timeout_terminates_wrapper_and_child_before_next_caller(self):
        child = write_stub(self.bin, "child", f"""#!{sys.executable}
import os, signal
from pathlib import Path
root = Path(__file__).parent
(root / 'child-pid').write_text(str(os.getpid()))
(root / 'ready').touch()
signal.pause()
""")
        wrapper = write_stub(self.bin, "wrapper", f"""#!{sys.executable}
import os, signal, subprocess, sys
from pathlib import Path
root = Path(__file__).parent
(root / 'lock').mkdir()
def stop(signum, frame):
    (root / 'term').touch()
    child.terminate()
    child.wait()
    (root / 'lock').rmdir()
    sys.exit(0)
signal.signal(signal.SIGTERM, stop)
child = subprocess.Popen([{str(child)!r}])
signal.pause()
""")
        original = subprocess.Popen
        try:
            with patch.object(check_page.subprocess, "Popen", partial(start_when_ready, self.bin, original)):
                with self.assertRaises(subprocess.TimeoutExpired):
                    check_page.run_one_shot([str(wrapper)], 0.1)
            self.assertTrue((self.bin / "term").exists())
            with self.assertRaises(ProcessLookupError):
                os.kill(int((self.bin / "child-pid").read_text()), 0)
            (self.bin / "lock").mkdir()
        finally:
            stop_pid(self.bin / "child-pid")
            stop_pid(self.bin / "wrapper-pid")

    def test_one_shot_without_horch_keeps_the_chrome_bound(self):
        argv = ["chrome", "--headless"]
        self.assertEqual(check_page.one_shot(argv),
                         (argv, check_page.CHROME_TIMEOUT))

    def test_one_shot_with_horch_wraps_and_extends_the_bound(self):
        argv = ["chrome", "--headless"]
        horch = write_stub(self.bin, "horch", FAKE_HORCH)
        wrapped, timeout = check_page.one_shot(argv)
        self.assertEqual(wrapped,
                         [str(horch), "browser", "run-exclusive", "--", *argv])
        self.assertGreater(timeout, check_page.CHROME_TIMEOUT)


class HeadlessShell(unittest.TestCase):
    def setUp(self):
        self.bin = stub_path(self)
        self.chrome = write_stub(self.bin, "chrome", FAKE_CHROME)
        self.shell = write_stub(self.bin, "headless-shell", FAKE_CHROME)

    def test_horch_browser_binary_comes_before_chrome_on_path(self):
        write_stub(self.bin, "horch", SHELL_HORCH)
        self.assertEqual(check_page.find_chrome(), str(self.shell))

    def test_a_failing_horch_keeps_the_chrome_on_path(self):
        write_stub(self.bin, "horch", FAILING_HORCH)
        self.assertEqual(check_page.find_chrome(), str(self.chrome))

    def test_the_preview_runs_the_headless_shell_behind_run_exclusive(self):
        write_stub(self.bin, "horch", SHELL_HORCH)
        page = self.bin / "page.html"
        page.write_text("<main class=sheet></main>", encoding="utf-8")
        png = self.bin / "out.png"
        check_page.make_preview(page, png, (17.0, 11.0))
        calls = (self.bin / "horch.log").read_text().splitlines()
        self.assertEqual(calls[0], "browser binary")
        self.assertTrue(calls[1].startswith(
            f"browser run-exclusive -- {self.shell} "), calls)


if __name__ == "__main__":
    unittest.main()
