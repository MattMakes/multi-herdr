from __future__ import annotations

import bisect
import json
import posixpath
import re
from collections import Counter
from dataclasses import dataclass, field
from typing import NamedTuple

from ..task import TaskError
from . import app_scan

BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
DIGITS = {ch: value for value, ch in enumerate(BASE64)}
CONTINUE = 32
LOW_BITS = 31
MAX_DIGITS = 7
MAX_VALUE = 2**31 - 1
MAX_MAP_BYTES = 16 << 20
MAX_SEGMENTS = 2_000_000
MAX_LIST = 100_000
FIELD_COUNTS = (1, 4, 5)
FIELD_NAMES = ("source", "original line", "original column", "name")
URL_PREFIX = re.compile(r"^(?:[A-Za-z][A-Za-z0-9+.-]*:(?://[^/]*)?|//[^/]*)")
LINE_BREAK = re.compile(r"\r\n|[\n\r\u2028\u2029]")
QUOTED_KEY = r"""(["'])([^"'\\\n]{1,512})\1"""
MODULE_KEY = re.compile(r"(?:" + QUOTED_KEY + r"|\b(\d{1,9}))\s*:\s*(?:function\b|async\b|\()")
REQUIRE = re.compile(r"\b(?:__webpack_require__|require)\(\s*(?:" + QUOTED_KEY + r"|(\d{1,9}))\s*\)")


class SourceMapError(TaskError):
    def __init__(self, code: str, message: str):
        super().__init__(f"{code}: {message}")
        self.code = code


class Segment(NamedTuple):
    line: int
    column: int
    source: int | None
    original_line: int | None
    original_column: int | None
    name: int | None


@dataclass(frozen=True)
class Source:
    name: str
    clamped: bool
    has_content: bool
    content: str | None = field(default=None, compare=False, repr=False)


@dataclass(frozen=True)
class SourceMap:
    sources: list[Source]
    names: list[str]
    segments: list[Segment]


def _digit(ch: str, at: int) -> int:
    value = DIGITS.get(ch)
    if value is None:
        raise SourceMapError("vlq_invalid", f"character {ch!r} at mappings offset {at} is not base64")
    return value


def _signed(raw: int, at: int) -> int:
    magnitude = raw >> 1
    if magnitude > MAX_VALUE:
        raise SourceMapError("vlq_overflow", f"the value at mappings offset {at} is larger than {MAX_VALUE}")
    return -magnitude if raw & 1 else magnitude


def _value_end(segment: str, pos: int, at: int) -> int:
    stop = min(len(segment), pos + MAX_DIGITS)
    for i in range(pos, stop):
        if not _digit(segment[i], at + i) & CONTINUE:
            return i + 1
    if stop - pos == MAX_DIGITS:
        raise SourceMapError("vlq_overflow", f"the value at mappings offset {at} has more than {MAX_DIGITS} digits")
    raise SourceMapError("vlq_truncated", f"the value at mappings offset {at} ends inside a continuation")


def _raw(digits: str) -> int:
    return sum((DIGITS[ch] & LOW_BITS) << (5 * i) for i, ch in enumerate(digits))


def _read_value(segment: str, pos: int, at: int) -> tuple[int, int]:
    end = _value_end(segment, pos, at)
    return _signed(_raw(segment[pos:end]), at), end


def _fields_error(at: int, count: str) -> SourceMapError:
    return SourceMapError("segment_fields", f"the segment at mappings offset {at} has {count} fields, not 1, 4 or 5")


def _segment_values(segment: str, at: int) -> list[int]:
    values, pos = [], 0
    while pos < len(segment):
        if len(values) == FIELD_COUNTS[-1]:
            raise _fields_error(at, f"more than {FIELD_COUNTS[-1]}")
        value, pos = _read_value(segment, pos, at)
        values.append(value)
    if len(values) not in FIELD_COUNTS:
        raise _fields_error(at, str(len(values)))
    return values


def _range_code(value: int, limit: int | None) -> str:
    if value < 0:
        return "negative_index"
    return "vlq_overflow" if limit is None else "index_out_of_range"


