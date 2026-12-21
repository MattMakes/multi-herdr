from collections import defaultdict, namedtuple
from dataclasses import dataclass, field
from difflib import SequenceMatcher
import hashlib
from itertools import accumulate
from operator import attrgetter
import re

import config
from callers import CallGraph, caller_count
from syntax import Group, Token, flatten, is_group, is_identifier, is_punct, node_at
from workspace import adapter_for

NORMAL_FORMS = {"ident": "ID", "lifetime": "ID", "literal": "LIT"}
FORWARD_ARGUMENT_TOKENS = frozenset({"&", "mut", "*"})
CALL_PREFIX_TOKENS = frozenset({".", "::", "self", "Self", "super", "crate"})
FORWARD_SUFFIXES = (("?",), (".", "await"), (";",))
IDENTIFIER_SPLIT = re.compile(r"\b([A-Za-z_]\w*)\b")
ALPHA_HASH_DIGITS = 16
BRACKET_DEPTH = {"(": 1, "[": 1, "<": 1, ")": -1, "]": -1, ">": -1}
Opcode = namedtuple("Opcode", "tag a_start a_end b_start b_end")


@dataclass
class Call:
    name: str
    line: int
    args: list
    path: str


@dataclass
class Holes:
    data: set = field(default_factory=set)
    structural: int = 0


class PairSearch:
    def __init__(self, sequences, comparable, targets, floor):
        self.sequences = sequences
        self.comparable = comparable
        self.order = {record.id: index for index, record in enumerate(targets)}
        self.floor = floor

    def pairs_of(self, target):
        matcher = SequenceMatcher(None, autojunk=False)
        matcher.set_seq2(self.sequences[target.id])
        others = [other for other in self.comparable if self.is_new_pair(target, other)]
        close = [other for other in others if passes_bounds(matcher, self.sequences[other.id], self.floor)]
        rows = [pair_row(target, other) for other in close]
        return [row for row in rows if row[2] >= self.floor]

    def is_new_pair(self, target, other):
        return other.id != target.id and self.order.get(other.id, len(self.order)) > self.order[target.id]


def normalise(tokens):
    return [NORMAL_FORMS.get(token.kind, token.text) for token in tokens]


def similarity(a, b):
    first, second = sorted((a, b), key=attrgetter("id"))
    matcher = SequenceMatcher(None, normalise(first.tokens), normalise(second.tokens), autojunk=False)
    return round(matcher.ratio(), 3)


def pair_row(a, b):
    first, second = sorted((a.id, b.id))
    return (first, second, similarity(a, b))


def band(ratio):
    return next((name for name, floor in config.BANDS if ratio >= floor), None)


def is_comparable(record):
    return not record.is_test and len(record.tokens) >= config.MIN_TOKENS


def similar_pairs(targets, population, floor):
    sequences = interned_sequences(targets + population)
    chosen = [record for record in targets if is_comparable(record)]
    search = PairSearch(sequences, [record for record in population if is_comparable(record)], chosen, floor)
    return sorted(pair for target in chosen for pair in search.pairs_of(target))


def interned_sequences(records):
    vocabulary = {}
    return {
        record.id: tuple(vocabulary.setdefault(text, len(vocabulary)) for text in normalise(record.tokens))
        for record in records
    }


def passes_bounds(matcher, sequence, floor):
    shorter, longer = sorted((len(sequence), len(matcher.b)))
    if shorter < config.MIN_SIZE_RATIO * longer:
        return False
    matcher.set_seq1(sequence)
    return matcher.real_quick_ratio() >= floor and matcher.quick_ratio() >= floor


def unification(a, b):
    template, holes = anti_unify(a, b)
    larger = max(len(flatten(a.tree.children)), len(flatten(b.tree.children)))
    return {
        "holes": len(holes.data) + holes.structural,
        "data_holes": len(holes.data),
        "structural_holes": holes.structural,
        "template_ratio": round(template / larger, 3) if larger else 1.0,
    }


def anti_unify(a, b):
    holes = Holes()
    split = adapter_for(a.path).split_statements
    return unify_units(a.tree.children, b.tree.children, holes, split), holes


def has_type_holes_only(a, b):
    _, holes = anti_unify(a, b)
    return holes.structural == 0 and all(is_type_name(x) and is_type_name(y) for x, y in holes.data)


def is_type_name(text):
    return text[:1].isupper() and text.isidentifier()


def unify_units(nodes_a, nodes_b, holes, split):
    units_a = split(nodes_a)
    units_b = split(nodes_b)
    matcher = SequenceMatcher(None, unit_shapes(units_a), unit_shapes(units_b), autojunk=False)
    return sum(unify_span(Opcode(*raw), units_a, units_b, holes, split) for raw in matcher.get_opcodes())


