from dataclasses import dataclass, field
import subprocess

import config
import shape
from workspace import fail, functions_in_text

COMMIT_MARK = "\x01"


@dataclass
class FileCommit:
    sha: str
    time: int
    author: str
    parent: str | None
    path: str
    parent_path: str | None


@dataclass
class Version:
    sha: str
    old: object
    new: object


@dataclass
class Lineage:
    current: str
    name: str | None
    commits: list = field(default_factory=list)
    versions: list = field(default_factory=list)
    first_seen: str | None = None

    def record_change(self, sha, previous, record):
        self.commits.append(sha)
        self.versions.append(Version(sha, previous, record))
        self.first_seen = sha if previous is None else self.first_seen
        self.name = None if previous is None else previous.qualified_name

    def oldest_first(self):
        self.commits.reverse()
        self.versions.reverse()


@dataclass
class FileHistory:
    commits: list
    truncated: bool
    lineages: dict


@dataclass
class BatchEntry:
    blob: str | None
    text: str
    end: int


class Git:
    def __init__(self, root):
        self.root = root
        self.parsed = {}
        self.by_blob = {}

    def run_raw(self, args, stdin=None):
        done = subprocess.run(
            ["git", "-C", str(self.root), "-c", "core.quotepath=off", *args],
            input=stdin, capture_output=True,
        )
        if done.returncode != 0:
            fail(f"git {args[0]} failed: {done.stderr.decode(errors='replace').strip()}")
        return done.stdout

    def run(self, args, stdin=None):
        return self.run_raw(args, stdin).decode(errors="replace")

    def succeeds(self, args):
        return subprocess.run(["git", "-C", str(self.root), *args], capture_output=True).returncode == 0

    def file_log(self, path, max_commits):
        text = self.run([
            "log", "--follow", "--no-merges", "--name-status", f"-n{max_commits + 1}",
            f"--format={COMMIT_MARK}%H %ct %ae %P", "--", path,
        ])
        commits = [commit for commit in map(parse_log_block, text.split(COMMIT_MARK)[1:]) if commit]
        truncated = len(commits) > max_commits
        return list(reversed(commits[:max_commits])), truncated

    def blobs(self, specs):
        missing = [spec for spec in dict.fromkeys(specs) if spec not in self.parsed]
        entries = self.cat_file(missing) if missing else []
        for spec, entry in zip(missing, entries):
            self.parsed[spec] = self.functions_in_blob(spec.split(":", 1)[1], entry)

    def cat_file(self, specs):
        return split_batch(self.run_raw(["cat-file", "--batch"], "".join(spec + "\n" for spec in specs).encode()))

    def functions_in_blob(self, path, entry):
        key = (entry.blob, path)
        if key not in self.by_blob:
            self.by_blob[key] = functions_by_name(entry.text, path)
        return self.by_blob[key]

    def functions_at(self, sha, path):
        if sha is None or path is None:
            return {}
        spec = f"{sha}:{path}"
        self.blobs([spec])
        return self.parsed[spec]

    def files_touched(self, shas):
        wanted = sorted(set(shas))
        stdin = "".join(sha + "\n" for sha in wanted).encode()
        text = self.run(["diff-tree", "--stdin", "-r", "--name-only", "--root"], stdin) if wanted else ""
        return group_touched(text.splitlines(), set(wanted))


def group_touched(lines, wanted):
    starts = [index for index, line in enumerate(lines) if line in wanted]
    ends = starts[1:] + [len(lines)]
    return {lines[start]: {line for line in lines[start + 1:end] if line} for start, end in zip(starts, ends)}


def parse_log_block(block):
    lines = [line for line in block.splitlines() if line.strip()]
    status = lines[-1].split("\t") if len(lines) > 1 else []
    return file_commit(lines[0].split(), status) if len(status) >= 2 else None


def file_commit(header, status):
    parent = header[3] if len(header) > 3 else None
    parent_path = previous_path(status) if parent else None
    return FileCommit(header[0], int(header[1]), header[2], parent, status[-1], parent_path)


def previous_path(status):
    kind = status[0][0]
    return None if kind == "A" else status[1] if kind in "RC" else status[-1]


def split_batch(raw):
    entries = [batch_entry(raw, 0)]
    while entries[-1].end < len(raw):
        entries.append(batch_entry(raw, entries[-1].end))
    return entries


def batch_entry(raw, position):
    newline = raw.index(b"\n", position)
    header = raw[position:newline].decode(errors="replace").split()
    is_blob = len(header) >= 3 and header[-1] != "missing"
    return blob_entry(raw, header, newline + 1) if is_blob else BatchEntry(None, "", newline + 1)


def blob_entry(raw, header, start):
    end = start + int(header[2])
    return BatchEntry(header[0], raw[start:end].decode(errors="replace"), end + 1)


def functions_by_name(text, path):
    return {record.qualified_name: record for record in functions_in_text(text, path)}


def body_key(record):
    return tuple(token.text for token in record.tokens)


def file_history(git, path, current_names, max_commits):
    commits, truncated = git.file_log(path, max_commits)
    return FileHistory(commits, truncated, trace_lineages(git, commits, current_names))


def trace_lineages(git, commits, current_names):
    git.blobs([spec for commit in commits for spec in version_specs(commit)])
    lineages = [Lineage(name, name) for name in current_names]
    for commit in reversed(commits):
        step_back(git, commit, lineages)
    for lineage in lineages:
        lineage.oldest_first()
    return {lineage.current: lineage for lineage in lineages}


def step_back(git, commit, lineages):
    new = git.functions_at(commit.sha, commit.path)
    old = git.functions_at(commit.parent, commit.parent_path)
    for lineage in lineages:
        follow(lineage, commit.sha, new, old)


def version_specs(commit):
    parent = [f"{commit.parent}:{commit.parent_path}"] if commit.parent and commit.parent_path else []
    return [f"{commit.sha}:{commit.path}", *parent]


def follow(lineage, sha, new, old):
    record = new.get(lineage.name)
    previous = None if record is None else old.get(lineage.name) or renamed_from(record, old, new)
    if record is not None and is_changed(previous, record):
        lineage.record_change(sha, previous, record)


def is_changed(previous, record):
    renamed = previous is None or previous.qualified_name != record.qualified_name
    return renamed or body_key(previous) != body_key(record)


def renamed_from(record, old, new):
    names = [name for name in sorted(old) if name not in new]
    ratios = {name: shape.similarity(record, old[name]) for name in names}
    best = max(names, key=ratios.get, default=None)
    return old[best] if best is not None and ratios[best] >= config.RENAME_MIN_SIMILARITY else None


def changed_functions(git, sha, parent, path):
    new = git.functions_at(sha, path)
    old = git.functions_at(parent, path)
    return {name for name, record in new.items() if name not in old or body_key(old[name]) != body_key(record)}
