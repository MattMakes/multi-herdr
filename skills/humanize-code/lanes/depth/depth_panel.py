from collections import defaultdict
from functools import cached_property
import math
from pathlib import Path

import config
import shape
from history import Git
from rust_items import scan_items
from syntax import flatten
from workspace import functions_in_text

EXTERNAL_EFFECTS = frozenset({"net", "process"})
LOCAL_EFFECTS = frozenset({"fs", "env", "time"})
CATEGORIES = (("external", EXTERNAL_EFFECTS), ("local-substitutable", LOCAL_EFFECTS))
BOUNCE_DEPTH = 2
CLUSTER_MIN_SHARED = 3
CLUSTER_MIN_CONFIDENCE = 0.3
WIDE_COMMIT_FILES = 30
SHALLOW_MIN_FORWARDER_SHARE = 0.5
FIFTH = 5
DIGITS = 3

THRESHOLDS = {
    "bounce_depth": BOUNCE_DEPTH,
    "cluster_min_confidence": CLUSTER_MIN_CONFIDENCE,
    "cluster_min_shared": CLUSTER_MIN_SHARED,
    "max_commits": config.DEFAULT_MAX_COMMITS,
    "rank_band": "lowest or highest fifth of scope, rounded up",
    "shallow_min_forwarder_share": SHALLOW_MIN_FORWARDER_SHARE,
    "wide_commit_files": WIDE_COMMIT_FILES,
}


class SourceFile:
    def __init__(self, path, text):
        self.path = path
        self.lines = len(text.splitlines())
        self.records = functions_in_text(text, path)
        self.items = scan_items(text)

    @cached_property
    def code_functions(self):
        return [record for record in self.records if not record.is_test]

    @cached_property
    def pub_functions(self):
        return [record for record in self.code_functions if "pub" in record.qualifiers]

    @cached_property
    def identifiers(self):
        return frozenset(token.text for token in self.items.code_tokens if token.kind == "ident")

    @cached_property
    def pub_names(self):
        functions = [(record.name, record.start_line) for record in self.pub_functions]
        return sorted(functions + [(item.name, item.line) for item in self.items.pub_items])

    @cached_property
    def pub_signature_tokens(self):
        return sum(map(signature_tokens, self.pub_functions))

    @cached_property
    def body_tokens(self):
        return len(self.items.code_tokens) - sum(map(signature_tokens, self.code_functions))

    @cached_property
    def depth_ratio(self):
        return ratio(self.body_tokens, self.pub_signature_tokens)

    @cached_property
    def callee_names(self):
        return frozenset(name for record in self.code_functions for name in shape.callee_names(record))

    @cached_property
    def function_names(self):
        return frozenset(record.name for record in self.code_functions)


class Scope:
    def __init__(self, paths, root):
        self.files = {path: SourceFile(path, Path(root, path).read_text(errors="replace")) for path in paths}
        self.functions_named = defaultdict(list)
        functions = [record for source in self.files.values() for record in source.code_functions]
        for record in functions:
            self.functions_named[record.name].append(record)
        self.callees = {record.id: shape.callee_names(record) for record in functions}

    def depth_rank(self, path):
        ratios = [source.depth_ratio for source in self.files.values() if source.depth_ratio is not None]
        mine = self.files[path].depth_ratio
        return (rank_below(ratios, mine) if mine is not None else None), len(ratios)

    @cached_property
    def bounces(self):
        pub_functions = (record for source in self.files.values() for record in source.pub_functions)
        return {record.id: self.bounce_files(record) for record in pub_functions}

    def bounce_rank(self, record):
        counts = [len(files) for files in self.bounces.values()]
        return rank_above(counts, len(self.bounces[record.id])), len(counts)

    def bounce_files(self, record):
        return sorted({callee.path for callee in self.reached(record, BOUNCE_DEPTH)})

    def reached(self, record, depth):
        direct = self.called(record) if depth > 0 else []
        return direct + [deeper for callee in direct for deeper in self.reached(callee, depth - 1)]

    def called(self, record):
        return [callee for name in self.callees[record.id] for callee in self.functions_named[name]]

    def outside_identifiers(self, path):
        return frozenset().union(*(source.identifiers for other, source in self.files.items() if other != path))

    def relation(self, path, other):
        source, partner = self.files[path], self.files[other]
        calls = bool(source.callee_names & partner.function_names)
        called = bool(partner.callee_names & source.function_names)
        return RELATIONS[(calls, called)]


