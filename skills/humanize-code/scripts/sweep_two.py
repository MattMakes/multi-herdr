from collections import defaultdict
from difflib import SequenceMatcher
from pathlib import Path
import subprocess

import config
import shape
from history import Git, Lineage, changed_functions, file_history
from workspace import InputError, adapter_for, load_population, scope_files

SHORT_SHA = 10
READING_BY_NAME = {rule["reading"]: rule for rule in config.READINGS}


class Evidence:
    def __init__(self, sweep1, repo, max_commits):
        self.root = repository_root(repo)
        self.git = Git(self.root)
        self.max_commits = max_commits
        self.target = sweep1["target"]
        self.scope = sweep1["scope"]
        paths = sorted(set(scope_files([self.root / folder for folder in self.scope], self.root)) | {self.target})
        self.records = [record for records in load_population(paths, self.root).values() for record in records]
        self.by_id = {record.id: record for record in self.records}
        self.histories = {}

    def record(self, function_id):
        if function_id not in self.by_id:
            raise InputError(f"sweep1 output is stale: {function_id} is not in the working tree")
        return self.by_id[function_id]

    def history(self, path):
        if path not in self.histories:
            names = [record.qualified_name for record in self.records if record.path == path]
            self.histories[path] = file_history(self.git, path, names, self.max_commits)
        return self.histories[path]

    def lineage(self, function_id):
        record = self.record(function_id)
        return self.history(record.path).lineages.get(record.qualified_name) or Lineage(record.qualified_name, None)

    def in_scope(self, path):
        inside = any(folder == "." or path == folder or path.startswith(folder.rstrip("/") + "/") for folder in self.scope)
        return inside and adapter_for(path) is not None

    def age(self, *function_ids):
        paths = {self.record(function_id).path for function_id in function_ids}
        timeline = sorted({(c.time, c.sha) for path in paths for c in self.history(path).commits})
        order = [sha for _, sha in timeline]
        first_seen = [self.lineage(function_id).first_seen for function_id in function_ids]
        return len(order) - max(order.index(sha) if sha in order else 0 for sha in first_seen)


