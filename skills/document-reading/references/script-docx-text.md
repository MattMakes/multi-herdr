# Script: docx-text

Prints the body text of 1 Word manuscript as JSON. Needs `python3` 3.10 or
later and nothing else. It opens the manuscript for reading only and writes no
file.

## Run

Stay in the working folder and pass the script on standard input. Replace the
middle line with the full first code block below, unchanged.

```sh
python3 -I - "manuscript.docx" <<'DOCX_TEXT'
<first code block of this file>
DOCX_TEXT
```

Keep `-I`. It stops Python from importing modules that lie in the working
folder. `--max-chars N` changes how much text comes back (default 200000).

## Result

Exit code 0, text found:

| Field | Value |
|---|---|
| `status` | always `partial` |
| `document` | the path you passed |
| `notice` | what is missing, in words |
| `truncated` | `true` when the text was cut |
| `full_length` | number of characters before the cut |
| `text` | 1 line per paragraph |

Exit code 1, no text: `status` is `failed`, with `document`, `reason` and
`message`.

| `reason` | Cause |
|---|---|
| `outside-folder` | the path is absolute, contains `..`, or is a link that leaves the working folder |
| `unsupported-type` | the name does not end in `.docx` or `.docm` |
| `unreadable` | the file is absent, is not a regular file, or access is denied |
| `not-word-package` | the file is not a ZIP package. Password-protected manuscripts also land here |
| `no-text` | the main body is absent or empty |
| `unsupported-compression` | the body is packed with something other than store or deflate |
| `too-large` | the body passes 50 MiB while it unpacks |
| `damaged` | the package or its XML is broken |

Wrong arguments give a usage message and exit code 2.

## What the text holds

- Tabs and line breaks within a paragraph stay. Because of a line break, 1
  paragraph can cover 2 or more lines.
- A run of empty paragraphs becomes 1 empty line.
- Table cells appear as plain paragraphs, row by row.
- Tracked insertions are in the text. Tracked deletions are not.
- `[equation]` and `[symbol]` stand for equations and symbol-font characters.
- Macros in a `.docm` file are neither run nor listed.

## Script

