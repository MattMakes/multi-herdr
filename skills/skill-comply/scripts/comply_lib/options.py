import argparse
import re
from pathlib import Path

from comply_lib.text import require

BASE_TOOLS = "Read,Write,Edit,Bash,Glob,Grep"
OUTSIDE_THE_SANDBOX = {"WebFetch"}
MODELS = ("haiku", "sonnet", "opus", "claude-haiku-5-5", "claude-sonnet-5-6", "claude-opus-5-6")


def parse_options(arguments):
    parser = argparse.ArgumentParser(prog="comply.py", description="Measure if an agent follows a skill, a rule file or an agent definition.")
    for name, settings in ARGUMENTS.items():
        parser.add_argument(name, **settings)
    options = parser.parse_args(arguments)
    refuse_conflict(parser, options)
    return options


def refuse_conflict(parser, options):
    conflicts = [
        ("--regrade needs --resume", options.regrade and not options.resume),
        ("--new-spec cannot go with --spec or --resume", options.new_spec and (options.spec or options.resume)),
    ]
    found = [text for text, holds in conflicts if holds]
    if found:
        parser.error(found[0])


def positive(text):
    is_positive = re.fullmatch(r"[0-9]{1,9}", text) and int(text) >= 1
    require(is_positive, "a positive whole number is necessary", argparse.ArgumentTypeError)
    return int(text)


def model_name(text):
    require(text in MODELS, f"{text!r} is not one of {', '.join(MODELS)}", argparse.ArgumentTypeError)
    return text


def tool_list(text):
    require(text.replace(",", "").strip(), "name 1 or more tools", argparse.ArgumentTypeError)
    require(not OUTSIDE_THE_SANDBOX & set(tool_names(text)), "WebFetch is not in the sandbox. Name the public domains in the spec, and let the subject use curl", argparse.ArgumentTypeError)
    return text


def tool_names(allowed):
    return list(dict.fromkeys(name.split("(")[0].strip() for name in allowed.split(",")))


ARGUMENTS = {
    "target": {"help": "a skill id of the horch catalog, a skill folder, or a Markdown file"},
    "--out": {"type": Path, "help": "folder of the records and the spec (default: eval-results/<name>)"},
    "--dry-run": {"action": "store_true", "help": "make the spec and the scenarios only"},
    "--mode": {"choices": ("auto", "sequence", "rubric"), "default": "auto", "help": "mode of a new spec"},
    "--spec": {"type": Path, "help": "use this spec file in place of <out>/spec.yaml"},
    "--new-spec": {"action": "store_true", "help": "keep the old spec and scenarios under a number, and make new ones"},
    "--model": {"type": model_name, "default": "sonnet", "help": "model of the subject"},
    "--gen-model": {"type": model_name, "default": "sonnet", "help": "model that writes the spec and the scenarios"},
    "--grade-model": {"type": model_name, "default": "sonnet", "help": "model that labels a trace or judges a result"},
    "--repeats": {"type": positive, "default": 1, "help": "subject runs of each level"},
    "--jobs": {"type": int, "choices": (1, 2), "default": 2, "help": "model runs at the same time"},
    "--max-turns": {"type": positive, "default": 30, "help": "turn cap of 1 subject run"},
    "--timeout": {"type": positive, "default": 900, "help": "time limit of 1 subject run, in seconds"},
    "--gen-timeout": {"type": positive, "default": 600, "help": "time limit of 1 spec, scenario or grade call, in seconds"},
    "--fixtures": {"type": Path, "help": "folder to copy into each sandbox"},
    "--horch": {"type": Path, "help": "the horch that answers `horch workflow` for the subject (default: the one on PATH)"},
    "--without-browser": {"action": "store_true", "help": "accept a target that calls `horch browser`. The task must need no browser"},
    "--allowed-tools": {"type": tool_list, "help": f"complete tool list of the subject (default: {BASE_TOOLS},Skill)"},
    "--changes": {"help": "what you changed since the last record"},
    "--resume": {"type": Path, "help": "run folder of an earlier evaluation: start only failed and missing runs"},
    "--regrade": {"action": "store_true", "help": "with --resume: grade the saved traces again"},
    "--keep-sandbox": {"action": "store_true", "help": "do not delete the sandbox folders"},
}