def repository_root(repo):
    done = subprocess.run(["git", "-C", str(repo), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if done.returncode != 0:
        raise InputError(f"not a git repository: {repo}")
    return Path(done.stdout.strip()).resolve()


def sweep_two(sweep1, repo, max_commits):
    context = Evidence(sweep1, repo, max_commits)
    context.history(context.target)
    candidates = [with_evidence(candidate, context) for candidate in sweep1["candidates"]]
    candidates += hidden_partner_candidates(sweep1, context)
    for candidate in candidates:
        add_reading(candidate)
    return {
        "command": "sweep2",
        "target": sweep1["target"],
        "scope": sweep1["scope"],
        "config": {**sweep1["config"], "max_commits": max_commits},
        "notes": sweep1["notes"],
        "history": {
            path: {"commits_read": len(history.commits), "truncated": history.truncated}
            for path, history in sorted(context.histories.items())
        },
        "rules": config.READINGS,
        "candidates": sorted(candidates, key=report_order),
    }


def with_evidence(candidate, context):
    candidate = {**candidate, "evidence": dict(candidate["evidence"])}
    builder = EVIDENCE_BUILDERS.get(candidate["type"])
    if builder:
        candidate["evidence"].update(builder(candidate, context))
    candidate["evidence"]["h7"] = purity(candidate["functions"], context)
    return candidate


def purity(function_ids, context):
    return {"pure": all(shape.is_pure(shape.effects(context.record(i))) for i in function_ids)}


def short(sha):
    return sha[:SHORT_SHA] if sha else None


def lineage_row(lineage):
    return {"changes": len(lineage.commits), "first_seen": short(lineage.first_seen), "commits": [short(s) for s in lineage.commits]}


def unify_evidence(candidate, context):
    a_id, b_id = candidate["functions"]
    a, b = context.record(a_id), context.record(b_id)
    lineage_a, lineage_b = context.lineage(a_id), context.lineage(b_id)
    effects_a, effects_b = shape.effects(a), shape.effects(b)
    return {
        "h1": {a_id: lineage_row(lineage_a), b_id: lineage_row(lineage_b)},
        "h2": co_change(lineage_a, lineage_b, context.age(a_id, b_id)),
        "h4": {"relation": effect_relation(set(effects_a), set(effects_b)), "a": effects_a, "b": effects_b},
        "h5": {"callee_overlap": jaccard(set(shape.callee_names(a)), set(shape.callee_names(b)))},
    }


def co_change(lineage_a, lineage_b, age):
    commits_a, commits_b = set(lineage_a.commits), set(lineage_b.commits)
    shared = len(commits_a & commits_b)
    return {
        "shared": shared,
        "only_a": len(commits_a - commits_b),
        "only_b": len(commits_b - commits_a),
        "confidence_a": round(shared / len(commits_a), 3) if commits_a else 0.0,
        "confidence_b": round(shared / len(commits_b), 3) if commits_b else 0.0,
        "first_seen_a": short(lineage_a.first_seen),
        "first_seen_b": short(lineage_b.first_seen),
        "age_commits": age,
    }


def effect_relation(a, b):
    if a == b:
        return "equal"
    if a <= b or b <= a:
        return "subset"
    return "overlap" if a & b else "disjoint"


def jaccard(a, b):
    return round(len(a & b) / len(a | b), 3) if a | b else 1.0


def split_evidence(candidate, context):
    function_id = candidate["functions"][0]
    lineage = context.lineage(function_id)
    component_names = [set(component["names"]) for component in candidate["evidence"]["m4"]["components"]]
    exclusive = [[] for _ in component_names]
    for version in lineage.versions:
        hit = touched_components(version, component_names)
        if len(hit) == 1:
            exclusive[hit[0]].append(version.sha)
    touched = context.git.files_touched([sha for shas in exclusive for sha in shas])
    path = context.record(function_id).path
    rows = [component_row(component, shas, touched, path) for component, shas in zip(candidate["evidence"]["m4"]["components"], exclusive)]
    confirmed = sum(len(shas) >= config.SPLIT_CONFIRM_MIN_COMMITS for shas in exclusive) >= config.SPLIT_MIN_COMPONENTS
    return {"h1": {function_id: lineage_row(lineage)}, "h3": {"components": rows, "confirmed": confirmed}}


def component_row(component, shas, touched, path):
    return {
        "statements": component["statements"],
        "exclusive_commits": len(shas),
        "commits": [short(sha) for sha in shas],
        "other_files": sorted({name for sha in shas for name in touched.get(sha, ()) if name != path}),
    }


def touched_components(version, component_names):
    names = changed_statement_names(version.old, version.new)
    return [index for index, component in enumerate(component_names) if names & component]


def changed_statement_names(old, new):
    if old is None:
        changed = new.statements
    else:
        before = [tuple(token.text for token in statement.tokens) for statement in old.statements]
        after = [tuple(token.text for token in statement.tokens) for statement in new.statements]
        changed = []
        for tag, i1, i2, j1, j2 in SequenceMatcher(None, before, after, autojunk=False).get_opcodes():
            if tag != "equal":
                changed += old.statements[i1:i2] + new.statements[j1:j2]
    return set().union(*(shape.local_names(statement.nodes, False) for statement in changed))


def hidden_partner_candidates(sweep1, context):
    history = context.history(context.target)
    commits = {commit.sha: commit for commit in history.commits}
    touched = context.git.files_touched(commits)
    co_changes = changed_in_scope(context, commits, touched)
    candidates = []
    for row in sweep1["functions"]:
        if not row["is_test"]:
            candidates += partners_of(context.record(row["id"]), context, co_changes)
    return candidates


def changed_in_scope(context, commits, touched):
    pairs = [(sha, path) for sha in sorted(touched) for path in sorted(touched[sha]) if context.in_scope(path)]
    context.git.blobs([spec for sha, path in pairs for spec in (f"{sha}:{path}", f"{commits[sha].parent}:{path}")])
    changed = defaultdict(set)
    for sha, path in pairs:
        changed[sha] |= {f"{path}::{name}" for name in changed_functions(context.git, sha, commits[sha].parent, path)}
    return changed


def partners_of(record, context, co_changes):
    shared = defaultdict(list)
    for sha in context.lineage(record.id).commits:
        for partner in co_changes.get(sha, ()):
            if partner != record.id:
                shared[partner].append(sha)
    found = []
    for partner_id, shas in shared.items():
        partner = context.by_id.get(partner_id)
        if partner is None or partner.is_test or len(shas) < config.HIDDEN_MIN_SHARED:
            continue
        ratio = shape.similarity(record, partner)
        if ratio < config.HIDDEN_MAX_SIMILARITY:
            found.append(hidden_candidate(record, partner, shas, ratio, context))
    found.sort(key=lambda candidate: (-candidate["evidence"]["h6"]["shared"], candidate["id"]))
    return found[:config.HIDDEN_TOP]


def hidden_candidate(record, partner, shas, ratio, context):
    return {
        "id": f"hidden_partner:{record.id}|{partner.id}",
        "type": "hidden_partner",
        "functions": [record.id, partner.id],
        "path": record.path,
        "line": record.start_line,
        "evidence": {
            "h6": {"shared": len(shas), "similarity": ratio, "commits": [short(sha) for sha in shas]},
            "h7": purity([record.id, partner.id], context),
        },
    }


def add_reading(candidate):
    reading = reading_of(candidate)
    rule = READING_BY_NAME[reading]
    candidate.update({"reading": reading, "outcome": rule["outcome"], "tier": rule["tier"], "score": score_of(candidate)})


def reading_of(candidate):
    evidence = candidate["evidence"]
    kind = candidate["type"]
    if kind == "unify":
        return unify_reading(evidence)
    if kind == "split":
        return "two-jobs" if evidence["h3"]["confirmed"] else "two-shapes"
    if kind == "flag":
        return "flag-switch" if evidence["m5"]["literal_call_sites"] else "flag-variable"
    return {"hidden_partner": "hidden-duplicate", "entangled": "entangled", "pass_through": "forwarder"}[kind]


def unify_reading(evidence):
    h2 = evidence["h2"]
    same_effects = evidence["h4"]["relation"] == "equal"
    same_callees = evidence["h5"]["callee_overlap"] >= config.SAME_DUCK_MIN_CALLEE_OVERLAP
    if same_effects and same_callees and h2["shared"] >= config.SAME_DUCK_MIN_SHARED:
        return "same-duck"
    if not (same_effects and same_callees) and h2["only_a"] + h2["only_b"] > h2["shared"]:
        return "battery-duck"
    return "young-twin"


def score_of(candidate):
    evidence = candidate["evidence"]
    scores = {
        "unify": lambda: sum(evidence["h2"][key] for key in ("shared", "only_a", "only_b")),
        "split": lambda: sum(row["exclusive_commits"] for row in evidence["h3"]["components"]),
        "hidden_partner": lambda: evidence["h6"]["shared"],
        "flag": lambda: len(evidence["m5"]["literal_call_sites"]),
        "entangled": lambda: len(evidence["m7"]["private_helpers"]),
        "pass_through": lambda: evidence["m7"]["callers"],
    }
    return scores[candidate["type"]]()


def report_order(candidate):
    return (config.TIER_ORDER.index(candidate["tier"]), -candidate["score"], candidate["path"], candidate["line"], candidate["id"])


EVIDENCE_BUILDERS = {"unify": unify_evidence, "split": split_evidence}