def _checked(value: int, limit: int | None, what: str, at: int) -> int:
    top = MAX_VALUE if limit is None else limit - 1
    if 0 <= value <= top:
        return value
    raise SourceMapError(_range_code(value, limit), f"the {what} at mappings offset {at} is {value}, not 0 to {top}")


class _Decoder:
    def __init__(self, sources: int, names: int):
        self.limits = (sources, None, None, names)
        self.state = [0, 0, 0, 0]
        self.segments: list[Segment] = []

    def _advance(self, deltas: list[int], at: int) -> tuple:
        for i, delta in enumerate(deltas):
            self.state[i] = _checked(self.state[i] + delta, self.limits[i], FIELD_NAMES[i], at)
        mapped = tuple(self.state[:3]) if deltas else (None, None, None)
        return mapped + ((self.state[3],) if len(deltas) == 4 else (None,))

    def segment(self, line: int, column: int, text: str, at: int) -> int:
        if len(self.segments) >= MAX_SEGMENTS:
            raise SourceMapError("oversize", f"the mappings hold more than {MAX_SEGMENTS} segments")
        values = _segment_values(text, at)
        column = _checked(column + values[0], None, "generated column", at)
        self.segments.append(Segment(line, column, *self._advance(values[1:], at)))
        return column

    def line(self, line: int, text: str, at: int) -> None:
        column = 0
        for offset, part in _parts(text, ",") if text else ():
            column = self.segment(line, column, part, at + offset)


def _parts(text: str, separator: str):
    start = 0
    while True:
        end = text.find(separator, start)
        if end == -1:
            yield start, text[start:]
            return
        yield start, text[start:end]
        start = end + 1


def decode_mappings(mappings: str, sources: int, names: int) -> list[Segment]:
    decoder = _Decoder(sources, names)
    for line, (at, text) in enumerate(_parts(mappings, ";")):
        decoder.line(line, text, at)
    return decoder.segments


def _joined(root: str, source: str) -> str:
    path = URL_PREFIX.sub("", source)
    if path != source or source.startswith("/") or not root:
        return path
    return URL_PREFIX.sub("", root).rstrip("/") + "/" + source


def _normalized(path: str) -> tuple[str, bool]:
    relative = posixpath.normpath(path.replace("\\", "/").lstrip("/") or ".")
    clamped = relative == ".." or relative.startswith("../")
    return posixpath.normpath("/" + relative).lstrip("/") or "(unnamed)", clamped


def resolve_source(root: str, source: str) -> tuple[str, bool]:
    return _normalized(_joined(root, source))


def _invalid(message: str) -> SourceMapError:
    return SourceMapError("map_invalid", message)


def _string_list(doc: dict, key: str, nullable: bool) -> list:
    value = doc.get(key, [])
    allowed = (str, type(None)) if nullable else (str,)
    if not isinstance(value, list) or not all(isinstance(v, allowed) for v in value):
        raise _invalid(f"{key} must be a list of strings")
    if len(value) > MAX_LIST:
        raise SourceMapError("oversize", f"{key} holds more than {MAX_LIST} entries")
    return value


def _load(data: bytes):
    if len(data) > MAX_MAP_BYTES:
        raise SourceMapError("oversize", f"the source map is larger than {MAX_MAP_BYTES} bytes")
    try:
        doc = json.loads(data)
        app_scan.require_shallow(doc)
        return doc
    except (ValueError, UnicodeDecodeError) as e:
        raise _invalid(f"the source map is not JSON: {e}") from None
    except RecursionError:
        raise _invalid("the source map nests too deep") from None


def _document(data: bytes) -> dict:
    doc = _load(data)
    if not isinstance(doc, dict) or doc.get("version") != 3:
        raise _invalid("the source map is not a version 3 object")
    if "sections" in doc:
        raise _invalid("an index map with sections is not supported")
    return doc


def _fields(doc: dict) -> tuple[str, str]:
    root = doc.get("sourceRoot") or ""
    mappings = doc.get("mappings")
    if not isinstance(root, str) or not isinstance(mappings, str):
        raise _invalid("sourceRoot and mappings must be strings")
    return _text(root), mappings


def _text(value: str) -> str:
    return value.encode("utf-8", "surrogatepass").decode("utf-8", "replace")


