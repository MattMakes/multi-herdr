from collections import defaultdict
from dataclasses import dataclass, field
from difflib import SequenceMatcher
import re

import config
from syntax import Group, Token, flatten, is_group, is_identifier, is_punct
from workspace import adapter_for

NORMAL_FORMS = {"ident": "ID", "lifetime": "ID", "literal": "LIT"}
FORWARD_ARGUMENT_TOKENS = frozenset({"&", "mut", "*"})
CALL_PREFIX_TOKENS = frozenset({".", "::", "self", "Self", "super", "crate"})
FORWARD_SUFFIXES = (("?",), (".", "await"), (";",))


@dataclass
class Call:
    name: str
    line: int
    args: list
    is_method: bool


@dataclass
class Holes:
    data: set = field(default_factory=set)
    structural: int = 0


def normalise(tokens):
    return [NORMAL_FORMS.get(token.kind, token.text) for token in tokens]


def similarity(a, b):
    first, second = sorted((a, b), key=lambda record: record.id)
    matcher = SequenceMatcher(None, normalise(first.tokens), normalise(second.tokens), autojunk=False)
    return round(matcher.ratio(), 3)


def band(ratio):
    return next((name for name, floor in config.BANDS if ratio >= floor), None)


def is_comparable(record):
    return not record.is_test and len(record.tokens) >= config.MIN_TOKENS


def similar_pairs(targets, population, floor):
    sequences = interned_sequences(targets + population)
    pairs = {}
    comparable = list(filter(is_comparable, population))
    for target in filter(is_comparable, targets):
        matcher = SequenceMatcher(None, autojunk=False)
        matcher.set_seq2(sequences[target.id])
        for other in comparable:
            key = tuple(sorted((target.id, other.id)))
            if other.id == target.id or key in pairs:
                continue
            if passes_bounds(matcher, sequences[other.id], floor):
                ratio = similarity(target, other)
                if ratio >= floor:
                    pairs[key] = ratio
    return sorted((a, b, ratio) for (a, b), ratio in pairs.items())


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
    holes = Holes()
    split = adapter_for(a.path).split_statements
    template = unify_units(a.tree.children, b.tree.children, holes, split)
    larger = max(len(flatten(a.tree.children)), len(flatten(b.tree.children)))
    return {
        "holes": len(holes.data) + holes.structural,
        "data_holes": len(holes.data),
        "structural_holes": holes.structural,
        "template_ratio": round(template / larger, 3) if larger else 1.0,
    }


def unify_units(nodes_a, nodes_b, holes, split):
    units_a, units_b = split(nodes_a), split(nodes_b)
    shapes_a = [tuple(normalise(flatten(unit))) for unit in units_a]
    shapes_b = [tuple(normalise(flatten(unit))) for unit in units_b]
    template = 0
    for tag, i1, i2, j1, j2 in SequenceMatcher(None, shapes_a, shapes_b, autojunk=False).get_opcodes():
        if tag == "equal" or (tag == "replace" and i2 - i1 == j2 - j1):
            template += sum(unify_unit(ua, ub, holes, split) for ua, ub in zip(units_a[i1:i2], units_b[j1:j2]))
        else:
            holes.structural += 1
    return template


def unify_unit(unit_a, unit_b, holes, split):
    if skeleton(unit_a) != skeleton(unit_b):
        holes.structural += 1
        return 0
    template = 0
    for node_a, node_b in zip(unit_a, unit_b):
        if isinstance(node_a, Group):
            template += 2 + unify_units(node_a.children, node_b.children, holes, split)
        elif node_a.text == node_b.text:
            template += 1
        else:
            holes.data.add((node_a.text, node_b.text))
    return template


def skeleton(nodes):
    return tuple(("group", node.open.text) if isinstance(node, Group) else NORMAL_FORMS.get(node.kind, node.text) for node in nodes)


