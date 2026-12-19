# Static markup checker

A local checker built on the Python standard library alone. It needs no network, no package and no install step.
It reads HTML, Vue, Svelte, JSX, TSX, JS, TS and CSS files, and it prints 1 line for each hit:

    path:line: [rule] WCAG criterion: message

A file that it cannot read or parse gets the line `path: NOT CHECKED: reason`, and the run goes on with the other files.
The last line is a summary. Exit code 0 means no hit and every file checked. Exit code 1 means at least 1 hit or 1 file
not checked. Exit code 2 means a usage error.

A static scan sees only part of WCAG. A clean run is not a conformance claim. Rendered checks (computed names, focus
visibility, reflow, contrast) are reported as Not verified until a browser tool the user approved has exercised them.

Rules:

| Rule | WCAG | Hit |
|---|---|---|
| focus-outline | 2.4.7 | outline set to none or 0, or `outline-none`, and the file has no focus-visible or focus style |
| click-generic | 2.1.1 | a click handler on a generic element (div, span, li and similar) with no role |
| role-no-keys | 2.1.1 | an interactive role on a non-native element with no key handler |
| tabindex-positive | 2.4.3 | a tabindex above 0 |
| submit-disabled | 3.3.1 | review cue: a submit control with a bound (conditional) disabled attribute, in a file where no field links an error message through aria-describedby or aria-errormessage |
| live-region-with-text | 4.1.3 | a live region that is rendered conditionally and holds text when it appears |
| assertive-success | 4.1.3 | an alert or assertive region whose text reads as a success message |
| img-no-alt | 1.1.1 | an img element with no alt attribute |
| label-not-in-name | 2.5.3 | a control whose aria-label does not contain its visible text |
| hidden-focusable | 4.1.2 | a focusable element inside an aria-hidden subtree that is not inert |
| viewport-zoom-lock | 1.4.4 | a viewport meta tag with user-scalable=no or a maximum-scale below 2 |
| tooltip-on-disabled | 2.1.1 | a natively disabled control that carries a tooltip |
| drag-only | 2.5.7 | drag code in the file and no control whose name says move or reorder |
| no-name | 4.1.2 | a button, a link or a button-like role with no text, label or named child |
| input-no-label | 1.3.1 | an input, select or textarea with no label, aria label or title (a placeholder does not count) |
| missing-id-ref | 1.3.1 | for, htmlFor or an aria reference attribute that names an id the file does not define |

Limits: the checker reads 1 file at a time. An id or a label in another file shows as a hit; confirm it in the code
before you report it. Bound values (`{expr}`, `:attr`, `[attr]`) are unknown, so the checker skips rules that need
their value. Component tags (capitalized, dotted or dashed names) get no element rule, except that an icon component
does not count as a name.

## Checker

