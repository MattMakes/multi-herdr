"""Decide which `pub` Rust items live code can reach.

A mention counts as a use of an item only when its shape fits: a method needs
a call with a receiver and the same number of arguments, an associated
function needs its type, and a free item needs its module, its own file or an
import. A mention inside an item that nothing reaches does not count. In doubt
a mention counts.
"""

from __future__ import annotations

import re
from bisect import bisect_right
from collections import defaultdict
from dataclasses import dataclass, field
from functools import cached_property
from pathlib import PurePosixPath

WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
BLOCK = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?(?:unsafe[ \t]+)?(impl\b|mod[ \t]+\w+)([^{;]*)\{", re.M)
USE = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?use\b[^;]*;", re.M)
ATTRIBUTE = re.compile(r"#!?\[")
MACRO_RULES = re.compile(r"\bmacro_rules!\s*(\w+)\s*")
ALIAS = re.compile(r"\bas\s+(\w+)|\btype\s+(\w+)")
QUALIFIER = re.compile(r"(\$?)(\w+)\s*(?:::\s*<[^<>]*>\s*)?::\s*$")
CLOSERS = {"(": ")", "[": "]", "{": "}"}
VALUE_KINDS = ("const", "static")


@dataclass
class Item:
    path: str
    line: int
    name: str
    kind: str
    start: int
    name_at: int
    end: int = 0
    owner: str | None = None
    module: str = ""
    parameters: list[str] = field(default_factory=list)

    def takes_self(self) -> bool:
        return bool(self.parameters) and bool(re.search(r"\bself\b", self.parameters[0].split(":")[0]))


def closing(text: str, start: int) -> int:
    opener, closer = text[start], CLOSERS[text[start]]
    depth = 0
    for i in range(start, len(text)):
        depth += (text[i] == opener) - (text[i] == closer)
        if depth == 0:
            return i + 1
    return len(text)


def item_end(blanked: str, start: int, kind: str) -> int:
    i = start
    while i < len(blanked):
        c = blanked[i]
        if c == ";":
            return i + 1
        if c == "{" and kind not in VALUE_KINDS:
            return closing(blanked, i)
        i = closing(blanked, i) if c in CLOSERS else i + 1
    return i


def split_arguments(blanked: str, text: str) -> list[str]:
    parts, depth, last = [], 0, 0
    blanked = blanked.replace("->", "  ")
    for i, c in enumerate(blanked):
        depth += (c in "([{<") - (c in ")]}>")
        if c == "," and depth == 0:
            parts.append(text[last:i])
            last = i + 1
    return [p for p in [*parts, text[last:]] if p.strip()]


def parameters_of(blanked: str, at: int) -> list[str]:
    depth = 0
    for i in range(at, len(blanked)):
        c = blanked[i]
        if c == "(" and depth == 0:
            inner = blanked[i + 1 : closing(blanked, i) - 1]
            return split_arguments(inner, inner)
        depth += (c == "<") - (c == ">" and blanked[i - 1] != "-")
    return []


def implemented_type(header: str) -> str:
    header = re.split(r"\bwhere\b", header)[0]
    while (bare := re.sub(r"<[^<>]*>", "", header.replace("->", ""))) != header:
        header = bare
    names = WORD.findall(re.split(r"\bfor\b", header)[-1])
    return names[-1] if names else ""


class Source:
    def __init__(self, path: str, text: str, blanked: str):
        self.path, self.text, self.blanked = path, text, blanked
        here = PurePosixPath(path)
        root = here.name in ("mod.rs", "lib.rs", "main.rs")
        self.module = here.parent.name if root else here.stem
        self.folder = f"{here.parent if root else here.with_suffix('')}/"
        self.impls: list[tuple[int, int, str]] = []
        self.headers: list[tuple[int, int]] = []
        self.modules: list[tuple[int, int, str]] = []
        for m in BLOCK.finditer(blanked):
            span = (m.start(), closing(blanked, m.end() - 1))
            if m.group(1) == "impl":
                self.impls.append((*span, implemented_type(m.group(2))))
                self.headers.append((m.start(), m.end()))
            else:
                self.modules.append((*span, m.group(1).split()[1]))
        self.uses = [(m.start(), m.end()) for m in USE.finditer(blanked)]
        self.attributes = [(m.start(), closing(blanked, m.end() - 1)) for m in ATTRIBUTE.finditer(blanked)]
        self.macros: list[tuple[int, int]] = []

    def owner_at(self, at: int) -> str | None:
        return innermost(self.impls, at)

    def module_at(self, at: int) -> str:
        return innermost(self.modules, at) or self.module

    def find_macro_calls(self, names: set[str]) -> None:
        for m in MACRO_RULES.finditer(self.blanked):
            self.macros.append((m.start(), closing(self.blanked, m.end())))
        for m in re.finditer(r"\b(\w+)!\s*(?=[(\[{])", self.blanked):
            if m.group(1) in names:
                self.macros.append((m.start(), closing(self.blanked, m.end())))


def innermost(blocks: list[tuple[int, int, str]], at: int) -> str | None:
    holding = [b for b in blocks if b[0] <= at < b[1]]
    return max(holding)[2] if holding else None


def within(spans: list[tuple[int, int]], at: int) -> tuple[int, int] | None:
    return next((s for s in spans if s[0] <= at < s[1]), None)


@dataclass(eq=False)
class Mention:
    """1 place that names an item. Each fact about its shape is computed once, for every item of that name."""

    source: Source
    name: str
    at: int
    in_test: bool
    inside: Item | None

    @cached_property
    def in_header(self) -> bool:
        return within(self.source.headers, self.at) is not None

    @cached_property
    def in_macro_or_attribute(self) -> bool:
        return within(self.source.macros, self.at) is not None or within(self.source.attributes, self.at) is not None

    @cached_property
    def in_string_or_comment(self) -> bool:
        return self.source.blanked[self.at] != self.source.text[self.at]

    @cached_property
    def before(self) -> str:
        return self.source.blanked[max(0, self.at - 200) : self.at].rstrip()

    @cached_property
    def after(self) -> str:
        return self.source.blanked[self.at + len(self.name) :][:200].lstrip()

    @cached_property
    def qualified(self) -> bool:
        return self.before.endswith("::")

    @cached_property
    def qualifier(self) -> str | None:
        """Return the name before `::`, or None when the text does not state it."""
        named = QUALIFIER.search(self.before)
        return named.group(2) if named and not named.group(1) else None

    @cached_property
    def owner(self) -> str | None:
        return self.source.owner_at(self.at)

    @cached_property
    def imported_path(self) -> set[str]:
        statement = within(self.source.uses, self.at)
        return set(WORD.findall(self.source.blanked[slice(*statement)])) if statement else set()

    @cached_property
    def argument_count(self) -> int | None:
        """Return the number of arguments of the call, or None when a closure or a generic hides it."""
        blanked = self.source.blanked
        opening = blanked.index("(", self.at)
        inner = slice(opening + 1, closing(blanked, opening) - 1)
        if re.search(r"[|<>]", blanked[inner]):
            return None
        return len(split_arguments(blanked[inner], self.source.text[inner]))

    @cached_property
    def is_binding(self) -> bool:
        if re.search(r"\b(?:let|mut|ref|fn)$", self.before[-4:]):
            return True
        return bool(re.match(r"\.(?!\.)|:(?!:)|=(?![=>])", self.after))


class Uses:
    def __init__(self, sources: dict[str, Source], items: list[Item], tests: dict[str, bytearray]):
        self.sources = sources
        self.items = items
        code = [s.blanked for s in sources.values()]
        macros = {m.group(1) for b in code for m in MACRO_RULES.finditer(b)}
        self.aliases = {m.group(1) or m.group(2) for b in code for m in ALIAS.finditer(b)}
        self.globbed = {q for b in code for q in re.findall(r"(\w+)\s*::\s*\*", b)}
        self.modules_of: dict[str, set[str]] = defaultdict(set)
        for item in items:
            source = sources[item.path]
            item.end = item_end(source.blanked, item.name_at, item.kind)
            item.owner = source.owner_at(item.start)
            item.module = source.module_at(item.start)
            if item.kind == "fn":
                item.parameters = parameters_of(source.blanked, item.name_at)
            if item.owner is None:
                self.modules_of[item.name].add(item.module)
        for source in sources.values():
            source.find_macro_calls(macros)
        self.tested: set[int] = set()
        self.used_by_code: list[Item] = []
        self.used_by_item: dict[int, list[Item]] = defaultdict(list)
        self.link(mentions_of(sources, items, tests))

    def link(self, mentions: dict[str, list[Mention]]) -> None:
        for item in self.items:
            for m in mentions[item.name]:
                if m.inside is item or not self.fits(item, m):
                    continue
                if m.in_test:
                    self.tested.add(id(item))
                elif m.inside is None:
                    self.used_by_code.append(item)
                else:
                    self.used_by_item[id(m.inside)].append(item)

    def reached_from(self, roots: list[Item]) -> set[int]:
        """Return the ids of the items that the roots and the code outside every judged item reach."""
        waiting = [*roots, *self.used_by_code]
        seen: set[int] = set()
        while waiting:
            item = waiting.pop()
            if id(item) not in seen:
                seen.add(id(item))
                waiting += self.used_by_item[id(item)]
        return seen

    def fits(self, item: Item, m: Mention) -> bool:
        if m.in_header:
            return False
        if m.in_macro_or_attribute:
            return True
        if m.in_string_or_comment:
            return item.kind in VALUE_KINDS and m.source.text[m.at - 1] == "{"
        return self.fits_free_item(item, m) if item.owner is None else self.fits_member(item, m)

    def fits_member(self, item: Item, m: Mention) -> bool:
        if m.qualified:
            if m.qualifier == "Self":
                return m.owner in (None, item.owner)
            return m.qualifier in (None, item.owner) or m.qualifier in self.aliases
        if not m.before.endswith(".") or not item.takes_self():
            return False
        if m.after.startswith("::"):
            return True
        return m.after.startswith("(") and m.argument_count in (None, len(item.parameters) - 1)

    def fits_free_item(self, item: Item, m: Mention) -> bool:
        others = self.modules_of[item.name] - {item.module}
        if m.imported_path:
            return item.module in m.imported_path or not m.imported_path & others
        if m.qualified:
            return m.qualifier is None or (m.qualifier not in others and not m.qualifier[0].isupper())
        if m.before.endswith(".") and not m.before.endswith(".."):
            return False
        if item.kind == "fn" and m.is_binding:
            return False
        in_reach = m.source.path == item.path or m.source.path.startswith(self.sources[item.path].folder)
        return in_reach or item.module in self.globbed


def mentions_of(sources: dict[str, Source], items: list[Item], tests: dict[str, bytearray]) -> dict[str, list[Mention]]:
    """Collect every mention of an item's name, with the item whose body holds it."""
    names = {i.name for i in items}
    definitions = {(i.path, i.name_at) for i in items}
    by_path: dict[str, list[Item]] = defaultdict(list)
    for item in sorted(items, key=lambda i: i.start):
        by_path[item.path].append(item)
    out: dict[str, list[Mention]] = defaultdict(list)
    for path, source in sources.items():
        bodies = by_path[path]
        starts = [i.start for i in bodies]
        for m in WORD.finditer(source.text):
            if m.group(0) not in names or (path, m.start()) in definitions:
                continue
            nearest = bisect_right(starts, m.start()) - 1
            inside = bodies[nearest] if nearest >= 0 and m.start() < bodies[nearest].end else None
            out[m.group(0)].append(Mention(source, m.group(0), m.start(), bool(tests[path][m.start()]), inside))
    return out