def signature_bucket(record):
    renames = {name: f"T{index}" for index, name in enumerate(record.generics)}

    def renamed(text):
        return re.sub(r"\b[A-Za-z_]\w*\b", lambda match: renames.get(match.group(0), match.group(0)), text)

    types = sorted(renamed(kind) for _, kind in record.params)
    return f"({', '.join(types)}) -> {renamed(record.return_type or '()')}"


def components(record):
    names = statement_names(record)
    parent = list(range(len(names)))
    first_user = {}
    for index, used in enumerate(names):
        for name in sorted(used):
            if name in first_user:
                join(parent, first_user[name], index)
            else:
                first_user[name] = index
    return component_rows(record, names, parent)


def statement_names(record):
    names = [local_names(statement.nodes, False) for statement in record.statements]
    params = {name for name, _ in record.params}
    if len(names) >= 2:
        everywhere = {param for param in params if all(param in used for used in names)}
        names = [used - everywhere for used in names]
    return names


def local_names(nodes, inside_braces):
    names = set()
    for index, node in enumerate(nodes):
        if isinstance(node, Group):
            names |= local_names(node.children, node.open.text == "{")
        elif is_local_name(nodes, index, inside_braces):
            names.add(node.text)
    return names


def is_local_name(nodes, index, inside_braces):
    node = nodes[index]
    if not is_identifier(node) or not (node.text[0].islower() or node.text[0] == "_"):
        return False
    before = nodes[index - 1] if index > 0 else None
    after = nodes[index + 1] if index + 1 < len(nodes) else None
    if is_punct(before, ".") or is_punct(before, "::"):
        return False
    if is_group(after, "(") or is_punct(after, "!") or is_punct(after, "::"):
        return False
    return not (inside_braces and is_punct(after, ":"))


def join(parent, a, b):
    root_a, root_b = find(parent, a), find(parent, b)
    parent[max(root_a, root_b)] = min(root_a, root_b)


def find(parent, index):
    while parent[index] != index:
        index = parent[index]
    return index


def component_rows(record, names, parent):
    members = defaultdict(list)
    for index in range(len(names)):
        members[find(parent, index)].append(index)
    rows = []
    for indexes in sorted(members.values()):
        rows.append({
            "statements": indexes,
            "lines": [[record.statements[i].start_line, record.statements[i].end_line] for i in indexes],
            "names": sorted(set().union(*(names[i] for i in indexes))),
        })
    return rows


def is_split_candidate(rows):
    large = [row for row in rows if len(row["statements"]) >= config.SPLIT_MIN_STATEMENTS]
    return len(large) >= config.SPLIT_MIN_COMPONENTS


def value_params(record):
    return [(name, kind) for name, kind in record.params if name != "self"]


def flag_parameters(record, population):
    flags = []
    conditions = adapter_for(record.path).CONDITION_KEYWORDS
    for position, (name, kind) in enumerate(value_params(record)):
        if kind != "bool":
            continue
        uses = condition_uses(record.tree.children, name, False, conditions)
        if uses and all(uses):
            flags.append({
                "param": name,
                "uses": len(uses),
                "literal_call_sites": literal_call_sites(record, position, population),
            })
    return flags


def condition_uses(nodes, name, in_condition, conditions):
    uses, open_condition = [], False
    for index, node in enumerate(nodes):
        if isinstance(node, Token) and node.kind == "keyword" and node.text in conditions:
            open_condition = True
        elif open_condition and is_group(node, "{"):
            open_condition = False
            uses += condition_uses(node.children, name, in_condition, conditions)
        elif isinstance(node, Group):
            uses += condition_uses(node.children, name, in_condition or open_condition, conditions)
        elif node.text == name and is_identifier(node) and not (index > 0 and is_punct(nodes[index - 1], ".")):
            uses.append(in_condition or open_condition)
    return uses


