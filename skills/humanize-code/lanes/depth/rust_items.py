from dataclasses import dataclass, field

from rust_adapter import build_tree, mentions_test, split_top_level, tokenize
from syntax import Token, flatten, is_group, is_identifier, is_keyword, is_punct, node_at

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
    pub_items: list = field(default_factory=list)
    code_tokens: list = field(default_factory=list)


def scan_items(text):
    found = FileItems()
    scan_nodes(build_tree(tokenize(text)), found)
    return found


def scan_nodes(nodes, found):
    for span in item_spans(nodes):
        if not is_test_span(span):
            read_span(span, found)


def item_spans(nodes):
    spans = [[]]
    for node in nodes:
        spans[-1].append(node)
        if ends_span(spans[-1]):
            spans.append([])
    return [span for span in spans if span]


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


def read_span(span, found):
    kind = span_kind(span)
    if kind == "mod" and is_group(span[-1], "{"):
        found.code_tokens += flatten(span[:-1])
        scan_nodes(span[-1].children, found)
        return
    found.code_tokens += flatten(span)
    if kind in NAMED_KINDS and is_pub(span):
        found.pub_items.append(named_item(span, kind))


def is_pub(nodes):
    return is_keyword(node_at(nodes, attribute_end(nodes)), "pub")


def named_item(span, kind):
    keyword = next(index for index, node in enumerate(span) if is_keyword(node, kind))
    name = span[keyword + 1]
    return Item(kind, name.text if is_identifier(name) else "", span[attribute_end(span)].line, members(span[keyword:], kind))


def members(nodes, kind):
    groups = [node for node in nodes if is_group(node, "{")] + [node for node in nodes if is_group(node, "(")]
    body = groups[0] if groups else None
    if body is None or kind not in ("struct", "enum"):
        return 0
    parts = split_top_level(body.children, ",")
    return len(parts) if kind == "enum" else sum(is_pub(part) for part in parts)