def unit_shapes(units):
    return [tuple(normalise(flatten(unit))) for unit in units]


def unify_span(opcode, units_a, units_b, holes, split):
    span_a = units_a[opcode.a_start:opcode.a_end]
    span_b = units_b[opcode.b_start:opcode.b_end]
    aligned = opcode.tag == "equal" or (opcode.tag == "replace" and len(span_a) == len(span_b))
    holes.structural += not aligned
    return unify_aligned(span_a, span_b, holes, split) if aligned else 0


def unify_aligned(units_a, units_b, holes, split):
    return sum(unify_unit(unit_a, unit_b, holes, split) for unit_a, unit_b in zip(units_a, units_b))


def unify_unit(unit_a, unit_b, holes, split):
    same = skeleton(unit_a) == skeleton(unit_b)
    holes.structural += not same
    return unify_nodes(unit_a, unit_b, holes, split) if same else 0


def unify_nodes(nodes_a, nodes_b, holes, split):
    return sum(unify_node(node_a, node_b, holes, split) for node_a, node_b in zip(nodes_a, nodes_b))


def unify_node(node_a, node_b, holes, split):
    return unify_groups(node_a, node_b, holes, split) if isinstance(node_a, Group) else unify_tokens(node_a, node_b, holes)


def unify_groups(group_a, group_b, holes, split):
    return 2 + unify_units(group_a.children, group_b.children, holes, split)


def unify_tokens(token_a, token_b, holes):
    same = token_a.text == token_b.text
    if not same:
        holes.data.add((token_a.text, token_b.text))
    return int(same)


def skeleton(nodes):
    return tuple(("group", node.open.text) if isinstance(node, Group) else NORMAL_FORMS.get(node.kind, node.text) for node in nodes)


def alpha_hash(record):
    bound = local_names(record.tree.children, False) | {name for name, _ in record.params}
    renames = {}
    texts = [alpha_text(token, bound, renames) for token in flatten(record.tree.children)]
    return hashlib.sha256("\x1f".join(texts).encode()).hexdigest()[:ALPHA_HASH_DIGITS]


def signature_bucket(record):
    renames = {name: f"T{index}" for index, name in enumerate(record.generics)}
    types = sorted(rename_generics(kind, renames) for _, tuple_kind in record.params for kind in tuple_fields(tuple_kind))
    return f"({', '.join(types)}) -> {rename_generics(record.return_type or '()', renames)}"


def alpha_text(token, bound, renames):
    is_bound = is_identifier(token) and token.text in bound
    return renames.setdefault(token.text, f"v{len(renames)}") if is_bound else token.text


def tuple_fields(kind):
    is_tuple = kind.startswith("(") and kind.endswith(")")
    return [part for part in top_level_parts(kind[1:-1]) if part] if is_tuple else [kind]


def top_level_parts(inner):
    depths = list(accumulate(BRACKET_DEPTH.get(character, 0) for character in inner))
    cuts = [index for index, character in enumerate(inner) if character == "," and depths[index] == 0]
    return [inner[start + 1:end].strip() for start, end in zip([-1] + cuts, cuts + [len(inner)])]


def rename_generics(text, renames):
    return "".join(renames.get(part, part) for part in IDENTIFIER_SPLIT.split(text))


def components(record):
    names = statement_names(record)
    parent = list(range(len(names)))
    for first, other in shared_name_links(names):
        join(parent, first, other)
    return component_rows(record, names, parent)


def shared_name_links(names):
    users = [[index for index, used in enumerate(names) if name in used] for name in sorted(set().union(*names))]
    return [(indexes[0], other) for indexes in users for other in indexes[1:]]


def statement_names(record):
    names = [local_names(statement.nodes, False) for statement in record.statements]
    params = {name for name, _ in record.params}
    everywhere = {param for param in params if all(param in used for used in names)} if len(names) >= 2 else set()
    return [used - everywhere for used in names]


def local_names(nodes, inside_braces):
    nested = [local_names(node.children, node.open.text == "{") for node in nodes if isinstance(node, Group)]
    direct = {node.text for index, node in enumerate(nodes) if is_local_name(nodes, index, inside_braces)}
    return direct.union(*nested)


def is_local_name(nodes, index, inside_braces):
    after = node_at(nodes, index + 1)
    named = looks_local(nodes[index]) and not follows_access(node_at(nodes, index - 1))
    return named and not precedes_call(after) and not (inside_braces and is_punct(after, ":"))


def looks_local(node):
    return is_identifier(node) and (node.text[0].islower() or node.text[0] == "_")


def follows_access(before):
    return is_punct(before, ".") or is_punct(before, "::")


