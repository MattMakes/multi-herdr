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
from collections.abc import Iterator
from dataclasses import dataclass, field
from functools import cached_property
from itertools import accumulate, tee
from pathlib import PurePosixPath

WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
BLOCK = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?(?:unsafe[ \t]+)?(impl\b|mod[ \t]+\w+)([^{;]*)\{", re.M)
USE = re.compile(r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?use\b[^;]*;", re.M)
ATTRIBUTE = re.compile(r"#!?\[")
MACRO_RULES = re.compile(r"\bmacro_rules!\s*(\w+)\s*")
ALIAS = re.compile(r"\bas\s+(\w+)|\btype\s+(\w+)")
QUALIFIER = re.compile(r"(\$?)(\w+)\s*(?:::\s*<[^<>]*>\s*)?::\s*$")
MACRO_CALL = re.compile(r"\b(\w+)!\s*(?=[(\[{])")
GLOB = re.compile(r"(\w+)\s*::\s*\*")
ITEM_MARK = re.compile(r"[;(\[{]")
ANGLE_OR_PARENTHESIS = re.compile(r"->|[<>(]")
BINDS_BEFORE = re.compile(r"\b(?:let|mut|ref|fn)$")
BINDS_AFTER = re.compile(r"\.(?!\.)|:(?!:)|=(?![=>])")
CLOSERS = {"(": ")", "[": "]", "{": "}"}
VALUE_KINDS = ("const", "static")
OUTSIDE = id(None)


@dataclass(eq=False)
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


def with_depth(marks: Iterator[re.Match], opener: str, closer: str) -> Iterator[tuple[re.Match, int]]:
    """Pair each mark with the bracket depth after it."""
    marks, steps = tee(marks)
    return zip(marks, accumulate((m.group() == opener) - (m.group() == closer) for m in steps))


def closing(text: str, start: int) -> int:
    opener, closer = text[start], CLOSERS[text[start]]
    brackets = re.compile(f"[{re.escape(opener + closer)}]").finditer(text, start)
    return next((m.end() for m, depth in with_depth(brackets, opener, closer) if depth == 0), len(text))


def item_end(blanked: str, start: int, kind: str) -> int:
    mark = ITEM_MARK.search(blanked, start)
    if mark is None:
        return len(blanked)
    end = mark.end() if mark.group() == ";" else closing(blanked, mark.start())
    is_last = mark.group() in (";" if kind in VALUE_KINDS else ";{")
    return end if is_last else item_end(blanked, end, kind)


def separators(blanked: str) -> list[int]:
    """Return where each comma stands that no bracket holds."""
    depths = accumulate((c in "([{<") - (c in ")]}>") for c in blanked)
    return [i for i, (c, depth) in enumerate(zip(blanked, depths)) if c == "," and depth == 0]


def split_arguments(blanked: str, text: str) -> list[str]:
    commas = separators(blanked.replace("->", "  "))
    starts = [0, *(i + 1 for i in commas)]
    parts = [text[a:b] for a, b in zip(starts, [*commas, len(text)])]
    return [p for p in parts if p.strip()]


def parameter_list_at(blanked: str, at: int) -> int | None:
    """Return where the parameter list of a function opens, after its generics."""
    marks = with_depth(ANGLE_OR_PARENTHESIS.finditer(blanked, at), "<", ">")
    return next((m.start() for m, depth in marks if m.group() == "(" and depth == 0), None)


def parameters_of(blanked: str, at: int) -> list[str]:
    opening = parameter_list_at(blanked, at)
    if opening is None:
        return []
    inner = blanked[opening + 1 : closing(blanked, opening) - 1]
    return split_arguments(inner, inner)


def implemented_type(header: str) -> str:
    header = re.split(r"\bwhere\b", header)[0]
    while (bare := re.sub(r"<[^<>]*>", "", header.replace("->", ""))) != header:
        header = bare
    names = WORD.findall(re.split(r"\bfor\b", header)[-1])
    return names[-1] if names else ""


@dataclass(eq=False)
class Source:
    """1 Rust file, with the spans that decide what a mention in it can name."""

    path: str
    text: str
    blanked: str
    macro_names: set[str]

    @cached_property
    def is_root(self) -> bool:
        return PurePosixPath(self.path).name in ("mod.rs", "lib.rs", "main.rs")

    @cached_property
    def module(self) -> str:
        here = PurePosixPath(self.path)
        return here.parent.name if self.is_root else here.stem

    @cached_property
    def folder(self) -> str:
        here = PurePosixPath(self.path)
        return f"{here.parent if self.is_root else here.with_suffix('')}/"

    @cached_property
    def blocks(self) -> list[re.Match]:
        return list(BLOCK.finditer(self.blanked))

    @cached_property
    def impl_blocks(self) -> list[re.Match]:
        return [m for m in self.blocks if m.group(1) == "impl"]

    @cached_property
    def headers(self) -> list[tuple[int, int]]:
        return [m.span() for m in self.impl_blocks]

    @cached_property
    def impls(self) -> list[tuple[int, int, str]]:
        return [(*self.block_span(m), implemented_type(m.group(2))) for m in self.impl_blocks]

    @cached_property
    def modules(self) -> list[tuple[int, int, str]]:
        return [(*self.block_span(m), m.group(1).split()[1]) for m in self.blocks if m.group(1) != "impl"]

    @cached_property
    def uses(self) -> list[tuple[int, int]]:
        return [m.span() for m in USE.finditer(self.blanked)]

    @cached_property
    def attributes(self) -> list[tuple[int, int]]:
        return [self.block_span(m) for m in ATTRIBUTE.finditer(self.blanked)]

    def block_span(self, head: re.Match) -> tuple[int, int]:
        """Return the span from the start of `head` to the bracket that closes its last character."""
        return head.start(), closing(self.blanked, head.end() - 1)

    def owner_at(self, at: int) -> str | None:
        return innermost(self.impls, at)

    def module_at(self, at: int) -> str:
        return innermost(self.modules, at) or self.module

    @cached_property
    def macros(self) -> list[tuple[int, int]]:
        """Return the span of each macro definition, and of each call of a macro that the project defines."""
        calls = [m for m in MACRO_CALL.finditer(self.blanked) if m.group(1) in self.macro_names]
        heads = [*MACRO_RULES.finditer(self.blanked), *calls]
        return [(m.start(), closing(self.blanked, m.end())) for m in heads]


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
        return bool(BINDS_BEFORE.search(self.before[-4:]) or BINDS_AFTER.match(self.after))


def locate(item: Item, source: Source) -> None:
    """Fill in where the item ends, what holds it and which parameters it takes."""
    item.end = item_end(source.blanked, item.name_at, item.kind)
    item.owner = source.owner_at(item.start)
    item.module = source.module_at(item.start)
    if item.kind == "fn":
        item.parameters = parameters_of(source.blanked, item.name_at)


def locate_all(sources: dict[str, Source], items: list[Item]) -> None:
    for item in items:
        locate(item, sources[item.path])


def modules_by_name(items: list[Item]) -> dict[str, set[str]]:
    """Return the modules that hold a free item of each name."""
    out: dict[str, set[str]] = defaultdict(set)
    for name, module in [(i.name, i.module) for i in items if i.owner is None]:
        out[name].add(module)
    return out


def found_in(sources: dict[str, Source], pattern: re.Pattern) -> set[str]:
    return {m.group(m.lastindex) for s in sources.values() for m in pattern.finditer(s.blanked)}


def sources_of(files: dict[str, str], blanked: dict[str, str]) -> dict[str, Source]:
    macro_names = {m.group(1) for text in blanked.values() for m in MACRO_RULES.finditer(text)}
    return {path: Source(path, text, blanked[path], macro_names) for path, text in files.items()}


class Uses:
    def __init__(self, sources: dict[str, Source], items: list[Item], mentions: dict[str, list[Mention]]):
        self.sources = sources
        self.aliases = found_in(sources, ALIAS) - {"Self"}
        self.globbed = found_in(sources, GLOB)
        self.modules_of = modules_by_name(items)
        self.tested: set[int] = set()
        self.used_by: dict[int, list[Item]] = defaultdict(list)
        for item in items:
            self.link(item, mentions[item.name])

    def link(self, item: Item, mentions: list[Mention]) -> None:
        """Record who uses the item: a test, another judged item, or code outside every judged item."""
        uses = [m for m in mentions if m.inside is not item and self.fits(item, m)]
        self.tested.update(id(item) for m in uses if m.in_test)
        holders = {id(m.inside) for m in uses if not m.in_test}
        for holder in holders:
            self.used_by[holder].append(item)

    def reached_from(self, roots: list[Item]) -> set[int]:
        """Return the ids of the items that the roots and the code outside every judged item reach."""
        first = [*roots, *self.used_by[OUTSIDE]]
        new = {id(i) for i in first}
        seen: set[int] = set()
        while new:
            seen |= new
            new = {id(i) for holder in new for i in self.used_by[holder]} - seen
        return seen

    def fits(self, item: Item, m: Mention) -> bool:
        return not m.in_header and (m.in_macro_or_attribute or self.fits_by_shape(item, m))

    def fits_by_shape(self, item: Item, m: Mention) -> bool:
        fits_code = self.fits_free_item if item.owner is None else self.fits_member
        return fits_format_string(item, m) if m.in_string_or_comment else fits_code(item, m)

    def fits_member(self, item: Item, m: Mention) -> bool:
        return self.fits_type(item, m) if m.qualified else fits_receiver(item, m)

    def fits_type(self, item: Item, m: Mention) -> bool:
        named = m.owner if m.qualifier == "Self" else m.qualifier
        is_alias = m.qualifier in self.aliases
        return is_alias or named in (None, item.owner)

    def fits_free_item(self, item: Item, m: Mention) -> bool:
        others = self.modules_of[item.name] - {item.module}
        if m.imported_path:
            return item.module in m.imported_path or not m.imported_path & others
        return fits_path(m, others) if m.qualified else self.fits_bare_name(item, m)

    def fits_bare_name(self, item: Item, m: Mention) -> bool:
        is_field = m.before.endswith(".") and not m.before.endswith("..")
        is_local = item.kind == "fn" and m.is_binding
        return not is_field and not is_local and self.in_reach(item, m)

    def in_reach(self, item: Item, m: Mention) -> bool:
        is_near = m.source.path == item.path or m.source.path.startswith(self.sources[item.path].folder)
        return is_near or item.module in self.globbed


def fits_format_string(item: Item, m: Mention) -> bool:
    return item.kind in VALUE_KINDS and m.source.text[m.at - 1] == "{"


def fits_receiver(item: Item, m: Mention) -> bool:
    is_method = m.before.endswith(".") and item.takes_self()
    return is_method and (m.after.startswith("::") or fits_call(item, m))


def fits_call(item: Item, m: Mention) -> bool:
    return m.after.startswith("(") and m.argument_count in (None, len(item.parameters) - 1)


def fits_path(m: Mention, others: set[str]) -> bool:
    return m.qualifier is None or (m.qualifier not in others and not m.qualifier[0].isupper())


class Bodies:
    """The judged items of 1 file, in the order of the file."""

    def __init__(self, source: Source, items: list[Item]):
        self.source = source
        self.items = sorted((i for i in items if i.path == source.path), key=lambda i: i.start)
        self.starts = [i.start for i in self.items]
        self.definitions = {i.name_at for i in self.items}

    def holding(self, at: int) -> Item | None:
        nearest = bisect_right(self.starts, at) - 1
        is_inside = nearest >= 0 and at < self.items[nearest].end
        return self.items[nearest] if is_inside else None

    def mentions(self, names: set[str], test: bytearray) -> list[Mention]:
        words = [(m.group(), m.start()) for m in WORD.finditer(self.source.text)]
        found = [(name, at) for name, at in words if name in names and at not in self.definitions]
        return [Mention(self.source, name, at, bool(test[at]), self.holding(at)) for name, at in found]


def by_name(mentions: list[Mention]) -> dict[str, list[Mention]]:
    out: dict[str, list[Mention]] = defaultdict(list)
    for mention in mentions:
        out[mention.name].append(mention)
    return out


def mentions_of(sources: dict[str, Source], items: list[Item], tests: dict[str, bytearray]) -> dict[str, list[Mention]]:
    """Collect every mention of the name of an item, with the item whose body holds it."""
    names = {i.name for i in items}
    return by_name([m for path, s in sources.items() for m in Bodies(s, items).mentions(names, tests[path])])
