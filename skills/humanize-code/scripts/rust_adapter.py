from dataclasses import dataclass, replace
from itertools import accumulate, tee
import re

from syntax import (
    FunctionRecord,
    Group,
    Statement,
    Token,
    flatten,
    is_group,
    is_identifier,
    is_keyword,
    is_punct,
    node_at,
    node_end_line,
)

SUFFIX = ".rs"
CONDITION_KEYWORDS = frozenset({"if", "while", "match"})

KEYWORDS = frozenset(
    "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod "
    "move mut pub ref return self Self static struct super trait type unsafe use where while yield".split()
)
LITERAL_WORDS = frozenset({"true", "false"})
OPENERS = {"(": ")", "[": "]", "{": "}"}
CLOSERS = frozenset(OPENERS.values())
BLOCK_STARTERS = frozenset("if match for while loop unsafe fn struct enum impl mod trait async".split())
QUALIFIERS = frozenset("pub async const unsafe extern default".split())
NO_SPACE_AFTER = frozenset({"&", "(", "[", "<", "::", "*"})
NO_SPACE_BEFORE = frozenset({")", "]", ",", ">", "::", "<", ";", "?", "("})
GROUP_KINDS = {
    "raw_string": "literal",
    "string": "literal",
    "char": "literal",
    "number": "literal",
    "lifetime": "lifetime",
    "punct": "punct",
}
COMMENT_MARK = re.compile(r"/\*|\*/")

TOKEN_PATTERN = re.compile(
    r"""
    (?P<space>\s+)
  | (?P<line_comment>//[^\n]*)
  | (?P<block_comment>/\*)
  | (?P<raw_string>b?r(?P<hashes>\#*)".*?"(?P=hashes))
  | (?P<string>b?"(?:\\.|[^"\\])*")
  | (?P<char>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^\\'\n])')
  | (?P<lifetime>'[A-Za-z_][A-Za-z0-9_]*)
  | (?P<number>(?:0x[0-9a-fA-F_]+|0o[0-7_]+|0b[01_]+|[0-9][0-9_]*(?:\.[0-9][0-9_]*)?(?:[eE][+-]?[0-9_]+)?)(?:[a-z][a-z0-9]*)?)
  | (?P<ident>r\#[A-Za-z_][A-Za-z0-9_]*|[A-Za-z_][A-Za-z0-9_]*)
  | (?P<punct>::|->|=>|==|!=|<=|>=|&&|\|\||\+=|-=|\*=|/=|%=|\^=|&=|\|=|\.\.=|\.\.\.|\.\.|.)
    """,
    re.VERBOSE | re.DOTALL,
)


@dataclass(frozen=True)
class Context:
    path: str
    prefix: tuple = ()
    in_test: bool = False
    interface: bool = False
    impl_trait: str | None = None
    owner: str | None = None

    def nested(self, name, in_test):
        return Context(self.path, self.prefix + (name,), in_test)

    def inside_type(self, name, is_interface, impl_trait=None):
        return replace(self.nested(name, self.in_test), interface=is_interface, impl_trait=impl_trait, owner=name)


@dataclass
class Piece:
    kind: str | None
    text: str
    end: int


@dataclass
class Signature:
    name_index: int
    generics: list
    params_index: int
    body_index: int


class TreeBuilder:
    def __init__(self):
        self.root = []
        self.open_groups = []

    def children(self):
        return self.open_groups[-1].children if self.open_groups else self.root

    def add(self, token):
        closes = token.kind == "punct" and token.text in CLOSERS and self.open_groups
        action = self.open if is_opener(token) else self.close if closes else self.children().append
        action(token)

    def open(self, token):
        group = Group(token)
        self.children().append(group)
        self.open_groups.append(group)

    def close(self, token):
        self.open_groups.pop().close = token

    def finish(self, last_line):
        closers = [Token("punct", OPENERS[group.open.text], last_line) for group in reversed(self.open_groups)]
        for closer in closers:
            self.close(closer)
        return self.root


