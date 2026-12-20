from dataclasses import dataclass, field
import subprocess

import config
import shape
from workspace import InputError, functions_in_text

COMMIT_MARK = "\x01"


@dataclass
class FileCommit:
    sha: str
    time: int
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


@dataclass
class FileHistory:
    commits: list
    truncated: bool
    lineages: dict


class Git:
    def __init__(self, root):
        self.root = root
        self.parsed = {}
        self.by_blob = {}

    def run(self, args, stdin=None):
        done = subprocess.run(
            ["git", "-C", str(self.root), "-c", "core.quotepath=off", *args],
            input=stdin, capture_output=True,
        )
        if done.returncode != 0:
            raise InputError(f"git {args[0]} failed: {done.stderr.decode(errors='replace').strip()}")
        return done.stdout.decode(errors="replace")

    def file_log(self, path, max_commits):
        text = self.run([
            "log", "--follow", "--no-merges", "--name-status", f"-n{max_commits + 1}",
            f"--format={COMMIT_MARK}%H %ct %P", "--", path,
        ])
        commits = [commit for commit in map(parse_log_block, text.split(COMMIT_MARK)[1:]) if commit]
        truncated = len(commits) > max_commits
        return list(reversed(commits[:max_commits])), truncated

    def blobs(self, specs):
        missing = [spec for spec in dict.fromkeys(specs) if spec not in self.parsed]
        if not missing:
            return
        raw = subprocess.run(
            ["git", "-C", str(self.root), "cat-file", "--batch"],
            input="".join(spec + "\n" for spec in missing).encode(), capture_output=True,
        ).stdout
        for spec, (blob, text) in zip(missing, split_batch(raw)):
            if blob is None:
                self.parsed[spec] = {}
                continue
            key = (blob, spec.split(":", 1)[1])
            if key not in self.by_blob:
                self.by_blob[key] = functions_by_name(text, key[1])
            self.parsed[spec] = self.by_blob[key]

    def functions_at(self, sha, path):
        if sha is None or path is None:
            return {}
        spec = f"{sha}:{path}"
        self.blobs([spec])
        return self.parsed[spec]

    def files_touched(self, shas):
        wanted = set(shas)
        if not wanted:
            return {}
        text = self.run(["diff-tree", "--stdin", "-r", "--name-only", "--root"], "".join(s + "\n" for s in sorted(wanted)).encode())
        touched, current = {}, None
        for line in text.splitlines():
            if line in wanted:
                current = line
                touched.setdefault(current, set())
            elif line and current:
                touched[current].add(line)
        return touched


def parse_log_block(block):
    lines = [line for line in block.splitlines() if line.strip()]
    if not lines:
        return None
    header = lines[0].split()
    status = lines[-1].split("\t") if len(lines) > 1 else []
    if len(status) < 2:
        return None
    path = status[-1]
    if status[0].startswith("A"):
        parent_path = None
    else:
        parent_path = status[1] if status[0][0] in "RC" else path
    parent = header[2] if len(header) > 2 else None
    return FileCommit(header[0], int(header[1]), parent, path, parent_path if parent else None)


def split_batch(raw):
    position = 0
    while position < len(raw):
        newline = raw.index(b"\n", position)
        header = raw[position:newline].decode(errors="replace").split()
        position = newline + 1
        if len(header) < 3 or header[-1] == "missing":
            yield None, None
            continue
        size = int(header[2])
        yield header[0], raw[position:position + size].decode(errors="replace")
        position += size + 1


def functions_by_name(text, path):
    return {record.qualified_name: record for record in functions_in_text(text, path)}


def body_key(record):
    return tuple(token.text for token in record.tokens)


def file_history(git, path, current_names, max_commits):
    commits, truncated = git.file_log(path, max_commits)
    git.blobs([spec for commit in commits for spec in version_specs(commit)])
    lineages = {name: Lineage(name, name) for name in current_names}
    for commit in reversed(commits):
        new = git.functions_at(commit.sha, commit.path)
        old = git.functions_at(commit.parent, commit.parent_path)
        for lineage in lineages.values():
            follow(lineage, commit.sha, new, old)
    for lineage in lineages.values():
        lineage.commits.reverse()
        lineage.versions.reverse()
    return FileHistory(commits, truncated, lineages)


def version_specs(commit):
    specs = [f"{commit.sha}:{commit.path}"]
    if commit.parent and commit.parent_path:
        specs.append(f"{commit.parent}:{commit.parent_path}")
    return specs


def follow(lineage, sha, new, old):
    if lineage.name is None or lineage.name not in new:
        return
    record = new[lineage.name]
    previous = old.get(lineage.name) or renamed_from(record, old, new)
    if previous is not None and previous.qualified_name == lineage.name and body_key(previous) == body_key(record):
        return
    lineage.commits.append(sha)
    lineage.versions.append(Version(sha, previous, record))
    if previous is None:
        lineage.first_seen = sha
        lineage.name = None
    else:
        lineage.name = previous.qualified_name


def renamed_from(record, old, new):
    best, best_ratio = None, config.RENAME_MIN_SIMILARITY
    for name in sorted(old):
        if name in new:
            continue
        ratio = shape.similarity(record, old[name])
        if ratio > best_ratio or (best is None and ratio == best_ratio):
            best, best_ratio = old[name], ratio
    return best


def changed_functions(git, sha, parent, path):
    new = git.functions_at(sha, path)
    old = git.functions_at(parent, path)
    return {name for name, record in new.items() if name not in old or body_key(old[name]) != body_key(record)}