def precedes_call(after):
    return is_group(after, "(") or is_punct(after, "!") or is_punct(after, "::")


def join(parent, a, b):
    root_a = find(parent, a)
    root_b = find(parent, b)
    parent[max(root_a, root_b)] = min(root_a, root_b)


def find(parent, index):
    return index if parent[index] == index else find(parent, parent[index])


def component_rows(record, names, parent):
    return [component_row(record, names, indexes) for indexes in component_groups(parent, len(names))]


def component_groups(parent, count):
    roots = [find(parent, index) for index in range(count)]
    return [[index for index, root in enumerate(roots) if root == chosen] for chosen in sorted(set(roots))]


def component_row(record, names, indexes):
    return {
        "statements": indexes,
        "lines": [[record.statements[i].start_line, record.statements[i].end_line] for i in indexes],
        "names": sorted(set().union(*(names[i] for i in indexes))),
    }


def is_split_candidate(rows):
    large = [row for row in rows if len(row["statements"]) >= config.SPLIT_MIN_STATEMENTS]
    return len(large) >= config.SPLIT_MIN_COMPONENTS


def value_params(record):
    return [(name, kind) for name, kind in record.params if name != "self"]


def flag_parameters(record, population):
    names = [name if kind == "bool" else None for name, kind in value_params(record)]
    flags = [index for index, name in enumerate(names) if name and is_flag(record, name)]
    return [flag_row(record, index, names[index], population) for index in flags]


def flag_uses(record, name):
    return condition_uses(record.tree.children, name, False, adapter_for(record.path).CONDITION_KEYWORDS)


def is_flag(record, name):
    uses = flag_uses(record, name)
    return bool(uses) and all(uses)


def flag_row(record, position, name, population):
    return {
        "param": name,
        "uses": len(flag_uses(record, name)),
        "literal_call_sites": literal_call_sites(record, position, population),
    }


def condition_uses(nodes, name, in_condition, conditions):
    contexts = condition_contexts(nodes, in_condition, conditions)
    return [use for index in range(len(nodes)) for use in node_uses(nodes, index, name, contexts[index], conditions)]


def condition_contexts(nodes, in_condition, conditions):
    opened = open_conditions(nodes, conditions)
    return [in_condition or (is_open and not is_group(node, "{")) for node, is_open in zip(nodes, opened)]


def open_conditions(nodes, conditions):
    keywords = accumulate((index if is_condition(node, conditions) else -1 for index, node in enumerate(nodes)), max, initial=-1)
    braces = accumulate((index if is_group(node, "{") else -1 for index, node in enumerate(nodes)), max, initial=-1)
    return [keyword > brace for keyword, brace in zip(keywords, braces)]


def is_condition(node, conditions):
    return isinstance(node, Token) and node.kind == "keyword" and node.text in conditions


def node_uses(nodes, index, name, context, conditions):
    node = nodes[index]
    if isinstance(node, Group):
        return condition_uses(node.children, name, context, conditions)
    return name_uses(nodes, index, name, context)


def name_uses(nodes, index, name, context):
    node = nodes[index]
    used = node.text == name and is_identifier(node) and not is_punct(node_at(nodes, index - 1), ".")
    return [context] if used else []


def literal_call_sites(record, position, population):
    calls = [call for caller in population if not caller.is_test for call in calls_of(caller)]
    sites = [call_site(call, position) for call in calls if call.name == record.name and is_bool_literal(argument(call, position))]
    return sorted(sites, key=site_order)


def argument(call, position):
    return call.args[position] if position < len(call.args) else []


def call_site(call, position):
    return {"path": call.path, "line": call.line, "value": call.args[position][0].text}


def site_order(site):
    return (site["path"], site["line"], site["value"])


def is_bool_literal(arg):
    return len(arg) == 1 and isinstance(arg[0], Token) and arg[0].text in ("true", "false")


def calls_of(record):
    return calls_in(record.tree.children, record.path)


def calls_in(nodes, path):
    return [call for index in range(len(nodes)) for call in node_calls(nodes, index, path)]


def node_calls(nodes, index, path):
    node = nodes[index]
    return calls_in(node.children, path) if isinstance(node, Group) else [call_at(nodes, index, path)] if is_call(nodes, index) else []


def is_call(nodes, index):
    return is_identifier(nodes[index]) and is_group(node_at(nodes, index + 1), "(")


def call_at(nodes, index, path):
    return Call(nodes[index].text, nodes[index].line, split_arguments(nodes[index + 1].children), path)


def split_arguments(nodes):
    cuts = [index for index, node in enumerate(nodes) if is_punct(node, ",")]
    parts = [nodes[after + 1:before] for after, before in zip([-1] + cuts, cuts + [len(nodes)])]
    return parts if parts[-1] else parts[:-1]


