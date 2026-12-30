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
import hashlib
import re
import subprocess
import sys
from collections.abc import Iterable
from dataclasses import dataclass, field
from functools import partial
from pathlib import Path
from typing import NoReturn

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
    "date": (r"\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])", "YYYY-MM-DD"),
    "kind": (r"baseline|change|recheck", "baseline, change or recheck"),
    "harness": (r".+", "a harness name"),
    "model": (r".+", "a model name"),
    "spec": (r".+", "the path of the compliance spec"),
    "scores": (
        ", ".join(rf"{name}: (0(\.\d+)?|1(\.0+)?)" for name in SCORES),
        f"a map with {', '.join(SCORES)}, in this order, each 0 to 1",
    ),
    "previous": (r"ER-\d{3,}|null", "an ER id or null"),
    "delta": (r"[+-]?\d+(\.\d+)?(e[+-]?\d+)?|null", "a number or null"),
    "verdict": (r"improved|same|regressed|baseline", "improved, same, regressed or baseline"),
}
VERDICT_RULE = (
    "verdict: must be baseline when delta is null, improved only above 0, "
    "regressed only below 0, and same in the other cases"
)
ROUNDING = 0.005

FRONT_MATTER = re.compile(r"\A---\n(.*?)\n---\n(.*)\Z", re.S)
FRONT_ENTRY = re.compile(r"^([a-z_]+):(?: +(.*))?$((?:\n +.*)*)", re.M)
CODE_BLOCK = re.compile(r"^(`{3,}|~{3,}).*?^\1", re.S | re.M)
SECTION = re.compile(r"^## +(.*?) *$", re.M)
RECORD_NAME = re.compile(r"ER-(\d{3,})\.md")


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
    args = command_line().parse_args(argv)
    return args.run(args)


def command_line() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Check and read the evaluation records of the skills.")
    commands = parser.add_subparsers(required=True)
    add_check_command(commands)
    next_args = commands.add_parser("next", help="print the path of the next record")
    next_args.add_argument("skill")
    next_args.set_defaults(run=print_next)
    trend_args = commands.add_parser("trend", help="print the scores over time")
    trend_args.add_argument("skill", nargs="?")
    trend_args.set_defaults(run=trend)
    return parser


def add_check_command(commands) -> None:
    parser = commands.add_parser("check", help="validate every record; fail on a changed skill with no new record")
    parser.add_argument("--base", default="origin/main", help="the commit to compare with (default origin/main)")
    parser.add_argument("--require-all", action="store_true", help="fail on a skill with no record")
    parser.set_defaults(run=check)


def check(args: argparse.Namespace) -> int:
    fork = fork_point(args.base)
    changed = changed_skills(fork)
    pending = sorted(unrecorded_skills() - changed)
    findings = record_findings(fork) + coverage_findings(args.base, changed)
    if args.require_all:
        findings += map(unrecorded, pending)
    print_lines("pending: ", pending)
    print_lines("FAIL skill-evals: ", findings)
    print(f"skill-evals: {len(evaluated_names())} skills with records, {len(pending)} pending, {len(findings)} findings")
    return 1 if findings else 0


def record_findings(fork: str) -> list[str]:
    histories = map(read_history, sorted(evaluated_names()))
    problems = [problem for history in histories for problem in history.problems]
    return [*problems, *map(rewritten, rewritten_records(fork))]


def coverage_findings(base: str, changed: set[str]) -> list[str]:
    return list(filter(None, map(partial(outdated, base), sorted(changed))))


def rewritten(path: str) -> str:
    return f"{path}: an older record was edited or deleted. Restore it, and write a new record"


def outdated(base: str, skill: str) -> str | None:
    history = read_history(skill)
    digest = current_digest(skill)
    newest = history.records[-1] if history.records else None
    if history.problems or (newest and newest.digest == digest):
        return None
    state = f"{newest.er} is for {newest.digest}" if newest else "it has no record"
    return (
        f"{skill}: its content differs from {base}, and {state}. "
        f"{how_to_record(skill)} The record needs `skill_digest: {digest}`"
    )


def unrecorded(skill: str) -> str:
    return f"{skill}: no record. {how_to_record(skill)}"


def how_to_record(skill: str) -> str:
    return f"Evaluate the skill, and write the record to the path that `{SELF} next {skill}` prints."


def print_lines(label: str, lines: Iterable[str], stream=None) -> None:
    text = "".join(f"{label}{line}\n" for line in lines)
    print(text, end="", file=stream)


def print_next(args: argparse.Namespace) -> int:
    require_skill(args.skill)
    numbers = [int(match[1]) for match in map(RECORD_NAME.fullmatch, record_names(args.skill)) if match]
    print(f"{RESULTS}/{args.skill}/ER-{max(numbers, default=0) + 1:03d}.md")
    return 0