```python
import argparse
import json
import sys
import zipfile
import zlib
from pathlib import Path
from xml.parsers import expat

BODY_PART = "word/document.xml"
MAX_BODY_BYTES = 50 * 1024 * 1024
DEFAULT_MAX_CHARS = 200_000
CHUNK_BYTES = 64 * 1024
SUPPORTED_TYPES = (".docx", ".docm")
SUPPORTED_COMPRESSION = (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
PREFIXES = {
    "/wordprocessingml/2006/main": "w:",
    "/ooxml/wordprocessingml/main": "w:",
    "/officeDocument/2006/math": "m:",
    "/ooxml/officeDocument/math": "m:",
    "/markup-compatibility/2006": "mc:",
}
RUN_MARKS = {
    "w:tab": "\t",
    "w:ptab": "\t",
    "w:br": "\n",
    "w:cr": "\n",
    "w:noBreakHyphen": "-",
    "w:sym": "[symbol]",
}
SKIPPED = {"w:del", "w:moveFrom", "mc:Fallback", "m:oMath"}
PACKAGE_ERRORS = (
    zipfile.BadZipFile,
    zlib.error,
    expat.ExpatError,
    EOFError,
    OSError,
    RuntimeError,
    ValueError,
)
NOTICE = (
    "Partial reading: body text only. Page layout, table grids, headers, footers, "
    "footnotes, endnotes, comments, images and equations are missing. "
    "Use a full office converter to read everything."
)


class Refusal(Exception):
    def __init__(self, reason, message):
        super().__init__(message)
        self.reason = reason


def short_name(name):
    space, _, local = name.rpartition(" ")
    for ending, prefix in PREFIXES.items():
        if space.endswith(ending):
            return prefix + local
    return ""


class BodyReader:
    def __init__(self):
        self.lines = []
        self.paragraphs = []
        self.ancestors = [""]
        self.in_body = False
        self.skip_depth = 0

    def start(self, name, _attributes):
        tag = short_name(name)
        parent = self.ancestors[-1]
        self.ancestors.append(tag)
        if self.skip_depth:
            self.skip_depth += 1
        elif tag in SKIPPED:
            self.skip_depth = 1
            if tag == "m:oMath":
                self.write("[equation]")
        elif tag == "w:body":
            self.in_body = True
        elif tag == "w:p" and self.in_body:
            self.paragraphs.append([])
        elif parent == "w:r":
            self.write(RUN_MARKS.get(tag, ""))

    def end(self, _name):
        tag = self.ancestors.pop()
        if self.skip_depth:
            self.skip_depth -= 1
        elif tag == "w:p" and self.paragraphs:
            self.finish_paragraph("".join(self.paragraphs.pop()))

    def characters(self, data):
        if not self.skip_depth and self.ancestors[-1] == "w:t":
            self.write(data)

    def write(self, text):
        if text and self.paragraphs:
            self.paragraphs[-1].append(text)

    def finish_paragraph(self, line):
        if line.strip():
            self.lines.append(line)
        elif self.lines and self.lines[-1]:
            self.lines.append("")

    def text(self):
        return "\n".join(self.lines).strip()


def refuse_doctype(*_details):
    raise Refusal("damaged", "The body declares a document type, which Word files never do.")


def locate(name):
    given = Path(name)
    folder = Path.cwd().resolve()
    if given.is_absolute() or ".." in given.parts:
        raise Refusal("outside-folder", "Give a relative path that stays in the working folder.")
    try:
        target = (folder / given).resolve()
    except (OSError, RuntimeError) as error:
        raise Refusal("unreadable", "The path cannot be resolved.") from error
    if not target.is_relative_to(folder):
        raise Refusal("outside-folder", "The path is a link that leaves the working folder.")
    if given.suffix.lower() not in SUPPORTED_TYPES:
        raise Refusal("unsupported-type", "Only .docx and .docm files are supported.")
    if not target.is_file():
        raise Refusal("unreadable", "There is no regular file at this path.")
    return target


def open_package(path):
    try:
        return zipfile.ZipFile(path)
    except OSError as error:
        raise Refusal("unreadable", "The file cannot be opened.") from error
    except PACKAGE_ERRORS as error:
        raise Refusal("not-word-package", "The file is no valid Word package.") from error


def find_body(package):
    try:
        part = package.getinfo(BODY_PART)
    except KeyError as error:
        raise Refusal("no-text", "No text found: the package has no main body.") from error
    if part.compress_type not in SUPPORTED_COMPRESSION:
        raise Refusal("unsupported-compression", "The body uses an unsupported compression method.")
    return part


def parse_stream(stream, reader):
    parser = expat.ParserCreate(namespace_separator=" ")
    parser.buffer_text = True
    parser.StartElementHandler = reader.start
    parser.EndElementHandler = reader.end
    parser.CharacterDataHandler = reader.characters
    parser.StartDoctypeDeclHandler = refuse_doctype
    size = 0
    while chunk := stream.read(CHUNK_BYTES):
        size += len(chunk)
        if size > MAX_BODY_BYTES:
            raise Refusal("too-large", "The unpacked body is larger than 50 MiB.")
        parser.Parse(chunk, False)
    if size:
        parser.Parse(b"", True)


def read_text(path):
    reader = BodyReader()
    with open_package(path) as package:
        part = find_body(package)
        try:
            with package.open(part) as stream:
                parse_stream(stream, reader)
        except PACKAGE_ERRORS as error:
            raise Refusal("damaged", "The package is damaged. No text is returned.") from error
    text = reader.text()
    if not text:
        raise Refusal("no-text", "No text found: the main body is empty.")
    return text


def partial_result(text, max_chars):
    truncated = len(text) > max_chars
    notice = NOTICE
    if truncated:
        notice += f" The text is cut: {max_chars} of {len(text)} characters are shown."
    return {
        "status": "partial",
        "notice": notice,
        "truncated": truncated,
        "full_length": len(text),
        "text": text[:max_chars],
    }


def positive_number(value):
    number = int(value)
    if number < 1:
        raise ValueError(value)
    return number


def main():
    options = argparse.ArgumentParser(prog="docx-text")
    options.add_argument("document")
    options.add_argument("--max-chars", type=positive_number, default=DEFAULT_MAX_CHARS)
    chosen = options.parse_args()
    try:
        result = partial_result(read_text(locate(chosen.document)), chosen.max_chars)
    except Refusal as refusal:
        result = {"status": "failed", "reason": refusal.reason, "message": str(refusal)}
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace")
    print(json.dumps({"document": chosen.document, **result}, ensure_ascii=False, indent=1))
    return 0 if result["status"] == "partial" else 1


if __name__ == "__main__":
    sys.exit(main())
```