RELATIONS = {(True, True): "both", (True, False): "calls", (False, True): "called_by", (False, False): None}


def panel(scope, path, root):
    source = scope.files[path]
    return {
        "A1": interface_size(source),
        "A2": body_size(scope, source),
        "A3": forwarders(source),
        "A4": outside_use(scope, source),
        "A5": bounce(scope, source),
        "A6": cluster(scope, path, root),
        "A7": dependency_category(source),
    }


def interface_size(source):
    return {
        "pub_items": len(source.pub_names),
        "pub_fn_params": sum(len(shape.value_params(record)) for record in source.pub_functions),
        "pub_fields_and_variants": sum(item.members for item in source.items.pub_items),
    }


def body_size(scope, source):
    rank, ranked = scope.depth_rank(source.path)
    return {
        "body_tokens": source.body_tokens,
        "pub_signature_tokens": source.pub_signature_tokens,
        "depth_ratio": source.depth_ratio,
        "depth_rank": rank,
        "files_ranked": ranked,
        "lines": source.lines,
    }


def forwarders(source):
    names = sorted(record.name for record in source.pub_functions if shape.is_pass_through(record))
    return {"forwarders": names, "pub_functions": len(source.pub_functions), "share": ratio(len(names), len(source.pub_functions))}


def outside_use(scope, source):
    outside = scope.outside_identifiers(source.path)
    unused = [{"item": name, "line": line} for name, line in source.pub_names if name not in outside]
    return {
        "pub_items": len(source.pub_names),
        "share_used": ratio(len(source.pub_names) - len(unused), len(source.pub_names)),
        "unused": sorted(row["item"] for row in unused),
        "unused_rows": unused,
    }


def bounce(scope, source):
    return {record.qualified_name: bounce_row(scope, record) for record in source.pub_functions}


def bounce_row(scope, record):
    rank, ranked = scope.bounce_rank(record)
    files = scope.bounces[record.id]
    return {"count": len(files), "files": files, "rank": rank, "functions_ranked": ranked, "line": record.start_line, "end_line": record.end_line}


def cluster(scope, path, root):
    history = commit_files(root, path)
    rows = [cluster_row(scope, path, other, history["kept"]) for other in sorted(scope.files) if other != path]
    return {
        "cluster": [row for row in rows if row],
        "commits_read": history["read"],
        "commits_skipped": history["read"] - len(history["kept"]),
        "truncated": history["truncated"],
    }


def commit_files(root, path):
    git = Git(root)
    commits, truncated = git.file_log(path, config.DEFAULT_MAX_COMMITS)
    touched = git.files_touched([commit.sha for commit in commits])
    changed = [touched.get(commit.sha, set()) for commit in commits]
    return {"kept": [files for files in changed if len(files) <= WIDE_COMMIT_FILES], "read": len(commits), "truncated": truncated}


def cluster_row(scope, path, other, kept):
    shared = sum(other in files for files in kept)
    confidence = ratio(shared, len(kept))
    relation = scope.relation(path, other)
    is_member = shared >= CLUSTER_MIN_SHARED and confidence >= CLUSTER_MIN_CONFIDENCE and relation
    return {"confidence": confidence, "path": other, "relation": relation, "shared": shared} if is_member else None


def dependency_category(source):
    found = sorted({effect for record in source.code_functions for effect in shape.effects(record)})
    return {"category": category_of(set(found)), "effects": found}


def category_of(effects):
    return next((name for name, marks in CATEGORIES if effects & marks), "in-process")


def signature_tokens(record):
    return len(record.tokens) - len(flatten([record.tree])) + len(record.qualifiers)


def ratio(part, whole):
    return round(part / whole, DIGITS) if whole else None


def rank_below(values, mine):
    return 1 + sum(value < mine for value in values)


def rank_above(values, mine):
    return 1 + sum(value > mine for value in values)


def in_band(rank, ranked):
    return rank is not None and rank <= math.ceil(ranked / FIFTH)