```python
import argparse
import bisect
import html
import os
import re
import sys

MARKUP = {".html", ".htm", ".xhtml", ".vue", ".svelte"}
SCRIPT = {".jsx", ".tsx", ".js", ".ts", ".mjs", ".cjs"}
STYLE = {".css", ".scss", ".sass", ".less"}
SKIP_DIRS = {"node_modules", "dist", "build", "coverage", "vendor"}
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"}
RAW_TEXT = {"script", "style"}
GENERIC = {"div", "span", "li", "p", "td", "tr", "section", "article", "header", "footer", "main", "aside", "nav",
           "ul", "ol", "img", "svg", "i"}
NATIVE_KEYS = {"a", "button", "input", "select", "textarea", "summary", "option"}
KEY_ROLES = {"button", "link", "tab", "menuitem", "menuitemcheckbox", "menuitemradio", "checkbox", "radio", "switch",
             "option", "treeitem", "slider", "spinbutton"}
NAME_ROLES = {"button", "link", "menuitem", "tab"}
REF_ATTRS = {"aria-labelledby", "aria-describedby", "aria-controls", "aria-errormessage", "aria-activedescendant",
             "aria-owns", "for", "htmlfor"}
LABEL_FOR = {"for", "htmlfor"}
NO_LABEL_TYPES = {"hidden", "submit", "button", "reset", "image"}
FIELDS = {"input", "select", "textarea"}
CONTROLS = {"button", "input", "select", "textarea"}
FOCUSABLE_UNLESS_DISABLED = {"button", "select", "textarea", "summary", "iframe"}
NAME_ATTRS = ("aria-label", "aria-labelledby", "title")
TOOLTIP_ATTRS = ("title", "data-tooltip", "data-tip", "data-bs-title")
QUOTES = ("\"", "'", chr(96))

RULES = {
    "focus-outline": ("2.4.7", "the focus outline is removed and this file has no visible focus style"),
    "click-generic": ("2.1.1", "<{name}> has a click handler; use a native button for an action or a link for navigation"),
    "role-no-keys": ("2.1.1", "role=\"{role}\" on <{name}> has no key handler; it needs the keys of its role"),
    "tabindex-positive": ("2.4.3", "tabindex=\"{value}\" changes the focus order; use 0 or -1"),
    "submit-disabled": ("3.3.1", "review cue: the submit button is switched off by a condition and no field links an error message; report a finding only if a detected error has no text"),
    "live-region-with-text": ("4.1.3", "the live region appears together with its text; render it empty first, then change its text"),
    "assertive-success": ("4.1.3", "a success message uses an assertive announcement; use a polite status region"),
    "img-no-alt": ("1.1.1", "<img> has no alt attribute; use alt=\"\" for decoration"),
    "label-not-in-name": ("2.5.3", "aria-label \"{label}\" does not contain the visible text \"{text}\""),
    "hidden-focusable": ("4.1.2", "focusable <{name}> is inside an aria-hidden subtree; remove the hiding or make the subtree inert"),
    "viewport-zoom-lock": ("1.4.4", "the viewport setting blocks zoom: {content}"),
    "tooltip-on-disabled": ("2.1.1", "<{name}> carries the disabled attribute, so keyboard users never reach its tooltip"),
    "drag-only": ("2.5.7", "a drag interaction has no button alternative in this file"),
    "no-name": ("4.1.2", "<{name}> has no accessible name"),
    "input-no-label": ("1.3.1", "<{name}> has no programmatic label; a placeholder is not a label"),
    "missing-id-ref": ("1.3.1", "{attr}=\"{ref}\" names an id that is not in this file"),
}

TAG_NAME = re.compile(r"[A-Za-z][\w.:-]*")
ATTR_NAME = re.compile(r"[^\s=/>\"'{}]+")
UNQUOTED = re.compile(r"[^\s>]+")
SPACE = re.compile(r"\s*")
NATIVE_NAME = re.compile(r"[a-z][a-z0-9]*")
SIMPLE_LITERAL = re.compile(r"-?\d+|true|false")
EXPRESSION = re.compile(r"\{[^{}]*\}")
CONDITIONAL_BEFORE = re.compile(r"(?:&&|\?|\{#if\b[^}]*\})\s*\(?\s*$")
SUCCESS = re.compile(r"\b(?:saved|success|successful|successfully|done|complete|completed|updated|added|sent|copied|submitted)\b", re.I)
MOVE = re.compile(r"\b(?:move|reorder)\b", re.I)
ICON = re.compile(r"icon|svg", re.I)
KEY_HANDLER = re.compile(r"key(?:down|up|press)")
ZOOM_LOCK = re.compile(r"user-scalable=(?:no|0)\b")
MAX_SCALE = re.compile(r"maximum-scale=([\d.]+)")
OUTLINE_OFF = re.compile(r"\boutline(?:-style)?\s*:\s*[\"']?(?:none|0(?:px)?)\b|\boutline-none\b", re.I)
FOCUS_STYLE = re.compile(
    r"focus-visible|focus:(?:ring|border|shadow|outline-(?!none))"
    r"|:focus\b[^{};]*\{[^}]*?(?:outline\s*:(?!\s*[\"']?(?:none|0)\b)|box-shadow|border)",
    re.I,
)
DRAG = re.compile(
    r"draggable\s*=\s*[\"'{]?\s*true|\bon:?dragstart\b|@dragstart|\(dragstart\)"
    r"|\buse(?:Draggable|Sortable|Drag)\b|<(?:DragDropContext|DndContext|Draggable|Sortable)\b",
    re.I,
)


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Static accessibility check of markup, component and style files. "
        "Partial WCAG coverage. Not a conformance claim."
    )
    parser.add_argument("paths", nargs="+", help="files or folders to check")
    args = parser.parse_args(argv)
    checked = hit_count = not_checked = 0
    for path in collect_paths(args.paths):
        hits, problem = check_path(path)
        if problem:
            print(f"{path}: NOT CHECKED: {problem}")
            not_checked += 1
            continue
        checked += 1
        hit_count += len(hits)
        for line, rule, criterion, message in hits:
            print(f"{path}:{line}: [{rule}] WCAG {criterion}: {message}")
    print(
        f"summary: {checked} files checked, {hit_count} hits, {not_checked} not checked. "
        "A static scan covers part of WCAG only. It is not a conformance claim."
    )
    return 1 if hit_count or not_checked else 0


def check_path(path):
    kind = classify(path)
    if kind is None:
        return [], "unsupported file type"
    try:
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
    except FileNotFoundError:
        return [], "file not found"
    except UnicodeDecodeError:
        return [], "not UTF-8 text"
    except OSError as error:
        return [], f"cannot read ({error.strerror})"
    try:
        return FileCheck(text, kind).run(), None
    except ParseError as error:
        return [], f"cannot parse ({error})"


def collect_paths(args):
    for arg in args:
        if not os.path.isdir(arg):
            yield arg
            continue
        for root, dirs, files in os.walk(arg):
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS and not d.startswith("."))
            for name in sorted(files):
                path = os.path.join(root, name)
                if classify(path):
                    yield path


def classify(path):
    suffix = os.path.splitext(path)[1].lower()
    if suffix in MARKUP:
        return "markup"
    if suffix in SCRIPT:
        return "script"
    if suffix in STYLE:
        return "style"
    return None


class ParseError(Exception):
    pass


class Tag:
    def __init__(self, name, start, attrs, bound, self_closing):
        self.name = name
        self.lname = name.lower()
        self.start = start
        self.attrs = attrs
        self.bound = bound
        self.self_closing = self_closing

    def literal(self, key):
        if key in self.bound:
            return None
        return self.attrs.get(key)

    def given(self, key):
        return key in self.bound or bool(self.attrs.get(key, "").strip())

    def value(self, key):
        return self.attrs.get(key, "").strip().lower()


class Frame:
    def __init__(self, tag, native, conditional):
        self.tag = tag
        self.native = native
        self.conditional = conditional
        self.text = []
        self.has_child_name = False

    def visible_text(self):
        raw = "".join(self.text)
        dynamic = "{" in raw
        previous = None
        while previous != raw:
            previous, raw = raw, EXPRESSION.sub(" ", raw)
        return " ".join(html.unescape(raw).split()), dynamic


def skip_string(text, j):
    quote = text[j]
    j += 1
    while j < len(text):
        if text[j] == "\\":
            j += 2
            continue
        if text[j] == quote:
            return j + 1
        j += 1
    raise ParseError("unterminated string")


def read_braced(text, j):
    depth = 0
    while j < len(text):
        c = text[j]
        if c in QUOTES:
            j = skip_string(text, j)
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return j + 1
        j += 1
    raise ParseError("unterminated expression")


def expression_value(inner):
    inner = inner.strip()
    if SIMPLE_LITERAL.fullmatch(inner):
        return inner, False
    if len(inner) >= 2 and inner[0] in QUOTES and inner[-1] == inner[0] and "${" not in inner:
        return inner[1:-1], False
    return inner, True


def normalize(raw):
    name = raw.lower()
    if name.startswith("v-bind:"):
        return name[7:], True
    if name.startswith(":"):
        return name[1:], True
    if name.startswith("[attr.") and name.endswith("]"):
        return name[6:-1], True
    if name.startswith("[") and name.endswith("]"):
        return name[1:-1], True
    return name, False


def read_value(text, j):
    if text[j] in QUOTES:
        end = skip_string(text, j)
        return text[j + 1:end - 1], False, end
    if text[j] == "{":
        end = read_braced(text, j)
        value, bound = expression_value(text[j + 1:end - 1])
        return value, bound, end
    match = UNQUOTED.match(text, j)
    if not match:
        raise ParseError("missing attribute value")
    return match.group(), False, match.end()


def read_attribute(text, j, tag_name):
    match = ATTR_NAME.match(text, j)
    if not match:
        raise ParseError(f"unexpected character in <{tag_name}> tag")
    key, bound = normalize(match.group())
    j = SPACE.match(text, match.end()).end()
    if j >= len(text) or text[j] != "=":
        return key, "", bound, j
    j = SPACE.match(text, j + 1).end()
    if j >= len(text):
        raise ParseError(f"unterminated <{tag_name}> tag")
    value, value_bound, j = read_value(text, j)
    return key, value, bound or value_bound, j


def read_tag(text, start):
    name = TAG_NAME.match(text, start + 1).group()
    j = start + 1 + len(name)
    attrs, bound = {}, set()
    while True:
        j = SPACE.match(text, j).end()
        if j >= len(text):
            raise ParseError(f"unterminated <{name}> tag")
        if text[j] == ">":
            return Tag(name, start, attrs, bound, False), j + 1
        if text.startswith("/>", j):
            return Tag(name, start, attrs, bound, True), j + 2
        if text[j] == "/":
            j += 1
            continue
        if text[j] == "{":
            j = read_braced(text, j)
            attrs["..."] = ""
            bound.add("...")
            continue
        key, value, is_bound, j = read_attribute(text, j, name)
        attrs[key] = value
        if is_bound:
            bound.add(key)


def skip_to(text, i, marker, strict, reason):
    end = text.find(marker, i)
    if end < 0:
        if strict:
            raise ParseError(reason)
        return len(text)
    return end + len(marker)


def tokenize(text, strict):
    lower = text.lower()
    pos = 0
    while pos < len(text):
        i = text.find("<", pos)
        if i < 0:
            yield "text", text[pos:]
            return
        if i > pos:
            yield "text", text[pos:i]
        if text.startswith("<!--", i):
            pos = skip_to(text, i + 4, "-->", strict, "unterminated comment")
        elif text.startswith("<!", i) or text.startswith("<?", i):
            pos = skip_to(text, i, ">", strict, "unterminated declaration")
        elif text.startswith("<>", i):
            pos = i + 2
        elif text.startswith("</", i):
            match = TAG_NAME.match(text, i + 2)
            pos = skip_to(text, i + 2, ">", strict, "unterminated closing tag")
            yield "close", match.group() if match else ""
        elif TAG_NAME.match(text, i + 1):
            try:
                tag, pos = read_tag(text, i)
            except ParseError:
                if strict:
                    raise
                yield "text", "<"
                pos = i + 1
                continue
            yield "open", tag
            if tag.lname in RAW_TEXT and not tag.self_closing:
                close = lower.find("</" + tag.lname, pos)
                if close < 0 and strict:
                    raise ParseError(f"unclosed <{tag.lname}>")
                pos = close if close >= 0 else pos
        else:
            yield "text", "<"
            pos = i + 1


def handles(tag, event):
    names = {f"on{event}", f"@{event}", f"v-on:{event}", f"on:{event}", f"({event})"}
    return any(key.split(".")[0] in names for key in tag.attrs)


class FileCheck:
    def __init__(self, text, kind):
        self.text = text
        self.kind = kind
        self.newlines = [i for i, c in enumerate(text) if c == "\n"]
        self.hits = set()
        self.stack = []
        self.ids = set()
        self.refs = []
        self.label_for = set()
        self.unlabeled = []
        self.has_move_control = False
        self.disabled_submits = []
        self.links_error_text = False

    def line(self, pos):
        return bisect.bisect_left(self.newlines, pos) + 1

    def hit(self, pos, rule, **fields):
        criterion, message = RULES[rule]
        self.hits.add((self.line(pos), rule, criterion, message.format(**fields)))

    def run(self):
        if self.kind != "style":
            for event, payload in tokenize(self.text, self.kind == "markup"):
                getattr(self, "on_" + event)(payload)
            self.check_references()
            self.check_submits()
            self.check_drag()
        self.check_outline()
        return sorted(self.hits)

    def native(self, tag):
        name = tag.lname if self.kind == "markup" else tag.name
        return NATIVE_NAME.fullmatch(name) is not None

    def on_text(self, text):
        for frame in self.stack:
            frame.text.append(text)

    def on_open(self, tag):
        self.collect(tag)
        native = self.native(tag)
        if native:
            self.check_open(tag)
        if self.names_parent(tag, native):
            for frame in self.stack:
                frame.has_child_name = True
        frame = Frame(tag, native, self.is_conditional(tag))
        if tag.self_closing or (native and tag.lname in VOID):
            self.close_frame(frame)
        else:
            self.stack.append(frame)

    def on_close(self, name):
        for index in range(len(self.stack) - 1, -1, -1):
            tag = self.stack[index].tag
            if tag.name == name or (self.kind == "markup" and tag.lname == name.lower()):
                break
        else:
            return
        closing = self.stack[index:]
        del self.stack[index:]
        for frame in reversed(closing):
            self.close_frame(frame)

    def names_parent(self, tag, native):
        if tag.value("aria-hidden") == "true":
            return False
        if tag.given("aria-label") or tag.given("aria-labelledby"):
            return True
        if native:
            return tag.lname == "img" and tag.given("alt")
        return not ICON.search(tag.name)

    def is_conditional(self, tag):
        if any(key in tag.attrs for key in ("v-if", "v-else-if", "*ngif", "x-if")):
            return True
        return CONDITIONAL_BEFORE.search(self.text[max(0, tag.start - 200):tag.start]) is not None

    def collect(self, tag):
        for key, value in tag.attrs.items():
            if key in tag.bound:
                continue
            if key == "id":
                self.ids.add(value.strip())
            elif key in REF_ATTRS:
                self.refs.extend((tag.start, key, ref) for ref in value.split())
                if key in LABEL_FOR:
                    self.label_for.add(value.strip())

    def check_open(self, tag):
        name = tag.lname
        role = tag.value("role")
        self.check_tabindex(tag)
        if name in GENERIC and not role and handles(tag, "click"):
            self.hit(tag.start, "click-generic", name=name)
        if role in KEY_ROLES and name not in NATIVE_KEYS and not any(KEY_HANDLER.search(k) for k in tag.attrs):
            self.hit(tag.start, "role-no-keys", role=role, name=name)
        if name == "img" and "alt" not in tag.attrs and "..." not in tag.bound:
            self.hit(tag.start, "img-no-alt")
        if name == "meta" and tag.value("name") == "viewport":
            self.check_viewport(tag)
        if self.is_submit(tag) and "disabled" in tag.bound:
            self.disabled_submits.append(tag)
        if name in CONTROLS and self.is_disabled(tag) and self.has_tooltip(tag):
            self.hit(tag.start, "tooltip-on-disabled", name=name)
        if self.focusable(tag) and self.hidden_from_assistive_tech(tag):
            self.hit(tag.start, "hidden-focusable", name=name)
        if name in FIELDS:
            self.check_label(tag)
            if "aria-describedby" in tag.attrs or "aria-errormessage" in tag.attrs:
                self.links_error_text = True

    def check_tabindex(self, tag):
        value = (tag.literal("tabindex") or "").strip()
        if value.isdigit() and int(value) > 0:
            self.hit(tag.start, "tabindex-positive", value=value)

    def check_viewport(self, tag):
        content = tag.value("content").replace(" ", "")
        locked = ZOOM_LOCK.search(content) is not None
        scale = MAX_SCALE.search(content)
        if scale:
            try:
                locked = locked or float(scale.group(1)) < 2
            except ValueError:
                pass
        if locked:
            self.hit(tag.start, "viewport-zoom-lock", content=tag.attrs.get("content", ""))

    def is_submit(self, tag):
        kind = tag.value("type")
        if tag.lname == "input":
            return kind == "submit"
        if tag.lname != "button":
            return False
        if kind:
            return kind == "submit"
        return any(frame.tag.lname == "form" for frame in self.stack)

    def is_disabled(self, tag):
        return "disabled" in tag.attrs and tag.value("disabled") != "false"

    def has_tooltip(self, tag):
        if any(key in tag.attrs for key in TOOLTIP_ATTRS) or tag.value("data-bs-toggle") == "tooltip":
            return True
        return any("tooltip" in frame.tag.lname or "data-tooltip" in frame.tag.attrs for frame in self.stack)

    def focusable(self, tag):
        index = (tag.literal("tabindex") or "").strip()
        if re.fullmatch(r"-?\d+", index):
            return int(index) >= 0
        if tag.lname == "a":
            return "href" in tag.attrs
        if tag.lname == "input":
            return tag.value("type") != "hidden" and "disabled" not in tag.attrs
        if tag.lname in FOCUSABLE_UNLESS_DISABLED:
            return "disabled" not in tag.attrs
        return "contenteditable" in tag.attrs and tag.value("contenteditable") != "false"

    def hidden_from_assistive_tech(self, tag):
        tags = [frame.tag for frame in self.stack] + [tag]
        return any(t.value("aria-hidden") == "true" and "inert" not in t.attrs for t in tags)

    def check_label(self, tag):
        if tag.value("type") in NO_LABEL_TYPES or "..." in tag.bound:
            return
        if any(tag.given(key) for key in NAME_ATTRS):
            return
        if any(frame.tag.lname == "label" for frame in self.stack):
            return
        self.unlabeled.append(tag)

    def close_frame(self, frame):
        if not frame.native:
            return
        tag = frame.tag
        text, dynamic = frame.visible_text()
        role = tag.value("role")
        needs_name = tag.lname == "button" or (tag.lname == "a" and "href" in tag.attrs) or role in NAME_ROLES
        if needs_name:
            self.check_name(frame, text, dynamic)
        if needs_name or tag.lname == "option":
            if MOVE.search(f"{text} {tag.attrs.get('aria-label', '')}"):
                self.has_move_control = True
        self.check_live_region(frame, text, dynamic)

    def check_name(self, frame, text, dynamic):
        tag = frame.tag
        named = text or dynamic or frame.has_child_name or any(tag.given(key) for key in NAME_ATTRS)
        if not named and "..." not in tag.bound:
            self.hit(tag.start, "no-name", name=tag.lname)
        label = tag.literal("aria-label")
        if label and re.search(r"[a-z]", text.lower()) and text.lower() not in label.lower():
            self.hit(tag.start, "label-not-in-name", label=label, text=text)

    def check_live_region(self, frame, text, dynamic):
        tag = frame.tag
        role = tag.value("role")
        live = tag.value("aria-live")
        if role not in ("status", "alert", "log") and live in ("", "off"):
            return
        if frame.conditional and (text or dynamic):
            self.hit(tag.start, "live-region-with-text")
        if (role == "alert" or live == "assertive") and SUCCESS.search(text):
            self.hit(tag.start, "assertive-success")

    def check_references(self):
        for start, key, ref in self.refs:
            if ref not in self.ids:
                self.hit(start, "missing-id-ref", attr=key, ref=ref)
        for tag in self.unlabeled:
            ident = (tag.literal("id") or "").strip()
            if "id" in tag.bound or (ident and ident in self.label_for):
                continue
            self.hit(tag.start, "input-no-label", name=tag.lname)

    def check_submits(self):
        if self.links_error_text:
            return
        for tag in self.disabled_submits:
            self.hit(tag.start, "submit-disabled")

    def check_drag(self):
        match = DRAG.search(self.text)
        if match and not self.has_move_control:
            self.hit(match.start(), "drag-only")

    def check_outline(self):
        if FOCUS_STYLE.search(self.text):
            return
        for match in OUTLINE_OFF.finditer(self.text):
            self.hit(match.start(), "focus-outline")


if __name__ == "__main__":
    sys.exit(main())
```

