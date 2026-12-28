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
| `--remote-accepted` | The user agreed that the copy loads the remote files in the printed list |

The last 4 options record an answer. Never add one on your own initiative to get past a refusal.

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
| 17 | The document names remote files. The error text lists them | Relay the list and wait |

A failed run leaves an older copy as it was. The script builds in a temporary folder beside the document, moves the finished file into place, and removes the folder.

## Where it looks for pandoc

The script takes the first `pandoc` on `PATH`. When `PATH` has none, it looks in
the usual install folders of the system. It installs nothing, and it looks for no
other program there.

| System | Folders |
|---|---|
| macOS | `/opt/homebrew/bin`, `/usr/local/bin` |
| Linux | `/usr/local/bin`, `/usr/bin`, `~/.local/bin` |
| Windows | `%ProgramFiles%\Pandoc`, `%LOCALAPPDATA%\Pandoc` |

## Remote files

pandoc has no option that stops each remote fetch. `--sandbox` limits what
pandoc reads for HTML, and its manual says that it does not limit the production
of a PDF. pandoc fetches a remote image while it builds a PDF, and a browser
fetches it when it shows an HTML page. The script therefore looks before either
can happen:

- **HTML:** it inspects the finished page in the temporary folder. pandoc
  downloads nothing for a page without `--embed-resources`, and the script never
  passes that option.
- **PDF:** it first converts the document to a trial page with the same reader
  options, inspects that page, and removes it. The TeX engine starts only after
  the inspection.

It looks at every attribute and style rule that makes a browser load a file, not
at links that a reader clicks. A trial page can show an HTML image that the PDF
would leave out, so the script can stop for a file that the PDF does not need.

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
INSTALL_FOLDERS = {
    "darwin": ("/opt/homebrew/bin", "/usr/local/bin",),
    "linux": ("/usr/local/bin", "/usr/bin", "~/.local/bin"),
    "win32": (r"%ProgramFiles%\Pandoc", r"%LOCALAPPDATA%\Pandoc"),
}

NO_CONVERTER = 10
NO_ENGINE = 11
BAD_INPUT = 12
FAILED = 13
NEEDS_AGREEMENT = 14
NAME_TAKEN = 15
ACTIVE_PAGE = 16
REMOTE_FILES = 17

LOADING = {"src", "poster", "background", "data"}
HREF_LOADS = {"base", "feimage", "image", "link", "use"}
REMOTE = re.compile(r"(?!data:)[a-z][a-z0-9+.-]+:|[\\/]{2}", re.I)
REMOTE_IN_TEXT = re.compile(r"(?:(?:https?|ftp|file):|[\\/]{2})[^\s'\"),;]+", re.I)
REFRESH = re.compile(r"[\s\d.]*[;,\s]\s*url\s*=", re.I)
CSS_COMMENT = re.compile(r"/\*.*?\*/", re.S)
CSS_ESCAPE = re.compile(r"\\(?:([0-9a-f]{1,6})\s?|([^\n]))", re.I)


