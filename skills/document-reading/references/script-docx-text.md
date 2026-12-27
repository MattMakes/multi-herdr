# Script: docx-text

Prints the body text of 1 Word manuscript as JSON. Needs `python3` 3.10 or
later and nothing else. It opens the manuscript for reading only and writes no
file.

## Run

Use the command in `SKILL.md`. It passes the only Python block of this file to
`python3 -I -` on standard input. Keep `-I`. It stops Python from importing modules that lie in the working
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
PACKAGE_INDEX = "_rels/.rels"
BODY_RELATION = "/relationships/officeDocument"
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
    raise Refusal("damaged", "The package declares a document type, which Word files never do.")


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


def body_name(package):
    if PACKAGE_INDEX not in package.namelist():
        return BODY_PART
    targets = []

    def note_target(_name, attributes):
        if attributes.get("Type", "").endswith(BODY_RELATION):
            targets.append(attributes.get("Target", ""))

    parser = expat.ParserCreate()
    parser.StartElementHandler = note_target
    with package.open(PACKAGE_INDEX) as stream:
        feed_parser(parser, stream)
    return targets[0].lstrip("/") if targets else BODY_PART


def find_body(package):
    try:
        part = package.getinfo(body_name(package))
    except KeyError as error:
        raise Refusal("no-text", "No text found: the package has no main body.") from error
    if part.compress_type not in SUPPORTED_COMPRESSION:
        raise Refusal("unsupported-compression", "The body uses an unsupported compression method.")
    return part


def parse_body(stream, reader):
    parser = expat.ParserCreate(namespace_separator=" ")
    parser.buffer_text = True
    parser.StartElementHandler = reader.start
    parser.EndElementHandler = reader.end
    parser.CharacterDataHandler = reader.characters
    feed_parser(parser, stream)


def feed_parser(parser, stream):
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
        try:
            with package.open(find_body(package)) as stream:
                parse_body(stream, reader)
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
