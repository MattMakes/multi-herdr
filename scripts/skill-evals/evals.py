#!/usr/bin/env python3
"""The evaluation records of the bundled skills (eval-results/README.md).

A record `eval-results/<skill>/ER-<nnn>.md` holds the scores of 1 evaluation
of 1 skill, and the digest of the skill content that was evaluated.

    evals.py check [--base REF] [--require-all]
                           validate every record; fail on a skill whose content
                           differs from REF (default origin/main) and whose
                           newest record is for other content
    evals.py next SKILL    print the path of the next record of a skill
    evals.py trend [SKILL] print the records of 1 skill, or the newest score of
                           every skill with the lowest first and each regression

Exit 0: no finding. Exit 1: a finding. Exit 2: a wrong argument, or a commit
that this checkout does not have.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import re
import subprocess
import sys
from collections.abc import Iterable, Iterator
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SKILLS = "skills"
RESULTS = "eval-results"
SELF = "python3 scripts/skill-evals/evals.py"

SCORES = ["supportive", "neutral", "competing", "overall"]
SECTIONS = [
    "Context",
    "Expected sequence",
    "Scenarios",
    "Results",
    "Failures and causes",
    "Changes made",
    "Decision",
    "Next",
]
VALUE_RULES = {
    "er": (r"ER-\d{3,}", "ER-<nnn>"),
    "skill": (r"\S+", "the name of the skill folder"),
    "skill_digest": (r"sha256:[0-9a-f]{64}", "sha256:<64 lowercase hex>"),
    "date": (r"\d{4}-\d{2}-\d{2}", "YYYY-MM-DD"),
    "kind": (r"baseline|change|recheck", "baseline, change or recheck"),
    "harness": (r".+", "a harness name"),
    "model": (r".+", "a model name"),
    "spec": (r".+", "the path of the compliance spec"),
    "scores": (None, f"a map with {', '.join(SCORES)}, each 0 to 1"),
    "previous": (r"ER-\d{3,}|null", "an ER id or null"),
    "delta": (r"[+-]?\d+(\.\d+)?(e[+-]?\d+)?|null", "a number or null"),
    "verdict": (r"improved|same|regressed|baseline", "improved, same, regressed or baseline"),
}
ROUNDING = 0.005

FRONT_MATTER = re.compile(r"\A---\n(.*?)\n---\n(.*)\Z", re.S)
FRONT_LINE = re.compile(r"( *)([a-z_]+):(?: +(.*))?")
CODE_BLOCK = re.compile(r"^(`{3,}|~{3,}).*?^\1", re.S | re.M)
RECORD_NAME = re.compile(r"ER-(\d{3,})\.md")


class UsageError(Exception):
    pass


@dataclass(frozen=True)
class Record:
    er: str
    digest: str
    date: str
    scores: dict[str, float]
    previous: str | None
    delta: float | None
    verdict: str

    @property
    def overall(self) -> float:
        return self.scores["overall"]


@dataclass
class History:
    skill: str
    records: list[Record] = field(default_factory=list)
    problems: list[str] = field(default_factory=list)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Check and read the evaluation records of the skills.")
    commands = parser.add_subparsers(dest="command", required=True)
    check_args = commands.add_parser("check", help="validate every record; fail on a changed skill with no new record")
    check_args.add_argument("--base", default="origin/main", help="the commit to compare with (default origin/main)")
    check_args.add_argument("--require-all", action="store_true", help="fail on a skill with no record")
    next_args = commands.add_parser("next", help="print the path of the next record")
    next_args.add_argument("skill")
    trend_args = commands.add_parser("trend", help="print the scores over time")
    trend_args.add_argument("skill", nargs="?")
    args = parser.parse_args(argv)
    try:
        if args.command == "check":
            return check(args.base, args.require_all)
        if args.command == "next":
            print(next_record(known_skill(args.skill)))
            return 0
        return trend([known_skill(args.skill)] if args.skill else None)
    except UsageError as error:
        print(f"skill-evals: {error}", file=sys.stderr)
        return 2


def check(base: str, require_all: bool) -> int:
    fork = fork_point(base)
    histories = {skill: read_history(skill) for skill in sorted(skill_names() | evaluated_names())}
    changed = changed_skills(fork)
    unrecorded = {skill for skill in skill_names() if not record_paths(skill)}
    pending = sorted(unrecorded - changed)

    findings = [problem for history in histories.values() for problem in history.problems]
    findings += [
        f"{path}: a record that exists at {base} was edited or deleted. Restore it, and write a new record"
        for path in rewritten_records(fork)
    ]
    findings += [
        finding for skill in sorted(changed) if (finding := outdated(histories[skill], base))
    ]
    if require_all:
        findings += [f"{skill}: no record. {how_to_record(skill)}" for skill in pending]

    for skill in pending:
        print(f"pending: {skill}")
    for finding in findings:
        print(f"FAIL skill-evals: {finding}")
    recorded = len(histories) - len(unrecorded)
    print(f"skill-evals: {recorded} skills with records, {len(pending)} pending, {len(findings)} findings")
    return 1 if findings else 0


def outdated(history: History, base: str) -> str | None:
    if history.problems:
        return None
    digest = current_digest(history.skill)
    newest = history.records[-1] if history.records else None
    if newest and newest.digest == digest:
        return None
    state = f"{newest.er} is for {newest.digest}" if newest else "it has no record"
    return (
        f"{history.skill}: its content differs from {base}, and {state}. "
        f"{how_to_record(history.skill)} The record needs `skill_digest: {digest}`"
    )


def how_to_record(skill: str) -> str:
    return f"Evaluate the skill, and write the record to the path that `{SELF} next {skill}` prints."


def next_record(skill: str) -> str:
    numbers = [int(match[1]) for path in record_paths(skill) if (match := RECORD_NAME.fullmatch(path.name))]
    return f"{RESULTS}/{skill}/ER-{max(numbers, default=0) + 1:03d}.md"


def trend(skills: list[str] | None) -> int:
    histories = [read_history(skill) for skill in skills or sorted(evaluated_names())]
    if skills:
        print_records(histories[0])
    else:
        print_overview([history for history in histories if history.records])
    problems = [problem for history in histories for problem in history.problems]
    for problem in problems:
        print(f"FAIL skill-evals: {problem}", file=sys.stderr)
    return 1 if problems else 0


def print_records(history: History) -> None:
    if not record_paths(history.skill):
        print(f"{history.skill}: no record")
    for record in history.records:
        parts = "  ".join(f"{name} {record.scores[name]:.2f}" for name in SCORES)
        print(f"{record.er}  {record.date}  {parts}  {delta_and_verdict(record)}")


def print_overview(histories: list[History]) -> None:
    for history in sorted(histories, key=lambda history: history.records[-1].overall):
        print(overview_line(history.skill, history.records[-1]))
    print("regressions:")
    for history in histories:
        for record in history.records:
            if record.verdict == "regressed":
                print(overview_line(history.skill, record))


def overview_line(skill: str, record: Record) -> str:
    return f"{skill}  {record.er}  {record.date}  overall {record.overall:.2f}  {delta_and_verdict(record)}"


def delta_and_verdict(record: Record) -> str:
    delta = "-" if record.delta is None else f"{record.delta:+.2f}"
    return f"delta {delta}  {record.verdict}"


def read_history(skill: str) -> History:
    history = History(skill)
    for path in record_paths(skill):
        label = path.relative_to(ROOT).as_posix()
        fields, body = split_record(path.read_text(encoding="utf-8"))
        problems = [*field_problems(fields, path), *section_problems(body)]
        if not problems:
            record = to_record(fields)
            problems = list(comparison_problems(record, history.records))
            history.records.append(record)
        history.problems += [f"{label}: {problem}" for problem in problems]
    history.problems += sequence_problems(skill)
    return history


def split_record(text: str) -> tuple[dict, str]:
    match = FRONT_MATTER.match(text)
    return (parse_front_matter(match[1]), match[2]) if match else ({}, text)


def parse_front_matter(block: str) -> dict:
    fields: dict = {}
    parent = ""
    for line in block.splitlines():
        match = FRONT_LINE.fullmatch(line)
        if not match:
            fields[line] = ""
            continue
        indent, key, value = match[1], match[2], unquoted(match[3] or "")
        if not indent:
            parent = key
            fields[key] = parse_inline_map(value) if value.startswith("{") else value
        elif isinstance(fields.get(parent), dict):
            fields[parent][key] = value
        else:
            fields[parent] = {key: value}
    return fields


def parse_inline_map(value: str) -> dict[str, str]:
    pairs = (pair.partition(":") for pair in value.strip("{} ").split(","))
    return {key.strip(): unquoted(item) for key, _, item in pairs}


def unquoted(value: str) -> str:
    value = value.strip()
    return value[1:-1] if len(value) > 1 and value[0] == value[-1] and value[0] in "'\"" else value


def field_problems(fields: dict, path: Path) -> Iterator[str]:
    if list(fields) != list(VALUE_RULES):
        yield f"the front matter keys must be, in this order: {', '.join(VALUE_RULES)}"
        return
    for key, (pattern, expected) in VALUE_RULES.items():
        valid = valid_scores(fields[key]) if pattern is None else matches(pattern, fields[key])
        if not valid:
            yield f"{key}: must be {expected}"
    if not valid_date(fields["date"]):
        yield f"date: {fields['date']} is not a day of the calendar"
    skill = path.parent.name
    spec = f"{RESULTS}/{skill}/spec.yaml"
    for key, value in (("er", path.stem), ("skill", skill), ("spec", spec)):
        if fields[key] != value:
            yield f"{key}: must be {value}"
    if not (ROOT / spec).is_file():
        yield f"spec: {spec} does not exist"


def matches(pattern: str, value: str | dict) -> bool:
    return isinstance(value, str) and re.fullmatch(pattern, value) is not None


def valid_scores(value: str | dict) -> bool:
    return (
        isinstance(value, dict)
        and list(value) == SCORES
        and all(re.fullmatch(r"\d+(\.\d+)?", score) and float(score) <= 1 for score in value.values())
    )


def valid_date(value: str) -> bool:
    try:
        datetime.date.fromisoformat(value)
    except (TypeError, ValueError):
        return False
    return True


def section_problems(body: str) -> Iterator[str]:
    found = re.findall(r"^## +(.*?) *$", CODE_BLOCK.sub("", body), re.M)
    if found != SECTIONS:
        yield f"the `##` sections must be, in this order: {', '.join(SECTIONS)}"


def to_record(fields: dict) -> Record:
    return Record(
        er=fields["er"],
        digest=fields["skill_digest"],
        date=fields["date"],
        scores={name: float(score) for name, score in fields["scores"].items()},
        previous=None if fields["previous"] == "null" else fields["previous"],
        delta=None if fields["delta"] == "null" else float(fields["delta"]),
        verdict=fields["verdict"],
    )


def comparison_problems(record: Record, earlier: list[Record]) -> Iterator[str]:
    overall = {other.er: other.overall for other in earlier}
    if record.previous is None and earlier:
        yield "previous: must be an earlier record of this skill, because one exists"
    if record.previous is not None and record.previous not in overall:
        yield f"previous: {record.previous} is not an earlier valid record of this skill"
    elif record.delta is not None:
        yield from delta_problems(record, overall.get(record.previous))
    if not verdict_fits(record):
        yield (
            "verdict: must be baseline when delta is null, improved only above 0, "
            "regressed only below 0, and same in the other cases"
        )


def delta_problems(record: Record, previous: float | None) -> Iterator[str]:
    if previous is None:
        yield "delta: must be null when previous is null"
    elif abs(record.overall - previous - record.delta) > ROUNDING:
        yield f"delta: must be {record.overall - previous:+.2f}, overall minus the overall of {record.previous}"


def verdict_fits(record: Record) -> bool:
    if record.delta is None:
        return record.verdict == "baseline"
    return {"improved": record.delta > 0, "regressed": record.delta < 0, "same": True}.get(record.verdict, False)


def sequence_problems(skill: str) -> list[str]:
    names = [path.name for path in record_paths(skill)]
    wanted = [f"ER-{number:03d}.md" for number in range(1, len(names) + 1)]
    missing = sorted(set(wanted) - set(names))
    return [f"{RESULTS}/{skill}: the numbers must go up by 1 from ER-001; {missing[0]} is missing"] if missing else []


def record_paths(skill: str) -> list[Path]:
    return sorted((ROOT / RESULTS / skill).glob("*.md"), key=lambda path: (len(path.name), path.name))


def evaluated_names() -> set[str]:
    return {path.parent.name for path in (ROOT / RESULTS).glob("*/*")}


def skill_names() -> set[str]:
    return {path.parent.name for path in (ROOT / SKILLS).glob("*/SKILL.md")}


def known_skill(name: str) -> str:
    if name not in skill_names() | evaluated_names():
        raise UsageError(f"'{name}' is not a skill in {SKILLS}/ and has no record in {RESULTS}/")
    return name


def current_digest(skill: str) -> str:
    folder = ROOT / SKILLS / skill
    prefix = f"{SKILLS}/{skill}/"
    listed = git_paths("ls-files", "--cached", "--others", "--exclude-standard", "--", prefix)
    return content_digest(folder, (path.removeprefix(prefix) for path in listed if (ROOT / path).is_file()))


def content_digest(folder: Path, files: Iterable[str]) -> str:
    tree = hashlib.sha256()
    for rel in sorted(set(files)):
        if is_content(rel):
            path = folder / rel
            executable = b"\0x" if path.stat().st_mode & 0o111 else b""
            line = rel.encode() + b"\0" + hashlib.sha256(path.read_bytes()).hexdigest().encode()
            tree.update(line + executable + b"\n")
    return f"sha256:{tree.hexdigest()}"


def is_content(rel: str) -> bool:
    return not rel.startswith("graph/") and not any(part.startswith(".") for part in rel.split("/"))


def changed_skills(fork: str) -> set[str]:
    paths = git_paths("diff", "--name-only", "--no-renames", fork, "--", SKILLS)
    paths += git_paths("ls-files", "--others", "--exclude-standard", "--", SKILLS)
    split = [path.split("/", 2) for path in paths]
    return {parts[1] for parts in split if len(parts) == 3 and is_content(parts[2])} & skill_names()


def rewritten_records(fork: str) -> list[str]:
    paths = git_paths("diff", "--name-only", "--no-renames", "--diff-filter=a", fork, "--", RESULTS)
    return [path for path in paths if RECORD_NAME.fullmatch(path.rsplit("/", 1)[-1])]


def fork_point(base: str) -> str:
    fetch = "Fetch it: `git fetch origin`, or `git fetch --unshallow origin` in a shallow clone"
    if git("rev-parse", "--verify", "--quiet", f"{base}^{{commit}}").returncode:
        raise UsageError(f"this checkout does not have the base commit {base}. {fetch}")
    found = git("merge-base", "HEAD", base)
    if found.returncode:
        raise UsageError(f"this checkout has no common commit of HEAD and {base}. {fetch}")
    return found.stdout.strip()


def git_paths(*args: str) -> list[str]:
    command, *rest = args
    done = git(command, "-z", *rest)
    if done.returncode:
        raise UsageError(f"git {command} failed: {done.stderr.strip()}")
    return [path for path in done.stdout.split("\0") if path]


def git(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
