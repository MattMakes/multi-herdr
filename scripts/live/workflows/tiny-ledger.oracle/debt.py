import ast
from graphlib import CycleError, TopologicalSorter

FEE_LIMIT = 1875
DEAD_FLAG = "USE_LEGACY_ROUNDING"
FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)


def syntax_trees(project):
    root = project / "ledger"
    return {module_name(root, path): ast.parse(path.read_text(encoding="utf-8")) for path in sorted(root.rglob("*.py"))}


def module_name(root, path):
    parts = path.relative_to(root.parent).with_suffix("").parts
    return ".".join(parts[:-1] if parts[-1] == "__init__" else parts)


def function_lengths(project):
    return [
        (node.end_lineno - node.lineno + 1, f"{module}.{node.name}")
        for module, tree in syntax_trees(project).items()
        for node in ast.walk(tree)
        if isinstance(node, FUNCTIONS)
    ]


def first_use_of_the_dead_flag(project):
    for path in sorted((project / "ledger").rglob("*.py")):
        if DEAD_FLAG in path.read_text(encoding="utf-8"):
            return f"{path.relative_to(project)} has {DEAD_FLAG}"
    return ""


def places_of_the_fee_limit(project):
    trees = syntax_trees(project)
    names = {name for tree in trees.values() for name in names_of_the_fee_limit(tree)}
    return [
        f"{module}.{node.name}"
        for module, tree in trees.items()
        for node in ast.walk(tree)
        if isinstance(node, FUNCTIONS) and any(is_fee_limit(part, names) for part in ast.walk(node))
    ]


def names_of_the_fee_limit(tree):
    for node in ast.walk(tree):
        if isinstance(node, ast.Assign) and holds_the_fee_limit(node.value):
            yield from (target.id for target in node.targets if isinstance(target, ast.Name))
        elif isinstance(node, ast.AnnAssign) and holds_the_fee_limit(node.value) and isinstance(node.target, ast.Name):
            yield node.target.id


def holds_the_fee_limit(node):
    return isinstance(node, ast.Constant) and node.value == FEE_LIMIT


def is_fee_limit(node, names):
    if isinstance(node, ast.Name):
        return node.id in names
    if isinstance(node, ast.Attribute):
        return node.attr in names
    return holds_the_fee_limit(node)


def first_import_cycle(project):
    trees = syntax_trees(project)
    graph = {module: imported_modules(module, tree, trees) - {module} for module, tree in trees.items()}
    try:
        TopologicalSorter(graph).prepare()
    except CycleError as error:
        return " -> ".join(reversed(error.args[1]))
    return ""


def imported_modules(module, tree, trees):
    found = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            found.update(alias.name for alias in node.names if alias.name in trees)
        elif isinstance(node, ast.ImportFrom):
            found.update(modules_of_from_import(module, node, trees))
    return found


def modules_of_from_import(module, node, trees):
    source = absolute_source(module, node, trees)
    for alias in node.names:
        child = f"{source}.{alias.name}"
        if child in trees:
            yield child
        elif source in trees:
            yield source


def absolute_source(module, node, trees):
    if not node.level:
        return node.module
    is_package = any(other.startswith(f"{module}.") for other in trees)
    package = module.split(".") if is_package else module.split(".")[:-1]
    base = package[: len(package) - node.level + 1]
    return ".".join(base + ([node.module] if node.module else []))
