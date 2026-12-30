import ast
from graphlib import CycleError, TopologicalSorter

DEAD_FLAG = "USE_LEGACY_ROUNDING"


def product_files(project):
    return sorted((project / "ledger").rglob("*.py"))


def first_use_of_the_dead_flag(project):
    texts = {path: path.read_text(encoding="utf-8") for path in product_files(project)}
    uses = [f"{path.relative_to(project)} has {DEAD_FLAG}" for path, text in texts.items() if DEAD_FLAG in text]
    return uses[0] if uses else ""


def module_name(project, path):
    parts = path.relative_to(project).with_suffix("").parts
    return ".".join(parts).removesuffix(".__init__")


def first_import_cycle(project):
    files = {module_name(project, path): path for path in product_files(project)}
    graph = {module: imported_modules(module, path, files) - {module} for module, path in files.items()}
    cycle = []
    try:
        TopologicalSorter(graph).prepare()
    except CycleError as error:
        cycle = reversed(error.args[1])
    return " -> ".join(cycle)


def imported_modules(module, path, files):
    package = module if path.name == "__init__.py" else module.rpartition(".")[0]
    nodes = ast.walk(ast.parse(path.read_text(encoding="utf-8")))
    return set().union(*(names_of_import(package, node) for node in nodes)) & set(files)


def names_of_import(package, node):
    plain = {alias.name for alias in node.names} if isinstance(node, ast.Import) else set()
    return names_of_from_import(package, node) if isinstance(node, ast.ImportFrom) else plain


def names_of_from_import(package, node):
    parents = package.split(".")
    base = parents[: len(parents) - node.level + 1] if node.level else []
    source = ".".join([*base, *filter(None, [node.module])])
    children = [f"{source}.{alias.name}" for alias in node.names]
    is_only_children = source == "ledger"
    return set(children if is_only_children else [source, *children])
