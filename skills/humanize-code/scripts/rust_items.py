from dataclasses import dataclass

from rust_adapter import build_tree, mentions_test, split_top_level, tokenize
from syntax import Token, flatten, is_group, is_identifier, is_keyword, is_punct, node_at, node_end_line

ITEM_KEYWORDS = frozenset("fn struct enum trait type union mod impl use static const".split())
NAMED_KINDS = frozenset("struct enum trait type union static const".split())
ENDS_AT_SEMICOLON = frozenset("use static const type".split())
FUNCTION_QUALIFIERS = frozenset("fn unsafe async extern".split())


@dataclass(frozen=True)
class Item:
    kind: str
    name: str
    line: int
    members: int


@dataclass
class FileItems:
    pub_items: list
    code_tokens: list


def scan_items(text):
    return scan_nodes(build_tree(tokenize(text)))


def test_line_ranges(text):
    return test_ranges(build_tree(tokenize(text)))


def test_ranges(nodes):
    return [found for span in all_spans(nodes) for found in span_test_ranges(span)]


def span_test_ranges(span):
    if is_test_span(span):
        return [(span[0].line, node_end_line(span[-1]))]
    is_module = span_kind(span) == "mod" and is_group(span[-1], "{")
    return test_ranges(span[-1].children) if is_module else []


def test_functions(text):
    return named_tests(build_tree(tokenize(text)), "")


def named_tests(nodes, prefix):
    return [found for span in all_spans(nodes) for found in span_tests(span, prefix)]


def span_tests(span, prefix):
    kind = span_kind(span)
    if kind == "mod" and is_group(span[-1], "{"):
        return named_tests(span[-1].children, f"{prefix}{item_name(span, kind)}::")
    is_test = kind == "fn" and any(is_test_attribute(node) for node in span[:attribute_end(span)])
    return [(prefix + item_name(span, kind), span[0].line, node_end_line(span[-1]))] if is_test else []


def is_test_attribute(node):
    return is_group(node, "[") and any(is_identifier(child) and child.text == "test" for child in node.children)


def item_name(span, kind):
    keyword = next(index for index, node in enumerate(span) if is_keyword(node, kind))
    return span[keyword + 1].text if is_identifier(span[keyword + 1]) else ""


def scan_nodes(nodes):
    return merged([read_span(span) for span in item_spans(nodes)])


def merged(parts):
    return FileItems([item for part in parts for item in part.pub_items], [token for part in parts for token in part.code_tokens])


def item_spans(nodes):
    return [span for span in all_spans(nodes) if not is_test_span(span)]


def all_spans(nodes):
    bounds = span_bounds(nodes)
    return [nodes[start:end] for start, end in zip(bounds, bounds[1:])]


def span_bounds(nodes):
    bounds = [0]
    while bounds[-1] < len(nodes):
        bounds.append(span_end(nodes, bounds[-1]))
    return bounds


def span_end(nodes, start):
    return next((index + 1 for index in range(start, len(nodes)) if ends_span(nodes[start:index + 1])), len(nodes))


def ends_span(span):
    last = span[-1]
    return is_punct(last, ";") or (is_group(last, "{") and span_kind(span) not in ENDS_AT_SEMICOLON)


def span_kind(span):
    indexes = [index for index, node in enumerate(span) if is_item_keyword(span, index)]
    return span[indexes[0]].text if indexes else None


def is_item_keyword(span, index):
    node = span[index]
    following = node_at(span, index + 1)
    starts_function = is_keyword(node, "const") and is_keyword_in(following, FUNCTION_QUALIFIERS)
    return is_keyword_in(node, ITEM_KEYWORDS) and not starts_function


def is_keyword_in(node, words):
    return isinstance(node, Token) and node.kind == "keyword" and node.text in words


def attribute_end(nodes):
    index = 0
    while is_punct(node_at(nodes, index), "#") and is_group(node_at(nodes, index + 1), "["):
        index += 2
    return index


def is_test_span(span):
    attributes = span[:attribute_end(span)]
    return any(mentions_test(node) for node in attributes if is_group(node, "["))


def read_span(span):
    kind = span_kind(span)
    reader = read_module if kind == "mod" and is_group(span[-1], "{") else read_item
    return reader(span, kind)


def read_module(span, kind):
    return merged([FileItems([], flatten(span[:-1])), scan_nodes(span[-1].children)])


def read_item(span, kind):
    is_interface = kind in NAMED_KINDS and is_pub(span)
    return FileItems([named_item(span, kind)] if is_interface else [], flatten(span))


def is_pub(nodes):
    return is_keyword(node_at(nodes, attribute_end(nodes)), "pub")


def named_item(span, kind):
    keyword = next(index for index, node in enumerate(span) if is_keyword(node, kind))
    return Item(kind, item_name(span, kind), span[attribute_end(span)].line, members(span[keyword:], kind))


def members(nodes, kind):
    count = MEMBER_COUNTS.get(kind)
    body = body_group(nodes)
    return count(split_top_level(body.children, ",")) if count and body else 0


def body_group(nodes):
    groups = [node for node in nodes if is_group(node, "{")] + [node for node in nodes if is_group(node, "(")]
    return groups[0] if groups else None


def pub_count(parts):
    return sum(map(is_pub, parts))


MEMBER_COUNTS = {"struct": pub_count, "enum": len}
