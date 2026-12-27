# Script: render

`render.py` makes 1 HTML page or 1 PDF from 1 Markdown or LaTeX file. It uses only the Python 3.10+ standard library and calls `pandoc`.

## Set up

Save the first code block as `render.py` in a temporary folder outside the project. To run the tests, save the second block as `test_render.py` in the same folder.

## Run

```sh
python3 render.py [options] '<document>'
```

Keep the single quotes. `SKILL.md` step 3 says how to write a path that contains one.

| Option | Meaning |
|---|---|
| `--to html` or `--to pdf` | Result format. Default: `html` |
| `--origin trusted` | The user wrote the file or vouches for it. Default: `untrusted` |
| `--engine <name>` | Pick `pdflatex`, `xelatex` or `lualatex`. Default: the first one found, in that order |
| `--open` | Show the result in the desktop's default application |
| `--replace` | Overwrite a file that already has the result's name |
| `--tex-risk-accepted` | The user agreed to a PDF from an untrusted file |
| `--unrestricted-accepted` | The user agreed to go on without pandoc's `--sandbox` |

The last 3 options record an answer. Never add one on your own initiative to get past a refusal.

## Exit codes

| Code | Meaning | Next step |
|---|---|---|
| 0 | The file exists. Its path follows `CREATED:` | Report the path and each `WARNING:` line |
| 2 | Wrong option | Correct the call |
| 10 | No working `pandoc` | Report it with the installation link. Stop |
| 11 | No TeX engine | Report it and offer HTML |
| 12 | The document is absent or is not Markdown or LaTeX | Report it |
| 13 | The conversion failed | Report the printed error. No new file exists |
| 14 | The user must agree to a risk first | Relay the printed risk and wait |
| 15 | The result's name is taken | See "Existing files" in `SKILL.md` |
| 16 | The page would run code when opened | Report it. The page was discarded |

A failed run leaves an older copy as it was. The script builds in a temporary folder beside the document, moves the finished file into place, and removes the folder.

## Program

