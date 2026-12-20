from dataclasses import dataclass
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
    node_end_line,
)

LANGUAGE = "rust"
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
LITERAL_GROUPS = frozenset({"raw_string", "string", "char", "number"})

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

    def nested(self, name, in_test, interface=False):
        return Context(self.path, self.prefix + (name,), in_test, interface)


def extract_functions(text, path):
    records = []
    collect_items(build_tree(tokenize(text)), Context(path), records)
    return with_unique_ids(records)


def tokenize(text):
    tokens, position, line = [], 0, 1
    while position < len(text):
        match = TOKEN_PATTERN.match(text, position)
        group = match.lastgroup
        end = block_comment_end(text, position) if group == "block_comment" else match.end()
        piece = text[position:end]
        kind = token_kind(group, piece)
        if kind:
            tokens.append(Token(kind, piece, line))
        line += piece.count("\n")
        position = end
    return tokens


def token_kind(group, piece):
    if group in LITERAL_GROUPS:
        return "literal"
    if group == "lifetime" or group == "punct":
        return group
    if group != "ident":
        return None
    if piece in LITERAL_WORDS:
        return "literal"
    return "keyword" if piece in KEYWORDS else "ident"


def block_comment_end(text, position):
    depth, index = 1, position + 2
    while depth and index < len(text):
        if text.startswith("/*", index):
            depth, index = depth + 1, index + 2
        elif text.startswith("*/", index):
            depth, index = depth - 1, index + 2
        else:
            index += 1
    return index


def build_tree(tokens):
    root = []
    stack = [(None, root)]
    for token in tokens:
        if token.kind == "punct" and token.text in OPENERS:
            group = Group(token)
            stack[-1][1].append(group)
            stack.append((group, group.children))
        elif token.kind == "punct" and token.text in CLOSERS and len(stack) > 1:
            stack.pop()[0].close = token
        else:
            stack[-1][1].append(token)
    last_line = tokens[-1].line if tokens else 1
    for group, _ in stack[1:]:
        group.close = Token("punct", OPENERS[group.open.text], last_line)
    return root


def render(nodes):
    pieces, previous = [], None
    for token in flatten(nodes):
        if previous is not None and previous not in NO_SPACE_AFTER and token.text not in NO_SPACE_BEFORE:
            pieces.append(" ")
        pieces.append(token.text)
        previous = token.text
    return "".join(pieces)


def collect_items(nodes, context, records):
    index, attribute_test = 0, False
    while index < len(nodes):
        node = nodes[index]
        if is_punct(node, "#") and index + 1 < len(nodes) and is_group(nodes[index + 1], "["):
            attribute_test = attribute_test or mentions_test(nodes[index + 1])
            index += 2
            continue
        handler = ITEM_HANDLERS.get(node.text) if isinstance(node, Token) and node.kind == "keyword" else None
        if handler:
            item_context = Context(context.path, context.prefix, context.in_test or attribute_test, context.interface)
            index = handler(nodes, index, item_context, records)
            attribute_test = False
            continue
        if is_punct(node, ";") or is_group(node, "{"):
            attribute_test = False
        index += 1


def mentions_test(attribute):
    texts = {token.text for token in flatten(attribute.children)}
    return "test" in texts and "not" not in texts


def next_brace(nodes, index):
    while index < len(nodes) and not is_group(nodes[index], "{"):
        if is_punct(nodes[index], ";"):
            return None
        index += 1
    return index if index < len(nodes) else None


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
    is_trait_impl = any(is_keyword(node, "for") for node in header)
    inner = context.nested(impl_type_name(header), context.in_test, is_trait_impl)
    collect_items(nodes[brace].children, inner, records)
    return brace + 1


def collect_trait(nodes, index, context, records):
    brace = next_brace(nodes, index + 1)
    if brace is None or not is_identifier(nodes[index + 1]):
        return index + 1
    collect_items(nodes[brace].children, context.nested(nodes[index + 1].text, context.in_test, True), records)
    return brace + 1


def impl_type_name(header):
    _, start = read_generics(header, 0)
    after_for = [i for i, node in enumerate(header) if is_keyword(node, "for")]
    if after_for:
        start = after_for[0] + 1
    name = "impl"
    for node in header[start:]:
        if is_punct(node, "<") or is_keyword(node, "where"):
            break
        if is_identifier(node):
            name = node.text
    return name


def read_generics(nodes, index):
    if index >= len(nodes) or not is_punct(nodes[index], "<"):
        return [], index
    names, depth, expect_name = [], 0, True
    while index < len(nodes):
        node = nodes[index]
        depth += is_punct(node, "<") - is_punct(node, ">")
        index += 1
        if depth == 0:
            break
        if depth == 1 and expect_name and is_identifier(node):
            names.append(node.text)
        expect_name = depth == 1 and (is_punct(node, "<") or is_punct(node, ",") or is_keyword(node, "const"))
    return names, index


def read_return_type(nodes, index):
    if index >= len(nodes) or not is_punct(nodes[index], "->"):
        return "", index
    end = index + 1
    while end < len(nodes) and not ends_signature(nodes[end]):
        end += 1
    return render(nodes[index + 1:end]), end