def trend(args: argparse.Namespace) -> int:
    histories = trend_of_skill(args.skill) if args.skill else trend_of_all()
    problems = [problem for history in histories for problem in history.problems]
    print_lines("FAIL skill-evals: ", problems, sys.stderr)
    return 1 if problems else 0


def trend_of_skill(skill: str) -> list[History]:
    require_skill(skill)
    history = read_history(skill)
    print_lines("", map(score_line, history.records))
    if not record_names(skill):
        print(f"{skill}: no record")
    return [history]


def trend_of_all() -> list[History]:
    histories = [read_history(skill) for skill in sorted(evaluated_names())]
    scored = [history for history in histories if history.records]
    print_lines("", map(newest_line, sorted(scored, key=newest_overall)))
    print("regressions:")
    print_lines("", [line for history in scored for line in regression_lines(history)])
    return histories


def score_line(record: Record) -> str:
    scores = "  ".join(f"{name} {score:.2f}" for name, score in record.scores.items())
    return f"{record.er}  {record.date}  {scores}  {delta_and_verdict(record)}"


def newest_line(history: History) -> str:
    return overview_line(history.skill, history.records[-1])


def newest_overall(history: History) -> float:
    return history.records[-1].overall


def regression_lines(history: History) -> list[str]:
    return [overview_line(history.skill, record) for record in history.records if record.verdict == "regressed"]


def overview_line(skill: str, record: Record) -> str:
    return f"{skill}  {record.er}  {record.date}  overall {record.overall:.2f}  {delta_and_verdict(record)}"


def delta_and_verdict(record: Record) -> str:
    delta = "-" if record.delta is None else f"{record.delta:+.2f}"
    return f"delta {delta}  {record.verdict}"


def read_history(skill: str) -> History:
    history = History(skill, problems=sequence_problems(skill))
    for name in record_names(skill):
        add_record(history, ROOT / RESULTS / skill / name)
    return history


def add_record(history: History, path: Path) -> None:
    fields, body = split_record(path.read_text(encoding="utf-8"))
    problems = [*field_problems(fields, path), *section_problems(body)]
    if not problems:
        problems = append_compared(history.records, to_record(fields))
    label = path.relative_to(ROOT).as_posix()
    history.problems += [f"{label}: {problem}" for problem in problems]


def append_compared(records: list[Record], record: Record) -> list[str]:
    problems = comparison_problems(record, records)
    records.append(record)
    return problems


def split_record(text: str) -> tuple[dict[str, str], str]:
    match = FRONT_MATTER.match(text)
    return (parse_front_matter(match[1]), match[2]) if match else ({}, text)


def parse_front_matter(block: str) -> dict[str, str]:
    unread = FRONT_ENTRY.sub("", block).strip()
    entries = {} if unread else {entry[1]: entry_value(entry) for entry in FRONT_ENTRY.finditer(block)}
    return entries


def entry_value(entry: re.Match) -> str:
    value = (entry[2] or "").strip()
    nested = re.sub(r"\n +", ", ", entry[3]).removeprefix(", ")
    if nested:
        return nested
    if value.startswith("{"):
        return re.sub(r"\s*,\s*", ", ", value.strip("{} "))
    return re.sub(r"""^(["'])(.*)\1$""", r"\2", value)


def field_problems(fields: dict[str, str], path: Path) -> list[str]:
    wrong_keys = f"the front matter keys must be, in this order: {', '.join(VALUE_RULES)}"
    if list(fields) != list(VALUE_RULES):
        return [wrong_keys]
    spec = path.with_name("spec.yaml")
    own_values = {"er": path.stem, "skill": path.parent.name, "spec": spec.relative_to(ROOT).as_posix()}
    missing_spec = [] if spec.is_file() else [f"spec: {own_values['spec']} does not exist"]
    return [*rule_problems(fields), *mismatches(fields, own_values), *missing_spec]


def rule_problems(fields: dict[str, str]) -> list[str]:
    return [f"{key}: must be {text}" for key, (rule, text) in VALUE_RULES.items() if not re.fullmatch(rule, fields[key])]


def mismatches(fields: dict[str, str], own_values: dict[str, str]) -> list[str]:
    return [f"{key}: must be {value}" for key, value in own_values.items() if fields[key] != value]


def section_problems(body: str) -> list[str]:
    found = SECTION.findall(CODE_BLOCK.sub("", body))
    return [] if found == SECTIONS else [f"the `##` sections must be, in this order: {', '.join(SECTIONS)}"]


def to_record(fields: dict[str, str]) -> Record:
    delta = none_if_null(fields["delta"])
    return Record(
        er=fields["er"],
        digest=fields["skill_digest"],
        date=fields["date"],
        scores=parse_scores(fields["scores"]),
        previous=none_if_null(fields["previous"]),
        delta=delta and float(delta),
        verdict=fields["verdict"],
    )


def parse_scores(value: str) -> dict[str, float]:
    pairs = [pair.split(": ") for pair in value.split(", ")]
    return {name: float(score) for name, score in pairs}


