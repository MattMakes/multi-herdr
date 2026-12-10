from __future__ import annotations

EQUAL, DIFFERENT, NOT_COMPARABLE = "equal", "different", "not_comparable"
LIST_LIMIT = 100
RUN_LIMIT = 8 << 20
UNRUN = ("launch_error", "capture_error")
NORMALIZATION = ("output is redacted; in output, file contents, symlink targets and paths the run folder path "
                 "becomes <run>, then the run id becomes <run-id>")
SIDES = ("left", "right")
NEITHER_EXITED = "neither run exited by itself, so no exit status is known"
EXIT_DIFFERS = "the status or the exit code differs"


def _part(result: str, reason: str | None, left, right) -> dict:
    return {"result": result, "reason": reason, "left": left, "right": right}


def _exit_of(doc: dict) -> dict:
    return {"status": doc["status"], "exit_code": doc["exit_code"]}


def _exit_judgement(a: dict, b: dict) -> tuple[str, str | None]:
    unrun = next((f"the {side} run has status {x['status']}" for side, x in zip(SIDES, (a, b))
                  if x["status"] in UNRUN), None)
    rules = ((unrun, NOT_COMPARABLE, unrun),
             ("exited" not in (a["status"], b["status"]), NOT_COMPARABLE, NEITHER_EXITED),
             (a == b, EQUAL, None))
    return next(((result, reason) for hit, result, reason in rules if hit), (DIFFERENT, EXIT_DIFFERS))


def exit_part(left: dict, right: dict) -> dict:
    a, b = _exit_of(left), _exit_of(right)
    return _part(*_exit_judgement(a, b), a, b)


def _stream_gap(doc: dict, name: str, side: str) -> str | None:
    s = doc[name]
    gaps = [(doc["status"] != "exited", f"the {side} run did not exit by itself, so its {name} is incomplete"),
            ("normalized_sha256" not in s, f"the {side} record has no {name} digest"),
            (s["redaction"] != "done", f"the redaction of the {side} {name} ended {s['redaction']}"),
            (s["truncated"], f"the {side} {name} is truncated at the output limit")]
    return next((text for hit, text in gaps if hit), None)


def _stream_of(doc: dict, name: str) -> dict:
    return {"bytes": doc[name]["bytes"], "normalized_sha256": doc[name].get("normalized_sha256")}


def stream_part(left: dict, right: dict, name: str) -> dict:
    a, b = _stream_of(left, name), _stream_of(right, name)
    gap = _stream_gap(left, name, "left") or _stream_gap(right, name, "right")
    if gap:
        return _part(NOT_COMPARABLE, gap, a, b)
    if a["normalized_sha256"] == b["normalized_sha256"]:
        return _part(EQUAL, None, a, b)
    return _part(DIFFERENT, f"the normalized {name} digests differ", a, b)


def _files_of(doc: dict) -> dict | None:
    return doc.get("effects", {}).get("files")


def _files_summary(files: dict | None) -> dict | None:
    return None if files is None else {"state": files["state"], "count": files["count"]}


def _files_gap(files: dict | None, side: str) -> str | None:
    if files is None:
        return f"the {side} record has no file effects"
    if files["state"] != "complete":
        return f"the file effects of the {side} run are {files['state']}: {files['reason']}"
    return None


def _keyed(files: dict) -> dict:
    return {e["path"]: (e["type"], e["bytes"], e["normalized_sha256"]) for e in files["entries"]}


def _lists(a: dict, b: dict) -> dict:
    return {"only_left": sorted(set(a) - set(b)), "only_right": sorted(set(b) - set(a)),
            "changed": sorted(p for p in set(a) & set(b) if a[p] != b[p])}


def _capped(lists: dict) -> dict:
    return {**{k: v[:LIST_LIMIT] for k, v in lists.items()}, "counts": {k: len(v) for k, v in lists.items()}}


def files_part(left: dict, right: dict) -> dict:
    fa, fb = _files_of(left), _files_of(right)
    summary = (_files_summary(fa), _files_summary(fb))
    gap = _files_gap(fa, "left") or _files_gap(fb, "right")
    if gap:
        return {**_part(NOT_COMPARABLE, gap, *summary), **_capped(_lists({}, {}))}
    lists = _lists(_keyed(fa), _keyed(fb))
    differs = any(lists.values())
    reason = "the files that the runs left differ" if differs else None
    return {**_part(DIFFERENT if differs else EQUAL, reason, *summary), **_capped(lists)}


def _info_side(doc: dict) -> tuple:
    effects = doc.get("effects")
    if effects is None:
        return None, None
    p = effects["processes"]
    return effects["wall_seconds"], {"state": p["state"], "seen": p["seen"], "names": p["names"]}


def _info(left: dict, right: dict) -> dict:
    (wa, pa), (wb, pb) = _info_side(left), _info_side(right)
    return {"wall_seconds": {"left": wa, "right": wb}, "processes": {"left": pa, "right": pb}}


def verdict(parts: dict) -> str:
    results = {part["result"] for part in parts.values()}
    if DIFFERENT in results:
        return DIFFERENT
    return NOT_COMPARABLE if NOT_COMPARABLE in results else EQUAL


def compare(left: dict, right: dict) -> dict:
    parts = {"exit": exit_part(left, right), "stdout": stream_part(left, right, "stdout"),
             "stderr": stream_part(left, right, "stderr"), "files": files_part(left, right)}
    return {"normalization": NORMALIZATION, "verdict": verdict(parts), "parts": parts, "info": _info(left, right)}