## Test

For maintainers. Save the script as `docx_text.py` and the next block as
`test_docx_text.py` in 1 temporary folder outside the project. Then run
`python3 -I` on the test file. The size test unpacks 2 GiB and needs some
seconds.

```python
import json
import resource
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

SCRIPT = Path(__file__).with_name("docx_text.py").read_text("utf-8")
SPACE = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
MATH = "http://schemas.openxmlformats.org/officeDocument/2006/math"
HEAD = f'<w:document xmlns:w="{SPACE}" xmlns:m="{MATH}"><w:body>'
TAIL = "</w:body></w:document>"
MEMORY_LIMIT = 250 * 1024 * 1024


def paragraph(content):
    return f"<w:p><w:r>{content}</w:r></w:p>"


def words(text):
    return paragraph(f"<w:t>{text}</w:t>")


class DocxTextTest(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.outside = Path(holder.name)
        self.folder = self.outside / "work"
        self.folder.mkdir()

    def package(self, body, name="paper.docx", method=zipfile.ZIP_DEFLATED, part="word/document.xml"):
        path = self.folder / name
        with zipfile.ZipFile(path, "w", method) as archive:
            archive.writestr(part, HEAD + body + TAIL)
        return path

    def run_helper(self, *arguments):
        done = subprocess.run(
            [sys.executable, "-I", "-", *arguments],
            input=SCRIPT,
            cwd=self.folder,
            capture_output=True,
            encoding="utf-8",
        )
        self.assertEqual(done.stderr, "")
        return done.returncode, json.loads(done.stdout)

    def read(self, *arguments):
        code, result = self.run_helper(*arguments)
        self.assertEqual((code, result["status"]), (0, "partial"), result)
        return result

    def assert_refused(self, reason, name="paper.docx"):
        code, result = self.run_helper(name)
        self.assertEqual((code, result["status"], result.get("reason")), (1, "failed", reason))
        self.assertNotIn("text", result)
        return result["message"]

    def test_ordinary_manuscript(self):
        site = paragraph("<w:t>Site A</w:t><w:tab/><w:t>Wetland</w:t>")
        self.package(words("Field Notes: Zoë &amp; Partners") + "<w:p/>" * 3 + site)
        before = (self.folder / "paper.docx").read_bytes()
        result = self.read("paper.docx")
        self.assertEqual(result["text"], "Field Notes: Zoë & Partners\n\nSite A\tWetland")
        self.assertFalse(result["truncated"])
        self.assertIn("Partial", result["notice"])
        self.assertEqual((self.folder / "paper.docx").read_bytes(), before)
        self.assertEqual([item.name for item in self.folder.iterdir()], ["paper.docx"])

    def test_character_references(self):
        self.package(words("&lt;&gt;&amp;&quot;&apos; caf&#233; &#x3B2;"))
        self.assertEqual(self.read("paper.docx")["text"], "<>&\"' café β")

    def test_breaks_and_edges(self):
        middle = paragraph("<w:t>one</w:t><w:br/><w:t>two</w:t>")
        self.package("<w:p/><w:p/>" + middle + words("three") + words(" ") + "<w:p/>")
        self.assertEqual(self.read("paper.docx")["text"], "one\ntwo\nthree")

    def test_tab_stop_setting_is_not_text(self):
        setting = "<w:pPr><w:tabs><w:tab/></w:tabs></w:pPr>"
        self.package(f"<w:p>{setting}<w:r><w:t>a</w:t></w:r></w:p>")
        self.assertEqual(self.read("paper.docx")["text"], "a")

    def test_left_out_content(self):
        deleted = "<w:del><w:r><w:delText>old</w:delText><w:tab/></w:r></w:del>"
        equation = "<m:oMath><m:r><m:t>x2</m:t></m:r></m:oMath>"
        symbol = "<w:r><w:sym/></w:r>"
        self.package(f"<w:p><w:r><w:t>a</w:t></w:r>{deleted}{equation}{symbol}</w:p>")
        self.assertEqual(self.read("paper.docx")["text"], "a[equation][symbol]")

    def test_macro_variant(self):
        self.package(words("body"), name="paper.docm")
        self.assertEqual(self.read("paper.docm")["text"], "body")

    def test_long_manuscript(self):
        self.package(words("x" * 350_000))
        result = self.read("paper.docx")
        self.assertEqual((len(result["text"]), result["full_length"]), (200_000, 350_000))
        self.assertTrue(result["truncated"])
        self.assertIn("350000", result["notice"])
        self.assertFalse(self.read("paper.docx", "--max-chars", "350000")["truncated"])

    def test_not_a_package(self):
        (self.folder / "paper.docx").write_text("plain text")
        self.assertIn("no valid Word package", self.assert_refused("not-word-package"))

    def test_missing_and_empty_body(self):
        self.package(words("x"), part="word/other.xml")
        self.assertIn("No text found", self.assert_refused("no-text"))
        self.package("<w:p/>")
        self.assertIn("No text found", self.assert_refused("no-text"))

    def test_other_compression(self):
        for method in (zipfile.ZIP_BZIP2, zipfile.ZIP_LZMA):
            self.package(words("x"), method=method)
            self.assert_refused("unsupported-compression")

    def test_stored_body(self):
        self.package(words("x"), method=zipfile.ZIP_STORED)
        self.assertEqual(self.read("paper.docx")["text"], "x")

    def test_damaged_content(self):
        path = self.package(words("secret"), method=zipfile.ZIP_STORED)
        path.write_bytes(path.read_bytes().replace(b"secret", b"sacred", 1))
        self.assert_refused("damaged")

    def test_cut_off_package(self):
        path = self.package(words("secret"))
        path.write_bytes(path.read_bytes()[:-30])
        self.assert_refused("not-word-package")

    def test_broken_markup(self):
        self.package(words("secret") + "<w:p>")
        self.assert_refused("damaged")

    def test_document_type_is_refused(self):
        with zipfile.ZipFile(self.folder / "paper.docx", "w") as archive:
            entity = '<!DOCTYPE d [<!ENTITY e "boom">]>'
            archive.writestr("word/document.xml", entity + HEAD + words("&e;") + TAIL)
        self.assert_refused("damaged")

    def test_unsupported_type(self):
        self.package(words("x"), name="talk.pptx")
        message = self.assert_refused("unsupported-type", "talk.pptx")
        self.assertIn(".docx", message)
        self.assertIn(".docm", message)

    def test_locations_outside(self):
        target = self.package(words("secret")).rename(self.outside / "target.docx")
        (self.folder / "link.docx").symlink_to(target)
        (self.folder / "dangling.docx").symlink_to(self.outside / "absent.docx")
        (self.folder / "door").symlink_to(self.outside)
        names = ("link.docx", "dangling.docx", "door/target.docx", "../target.docx", str(target))
        for name in names:
            with self.subTest(name=name):
                self.assert_refused("outside-folder", name)

    def test_link_inside_folder(self):
        self.package(words("x"))
        (self.folder / "link.docx").symlink_to("paper.docx")
        self.assertEqual(self.read("link.docx")["text"], "x")

    def test_missing_file(self):
        self.assert_refused("unreadable", "absent.docx")

    def test_oversized_body(self):
        block = b"x" * (16 * 1024 * 1024)
        with zipfile.ZipFile(self.folder / "paper.docx", "w", zipfile.ZIP_DEFLATED, compresslevel=1) as archive:
            with archive.open("word/document.xml", "w", force_zip64=True) as part:
                part.write((HEAD + "<w:p><w:r><w:t>").encode())
                for _ in range(128):
                    part.write(block)
                part.write(("</w:t></w:r></w:p>" + TAIL).encode())
        self.assert_refused("too-large")
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        peak_bytes = peak if sys.platform == "darwin" else peak * 1024
        self.assertLess(peak_bytes, MEMORY_LIMIT)


if __name__ == "__main__":
    unittest.main()
```