```python
import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from html.parser import HTMLParser
from pathlib import Path

INSTALL_PAGE = "https://pandoc.org/installing.html"
FORMATS = {
    ".md": "markdown",
    ".markdown": "markdown",
    ".mdown": "markdown",
    ".mkd": "markdown",
    ".tex": "latex",
    ".latex": "latex",
}
ENGINES = ("pdflatex", "xelatex", "lualatex")
SANDBOX_SINCE = (2, 15)

NO_CONVERTER = 10
NO_ENGINE = 11
BAD_INPUT = 12
FAILED = 13
NEEDS_AGREEMENT = 14
NAME_TAKEN = 15
ACTIVE_PAGE = 16


class Stop(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


class PageScan(HTMLParser):
    def __init__(self):
        super().__init__()
        self.active = set()
        self.warnings = set()

    def handle_starttag(self, tag, attrs):
        if tag == "script":
            self.active.add("a script element")
        if tag in ("iframe", "object", "embed"):
            self.warnings.add(f"The page embeds other content with <{tag}>.")
        for name, value in attrs:
            if name.startswith("on"):
                self.active.add(f"an {name} handler")
            if name in ("href", "xlink:href"):
                target = re.sub(r"[\x00-\x20]", "", value or "").lower()
                if target.startswith(("javascript:", "vbscript:", "data:")):
                    self.warnings.add(
                        "The page has a link that can run code. Do not click it: "
                        + ascii(target[:60])
                    )


def converter_version():
    program = shutil.which("pandoc")
    if program:
        try:
            result = subprocess.run(
                [program, "--version"], capture_output=True, text=True, errors="replace"
            )
        except OSError:
            result = None
        if result and result.returncode == 0:
            match = re.search(r"(\d+)\.(\d+)", result.stdout)
            version = (int(match[1]), int(match[2])) if match else (0, 0)
            return program, version
    raise Stop(
        NO_CONVERTER,
        f"pandoc is not available. Nothing was rendered. Installation: {INSTALL_PAGE}",
    )


def find_engine(wanted):
    for name in (wanted,) if wanted else ENGINES:
        if shutil.which(name):
            return name
    raise Stop(
        NO_ENGINE,
        f"No PDF was made: {wanted or 'a TeX engine'} is not available. "
        "An HTML page is possible.",
    )


def build_command(program, version, args, document, source, engine, result):
    command = [program, "--standalone"]
    if args.origin == "untrusted":
        if version >= SANDBOX_SINCE:
            command.append("--sandbox")
        elif not args.unrestricted_accepted:
            raise Stop(
                NEEDS_AGREEMENT,
                "This pandoc is older than 2.15 and has no --sandbox option. "
                "An untrusted document could make it read other local files.",
            )
        if source == "markdown":
            raw = "raw_tex" if engine else "raw_html"
            source += f"-{raw}-raw_attribute"
    if engine:
        command.append(f"--pdf-engine={engine}")
    return command + ["--from", source, "--output", str(result), str(document)]


def convert(command, document, result):
    done = subprocess.run(
        command,
        cwd=document.parent,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        errors="replace",
    )
    if done.returncode != 0:
        raise Stop(FAILED, f"pandoc failed ({done.returncode}): {done.stderr.strip()}")
    if not result.is_file() or result.stat().st_size == 0:
        raise Stop(FAILED, "pandoc reported success but wrote no content.")
    if done.stderr.strip():
        print(f"WARNING: {done.stderr.strip()}")


def check_page(result):
    scan = PageScan()
    scan.feed(result.read_text(encoding="utf-8", errors="replace"))
    scan.close()
    if scan.active:
        raise Stop(
            ACTIVE_PAGE,
            "The page was discarded. It contains " + ", ".join(sorted(scan.active)) + ".",
        )
    for warning in sorted(scan.warnings):
        print(f"WARNING: {warning}")


def show(path):
    opener = None
    if sys.platform == "darwin":
        opener = shutil.which("open")
    elif sys.platform.startswith("linux") and (
        os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
    ):
        opener = shutil.which("xdg-open")
    if opener:
        done = subprocess.run([opener, str(path)], capture_output=True)
        if done.returncode == 0:
            print("OPENED")
            return
    print(f"NOT OPENED: open this file by hand: {path}")


def render(args):
    program, version = converter_version()
    document = Path(os.path.abspath(args.document))
    if not document.is_file():
        raise Stop(BAD_INPUT, f"The document does not exist: {document}")
    source = FORMATS.get(document.suffix.lower())
    if source is None:
        raise Stop(BAD_INPUT, f"Not a Markdown or LaTeX file name: {document.name}")
    engine = find_engine(args.engine) if args.to == "pdf" else None
    if engine and args.origin == "untrusted" and not args.tex_risk_accepted:
        raise Stop(
            NEEDS_AGREEMENT,
            "TeX commands in this document, also in its formulas, can copy local "
            "files into the PDF. --sandbox does not stop the TeX engine. "
            "An HTML page is the safer choice.",
        )
    target = document.with_suffix(f".{args.to}")
    if os.path.lexists(target) and not args.replace:
        raise Stop(NAME_TAKEN, f"A file with this name exists: {target}")
    with tempfile.TemporaryDirectory(prefix="render-", dir=document.parent) as folder:
        result = Path(folder) / target.name
        command = build_command(
            program, version, args, document, source, engine, result
        )
        convert(command, document, result)
        if args.origin == "untrusted" and args.to == "html":
            check_page(result)
        os.replace(result, target)
    print(f"CREATED: {target}")
    if args.open:
        show(target)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("document")
    parser.add_argument("--to", choices=("html", "pdf"), default="html")
    parser.add_argument("--origin", choices=("trusted", "untrusted"), default="untrusted")
    parser.add_argument("--engine", choices=ENGINES)
    parser.add_argument("--open", action="store_true")
    parser.add_argument("--replace", action="store_true")
    parser.add_argument("--tex-risk-accepted", action="store_true")
    parser.add_argument("--unrestricted-accepted", action="store_true")
    try:
        render(parser.parse_args())
    except Stop as stop:
        print(f"STOPPED: {stop}", file=sys.stderr)
        return stop.code
    except OSError as error:
        print(f"STOPPED: {error}", file=sys.stderr)
        return FAILED
    return 0


if __name__ == "__main__":
    sys.exit(main())
```

## Tests

The tests put stand-ins for `pandoc`, the TeX engines, the openers and 2 package managers on `PATH`. They check the calls and the decisions of `render.py`, not the behavior of a real pandoc.