def referenced_names(record):
    tokens = flatten(record.tree.children)
    paths = {token.text for previous, token in zip(tokens, tokens[1:]) if is_identifier(token) and previous.text == "::"}
    return paths | {call.name for call in calls_of(record)}


def callee_names(record):
    return sorted({call.name for call in calls_of(record)})


def effects(record):
    texts = [token.text for token in flatten(record.tree.children)]
    found = {category for category, patterns in config.EFFECT_PATTERNS.items() if any(contains(texts, p) for p in patterns)}
    found |= signature_effects(record)
    return sorted(found)


def contains(texts, pattern):
    width = len(pattern)
    return any(texts[index:index + width] == pattern for index, text in enumerate(texts) if text == pattern[0])


def signature_effects(record):
    found = set()
    if any(kind.startswith("&mut") for _, kind in record.params):
        found.add("mutates_param")
    if re.search(r"\bResult\b", record.return_type):
        found.add("fallible")
    found |= {qualifier for qualifier in ("async", "unsafe") if qualifier in record.qualifiers}
    return found


def is_pure(effect_set):
    return set(effect_set) <= config.PURE_EFFECTS


def fan_in(records):
    links, by_name = CallGraph(records).links, callers_by_name(records)
    rows = {record.id: fan_in_row(record, links, by_name[record.name] - {record.id}) for record in records}
    helpers = private_helpers(rows, links)
    return {record_id: {**row, "private_helpers": helpers.get(record_id, [])} for record_id, row in rows.items()}


def callers_by_name(records):
    links = [(name, record.id) for record in records if not record.is_test for name in referenced_names(record)]
    callers = defaultdict(set)
    for name, caller in links:
        callers[name].add(caller)
    return callers


def private_helpers(rows, links):
    helpers = defaultdict(list)
    singles = [record_id for record_id, row in rows.items() if row["single_caller_private"]]
    for record_id in singles:
        helpers[min(any_callers(links, record_id))].append(record_id)
    return {caller: sorted(ids) for caller, ids in helpers.items()}


def any_callers(links, function_id):
    return links.certain[function_id] | links.possible[function_id]


def fan_in_row(record, links, name_matches):
    return {
        "callers": caller_count(links, record.id),
        "caller_ids": sorted(links.certain[record.id]),
        "name_matches": len(name_matches),
        "single_caller_private": record.visibility == "private" and len(any_callers(links, record.id)) == 1,
        "pass_through": is_pass_through(record),
    }


def is_entangled(record, row):
    return record.visibility == "pub" and len(row["private_helpers"]) >= config.ENTANGLED_MIN_HELPERS


def is_pass_through(record):
    nodes = strip_forward_suffixes(record.statements[0].nodes) if len(record.statements) == 1 else []
    params = {name for name, _ in record.params}
    return is_plain_call(nodes) and forwards_parameters(split_arguments(nodes[-1].children), params)


def is_plain_call(nodes):
    shaped = len(nodes) >= 2 and is_group(nodes[-1], "(") and is_identifier(nodes[-2])
    return shaped and all(is_call_prefix(node) for node in nodes[:-2])


def is_call_prefix(node):
    return isinstance(node, Token) and (is_identifier(node) or node.text in CALL_PREFIX_TOKENS)


def strip_forward_suffixes(nodes):
    returns = bool(nodes) and isinstance(nodes[0], Token) and nodes[0].text == "return"
    return strip_suffixes(list(nodes[1:] if returns else nodes))


def strip_suffixes(nodes):
    suffix = next((suffix for suffix in FORWARD_SUFFIXES if ends_with(nodes, suffix)), None)
    return strip_suffixes(nodes[:-len(suffix)]) if suffix else nodes


def ends_with(nodes, suffix):
    tail = nodes[-len(suffix):]
    return len(nodes) > len(suffix) and all(isinstance(n, Token) and n.text == t for n, t in zip(tail, suffix))


def forwards_parameters(args, params):
    return all(forwards_parameter(arg, params) for arg in args)


def forwards_parameter(arg, params):
    texts = [node.text for node in arg if isinstance(node, Token)]
    whole = len(texts) == len(arg) and any(text in params for text in texts)
    return whole and all(text in params or text in FORWARD_ARGUMENT_TOKENS for text in texts)


def size(record):
    return {
        "lines": record.end_line - record.start_line + 1,
        "params": len(value_params(record)),
        "bool_params": sum(kind == "bool" for _, kind in value_params(record)),
        "max_depth": brace_depth(record.tree.children),
        "statements": len(record.statements),
    }


def brace_depth(nodes):
    depths = [brace_depth(node.children) + is_group(node, "{") for node in nodes if isinstance(node, Group)]
    return max(depths, default=0)
