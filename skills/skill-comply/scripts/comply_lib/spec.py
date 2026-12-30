import hashlib
import json
import math
import re
from dataclasses import dataclass
from graphlib import CycleError, TopologicalSorter

from comply_lib.text import ComplyError, explaining, parse_json, read_text, require, require_none, write_new

MODES = ("sequence", "rubric")
ORDER_LIMITS = ("after_step", "before_step")
DOMAIN = re.compile(r"(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z][a-z0-9-]*[a-z0-9]")


@dataclass(frozen=True)
class Step:
    id: str
    description: str
    required: bool
    detector: str
    after_step: str | None = None
    before_step: str | None = None


@dataclass(frozen=True)
class Spec:
    id: str
    name: str
    source_rule: str
    version: str | int | float
    mode: str
    steps: tuple
    threshold: float
    target_digest: str | None = None
    domains: tuple = ()


def load_spec(path):
    return parse_spec(parse_json(read_text(path), path), path)


def save_spec(path, spec):
    write_new(path, json.dumps(spec_data(spec), indent=2, ensure_ascii=False) + "\n")


def spec_digest(spec):
    data = spec_data(spec)
    data.pop("target_digest", None)
    return "sha256:" + hashlib.sha256(json.dumps(data, ensure_ascii=False).encode("utf-8", "backslashreplace")).hexdigest()


def spec_data(spec):
    data = {"id": spec.id, "name": spec.name, "source_rule": spec.source_rule, "version": spec.version, "mode": spec.mode}
    if spec.target_digest:
        data["target_digest"] = spec.target_digest
    if spec.domains:
        data["domains"] = list(spec.domains)
    data["steps"] = [step_data(step) for step in spec.steps]
    data["scoring"] = {"threshold_promote_to_hook": spec.threshold}
    return data


def step_data(step):
    limits = {limit: getattr(step, limit) for limit in ORDER_LIMITS if getattr(step, limit)}
    detector = {"description": step.detector, **limits}
    return {"id": step.id, "description": step.description, "required": step.required, "detector": detector}


def parse_spec(data, source):
    build = explaining((ValueError, ComplyError), source)(build_spec)
    return build(data)


def build_spec(data):
    require(isinstance(data, dict), "the document must be a map")
    steps = build_steps(data)
    digest = data.get("target_digest")
    require(digest is None or isinstance(digest, str), "target_digest must be text")
    names = {key: text_field(data, key) for key in ("id", "name", "source_rule")}
    return Spec(**names, version=version_field(data), mode=data["mode"], steps=steps, threshold=threshold_field(data), target_digest=digest, domains=domains_field(data))


def build_steps(data):
    rows = data.get("steps")
    require(isinstance(rows, list) and rows, "steps must be a list with 1 or more entries")
    require(data.get("mode") in MODES, f"mode must be 1 of {', '.join(MODES)}")
    steps = tuple(build_step(row, f"steps[{index}]") for index, row in enumerate(rows))
    require(any(step.required for step in steps), "1 or more steps must be required, because the score counts only required steps")
    check_order_limits(steps, data["mode"])
    return steps


def build_step(row, place):
    require(isinstance(row, dict), f"{place} must be a map")
    require(isinstance(row.get("detector"), dict), f"{place}.detector must be a map")
    require(isinstance(row.get("required"), bool), f"{place}.required must be true or false, without quotes")
    limits = order_limits(row["detector"], f"{place}.detector.")
    names = {key: text_field(row, key, f"{place}.") for key in ("id", "description")}
    return Step(**names, required=row["required"], detector=text_field(row["detector"], "description", f"{place}.detector."), **limits)


def order_limits(detector, place):
    return {limit: text_field(detector, limit, place) for limit in ORDER_LIMITS if detector.get(limit) is not None}


def check_shortest_run(spec, actions):
    require(isinstance(actions, list) and all(map(is_action, actions)), "shortest_run must be a list of maps, each with the text action and the list proves")
    require_none([f"the action {row['action']!r} proves {', '.join(row['proves'])}. Make 1 step of them" for row in actions if len(row["proves"]) > 1])
    check_proved_steps(spec.steps, {step_id for row in actions for step_id in row["proves"]})


def check_proved_steps(steps, proved):
    require_none([f"shortest_run names the unknown step {step_id!r}" for step_id in sorted(proved - {step.id for step in steps})])
    require_none([f"no action of shortest_run proves the required step {step.id}" for step in steps if step.required and step.id not in proved])


def is_action(row):
    proves = row.get("proves") if isinstance(row, dict) else None
    return isinstance(proves, list) and all(isinstance(step_id, str) for step_id in proves) and isinstance(row.get("action"), str)


def text_field(data, key, place=""):
    value = data.get(key)
    require(isinstance(value, str) and value.strip(), f"{place}{key} must be text that is not blank")
    return value


def version_field(data):
    version = data.get("version")
    require(isinstance(version, (str, int, float)) and not isinstance(version, bool), "version must be text or a number")
    return version


def domains_field(data):
    domains = data.get("domains", [])
    require(isinstance(domains, list), "domains must be a list")
    for domain in domains:
        require(isinstance(domain, str) and DOMAIN.fullmatch(domain), f"domains: {domain!r} must be 1 exact public host name, such as docs.example.com")
    return tuple(domains)


def threshold_field(data):
    scoring = data.get("scoring")
    require(isinstance(scoring, dict), "scoring must be a map")
    value = scoring.get("threshold_promote_to_hook")
    is_number = isinstance(value, (int, float)) and not isinstance(value, bool)
    require(is_number and not (isinstance(value, float) and math.isnan(value)) and 0 <= value <= 1,
            "scoring.threshold_promote_to_hook must be a number from 0 to 1")
    return value


def check_order_limits(steps, mode):
    ids = [step.id for step in steps]
    require(len(set(ids)) == len(ids), "each step id must be unique")
    for step in steps:
        check_step_limits(step, ids, mode)
    refuse_cycle(steps)


def check_step_limits(step, ids, mode):
    limits = [limit for limit in (step.after_step, step.before_step) if limit]
    require(not (limits and mode == "rubric"), f"step {step.id}: a rubric has no order limits")
    require(all(limit in ids and limit != step.id for limit in limits), f"step {step.id}: an order limit must name another step of the spec")


def refuse_cycle(steps):
    earlier = {step.id: {other.id for other in steps if must_come_before(other, step)} for step in steps}
    sort = explaining(CycleError, "the order limits form a cycle", cycle_path)(TopologicalSorter(earlier).prepare)
    sort()


def must_come_before(one, other):
    return other.after_step == one.id or one.before_step == other.id


def cycle_path(error):
    return " -> ".join(error.args[1])