def ends_signature(node):
    return is_keyword(node, "where") or is_group(node, "{") or is_punct(node, ";")


def collect_function(nodes, index, context, records):
    if index + 1 >= len(nodes) or not is_identifier(nodes[index + 1]):
        return index + 1
    generics, cursor = read_generics(nodes, index + 2)
    if cursor >= len(nodes) or not is_group(nodes[cursor], "("):
        return cursor
    params_group = nodes[cursor]
    return_type, cursor = read_return_type(nodes, cursor + 1)
    while cursor < len(nodes) and not ends_signature(nodes[cursor]):
        cursor += 1
    if cursor >= len(nodes) or not is_group(nodes[cursor], "{"):
        return cursor + 1
    start = qualifier_start(nodes, index)
    record = function_record(nodes, start, cursor, context, generics, params_group, return_type)
    records.append(record)
    collect_items(nodes[cursor].children, context.nested(record.name, record.is_test), records)
    return cursor + 1


def function_record(nodes, start, body_index, context, generics, params_group, return_type):
    fn_index = next(i for i in range(start, body_index) if is_keyword(nodes[i], "fn"))
    name = nodes[fn_index + 1].text
    qualifiers = frozenset(node.text for node in nodes[start:fn_index] if isinstance(node, Token))
    qualified_name = "::".join(context.prefix + (name,))
    body = nodes[body_index]
    return FunctionRecord(
        id=f"{context.path}::{qualified_name}",
        name=name,
        qualified_name=qualified_name,
        path=context.path,
        start_line=nodes[start].line,
        end_line=body.end_line,
        visibility="pub" if "pub" in qualifiers or context.interface else "private",
        params=parse_params(params_group.children),
        return_type=return_type,
        is_test=context.in_test,
        qualifiers=qualifiers,
        generics=generics,
        tokens=flatten(nodes[fn_index:body_index + 1]),
        tree=body,
        statements=statements_of(body.children),
    )


def qualifier_start(nodes, index):
    while index > 0 and is_qualifier(nodes, index - 1):
        index -= 1
    return index


def is_qualifier(nodes, index):
    node = nodes[index]
    if isinstance(node, Token):
        return (node.kind == "keyword" and node.text in QUALIFIERS) or (
            node.kind == "literal" and index > 0 and is_keyword(nodes[index - 1], "extern")
        )
    return is_group(node, "(") and index > 0 and is_keyword(nodes[index - 1], "pub")


def split_top_level(nodes, separator):
    parts, current, depth = [], [], 0
    for node in nodes:
        depth += is_punct(node, "<") - is_punct(node, ">")
        if depth == 0 and is_punct(node, separator):
            parts.append(current)
            current = []
        else:
            current.append(node)
    parts.append(current)
    return [part for part in parts if part]


def parse_params(nodes):
    return [parse_param(part) for part in split_top_level(nodes, ",")]


def parse_param(part):
    colon = next((i for i, node in enumerate(part) if is_punct(node, ":")), len(part))
    pattern = part[1:colon] if is_keyword(part[0], "mut") else part[:colon]
    if any(is_keyword(node, "self") for node in pattern):
        if colon < len(part):
            return ("self", render(part[colon + 1:]))
        return ("self", render([Token("keyword", "Self", node.line) if is_keyword(node, "self") else node for node in pattern]))
    return (render(pattern), render(part[colon + 1:]))


def split_statements(nodes):
    statements, current = [], []
    for index, node in enumerate(nodes):
        current.append(node)
        if is_punct(node, ";") or ends_block(current, nodes, index):
            statements.append(current)
            current = []
    if current:
        statements.append(current)
    return statements


def ends_block(current, nodes, index):
    if not is_group(nodes[index], "{"):
        return False
    following = nodes[index + 1] if index + 1 < len(nodes) else None
    if is_keyword(following, "else") or is_punct(following, ".") or is_punct(following, "?"):
        return False
    if len(current) >= 2 and is_punct(current[-2], "|"):
        return False
    head = statement_head(current)
    return is_group(head, "{") or (isinstance(head, Token) and head.text in BLOCK_STARTERS)


def statement_head(nodes):
    index = 0
    while index + 1 < len(nodes):
        if is_punct(nodes[index], "#") and is_group(nodes[index + 1], "["):
            index += 2
        elif isinstance(nodes[index], Token) and nodes[index].kind == "lifetime":
            index += 2
        else:
            break
    return nodes[index]


def statements_of(body_nodes):
    statements, offset = [], 0
    for nodes in split_statements(body_nodes):
        tokens = flatten(nodes)
        if not (len(nodes) == 1 and is_punct(nodes[0], ";")):
            statements.append(
                Statement(nodes, tokens, nodes[0].line, node_end_line(nodes[-1]), offset, offset + len(tokens))
            )
        offset += len(tokens)
    return statements


def with_unique_ids(records):
    seen = set()
    for record in records:
        if record.id in seen:
            record.id = f"{record.id}#{record.start_line}"
        seen.add(record.id)
    return records


ITEM_HANDLERS = {
    "mod": collect_module,
    "impl": collect_impl,
    "trait": collect_trait,
    "fn": collect_function,
}