def _source(root: str, name: str | None, content: str | None) -> Source:
    resolved, clamped = resolve_source(root, _text(name or ""))
    return Source(resolved, clamped, content is not None, None if content is None else _text(content))


def _check_names(root: str, names: list) -> None:
    total = sum(len(root) + len(name or "") for name in names)
    if total > MAX_MAP_BYTES:
        raise SourceMapError("oversize", f"the resolved source names hold more than {MAX_MAP_BYTES} characters")


def _sources(doc: dict, root: str) -> list[Source]:
    names = _string_list(doc, "sources", True)
    _check_names(root, names)
    content = _string_list(doc, "sourcesContent", True) + [None] * len(names)
    return [_source(root, name, text) for name, text in zip(names, content)]


def parse(data: bytes) -> SourceMap:
    doc = _document(data)
    root, mappings = _fields(doc)
    sources = _sources(doc, root)
    names = _string_list(doc, "names", False)
    return SourceMap(sources, names, decode_mappings(mappings, len(sources), len(names)))


def _indexer(line: str):
    if line.isascii():
        return lambda column: min(column, len(line))
    starts, units = [], 0
    for ch in line:
        starts.append(units)
        units += 2 if ord(ch) > 0xFFFF else 1
    return lambda column: bisect.bisect_left(starts, column)


def _line_spans(segments: list[Segment], line: str) -> list[tuple[Segment, int]]:
    index = _indexer(line)
    ordered = sorted(segments, key=lambda s: s.column)
    ends = [index(s.column) for s in ordered[1:]] + [len(line)]
    return [(s, max(0, end - index(s.column))) for s, end in zip(ordered, ends)]


def _by_line(segments: list[Segment]) -> dict[int, list[Segment]]:
    grouped: dict[int, list[Segment]] = {}
    for s in segments:
        grouped.setdefault(s.line, []).append(s)
    return grouped


def _line_at(lines: list[str], number: int) -> str:
    return lines[number] if number < len(lines) else ""


def _mapped_spans(segments: list[Segment], line: str) -> list[tuple[int, int]]:
    return [(s.source, length) for s, length in _line_spans(segments, line) if s.source is not None]


def _chars(spans: list[tuple[int, int]]) -> Counter:
    chars: Counter = Counter()
    for source, length in spans:
        chars[source] += length
    return chars


def _all_spans(sm: SourceMap, lines: list[str]) -> list[tuple[int, int]]:
    grouped = _by_line(sm.segments).items()
    return [span for number, segments in grouped for span in _mapped_spans(segments, _line_at(lines, number))]


def attribution(sm: SourceMap, generated: str) -> list[dict]:
    chars = _chars(_all_spans(sm, LINE_BREAK.split(generated)))
    return [{**row, "generated_chars": chars[i]} for i, row in enumerate(_counted(sm))]


def _segment_counts(sm: SourceMap) -> Counter:
    return Counter(s.source for s in sm.segments if s.source is not None)


def _source_row(source: Source, segments: int, chars: int | None) -> dict:
    return {"name": source.name, "clamped": source.clamped, "has_content": source.has_content,
            "segments": segments, "generated_chars": chars}


def _counted(sm: SourceMap) -> list[dict]:
    counts = _segment_counts(sm)
    return [_source_row(source, counts[i], None) for i, source in enumerate(sm.sources)]


def summary(sm: SourceMap, generated: str | None) -> dict:
    rows = _counted(sm) if generated is None else attribution(sm, generated)
    lines = sm.segments[-1].line + 1 if sm.segments else 0
    return {"sources": rows, "names": len(sm.names), "segments": len(sm.segments), "lines": lines}


def _key(match: re.Match) -> str:
    return match.group(2) if match.group(2) is not None else match.group(3)


def module_table(text: str) -> dict:
    keys = list(MODULE_KEY.finditer(text))
    ends = [m.start() for m in keys[1:]] + [len(text)]
    modules = [{"id": _key(m), "imports": sorted({_key(r) for r in REQUIRE.finditer(text, m.end(), end)})}
               for m, end in zip(keys, ends)]
    imported = {name for module in modules for name in module["imports"]}
    entries = sorted({module["id"] for module in modules} - imported)
    return {"modules": modules, "entries": entries}