## Test

```python
import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

CHECKER = Path(__file__).with_name("a11y_check.py")
SPEC = importlib.util.spec_from_file_location("a11y_check", CHECKER)
checker = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(checker)


class CheckerTest(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)

    def write(self, name, text):
        path = os.path.join(self.folder.name, name)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        return path

    def rules(self, name, text):
        hits, problem = checker.check_path(self.write(name, text))
        self.assertIsNone(problem)
        return sorted((hit[1], hit[2]) for hit in hits)

    def run_main(self, *paths):
        return subprocess.run([sys.executable, "-I", str(CHECKER), *paths], capture_output=True, text=True)

    def test_icon_only_button_has_no_name(self):
        source = (
            "export function Notice({ onClose }) {\n"
            "  return (\n"
            "    <div role=\"dialog\" aria-label=\"Notification\">\n"
            "      <p>Draft kept</p>\n"
            "      <button onClick={onClose}><XIcon /></button>\n"
            "    </div>\n"
            "  );\n"
            "}\n"
        )
        path = self.write("notice.tsx", source)
        hits, problem = checker.check_path(path)
        self.assertIsNone(problem)
        self.assertEqual([(5, "no-name", "4.1.2")], [hit[:3] for hit in hits])
        result = self.run_main(path)
        self.assertEqual(1, result.returncode)
        self.assertIn("notice.tsx:5: [no-name] WCAG 4.1.2", result.stdout)

    def test_named_icon_button_passes(self):
        source = "<button aria-label=\"Dismiss notification\" onClick={close}><XIcon aria-hidden=\"true\" /></button>\n"
        self.assertEqual([], self.rules("ok.tsx", source))

    def test_submit_disabled_until_valid(self):
        source = (
            "<form onSubmit={submit} noValidate>\n"
            "  <label htmlFor=\"email\">Email</label>\n"
            "  <input id=\"email\" type=\"email\" className={valid ? \"\" : \"border-red\"} />\n"
            "  <button type=\"submit\" disabled={!valid}>Join</button>\n"
            "</form>\n"
        )
        self.assertEqual([("submit-disabled", "3.3.1")], self.rules("signup.jsx", source))

    def test_submit_disabled_with_linked_error_text_passes(self):
        source = (
            "<form onSubmit={submit} noValidate>\n"
            "  <label htmlFor=\"email\">Email</label>\n"
            "  <input id=\"email\" type=\"email\" aria-invalid={!valid} aria-describedby=\"email-error\" />\n"
            "  <p id=\"email-error\">{valid ? \"\" : \"Enter an email address like name@example.com\"}</p>\n"
            "  <button type=\"submit\" disabled={!valid}>Join</button>\n"
            "</form>\n"
        )
        self.assertEqual([], self.rules("signup.jsx", source))

    def test_clean_settings_page_exits_zero(self):
        source = (
            "<!doctype html>\n<html lang=\"en\">\n<head>\n"
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"
            "<title>Settings</title>\n"
            "<style>\nbutton:focus-visible { outline: 2px solid #1a4fd6; }\n</style>\n"
            "</head>\n<body>\n<main>\n<h1>Settings</h1>\n<form>\n"
            "<label for=\"name\">Display name</label>\n"
            "<input id=\"name\" type=\"text\" autocomplete=\"name\">\n"
            "<label><input type=\"checkbox\" name=\"news\"> Email me news</label>\n"
            "<button type=\"submit\">Save</button>\n"
            "</form>\n</main>\n</body>\n</html>\n"
        )
        result = self.run_main(self.write("settings.html", source))
        self.assertEqual(0, result.returncode, result.stdout)
        self.assertIn("1 files checked, 0 hits, 0 not checked", result.stdout)
        self.assertIn("not a conformance claim", result.stdout)

    def test_drag_only_board(self):
        source = "<div draggable=\"true\" onDragStart={start}>Write report</div>\n"
        self.assertEqual([("drag-only", "2.5.7")], self.rules("board.jsx", source))

    def test_drag_with_move_button_passes(self):
        source = (
            "<div draggable=\"true\" onDragStart={start}>Write report\n"
            "  <button onClick={openMenu}>Move to</button>\n"
            "</div>\n"
        )
        self.assertEqual([], self.rules("board.jsx", source))

    def test_small_spaced_toolbar_has_no_hit(self):
        source = (
            "<div role=\"toolbar\" aria-label=\"Format\" style=\"display:flex;gap:6px\">\n"
            "<button type=\"button\" aria-label=\"Underline\" class=\"tool-20\"><svg focusable=\"false\" aria-hidden=\"true\"></svg></button>\n"
            "<button type=\"button\" aria-label=\"Strikethrough\" class=\"tool-20\"><svg focusable=\"false\" aria-hidden=\"true\"></svg></button>\n"
            "</div>\n"
        )
        self.assertEqual([], self.rules("toolbar.html", source))

    def test_toast_inserted_with_text_assertively(self):
        source = "export const Toast = ({ saved }) => <div>{saved && <div aria-live=\"assertive\">Saved</div>}</div>;\n"
        self.assertEqual(
            [("assertive-success", "4.1.3"), ("live-region-with-text", "4.1.3")],
            self.rules("toast.jsx", source),
        )

    def test_empty_polite_region_passes(self):
        source = "<div role=\"status\" aria-live=\"polite\">{message}</div>\n"
        self.assertEqual([], self.rules("status.jsx", source))

    def test_description_points_at_missing_id(self):
        source = "<label for=\"phone\">Phone</label>\n<input id=\"phone\" type=\"tel\" aria-describedby=\"phone-error\">\n"
        self.assertEqual([("missing-id-ref", "1.3.1")], self.rules("phone.html", source))

    def test_outline_removed_without_replacement(self):
        self.assertEqual([("focus-outline", "2.4.7")], self.rules("a.css", "button:focus { outline: none; }\n"))

    def test_outline_removed_with_focus_visible_passes(self):
        source = "a:focus { outline: 0; }\na:focus-visible { box-shadow: 0 0 0 3px #1a4fd6; }\n"
        self.assertEqual([], self.rules("b.css", source))

    def test_click_on_generic_element(self):
        self.assertEqual([("click-generic", "2.1.1")], self.rules("c.tsx", "<div onClick={open}>Open</div>\n"))

    def test_vue_click_on_generic_element(self):
        source = "<template><div @click=\"open\">Open</div></template>\n"
        self.assertEqual([("click-generic", "2.1.1")], self.rules("c.vue", source))

    def test_custom_button_role_without_keys(self):
        source = "<span role=\"button\" tabIndex={0} onClick={go}>Go</span>\n"
        self.assertEqual([("role-no-keys", "2.1.1")], self.rules("d.tsx", source))

    def test_custom_button_role_with_keys_passes(self):
        source = "<span role=\"button\" tabIndex={0} onClick={go} onKeyDown={key}>Go</span>\n"
        self.assertEqual([], self.rules("d.tsx", source))

    def test_positive_tabindex(self):
        source = "<a href=\"/next\" tabindex=\"2\">Next</a>\n"
        self.assertEqual([("tabindex-positive", "2.4.3")], self.rules("e.html", source))

    def test_image_without_alt(self):
        self.assertEqual([("img-no-alt", "1.1.1")], self.rules("f.html", "<img src=\"logo.png\">\n"))
        self.assertEqual([], self.rules("g.html", "<img src=\"line.png\" alt=\"\">\n"))

    def test_label_missing_from_name(self):
        source = "<button aria-label=\"Close dialog\">Cancel</button>\n"
        self.assertEqual([("label-not-in-name", "2.5.3")], self.rules("h.html", source))

    def test_focusable_inside_hidden_subtree(self):
        source = "<div aria-hidden=\"true\"><a href=\"/help\">Help</a></div>\n"
        self.assertEqual([("hidden-focusable", "4.1.2")], self.rules("i.html", source))
        source = "<div aria-hidden=\"true\" inert><a href=\"/help\">Help</a></div>\n"
        self.assertEqual([], self.rules("j.html", source))

    def test_viewport_locks_zoom(self):
        source = "<meta name=\"viewport\" content=\"width=device-width, maximum-scale=1, user-scalable=no\">\n"
        self.assertEqual([("viewport-zoom-lock", "1.4.4")], self.rules("k.html", source))

    def test_tooltip_on_disabled_control(self):
        source = "<button disabled title=\"Fill in the form first\">Send</button>\n"
        self.assertEqual([("tooltip-on-disabled", "2.1.1")], self.rules("l.html", source))

    def test_placeholder_is_not_a_label(self):
        source = "<input type=\"text\" placeholder=\"Your name\">\n"
        self.assertEqual([("input-no-label", "1.3.1")], self.rules("m.html", source))

    def test_script_comparisons_do_not_break_the_scan(self):
        source = "for (let i = 0; i<items.length; i++) { if (a < b) { total += 1; } }\n"
        self.assertEqual([], self.rules("n.ts", source))

    def test_unparsable_markup_is_not_checked(self):
        bad = self.write("broken.html", "<div class=\"panel\n")
        good = self.write("fine.html", "<p>Text</p>\n")
        hits, problem = checker.check_path(bad)
        self.assertEqual([], hits)
        self.assertTrue(problem.startswith("cannot parse"))
        result = self.run_main(bad, good)
        self.assertEqual(1, result.returncode)
        self.assertIn("broken.html: NOT CHECKED: cannot parse", result.stdout)
        self.assertIn("1 files checked, 0 hits, 1 not checked", result.stdout)

    def test_unsupported_file_type(self):
        hits, problem = checker.check_path(self.write("notes.txt", "<div onclick=\"x()\"></div>\n"))
        self.assertEqual(([], "unsupported file type"), (hits, problem))


if __name__ == "__main__":
    unittest.main()
```
