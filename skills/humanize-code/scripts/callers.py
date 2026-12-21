from collections import defaultdict, namedtuple
from functools import cached_property
from pathlib import PurePosixPath

from syntax import flatten, is_identifier

UNKNOWN = "unknown"
CRATE_PATHS = frozenset({"self", "super", "crate"})
Reference = namedtuple("Reference", "name form qualifier")
Match = namedtuple("Match", "certain possible")
NO_MATCH = Match([], [])


class CallGraph:
    def __init__(self, records):
        self.records = [record for record in records if not record.is_test]
        self.named = defaultdict(list)
        for record in self.records:
            self.named[record.name].append(record)

    @cached_property
    def links(self):
        return self.links_from(self.records)

    def links_from(self, callers):
        found = [(caller, self.resolve(reference, caller)) for caller in callers for reference in references(caller)]
        return Match(*(caller_ids(reached_pairs(found, kind)) for kind in Match._fields))

    def called(self, record):
        matches = [self.resolve(reference, record).certain for reference in references(record)]
        return {frozenset(target.id for target in targets) for targets in matches if targets}

    def not_followed(self, record):
        return sorted({reference.name for reference in references(record) if self.resolve(reference, record).possible})

    def resolve(self, reference, caller):
        named = self.named.get(reference.name)
        return RESOLVERS[reference.form](named, reference.qualifier, caller) if named else NO_MATCH


def reached_pairs(found, kind):
    pairs = {(target.id, caller.id) for caller, match in found for target in getattr(match, kind)}
    return {(target_id, caller_id) for target_id, caller_id in pairs if target_id != caller_id}


def caller_ids(pairs):
    links = defaultdict(set)
    for target_id, caller_id in pairs:
        links[target_id].add(caller_id)
    return links


def caller_count(links, function_id):
    return UNKNOWN if links.possible[function_id] else len(links.certain[function_id])


def references(record):
    tokens = flatten(record.tree.children)
    return sorted({reference_at(tokens, index) for index in range(len(tokens)) if is_reference(tokens, index)})


def text_at(tokens, index):
    return tokens[index].text if 0 <= index < len(tokens) else ""


def is_reference(tokens, index):
    before = text_at(tokens, index - 1)
    return is_identifier(tokens[index]) and before != "fn" and (before == "::" or opens_call(tokens, index + 1))


def opens_call(tokens, index):
    return text_at(tokens, index) == "(" or (text_at(tokens, index), text_at(tokens, index + 1)) == ("::", "<")


def reference_at(tokens, index):
    name, before, owner = tokens[index].text, text_at(tokens, index - 1), text_at(tokens, index - 2)
    on_self = owner == "self" and text_at(tokens, index - 3) != "."
    return (
        Reference(name, "path", owner) if before == "::"
        else Reference(name, "free", "") if before != "."
        else Reference(name, "own" if on_self else "method", "")
    )


def free_functions(named):
    return [record for record in named if record.owner is None]


def methods(named):
    return [record for record in named if record.owner is not None]


def owned_by(named, owner):
    return [record for record in named if owner and record.owner == owner]


def implementations_of(named, trait):
    return [record for record in named if trait and record.impl_trait == trait]


def trait_items(named):
    return [record for record in named if record.is_trait_item]


def resolve_free(named, qualifier, caller):
    free = free_functions(named)
    return Match([record for record in free if record.path == caller.path] or free, [])


def resolve_method(named, qualifier, caller):
    return Match([], methods(named))


def resolve_own(named, qualifier, caller):
    own = owned_by(named, caller.owner)
    dispatched = implementations_of(named, caller.owner)
    return Match([], own + dispatched) if dispatched else Match(own, [] if own else trait_items(named))


def resolve_path(named, qualifier, caller):
    resolver = resolve_own if qualifier == "Self" else resolve_module if qualifier[:1].islower() else resolve_type
    return resolver(named, qualifier, caller)


def resolve_module(named, qualifier, caller):
    free = free_functions(named)
    inside = [record for record in free if qualifier in CRATE_PATHS or qualifier in module_names(record)]
    return Match(inside, [] if inside else free)


def resolve_type(named, qualifier, caller):
    if not qualifier.isidentifier():
        return resolve_method(named, qualifier, caller)
    is_generic = qualifier in caller.generics or len(qualifier) == 1
    owned = owned_by(named, qualifier)
    dispatched = trait_items(named) if is_generic else implementations_of(named, qualifier)
    return Match([], owned + dispatched) if dispatched else Match(owned, [])


def module_names(record):
    parts = PurePosixPath(record.path).with_suffix("").parts
    return {part.replace("-", "_") for part in (*parts, *record.qualified_name.split("::")[:-1])}


RESOLVERS = {"free": resolve_free, "method": resolve_method, "own": resolve_own, "path": resolve_path}
