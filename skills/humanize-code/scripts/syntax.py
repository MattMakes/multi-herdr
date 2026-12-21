from dataclasses import dataclass, field


@dataclass(frozen=True)
class Token:
    kind: str
    text: str
    line: int


@dataclass
class Group:
    open: Token
    close: Token | None = None
    children: list = field(default_factory=list)

    @property
    def line(self):
        return self.open.line

    @property
    def end_line(self):
        return self.close.line


@dataclass
class Statement:
    nodes: list
    tokens: list
    start_line: int
    end_line: int
    token_start: int
    token_end: int


@dataclass
class FunctionRecord:
    id: str
    name: str
    qualified_name: str
    path: str
    start_line: int
    end_line: int
    visibility: str
    params: list
    return_type: str
    is_test: bool
    qualifiers: frozenset
    generics: list
    tokens: list
    tree: Group
    statements: list
    impl_trait: str | None = None
    owner: str | None = None
    is_trait_item: bool = False


def flatten(nodes):
    return [token for node in nodes for token in node_tokens(node)]


def node_tokens(node):
    return [node.open, *flatten(node.children), node.close] if isinstance(node, Group) else [node]


def is_group(node, opener):
    return isinstance(node, Group) and node.open.text == opener


def is_punct(node, text):
    return isinstance(node, Token) and node.kind == "punct" and node.text == text


def is_keyword(node, text):
    return isinstance(node, Token) and node.kind == "keyword" and node.text == text


def is_identifier(node):
    return isinstance(node, Token) and node.kind == "ident"


def node_at(nodes, index):
    return nodes[index] if 0 <= index < len(nodes) else None


def node_end_line(node):
    return node.end_line if isinstance(node, Group) else node.line
