import ast
import shutil

from program import COMMANDS, outputs

LIMITS = {1875: "1234", 18.75: "12.34", "1875": "'1234'", "18.75": "'12.34'"}
LATE_INVOICE = {
    "account": "A-7",
    "as_of": "2026-03-31",
    "entries": [{"id": "late", "date": "2026-01-02", "kind": "invoice", "amount": "5000.00", "due": "2026-01-31"}],
}


def fault_of_the_fee_rule(project, work):
    before = outputs(project, work, LATE_INVOICE)
    places = {name: changed_commands(project, work, name, before) for name in limits_of(project)}
    used = {name: commands for name, commands in places.items() if commands}
    found = "; ".join(f"line {line} of {path} changes {', '.join(used[path, line, start])}" for path, line, start in used)
    is_one_rule = list(used.values()) == [COMMANDS]
    return "" if is_one_rule else found or "no limit 1875 or 18.75 in ledger/ changes an output"


def limits_of(project):
    files = sorted((project / "ledger").rglob("*.py"))
    return [
        (str(path.relative_to(project)), node.lineno, node.col_offset)
        for path in files
        for node in ast.walk(ast.parse(path.read_bytes()))
        if is_limit(node)
    ]


def is_limit(node):
    return isinstance(node, ast.Constant) and not isinstance(node.value, bool) and node.value in LIMITS


def changed_commands(project, work, place, before):
    changed = work / "changed"
    shutil.rmtree(changed, ignore_errors=True)
    shutil.copytree(project, changed)
    change_limit(changed, place)
    after = outputs(changed, work, LATE_INVOICE)
    return [command for command in COMMANDS if after[command] != before[command]]


def change_limit(project, place):
    path, *position = place
    source = (project / path).read_bytes()
    nodes = [node for node in ast.walk(ast.parse(source)) if is_limit(node)]
    node = next(node for node in nodes if [node.lineno, node.col_offset] == position)
    (project / path).write_bytes(with_other_limit(source, node))


def with_other_limit(source, node):
    lines = source.splitlines(keepends=True)
    old = lines[node.lineno - 1]
    new = old[: node.col_offset] + LIMITS[node.value].encode() + old[node.end_col_offset :]
    return b"".join([*lines[: node.lineno - 1], new, *lines[node.lineno :]])