def none_if_null(value: str) -> str | None:
    return None if value == "null" else value


def comparison_problems(record: Record, earlier: list[Record]) -> list[str]:
    overall = {other.er: other.overall for other in earlier}
    problems = [] if verdict_fits(record) else [VERDICT_RULE]
    if record.previous in overall:
        return problems + delta_problems(record, overall[record.previous])
    if record.previous or earlier:
        return [*problems, "previous: must be an earlier valid record of this skill"]
    first_has_delta = record.delta is not None
    return [*problems, "delta: must be null when previous is null"] if first_has_delta else problems


def delta_problems(record: Record, previous: float) -> list[str]:
    difference = record.overall - previous
    agrees = record.delta is None or abs(difference - record.delta) <= ROUNDING
    return [] if agrees else [f"delta: must be {difference:+.2f}, overall minus the overall of {record.previous}"]


def verdict_fits(record: Record) -> bool:
    measured = record.delta is not None
    delta = record.delta or 0
    fits = {"baseline": not measured, "improved": delta > 0, "regressed": delta < 0, "same": measured}
    return fits[record.verdict]


def sequence_problems(skill: str) -> list[str]:
    names = record_names(skill)
    wanted = [f"ER-{number:03d}.md" for number in range(1, len(names) + 1)]
    missing = sorted(set(wanted) - set(names))
    return [f"{RESULTS}/{skill}: the numbers must go up by 1 from ER-001; {name} is missing" for name in missing[:1]]


def record_names(skill: str) -> list[str]:
    names = sorted(path.name for path in (ROOT / RESULTS / skill).glob("*.md"))
    return sorted(names, key=len)


def evaluated_names() -> set[str]:
    return {path.parent.name for path in (ROOT / RESULTS).glob("*/*.md")}


def skill_names() -> set[str]:
    return {path.parent.name for path in (ROOT / SKILLS).glob("*/SKILL.md")}


def unrecorded_skills() -> set[str]:
    return skill_names() - evaluated_names()


def require_skill(name: str) -> None:
    known = skill_names() | evaluated_names()
    unknown = f"'{name}' is not a skill in {SKILLS}/ and has no record in {RESULTS}/"
    if name not in known:
        refuse(unknown)


def current_digest(skill: str) -> str:
    prefix = f"{SKILLS}/{skill}/"
    listed = git_paths("ls-files", "--cached", "--others", "--exclude-standard", "--", prefix)
    present = [path.removeprefix(prefix) for path in listed if (ROOT / path).is_file()]
    return content_digest(ROOT / SKILLS / skill, present)


def content_digest(folder: Path, files: Iterable[str]) -> str:
    lines = [digest_line(folder, rel) for rel in sorted(set(filter(is_content, files)))]
    return f"sha256:{hashlib.sha256(b''.join(lines)).hexdigest()}"


def digest_line(folder: Path, rel: str) -> bytes:
    path = folder / rel
    executable = "\0x" if path.stat().st_mode & 0o111 else ""
    return f"{rel}\0{hashlib.sha256(path.read_bytes()).hexdigest()}{executable}\n".encode()


def is_content(rel: str) -> bool:
    return not rel.startswith("graph/") and not any(part.startswith(".") for part in rel.split("/"))


def changed_skills(fork: str) -> set[str]:
    paths = git_paths("diff", "--name-only", "--no-renames", fork, "--", SKILLS)
    paths += git_paths("ls-files", "--others", "--exclude-standard", "--", SKILLS)
    inside = [path.split("/", 2)[1:] for path in paths if path.count("/") > 1]
    return {skill for skill, rel in inside if is_content(rel)} & skill_names()


def rewritten_records(fork: str) -> list[str]:
    paths = git_paths("diff", "--name-only", "--no-renames", "--diff-filter=a", fork, "--", RESULTS)
    return [path for path in paths if RECORD_NAME.fullmatch(path.rsplit("/", 1)[-1])]


def fork_point(base: str) -> str:
    fetch = "Fetch it: `git fetch origin`, or `git fetch --unshallow origin` in a shallow clone"
    if git("rev-parse", "--verify", "--quiet", f"{base}^{{commit}}").returncode:
        refuse(f"this checkout does not have the base commit {base}. {fetch}")
    found = git("merge-base", "HEAD", base)
    if found.returncode:
        refuse(f"this checkout has no common commit of HEAD and {base}. {fetch}")
    return found.stdout.strip()


def git_paths(command: str, *args: str) -> list[str]:
    done = git(command, "-z", *args)
    if done.returncode:
        refuse(f"git {command} failed: {done.stderr.strip()}")
    return [path for path in done.stdout.split("\0") if path]


def git(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")


def refuse(message: str) -> NoReturn:
    print(f"skill-evals: {message}", file=sys.stderr)
    sys.exit(2)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