@dataclass
class ItemWalk:
    nodes: list
    context: Context
    records: list
    index: int = 0
    attribute_test: bool = False

    def step(self):
        node = self.nodes[self.index]
        action = (
            self.read_attribute if self.starts_attribute()
            else self.read_item if item_handler(node)
            else self.end_statement if is_punct(node, ";") or is_group(node, "{")
            else self.skip
        )
        action()

    def starts_attribute(self):
        following = self.index + 1 < len(self.nodes) and is_group(self.nodes[self.index + 1], "[")
        return is_punct(self.nodes[self.index], "#") and following

    def read_attribute(self):
        self.attribute_test = self.attribute_test or mentions_test(self.nodes[self.index + 1])
        self.index += 2

    def read_item(self):
        context = replace(self.context, in_test=self.context.in_test or self.attribute_test)
        self.index = item_handler(self.nodes[self.index])(self.nodes, self.index, context, self.records)
        self.attribute_test = False

    def end_statement(self):
        self.attribute_test = False
        self.index += 1

    def skip(self):
        self.index += 1


def extract_functions(text, path):
    return with_unique_ids(collect_items(build_tree(tokenize(text)), Context(path), []))


def tokenize(text):
    pieces = split_pieces(text)
    lines = accumulate((piece.text.count("\n") for piece in pieces), initial=1)
    return [Token(piece.kind, piece.text, line) for piece, line in zip(pieces, lines) if piece.kind]


def split_pieces(text):
    pieces = [Piece(None, "", 0)]
    while pieces[-1].end < len(text):
        pieces.append(next_piece(text, pieces[-1].end))
    return pieces[1:]


def next_piece(text, position):
    match = TOKEN_PATTERN.match(text, position)
    end = block_comment_end(text, position) if match.lastgroup == "block_comment" else match.end()
    return Piece(token_kind(match.lastgroup, text[position:end]), text[position:end], end)


def token_kind(group, piece):
    return ident_kind(piece) if group == "ident" else GROUP_KINDS.get(group)


def ident_kind(piece):
    return "literal" if piece in LITERAL_WORDS else "keyword" if piece in KEYWORDS else "ident"


def block_comment_end(text, position):
    marks, steps = tee(COMMENT_MARK.finditer(text, position))
    depths = accumulate(1 if mark.group() == "/*" else -1 for mark in steps)
    return next((mark.end() for mark, depth in zip(marks, depths) if depth == 0), len(text))


def is_opener(token):
    return token.kind == "punct" and token.text in OPENERS


def build_tree(tokens):
    builder = TreeBuilder()
    for token in tokens:
        builder.add(token)
    return builder.finish(tokens[-1].line if tokens else 1)


def render(nodes):
    texts = [token.text for token in flatten(nodes)]
    gaps = [""] + [" " if needs_space(before, after) else "" for before, after in zip(texts, texts[1:])]
    return "".join(gap + text for gap, text in zip(gaps, texts))


def needs_space(before, after):
    return before not in NO_SPACE_AFTER and after not in NO_SPACE_BEFORE


def find(nodes, start, predicate):
    return next((index for index in range(start, len(nodes)) if predicate(nodes[index])), len(nodes))


def collect_items(nodes, context, records):
    walk = ItemWalk(nodes, context, records)
    while walk.index < len(nodes):
        walk.step()
    return records


def item_handler(node):
    return ITEM_HANDLERS.get(node.text) if isinstance(node, Token) and node.kind == "keyword" else None


def mentions_test(attribute):
    texts = {token.text for token in flatten(attribute.children)}
    return "test" in texts and "not" not in texts


def ends_item_header(node):
    return is_group(node, "{") or is_punct(node, ";")


def next_brace(nodes, index):
    stop = find(nodes, index, ends_item_header)
    return stop if is_group(node_at(nodes, stop), "{") else None


def collect_module(nodes, index, context, records):
    brace = next_brace(nodes, index + 1)
    if brace is None or not is_identifier(nodes[index + 1]):
        return index + 1
    collect_items(nodes[brace].children, context.nested(nodes[index + 1].text, context.in_test), records)
    return brace + 1


def collect_impl(nodes, index, context, records):
    brace = next_brace(nodes, index + 1)
    if brace is None:
        return index + 1
    header = nodes[index + 1:brace]
    trait = impl_trait_name(header) if is_trait_impl(header) else None
    collect_items(nodes[brace].children, context.inside_type(impl_type_name(header), trait is not None, trait), records)
    return brace + 1


