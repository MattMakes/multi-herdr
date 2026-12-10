from __future__ import annotations

import json
import sys

from . import authority, standin_probe, state

HELP = "measure the stand-in bundle against probe recordings of the live app that standin build did not read"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--probe-capture", action="append", default=[], metavar="FILE",
                   help="a capture.json of the live app that standin build did not read; repeat it")
    p.add_argument("--probe-scenario", action="append", default=[], metavar="FILE",
                   help="a scenario.json whose capture standin build did not read; repeat it")
    p.add_argument("--built-capture", action="append", default=[], metavar="FILE",
                   help="a --capture input of the last standin build, in the same order; repeat it")
    p.add_argument("--built-scenario", action="append", default=[], metavar="FILE",
                   help="a --scenario input of the last standin build, in the same order; repeat it")


def _summary(doc: dict) -> str:
    c = doc["counts"]
    return (f"recreate standin-probe: {doc['status']}: {c['exchanges']} exchanges, {c['agrees']} agree, "
            f"{c['differs']} differ, {c['not-served']} not served, {c['skipped']} skipped, "
            f"{len(doc['unprobed'])} endpoints unprobed")


def _schema_failure(path, doc: dict) -> str | None:
    try:
        state.validate(path, doc, standin_probe.SCHEMA)
    except state.SchemaFailure as e:
        return str(e)
    return None


def _report(path, doc: dict) -> int:
    print(json.dumps({**doc, "record": str(path)}, indent=2, sort_keys=True))
    print(_summary(doc), file=sys.stderr)
    return 0 if doc["status"] == standin_probe.AGREES else 1


def _publish(t, doc: dict) -> int:
    path = standin_probe.record_path(t)
    failure = _schema_failure(path, doc)
    if failure:
        print(f"recreate standin-probe: internal error: {failure}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    return _report(path, doc)


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        authority.record(t, standin_probe.record_path(t), None)
        doc = standin_probe.measure(t, (args.probe_capture, args.probe_scenario),
                                    (args.built_capture, args.built_scenario))
        return _publish(t, doc)
