from collections import Counter

from shape import open_conditions
from syntax import Group, is_group, is_punct, node_at

CLOSURE_LEVELS = 1
ARM_LEVELS = 2
MATCH = frozenset({"match"})
CLOSURE_MARKS = ("|", "||")
CLOSURE_FOLLOWS = frozenset({",", "=", "=>", "return", "move", ":", "&", "&&"})


def extra_levels(record):
    deepest = Counter()
    for line, level in line_levels(record.tree.children, 0):
        deepest[line] = max(deepest[line], level)
    return sum(deepest.values())


def line_levels(nodes, level):
    rows = zip(nodes, closure_levels(nodes, level), open_conditions(nodes, MATCH))
    return [found for row in rows for found in node_levels(*row)]


def closure_levels(nodes, level):
    spans = closure_spans(nodes)
    return [level + CLOSURE_LEVELS * sum(index in span for span in spans) for index in range(len(nodes))]


def node_levels(node, level, in_match):
    if not isinstance(node, Group):
        return [(node.line, level)]
    inner = arm_levels if in_match and is_group(node, "{") else line_levels
    return [(node.line, level), *inner(node.children, level)]


def arm_levels(nodes, level):
    return [found for arm in arms(nodes) for found in line_levels(arm, level + ARM_LEVELS * is_expression_arm(arm))]


def arms(nodes):
    bounds = [0]
    while bounds[-1] < len(nodes):
        bounds.append(arm_end(nodes, bounds[-1]))
    return [nodes[start:end] for start, end in zip(bounds, bounds[1:])]


def arm_end(nodes, start):
    value = index_of(nodes, start, "=>") + 1
    return value + 1 if is_group(node_at(nodes, value), "{") else index_of(nodes, value, ",") + 1


def is_expression_arm(arm):
    return not any(is_group(node, "{") for node in arm[index_of(arm, 0, "=>"):])


def index_of(nodes, start, text):
    return next((index for index in range(start, len(nodes)) if is_punct(nodes[index], text)), len(nodes))


def closure_spans(nodes):
    starts = [index for index in range(len(nodes)) if starts_closure(nodes, index)]
    return [span for span in (closure_span(nodes, start) for start in starts) if span]


def starts_closure(nodes, index):
    is_mark = any(is_punct(nodes[index], mark) for mark in CLOSURE_MARKS)
    return is_mark and (index == 0 or getattr(nodes[index - 1], "text", "") in CLOSURE_FOLLOWS)


def closure_span(nodes, start):
    body = start + 1 if is_punct(nodes[start], "||") else index_of(nodes, start + 1, "|") + 1
    has_block = is_group(node_at(nodes, body), "{") or is_punct(node_at(nodes, body), "->")
    return None if has_block else range(start, min(index_of(nodes, body, ","), index_of(nodes, body, ";")))