def collect_trait(nodes, index, context, records):
    brace = next_brace(nodes, index + 1)
    if brace is None or not is_identifier(nodes[index + 1]):
        return index + 1
    collect_items(nodes[brace].children, context.inside_type(nodes[index + 1].text, True), records)
    return brace + 1


def is_trait_impl(header):
    return any(is_keyword(node, "for") for node in header)


def impl_type_name(header):
    start = type_start(header)
    names = [node.text for node in header[start:find(header, start, ends_type_name)] if is_identifier(node)]
    return names[-1] if names else "impl"


def impl_trait_name(header):
    start = read_generics(header, 0)[1]
    names = [node.text for node in header[start:find(header, start, ends_trait_name)] if is_identifier(node)]
    return names[-1] if names else "impl"


def ends_trait_name(node):
    return is_punct(node, "<") or is_keyword(node, "for")


def type_start(header):
    after_for = [index + 1 for index, node in enumerate(header) if is_keyword(node, "for")]
    return after_for[0] if after_for else read_generics(header, 0)[1]


def ends_type_name(node):
    return is_punct(node, "<") or is_keyword(node, "where")


def read_generics(nodes, index):
    end = generics_end(nodes, index) if is_punct(node_at(nodes, index), "<") else index
    return generic_names(nodes[index:end]), end


def angle_step(node):
    return is_punct(node, "<") - is_punct(node, ">")


def generics_end(nodes, index):
    depths = accumulate(angle_step(node) for node in nodes[index:])
    return next((index + offset + 1 for offset, depth in enumerate(depths) if depth == 0), len(nodes))


def generic_names(span):
    depths = list(accumulate(angle_step(node) for node in span))
    starts = [depth == 1 and starts_generic_name(node) for node, depth in zip(span, depths)]
    return [node.text for node, depth, expect in zip(span[1:], depths[1:], starts) if depth == 1 and expect and is_identifier(node)]


def starts_generic_name(node):
    return is_punct(node, "<") or is_punct(node, ",") or is_keyword(node, "const")


def read_return_type(nodes, index):
    arrow = is_punct(node_at(nodes, index), "->")
    return render(nodes[index + 1:find(nodes, index + 1, ends_signature)]) if arrow else ""


def ends_signature(node):
    return is_keyword(node, "where") or ends_item_header(node)


def collect_function(nodes, index, context, records):
    signature = read_signature(nodes, index)
    if not has_body(nodes, signature):
        return index + 1
    record = function_record(nodes, qualifier_start(nodes, index), signature, context)
    records.append(record)
    collect_items(record.tree.children, context.nested(record.name, record.is_test), records)
    return signature.body_index + 1


def read_signature(nodes, index):
    generics, params_index = read_generics(nodes, index + 2)
    return Signature(index + 1, generics, params_index, find(nodes, params_index + 1, ends_item_header))


def has_body(nodes, signature):
    named = is_identifier(node_at(nodes, signature.name_index))
    with_params = is_group(node_at(nodes, signature.params_index), "(")
    return named and with_params and is_group(node_at(nodes, signature.body_index), "{")


def function_record(nodes, start, signature, context):
    return FunctionRecord(
        **identity_fields(nodes[signature.name_index].text, context),
        **header_fields(nodes, start, signature, context),
        **body_fields(nodes, signature),
    )


def identity_fields(name, context):
    qualified_name = "::".join(context.prefix + (name,))
    place = {"path": context.path, "is_test": context.in_test, "impl_trait": context.impl_trait}
    owner = {"owner": context.owner, "is_trait_item": context.interface}
    return {"id": f"{context.path}::{qualified_name}", "name": name, "qualified_name": qualified_name, **place, **owner}


def header_fields(nodes, start, signature, context):
    qualifiers = frozenset(node.text for node in nodes[start:signature.name_index - 1] if isinstance(node, Token))
    return {
        "start_line": nodes[start].line,
        "visibility": "pub" if "pub" in qualifiers or context.interface else "private",
        "qualifiers": qualifiers,
        "generics": signature.generics,
        "params": parse_params(nodes[signature.params_index].children),
        "return_type": read_return_type(nodes, signature.params_index + 1),
    }