class Stop(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def css_character(match):
    if match[1] is None:
        return match[2]
    code = int(match[1], 16)
    return chr(code) if code <= sys.maxunicode else "\ufffd"


def remote_in_css(text):
    plain = CSS_ESCAPE.sub(css_character, CSS_COMMENT.sub(" ", text))
    return REMOTE_IN_TEXT.findall(plain)


def remote_in_attribute(tag, name, value):
    if name == "style":
        return remote_in_css(value)
    if name == "srcset" or (tag == "meta" and name == "content" and REFRESH.match(value)):
        return REMOTE_IN_TEXT.findall(value)
    if name in LOADING or (name in ("href", "xlink:href") and tag in HREF_LOADS):
        address = re.sub(r"[\x00-\x20]", "", value)
        return [address] if REMOTE.match(address) else []
    return []


class PageScan(HTMLParser):
    def __init__(self):
        super().__init__()
        self.active = set()
        self.warnings = set()
        self.remote = set()
        self.in_style = False

    def handle_endtag(self, tag):
        if tag == "style":
            self.in_style = False

    def handle_data(self, data):
        if self.in_style:
            self.remote.update(remote_in_css(data))

    def scan_inner_page(self, text):
        inner = scan_page(text)
        self.active |= inner.active
        self.warnings |= inner.warnings
        self.remote |= inner.remote

    def handle_starttag(self, tag, attrs):
        self.in_style = tag == "style"
        if tag == "script":
            self.active.add("a script element")
        if tag in ("iframe", "object", "embed"):
            self.warnings.add(f"The page embeds other content with <{tag}>.")
        for name, value in attrs:
            self.remote.update(remote_in_attribute(tag, name, value or ""))
            if name == "srcdoc":
                self.scan_inner_page(value or "")
            if name.startswith("on"):
                self.active.add(f"an {name} handler")
            if name in ("href", "xlink:href"):
                target = re.sub(r"[\x00-\x20]", "", value or "").lower()
                if target.startswith(("javascript:", "vbscript:", "data:")):
                    self.warnings.add(
                        "The page has a link that can run code. Do not click it: "
                        + ascii(target[:60])
                    )


def scan_page(text):
    scan = PageScan()
    scan.feed(text)
    scan.close()
    return scan


def find_converter():
    folders = [
        os.path.expandvars(os.path.expanduser(folder))
        for folder in INSTALL_FOLDERS.get(sys.platform, ())
    ]
    return shutil.which("pandoc") or shutil.which("pandoc", path=os.pathsep.join(folders))


def converter_version():
    program = find_converter()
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
        "No working pandoc on PATH or in the usual install folders. "
        f"Nothing was rendered. Installation: {INSTALL_PAGE}",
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


def build_command(program, version, args, document, source, engine, result, trial=False):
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
    if trial:
        command += ["--to", "html"]
    elif engine:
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
    return done.stderr.strip()


def read_page(result):
    return scan_page(result.read_text(encoding="utf-8", errors="replace"))


def stop_for_remote_files(scan, args):
    if scan.remote and not args.remote_accepted:
        raise Stop(
            REMOTE_FILES,
            "The document names remote files, and the copy would load them: "
            + ", ".join(ascii(address[:200]) for address in sorted(scan.remote)),
        )


def check_page(result, args):
    scan = read_page(result)
    active = ", ".join(sorted(scan.active))
    if active and args.origin == "untrusted":
        raise Stop(ACTIVE_PAGE, f"The page was discarded. It contains {active}.")
    stop_for_remote_files(scan, args)
    if active:
        print(f"WARNING: The page contains {active}, which can load remote files.")
    if args.origin == "untrusted":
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
        parts = (program, version, args, document, source, engine)
        if engine and not args.remote_accepted:
            trial = Path(folder) / "trial.html"
            convert(build_command(*parts, trial, trial=True), document, trial)
            stop_for_remote_files(read_page(trial), args)
        warning = convert(build_command(*parts, result), document, result)
        if warning:
            print(f"WARNING: {warning}")
        if not engine:
            check_page(result, args)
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
    parser.add_argument("--remote-accepted", action="store_true")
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
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).resolve().parent / "render.py"

STUB = """#!{python}
import html, json, os, re, sys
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
text = re.sub(r"!\\[[^]]*\\]\\(([^)]+)\\)", r'<img src="\\1">', text)
Path(args[args.index("--output") + 1]).write_text("<html><body>" + text + "</body></html>")
"""