```python
import html
import importlib.util
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).resolve().parent / "render.py"

STUB = """#!{python}
import html, json, os, sys
from pathlib import Path
name = Path(sys.argv[0]).name
args = sys.argv[1:]
with open(os.environ["CALLS"], "a") as log:
    log.write(json.dumps([name] + args) + "\\n")
if name != "pandoc":
    sys.exit(0)
if args == ["--version"]:
    print("pandoc " + os.environ["PANDOC_VERSION"])
    sys.exit(0)
if os.environ.get("PANDOC_FAIL"):
    print("bad input at line 3", file=sys.stderr)
    sys.exit(64)
text = Path(args[-1]).read_text()
source = args[args.index("--from") + 1]
if "-raw_html" in source and not os.environ.get("PANDOC_LEAKS"):
    text = html.escape(text)
Path(args[args.index("--output") + 1]).write_text("<html><body>" + text + "</body></html>")
"""


class RenderTest(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        root = Path(holder.name).resolve()
        self.bin = root / "bin"
        self.docs = root / "docs"
        self.bin.mkdir()
        self.docs.mkdir()
        self.log = root / "calls"
        self.env = {
            "PATH": str(self.bin),
            "CALLS": str(self.log),
            "PANDOC_VERSION": "3.1.9",
            "DISPLAY": ":0",
        }
        for name in ("pandoc", "open", "xdg-open", "brew", "apt-get"):
            self.add_program(name)

    def add_program(self, name):
        path = self.bin / name
        path.write_text(STUB.replace("{python}", sys.executable))
        path.chmod(0o755)

    def document(self, name, text="# Title\n"):
        path = self.docs / name
        path.write_text(text)
        return path

    def run_script(self, *args):
        return subprocess.run(
            [sys.executable, str(SCRIPT), *map(str, args)],
            env=self.env,
            capture_output=True,
            text=True,
        )

    def calls(self, name=None):
        lines = self.log.read_text().splitlines() if self.log.exists() else []
        calls = [json.loads(line) for line in lines]
        return [call for call in calls if name in (None, call[0])]

    def names(self):
        return sorted(path.name for path in self.docs.iterdir())

    @unittest.skipUnless(sys.platform in ("darwin", "linux"), "needs a known opener")
    def test_t1_trusted_page_is_made_and_opened(self):
        source = self.document("tidal-energy.md", "# Tides\n")
        done = self.run_script("--origin", "trusted", "--open", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        page = self.docs / "tidal-energy.html"
        self.assertIn("# Tides", page.read_text())
        self.assertEqual(source.read_text(), "# Tides\n")
        self.assertEqual(self.names(), ["tidal-energy.html", "tidal-energy.md"])
        self.assertEqual(self.calls()[0], ["pandoc", "--version"])
        command = self.calls("pandoc")[1]
        self.assertIn("--standalone", command)
        self.assertNotIn("--sandbox", command)
        opener = "open" if sys.platform == "darwin" else "xdg-open"
        self.assertEqual(self.calls(opener), [[opener, str(page)]])

    def test_t2_pdf_without_engine(self):
        source = self.document("bee-census.md")
        done = self.run_script("--to", "pdf", "--origin", "trusted", source)
        self.assertEqual(done.returncode, 11)
        self.assertIn("HTML page is possible", done.stderr)
        self.assertEqual(self.names(), ["bee-census.md"])

    def test_t3_no_converter_runs_nothing(self):
        (self.bin / "pandoc").unlink()
        source = self.document("soil-survey.md")
        done = self.run_script(source)
        self.assertEqual(done.returncode, 10)
        self.assertIn("https://pandoc.org/installing.html", done.stderr)
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.names(), ["soil-survey.md"])

    def test_t4_script_from_the_web_is_inert(self):
        source = self.document("web.md", "<script>alert(1)</script>\n")
        done = self.run_script(source)
        self.assertEqual(done.returncode, 0, done.stderr)
        command = self.calls("pandoc")[1]
        self.assertIn("--sandbox", command)
        self.assertIn("markdown-raw_html-raw_attribute", command)
        page = (self.docs / "web.html").read_text()
        self.assertNotIn("<script", page)
        self.assertIn(html.escape("<script>"), page)

    def test_page_with_active_content_is_discarded(self):
        self.env["PANDOC_LEAKS"] = "1"
        for text in ("<script>alert(1)</script>", "<p onclick='alert(1)'>x</p>"):
            with self.subTest(text=text):
                done = self.run_script(self.document("web.md", text))
                self.assertEqual(done.returncode, 16)
                self.assertEqual(self.names(), ["web.md"])

    def test_script_link_gives_a_warning(self):
        self.env["PANDOC_LEAKS"] = "1"
        source = self.document("web.md", "<a href='java&#10;script:alert(1)'>x</a>")
        done = self.run_script(source)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("link that can run code", done.stdout)

    def test_t5_untrusted_pdf_waits_for_agreement(self):
        self.add_program("xelatex")
        source = self.document("stranger.tex")
        done = self.run_script("--to", "pdf", source)
        self.assertEqual(done.returncode, 14)
        self.assertIn("local files", done.stderr)
        self.assertEqual(self.names(), ["stranger.tex"])
        self.assertEqual(self.calls("pandoc"), [["pandoc", "--version"]])
        done = self.run_script("--to", "pdf", "--tex-risk-accepted", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        command = self.calls("pandoc")[-1]
        self.assertIn("--sandbox", command)
        self.assertIn("--pdf-engine=xelatex", command)
        self.assertIn("latex", command)
        self.assertEqual(self.names(), ["stranger.pdf", "stranger.tex"])

    def test_trusted_pdf_is_made_without_limits(self):
        self.add_program("lualatex")
        source = self.document("report.md")
        done = self.run_script("--to", "pdf", "--origin", "trusted", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        command = self.calls("pandoc")[1]
        self.assertIn("--pdf-engine=lualatex", command)
        self.assertEqual(command[command.index("--from") + 1], "markdown")
        self.assertNotIn("--sandbox", command)
        self.assertEqual(self.names(), ["report.md", "report.pdf"])

    def test_untrusted_markdown_pdf_turns_raw_tex_off(self):
        self.add_program("pdflatex")
        source = self.document("web.md")
        done = self.run_script("--to", "pdf", "--tex-risk-accepted", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("markdown-raw_tex-raw_attribute", self.calls("pandoc")[1])

    def test_t6_special_names_stay_whole(self):
        for stem in ("river levels 2031", "-o x; $(id) 'q'"):
            with self.subTest(stem=stem):
                source = self.document(f"{stem}.md")
                done = self.run_script(source)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertTrue((self.docs / f"{stem}.html").is_file())
                self.assertEqual(self.calls("pandoc")[-1][-1], str(source))
        self.assertEqual(len(self.names()), 4)

    def test_missing_document_starts_no_conversion(self):
        done = self.run_script(self.docs / "gone.md")
        self.assertEqual(done.returncode, 12)
        self.assertEqual(self.calls("pandoc"), [["pandoc", "--version"]])

    def test_failure_keeps_the_older_copy(self):
        source = self.document("notes.md")
        page = self.document("notes.html", "older")
        self.env["PANDOC_FAIL"] = "1"
        done = self.run_script("--replace", source)
        self.assertEqual(done.returncode, 13)
        self.assertIn("bad input at line 3", done.stderr)
        self.assertNotIn("CREATED", done.stdout)
        self.assertEqual(page.read_text(), "older")
        self.assertEqual(self.names(), ["notes.html", "notes.md"])

    def test_old_converter_needs_agreement(self):
        self.env["PANDOC_VERSION"] = "2.14.2"
        source = self.document("web.md")
        done = self.run_script(source)
        self.assertEqual(done.returncode, 14)
        self.assertEqual(self.names(), ["web.md"])
        done = self.run_script("--unrestricted-accepted", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        command = self.calls("pandoc")[-1]
        self.assertNotIn("--sandbox", command)
        self.assertIn("markdown-raw_html-raw_attribute", command)

    def test_existing_file_needs_replace_and_then_shows_new_text(self):
        source = self.document("notes.md", "first")
        self.assertEqual(self.run_script(source).returncode, 0)
        source.write_text("second")
        self.assertEqual(self.run_script(source).returncode, 15)
        page = self.docs / "notes.html"
        self.assertIn("first", page.read_text())
        self.assertEqual(self.run_script("--replace", source).returncode, 0)
        self.assertIn("second", page.read_text())
        self.assertEqual(source.read_text(), "second")

    def test_opener_for_each_system(self):
        spec = importlib.util.spec_from_file_location("render", SCRIPT)
        render = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(render)
        cases = [
            ("darwin", {}, "open"),
            ("linux", {"DISPLAY": ":0"}, "xdg-open"),
            ("linux", {"WAYLAND_DISPLAY": "wayland-0"}, "xdg-open"),
            ("linux", {}, None),
            ("win32", {"DISPLAY": ":0"}, None),
        ]
        for platform, extra, opener in cases:
            with self.subTest(platform=platform, extra=extra):
                self.log.unlink(missing_ok=True)
                env = {"PATH": str(self.bin), "CALLS": str(self.log), **extra}
                output = io.StringIO()
                with mock.patch.dict(os.environ, env, clear=True), mock.patch.object(
                    render.sys, "platform", platform
                ), redirect_stdout(output):
                    render.show(Path("/x/a page.html"))
                expected = [[opener, "/x/a page.html"]] if opener else []
                self.assertEqual(self.calls(), expected)
                if not opener:
                    self.assertIn("/x/a page.html", output.getvalue())


if __name__ == "__main__":
    unittest.main()
```