def body_fields(nodes, signature):
    body = nodes[signature.body_index]
    return {
        "end_line": body.end_line,
        "tokens": flatten(nodes[signature.name_index - 1:signature.body_index + 1]),
        "tree": body,
        "statements": statements_of(body.children),
    }


def qualifier_start(nodes, index):
    return next((before + 1 for before in range(index - 1, -1, -1) if not is_qualifier(nodes, before)), 0)


def is_qualifier(nodes, index):
    node = nodes[index]
    previous = nodes[index - 1] if index > 0 else None
    keyword = isinstance(node, Token) and node.kind == "keyword" and node.text in QUALIFIERS
    abi = isinstance(node, Token) and node.kind == "literal" and is_keyword(previous, "extern")
    return keyword or abi or (is_group(node, "(") and is_keyword(previous, "pub"))


def split_top_level(nodes, separator):
    depths = accumulate(angle_step(node) for node in nodes)
    cuts = [index for index, depth in enumerate(depths) if depth == 0 and is_punct(nodes[index], separator)]
    bounds = zip([-1] + cuts, cuts + [len(nodes)])
    return [nodes[after + 1:before] for after, before in bounds if before > after + 1]


def parse_params(nodes):
    return [parse_param(part) for part in split_top_level(nodes, ",")]


def is_colon(node):
    return is_punct(node, ":")


def parse_param(part):
    colon = find(part, 0, is_colon)
    pattern = part[1:colon] if is_keyword(part[0], "mut") else part[:colon]
    is_self = any(is_keyword(node, "self") for node in pattern)
    return self_param(pattern, part[colon + 1:]) if is_self else (render(pattern), render(part[colon + 1:]))


def self_param(pattern, annotation):
    return ("self", render(annotation) if annotation else render([self_type(node) for node in pattern]))


def self_type(node):
    return Token("keyword", "Self", node.line) if is_keyword(node, "self") else node


def split_statements(nodes):
    bounds = [0]
    for index in range(len(nodes)):
        bounds += [index + 1] if ends_statement(nodes[bounds[-1]:index + 1], nodes, index) else []
    return [nodes[start:end] for start, end in zip(bounds, bounds[1:] + [len(nodes)]) if end > start]


def ends_statement(current, nodes, index):
    return is_punct(nodes[index], ";") or ends_block(current, nodes, index)


def ends_block(current, nodes, index):
    opens = is_group(nodes[index], "{") and not continues_expression(node_at(nodes, index + 1))
    return opens and not is_closure_body(current) and starts_block(statement_head(current))


def continues_expression(following):
    return is_keyword(following, "else") or is_punct(following, ".") or is_punct(following, "?")


def is_closure_body(current):
    return len(current) >= 2 and is_punct(current[-2], "|")


def starts_block(head):
    return is_group(head, "{") or (isinstance(head, Token) and head.text in BLOCK_STARTERS)


def statement_head(nodes):
    index = 0
    while index + 1 < len(nodes) and is_prefix(nodes, index):
        index += 2
    return nodes[index]


def is_prefix(nodes, index):
    attribute = is_punct(nodes[index], "#") and is_group(nodes[index + 1], "[")
    return attribute or (isinstance(nodes[index], Token) and nodes[index].kind == "lifetime")


def statements_of(body_nodes):
    parts = split_statements(body_nodes)
    token_lists = [flatten(nodes) for nodes in parts]
    offsets = accumulate((len(tokens) for tokens in token_lists), initial=0)
    return [
        statement(nodes, tokens, offset)
        for nodes, tokens, offset in zip(parts, token_lists, offsets)
        if not is_lone_semicolon(nodes)
    ]


def statement(nodes, tokens, offset):
    return Statement(nodes, tokens, nodes[0].line, node_end_line(nodes[-1]), offset, offset + len(tokens))


def is_lone_semicolon(nodes):
    return len(nodes) == 1 and is_punct(nodes[0], ";")


def with_unique_ids(records):
    ids = [record.id for record in records]
    first = {key: index for index, key in reversed(list(enumerate(ids)))}
    repeated = [index for index, key in enumerate(ids) if first[key] != index]
    for index in repeated:
        records[index].id = f"{ids[index]}#{records[index].start_line}"
    return records


ITEM_HANDLERS = {
    "mod": collect_module,
    "impl": collect_impl,
    "trait": collect_trait,
    "fn": collect_function,
}