def load_render():
    spec = importlib.util.spec_from_file_location("render", SCRIPT)
    render = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(render)
    return render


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

    def run_with_folders(self, folders, *args):
        render = load_render()
        errors = io.StringIO()
        with (
            mock.patch.dict(os.environ, self.env, clear=True),
            mock.patch.object(render, "INSTALL_FOLDERS", folders),
            mock.patch.object(sys, "argv", ["render.py", *map(str, args)]),
            redirect_stdout(io.StringIO()),
            redirect_stderr(errors),
        ):
            return render.main(), errors.getvalue()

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
        code, errors = self.run_with_folders({}, source)
        self.assertEqual(code, 10)
        self.assertIn("https://pandoc.org/installing.html", errors)
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.names(), ["soil-survey.md"])

    def test_converter_outside_path_is_found_in_an_install_folder(self):
        programs = self.bin.parent / "programs"
        programs.mkdir()
        (self.bin / "pandoc").rename(programs / "pandoc")
        self.env["HOME"] = str(self.bin.parent)
        folders = {sys.platform: ("/no/such/folder", "~/programs")}
        code, errors = self.run_with_folders(folders, self.document("soil-survey.md"))
        self.assertEqual(code, 0, errors)
        self.assertEqual(self.names(), ["soil-survey.html", "soil-survey.md"])

    def test_converter_of_homebrew_on_apple_silicon_is_found(self):
        render = load_render()

        def only_in_homebrew(name, path=""):
            folder = "/opt/homebrew/bin"
            return f"{folder}/{name}" if folder in path.split(os.pathsep) else None

        with (
            mock.patch.object(render.sys, "platform", "darwin"),
            mock.patch.object(render.shutil, "which", only_in_homebrew),
        ):
            self.assertEqual(render.find_converter(), "/opt/homebrew/bin/pandoc")

    def test_converter_on_path_wins_over_an_install_folder(self):
        programs = self.bin.parent / "programs"
        programs.mkdir()
        (programs / "pandoc").write_text("#!/bin/sh\nexit 1\n")
        (programs / "pandoc").chmod(0o755)
        folders = {sys.platform: (str(programs),)}
        code, errors = self.run_with_folders(folders, self.document("soil-survey.md"))
        self.assertEqual(code, 0, errors)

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
        trial, command = self.calls("pandoc")[1:]
        self.assertNotIn("--pdf-engine=lualatex", trial)
        self.assertIn("--pdf-engine=lualatex", command)
        self.assertEqual(command[command.index("--from") + 1], "markdown")
        self.assertNotIn("--sandbox", command)
        self.assertEqual(self.names(), ["report.md", "report.pdf"])

    def test_untrusted_markdown_pdf_turns_raw_tex_off(self):
        self.add_program("pdflatex")
        source = self.document("web.md")
        done = self.run_script("--to", "pdf", "--tex-risk-accepted", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        for command in self.calls("pandoc")[1:]:
            self.assertIn("--sandbox", command)
            self.assertIn("markdown-raw_tex-raw_attribute", command)

    def test_remote_image_stops_html_and_pdf_until_it_is_accepted(self):
        self.add_program("xelatex")
        address = "https://images.example/a.png"
        source = self.document("report.md", f"![a]({address})\n![b](local.png)\n")
        for format in ("html", "pdf"):
            with self.subTest(format=format):
                call = ("--to", format, "--origin", "trusted")
                done = self.run_script(*call, source)
                self.assertEqual(done.returncode, 17, done.stderr)
                self.assertIn(address, done.stderr)
                self.assertNotIn("local.png", done.stderr)
                self.assertFalse((self.docs / f"report.{format}").exists())
                engines = [c for c in self.calls("pandoc") if "--pdf-engine=xelatex" in c]
                self.assertEqual(engines, [])
                done = self.run_script(*call, "--remote-accepted", source)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertTrue((self.docs / f"report.{format}").is_file())

    def test_untrusted_remote_image_stops_too(self):
        source = self.document("web.md", "![a](//images.example/a.png)\n")
        done = self.run_script(source)
        self.assertEqual(done.returncode, 17)
        self.assertIn("//images.example/a.png", done.stderr)
        self.assertEqual(self.names(), ["web.md"])

    def test_every_way_to_load_a_remote_file_is_found(self):
        remote = (
            '<img srcset="a.png 1x, https://h.example/b.png 2x">',
            '<img src="\\\\h.example\\b.png">',
            '<img src=" HTTP://h.example/b.png">',
            '<video poster="https://h.example/b.png"></video>',
            '<object data="https://h.example/b.svg"></object>',
            '<link rel="stylesheet" href="https://h.example/b.css">',
            '<base href="https://h.example/">',
            '<svg><image xlink:href="https://h.example/b.png"/></svg>',
            '<p style="background: url(https://h.example/b.png)">x</p>',
            '<p style="background: u\\72l(\\68ttps://h.example/b.png)">x</p>',
            '<style>@import "https://h.example/b.css";</style>',
            '<meta http-equiv="refresh" content="0; url=https://h.example/">',
            '<iframe srcdoc="&lt;img src=https://h.example/b.png&gt;"></iframe>',
        )
        for number, text in enumerate(remote):
            with self.subTest(text=text):
                source = self.document(f"r{number}.md", text)
                done = self.run_script("--origin", "trusted", source)
                self.assertEqual(done.returncode, 17, done.stdout)
                self.assertIn("h.example", done.stderr)

    def test_links_and_local_files_are_not_remote(self):
        source = self.document(
            "notes.md",
            '<a href="https://h.example/">x</a> https://h.example/ ![a](b.png)'
            '<meta name="description" content="url of https://h.example/">'
            '<img src="data:image/png;base64,AA=="><img src="img/https.png">'
            "<style>/* https://h.example/ */ p { color: red }</style>",
        )
        done = self.run_script("--origin", "trusted", source)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_trusted_page_with_a_script_gives_a_warning(self):
        source = self.document("notes.md", "<script>x()</script>\n")
        done = self.run_script("--origin", "trusted", source)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("WARNING: The page contains a script element", done.stdout)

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
        render = load_render()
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