def literal_call_sites(record, position, population):
    sites = []
    for caller in population:
        if caller.is_test:
            continue
        for call in calls_of(caller):
            if call.name == record.name and position < len(call.args) and is_bool_literal(call.args[position]):
                sites.append({"path": caller.path, "line": call.line, "value": call.args[position][0].text})
    return sorted(sites, key=lambda site: (site["path"], site["line"], site["value"]))


def is_bool_literal(arg):
    return len(arg) == 1 and isinstance(arg[0], Token) and arg[0].text in ("true", "false")


def calls_of(record):
    return calls_in(record.tree.children)


def calls_in(nodes):
    calls = []
    for index, node in enumerate(nodes):
        if isinstance(node, Group):
            calls += calls_in(node.children)
        elif is_identifier(node) and index + 1 < len(nodes) and is_group(nodes[index + 1], "("):
            is_method = index > 0 and is_punct(nodes[index - 1], ".")
            calls.append(Call(node.text, node.line, split_arguments(nodes[index + 1].children), is_method))
    return calls


def split_arguments(nodes):
    args, current = [], []
    for node in nodes:
        if is_punct(node, ","):
            args.append(current)
            current = []
        else:
            current.append(node)
    if current:
        args.append(current)
    return args


def referenced_names(record):
    names = {call.name for call in calls_of(record)}
    tokens = flatten(record.tree.children)
    for index in range(1, len(tokens)):
        if is_identifier(tokens[index]) and tokens[index - 1].text == "::":
            names.add(tokens[index].text)
    return names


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
    callers_by_name = defaultdict(set)
    for record in records:
        if not record.is_test:
            for name in referenced_names(record):
                callers_by_name[name].add(record.id)
    rows = {record.id: fan_in_row(record, callers_by_name) for record in records}
    helpers = defaultdict(list)
    for record_id, row in rows.items():
        if row["single_caller_private"]:
            helpers[row["caller_ids"][0]].append(record_id)
    for record_id, row in rows.items():
        row["private_helpers"] = sorted(helpers[record_id])
    return rows


def fan_in_row(record, callers_by_name):
    caller_ids = sorted(callers_by_name[record.name] - {record.id})
    return {
        "callers": len(caller_ids),
        "caller_ids": caller_ids,
        "single_caller_private": record.visibility == "private" and len(caller_ids) == 1,
        "pass_through": is_pass_through(record),
    }


def is_entangled(record, row):
    return record.visibility == "pub" and len(row["private_helpers"]) >= config.ENTANGLED_MIN_HELPERS


def is_pass_through(record):
    if len(record.statements) != 1:
        return False
    nodes = strip_forward_suffixes(record.statements[0].nodes)
    if len(nodes) < 2 or not is_group(nodes[-1], "(") or not is_identifier(nodes[-2]):
        return False
    prefix_ok = all(is_identifier(node) or node.text in CALL_PREFIX_TOKENS for node in nodes[:-2] if isinstance(node, Token))
    if not prefix_ok or any(isinstance(node, Group) for node in nodes[:-2]):
        return False
    return forwards_parameters(split_arguments(nodes[-1].children), {name for name, _ in record.params})


def strip_forward_suffixes(nodes):
    nodes = list(nodes)
    if nodes and isinstance(nodes[0], Token) and nodes[0].text == "return":
        nodes = nodes[1:]
    changed = True
    while changed:
        changed = False
        for suffix in FORWARD_SUFFIXES:
            tail = nodes[-len(suffix):]
            if len(nodes) > len(suffix) and all(isinstance(n, Token) and n.text == t for n, t in zip(tail, suffix)):
                nodes, changed = nodes[:-len(suffix)], True
    return nodes


def forwards_parameters(args, params):
    for arg in args:
        texts = [node.text for node in arg if isinstance(node, Token)]
        if len(texts) != len(arg) or not any(text in params for text in texts):
            return False
        if not all(text in params or text in FORWARD_ARGUMENT_TOKENS for text in texts):
            return False
    return True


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
