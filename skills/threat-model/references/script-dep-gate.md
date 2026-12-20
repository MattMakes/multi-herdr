# Script: dep-gate

`dep-gate` runs the dependency audit tools of a project, turns their reports
into one finding list, applies the remediation policy of
`dependency-gate.md` and prints a JSON result. It uses only the Python 3.10+
standard library.

Run it only after the user asked for or agreed to the audit run. Before the
run, tell the user what `dependency-gate.md` section "Before a run" says.

## Use

Save the first code block below as `dep_gate.py` in a temporary folder, then
run:

    python3 -I dep_gate.py --project <project folder> [--config <suppressions.json>] [--today YYYY-MM-DD]

- `--project`: the folder that holds `package.json` or `requirements.txt`
  (a `pyproject.toml` alone makes the scan incomplete). The tools run with
  this folder as their working folder.
- `--config`: an optional JSON file with suppressions (format in
  `dependency-gate.md`).
- `--today`: the date to compare suppression expiry against. The default is
  the local date.

Exit status: `0` pass, `1` fail (at least 1 blocking violation), `2`
incomplete (promotion stays blocked).

```python
import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys

LEVEL_MAP = {
    "critical": "critical",
    "high": "high",
    "moderate": "medium",
    "medium": "medium",
    "low": "low",
    "info": "low",
}
LEVELS = ("critical", "high", "medium", "low")
SUPPRESSION_FIELDS = ("advisory", "justification", "approver", "expires")
EXIT_CODES = {"pass": 0, "fail": 1, "incomplete": 2}


class Incomplete(Exception):
    pass


def main(argv=None):
    parser = argparse.ArgumentParser(description="Block a build when dependencies have known vulnerabilities.")
    parser.add_argument("--project", default=".")
    parser.add_argument("--config")
    parser.add_argument("--today")
    args = parser.parse_args(argv)
    today = datetime.date.fromisoformat(args.today) if args.today else datetime.date.today()
    reasons = []
    try:
        suppressions, rejected = load_suppressions(args.config, today)
    except Incomplete as err:
        suppressions, rejected = {}, []
        reasons.append(str(err))
    findings, audit_reasons = audit(args.project)
    reasons += audit_reasons
    result = apply_policy(findings, suppressions)
    if reasons:
        outcome = "incomplete"
    elif result["violations"]:
        outcome = "fail"
    else:
        outcome = "pass"
    output = {
        "outcome": outcome,
        "incomplete_reasons": reasons,
        "total_findings": len(findings),
        **result,
        "rejected_suppressions": rejected,
    }
    print(json.dumps(output, indent=2))
    return EXIT_CODES[outcome]


def run_tool(argv, cwd):
    tool = argv[0]
    if shutil.which(tool) is None:
        raise Incomplete(f"{tool} is not installed or not on PATH")
    try:
        proc = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
    except OSError as err:
        raise Incomplete(f"{tool} could not start: {err}")
    if proc.returncode not in (0, 1):
        raise Incomplete(f"{tool} failed with exit status {proc.returncode}")
    try:
        return json.loads(proc.stdout)
    except json.JSONDecodeError:
        raise Incomplete(f"{tool} printed a report that is not valid JSON")


def map_level(raw, tool, package):
    level = LEVEL_MAP.get(str(raw).strip().lower())
    if level is None:
        raise Incomplete(f"{tool} gave unknown severity {raw!r} for {package}")
    return level


def npm_fix(fix):
    if isinstance(fix, dict):
        return fix.get("version") or "available"
    return "available" if fix is True else None


def npm_advisory(item, entry_level, name):
    ids = []
    url = item.get("url") or ""
    if url:
        ids += [url.rstrip("/").rsplit("/", 1)[-1], url]
    if item.get("source") is not None:
        ids.append(str(item["source"]))
    if not ids:
        raise Incomplete(f"npm audit entry for {name} has an advisory with no id")
    raw = item.get("severity")
    level = entry_level if raw in (None, "") else map_level(raw, "npm", name)
    return ids, level, item.get("title") or ""


def npm_entry_findings(name, entry, names):
    level = map_level(entry.get("severity"), "npm", name)
    base = {"ecosystem": "node", "package": name, "version": entry.get("range") or "unknown", "fixed_version": npm_fix(entry["fixAvailable"])}
    findings = []
    for item in entry["via"] or ["unknown"]:
        if isinstance(item, dict):
            ids, item_level, title = npm_advisory(item, level, name)
            findings.append({**base, "severity": item_level, "advisory": ids[0], "advisories": ids, "description": title})
        elif not isinstance(item, str) or item not in names:
            ids = [f"via {item}"]
            findings.append({**base, "severity": level, "advisory": ids[0], "advisories": ids, "description": ""})
    return findings


def npm_findings(report):
    if not isinstance(report, dict) or "error" in report:
        raise Incomplete("npm audit report has an unexpected shape or holds an error")
    vulns = report.get("vulnerabilities")
    if not isinstance(vulns, dict):
        raise Incomplete("npm audit report has no vulnerabilities object")
    findings = []
    for name, entry in vulns.items():
        if not isinstance(entry, dict) or not isinstance(entry.get("via"), list) or "fixAvailable" not in entry:
            raise Incomplete(f"npm audit entry for {name} has an unexpected shape")
        findings += npm_entry_findings(name, entry, vulns)
    return findings


def canonical(name):
    return re.sub(r"[-_.]+", "-", name).lower()


def requirement_names(path):
    names = set()
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            match = re.match(r"\s*([A-Za-z0-9][A-Za-z0-9._-]*)", line)
            if match:
                names.add(canonical(match.group(1)))
    return names


def pip_findings(report, required):
    deps = report.get("dependencies") if isinstance(report, dict) else report
    if not isinstance(deps, list):
        raise Incomplete("pip-audit report has no dependency list")
    findings = []
    skipped = []
    for dep in deps:
        if not isinstance(dep, dict) or "name" not in dep:
            raise Incomplete("pip-audit report holds a dependency with an unexpected shape")
        name = dep["name"]
        if dep.get("skip_reason"):
            skipped.append(f"{name} ({dep['skip_reason']})")
            continue
        vulns = dep.get("vulns")
        if not isinstance(vulns, list):
            raise Incomplete(f"pip-audit entry for {name} has no vulns list")
        for vuln in vulns:
            if not isinstance(vuln, dict) or not isinstance(vuln.get("id"), str) or not vuln["id"]:
                raise Incomplete(f"pip-audit entry for {name} has an advisory with no id")
            fixes = vuln.get("fix_versions")
            aliases = vuln.get("aliases", [])
            if not isinstance(fixes, list) or not isinstance(aliases, list) or not all(isinstance(a, str) and a for a in aliases):
                raise Incomplete(f"pip-audit advisory {vuln['id']} for {name} has an unexpected shape")
            raw = vuln.get("severity")
            level = "high" if raw in (None, "") else map_level(raw, "pip-audit", name)
            findings.append({
                "ecosystem": "python",
                "package": name,
                "version": dep.get("version") or "unknown",
                "severity": level,
                "advisory": vuln["id"],
                "advisories": [vuln["id"], *aliases],
                "fixed_version": fixes[0] if fixes else None,
                "description": vuln.get("description") or "",
            })
    if skipped:
        raise Incomplete("pip-audit skipped " + ", ".join(skipped))
    missing = sorted(required - {canonical(str(dep["name"])) for dep in deps})
    if missing:
        raise Incomplete("pip-audit report leaves out " + ", ".join(missing))
    return findings


def detect(project):
    ecosystems = []
    if os.path.isfile(os.path.join(project, "package.json")):
        ecosystems.append("node")
    has_requirements = os.path.isfile(os.path.join(project, "requirements.txt"))
    if has_requirements or os.path.isfile(os.path.join(project, "pyproject.toml")):
        ecosystems.append("python")
    return ecosystems, has_requirements


def audit(project):
    ecosystems, has_requirements = detect(project)
    if not ecosystems:
        return [], ["no package.json, requirements.txt or pyproject.toml found"]
    findings = []
    reasons = []
    for ecosystem in ecosystems:
        try:
            if ecosystem == "node":
                findings += npm_findings(run_tool(["npm", "audit", "--json"], project))
            elif has_requirements:
                argv = ["pip-audit", "--format", "json", "--requirement", "requirements.txt"]
                findings += pip_findings(run_tool(argv, project), requirement_names(os.path.join(project, "requirements.txt")))
            else:
                raise Incomplete("pyproject.toml has no resolved requirements.txt; pip-audit would check the active environment, not the project")
        except Incomplete as err:
            reasons.append(str(err))
    return findings, reasons


def missing_fields(entry):
    return [k for k in SUPPRESSION_FIELDS if not isinstance(entry.get(k), str) or not entry[k].strip()]


def load_suppressions(path, today):
    valid = {}
    rejected = []
    if path is None:
        return valid, rejected
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, json.JSONDecodeError) as err:
        raise Incomplete(f"suppression file cannot be read: {err}")
    entries = data.get("suppressions") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        raise Incomplete("suppression file has no suppressions list")
    entries = [entry if isinstance(entry, dict) else {} for entry in entries]
    named = [e["advisory"] for e in entries if isinstance(e.get("advisory"), str)]
    for entry in entries:
        advisory = entry.get("advisory")
        missing = missing_fields(entry)
        if missing:
            rejected.append({"advisory": advisory, "status": "invalid", "reason": "missing or not text: " + ", ".join(missing)})
            continue
        if named.count(advisory) > 1:
            rejected.append({"advisory": advisory, "status": "invalid", "reason": "duplicate advisory"})
            continue
        try:
            expires = datetime.date.fromisoformat(str(entry["expires"]))
        except ValueError:
            rejected.append({"advisory": advisory, "status": "invalid", "reason": "expires is not a YYYY-MM-DD date"})
            continue
        if expires < today:
            rejected.append({"advisory": advisory, "status": "expired", "reason": f"expired on {expires.isoformat()}"})
            continue
        valid[advisory] = entry
    return valid, rejected


def violation_message(finding):
    where = f"{finding['package']} has {finding['advisory']}"
    if finding["fixed_version"]:
        return f"{where}; upgrade to {finding['fixed_version']}"
    return f"{where} with no known fix; mitigate it and record the accepted risk as a suppression"


def apply_policy(findings, suppressions):
    result = {"violations": [], "suppressed": [], "counts": {level: 0 for level in LEVELS}}
    for finding in findings:
        result["counts"][finding["severity"]] += 1
        matched = [a for a in finding["advisories"] if a in suppressions]
        if matched:
            result["suppressed"].append({**finding, "suppression": suppressions[matched[0]]})
        elif finding["severity"] in ("critical", "high"):
            result["violations"].append({**finding, "message": violation_message(finding)})
    return result


if __name__ == "__main__":
    sys.exit(main())
```

## Test

The test replaces `npm` and `pip-audit` with small fake programs, so it needs
no network. Run it from the folder that holds this skill folder:

    python3 -I -c "import re,sys;b=re.findall(r'~~~python\n(.*?)~~~',open(sys.argv[1]).read(),re.S);exec(b[0])" threat-model/references/script-dep-gate.md

The test reads this file, writes the gate to a temporary folder and runs each
case as a child process.

~~~python
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

DOC = sys.argv[1]
TICKS = chr(96) * 3
SOURCE = re.findall(TICKS + r"python\n(.*?)" + TICKS, open(DOC, encoding="utf-8").read(), re.S)[0]
WORK = tempfile.mkdtemp()
GATE = os.path.join(WORK, "dep_gate.py")
with open(GATE, "w", encoding="utf-8") as handle:
    handle.write(SOURCE)


def fake_tool(bin_dir, name, payload, status):
    payload_path = os.path.join(bin_dir, name + ".out")
    with open(payload_path, "w", encoding="utf-8") as handle:
        handle.write(payload if isinstance(payload, str) else json.dumps(payload))
    tool_path = os.path.join(bin_dir, name)
    with open(tool_path, "w", encoding="utf-8") as handle:
        handle.write(f"#!{sys.executable}\nimport sys\nsys.stdout.write(open({payload_path!r}, encoding='utf-8').read())\nsys.exit({status})\n")
    os.chmod(tool_path, 0o755)


def run_gate(manifest, tools, suppressions=None, today="2026-03-01", requirements=""):
    case = tempfile.mkdtemp(dir=WORK)
    project = os.path.join(case, "project")
    bin_dir = os.path.join(case, "bin")
    os.makedirs(project)
    os.makedirs(bin_dir)
    with open(os.path.join(project, manifest), "w", encoding="utf-8") as handle:
        handle.write("{}\n" if manifest == "package.json" else requirements)
    for name, (payload, status) in tools.items():
        fake_tool(bin_dir, name, payload, status)
    argv = [sys.executable, "-I", GATE, "--project", project, "--today", today]
    if suppressions is not None:
        config = os.path.join(case, "suppressions.json")
        with open(config, "w", encoding="utf-8") as handle:
            json.dump({"suppressions": suppressions}, handle)
        argv += ["--config", config]
    env = {"PATH": bin_dir + os.pathsep + os.defpath}
    proc = subprocess.run(argv, capture_output=True, text=True, env=env)
    return proc.returncode, json.loads(proc.stdout)


def npm_report(vulnerabilities):
    return {"auditReportVersion": 2, "vulnerabilities": vulnerabilities, "metadata": {}}


def npm_entry(name, severity, fix, advisory):
    return {
        "name": name,
        "severity": severity,
        "range": "<2.0.0",
        "fixAvailable": fix,
        "via": [{"source": 1, "name": name, "title": "test issue", "url": "https://example.invalid/advisories/" + advisory, "severity": severity}],
    }


def pip_report(dependencies):
    return {"dependencies": dependencies, "fixes": []}


BETA_CRITICAL = pip_report([{"name": "fastcsv", "version": "1.0", "vulns": [{"id": "beta", "fix_versions": ["1.2"], "aliases": [], "description": "x", "severity": "critical"}]}])
BETA_SUPPRESSION = {"advisory": "beta", "justification": "not reachable", "approver": "security lead"}


class GateTests(unittest.TestCase):
    def test_t7_high_python_finding_with_fix_blocks(self):
        report = pip_report([{"name": "tinyparser", "version": "1.0", "vulns": [{"id": "alpha", "fix_versions": ["1.1"], "aliases": [], "description": "x"}]}])
        code, out = run_gate("requirements.txt", {"pip-audit": (report, 1)})
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual([v["package"] for v in out["violations"]], ["tinyparser"])
        self.assertEqual(out["violations"][0]["severity"], "high")

    def test_t8_high_node_finding_without_fix_blocks(self):
        report = npm_report({"leftjoin": npm_entry("leftjoin", "high", False, "GHSA-left")})
        code, out = run_gate("package.json", {"npm": (report, 1)})
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual(len(out["violations"]), 1)
        self.assertIn("leftjoin", out["violations"][0]["message"])
        self.assertIn("no known fix", out["violations"][0]["message"])

    def test_t9_suppression_past_expiry_is_ignored(self):
        suppression = {**BETA_SUPPRESSION, "expires": "2026-01-31"}
        code, out = run_gate("requirements.txt", {"pip-audit": (BETA_CRITICAL, 1)}, [suppression])
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual(out["rejected_suppressions"][0]["status"], "expired")
        self.assertEqual(len(out["violations"]), 1)

    def test_t10_valid_suppression_applies(self):
        suppression = {**BETA_SUPPRESSION, "expires": "2026-12-31"}
        code, out = run_gate("requirements.txt", {"pip-audit": (BETA_CRITICAL, 1)}, [suppression])
        self.assertEqual((code, out["outcome"]), (0, "pass"))
        self.assertEqual([s["package"] for s in out["suppressed"]], ["fastcsv"])
        self.assertEqual(out["violations"], [])

    def test_suppression_without_approver_is_invalid(self):
        suppression = {"advisory": "beta", "justification": "x", "expires": "2026-12-31"}
        code, out = run_gate("requirements.txt", {"pip-audit": (BETA_CRITICAL, 1)}, [suppression])
        self.assertEqual(code, 1)
        self.assertEqual(out["rejected_suppressions"][0]["status"], "invalid")
        self.assertIn("approver", out["rejected_suppressions"][0]["reason"])

    def test_t11_tool_failure_is_incomplete(self):
        code, out = run_gate("package.json", {"npm": ("something went wrong", 3)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("npm", out["incomplete_reasons"][0])

    def test_text_report_with_findings_status_is_incomplete(self):
        code, out = run_gate("package.json", {"npm": ("not json", 1)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))

    def test_t12_skipped_dependency_is_incomplete(self):
        report = pip_report([{"name": "localonly", "skip_reason": "not on the public index"}])
        code, out = run_gate("requirements.txt", {"pip-audit": (report, 0)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("localonly", out["incomplete_reasons"][0])

    def test_t13_moderate_and_info_map_to_medium_and_low(self):
        report = npm_report({
            "midpkg": npm_entry("midpkg", "moderate", False, "GHSA-mid"),
            "infopkg": npm_entry("infopkg", "info", False, "GHSA-info"),
        })
        code, out = run_gate("package.json", {"npm": (report, 1)})
        self.assertEqual((code, out["outcome"]), (0, "pass"))
        self.assertEqual(out["total_findings"], 2)
        self.assertEqual(out["counts"], {"critical": 0, "high": 0, "medium": 1, "low": 1})
        self.assertEqual(out["violations"], [])

    def test_unknown_severity_is_incomplete(self):
        report = npm_report({"oddpkg": npm_entry("oddpkg", "severe", True, "GHSA-odd")})
        code, out = run_gate("package.json", {"npm": (report, 1)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("oddpkg", out["incomplete_reasons"][0])

    def test_unexpected_shape_is_incomplete(self):
        code, out = run_gate("package.json", {"npm": ([], 0)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))

    def test_missing_tool_is_incomplete_and_named(self):
        code, out = run_gate("requirements.txt", {})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("pip-audit", out["incomplete_reasons"][0])

    def test_clean_scan_passes(self):
        code, out = run_gate("package.json", {"npm": (npm_report({}), 0)})
        self.assertEqual((code, out["outcome"], out["total_findings"]), (0, "pass", 0))

    def test_pyproject_without_resolved_requirements_is_incomplete(self):
        code, out = run_gate("pyproject.toml", {"pip-audit": (pip_report([]), 0)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("requirements", out["incomplete_reasons"][0])

    def test_suppression_covers_only_its_own_npm_advisory(self):
        entry = npm_entry("twoissues", "high", True, "GHSA-one")
        entry["via"].append({**entry["via"][0], "source": 2, "url": "https://example.invalid/advisories/GHSA-two"})
        suppression = {"advisory": "GHSA-one", "justification": "x", "approver": "y", "expires": "2026-12-31"}
        code, out = run_gate("package.json", {"npm": (npm_report({"twoissues": entry}), 1)}, [suppression])
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual([v["advisory"] for v in out["violations"]], ["GHSA-two"])
        self.assertEqual([s["advisory"] for s in out["suppressed"]], ["GHSA-one"])

    def test_pip_dependency_without_vulns_field_is_incomplete(self):
        report = pip_report([{"name": "quiet", "version": "1.0"}])
        code, out = run_gate("requirements.txt", {"pip-audit": (report, 0)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("quiet", out["incomplete_reasons"][0])

    def test_npm_entry_without_fix_field_is_incomplete(self):
        entry = npm_entry("nofixfield", "high", True, "GHSA-nf")
        del entry["fixAvailable"]
        code, out = run_gate("package.json", {"npm": (npm_report({"nofixfield": entry}), 1)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))

    def test_suppression_with_non_string_fields_is_invalid(self):
        suppressions = [
            {"advisory": ["beta"], "justification": "x", "approver": "y", "expires": "2026-12-31"},
            {"advisory": "beta", "justification": 1, "approver": "y", "expires": "2026-12-31"},
        ]
        code, out = run_gate("requirements.txt", {"pip-audit": (BETA_CRITICAL, 1)}, suppressions)
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual([r["status"] for r in out["rejected_suppressions"]], ["invalid", "invalid"])

    def test_duplicate_suppressions_are_rejected(self):
        suppression = {**BETA_SUPPRESSION, "expires": "2026-12-31"}
        code, out = run_gate("requirements.txt", {"pip-audit": (BETA_CRITICAL, 1)}, [suppression, suppression])
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual([r["reason"] for r in out["rejected_suppressions"]], ["duplicate advisory", "duplicate advisory"])

    def test_malformed_duplicate_rejects_the_valid_suppression(self):
        suppression = {**BETA_SUPPRESSION, "expires": "2026-12-31"}
        code, out = run_gate("requirements.txt", {"pip-audit": (BETA_CRITICAL, 1)}, [suppression, {**suppression, "approver": 1}])
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual([r["status"] for r in out["rejected_suppressions"]], ["invalid", "invalid"])
        self.assertEqual(out["suppressed"], [])

    def test_unresolved_transitive_link_of_a_mixed_npm_entry_blocks(self):
        entry = npm_entry("mixed", "high", True, "GHSA-low")
        entry["via"][0]["severity"] = "low"
        entry["via"] += ["child", "ghost"]
        report = npm_report({"mixed": entry, "child": npm_entry("child", "low", True, "GHSA-child")})
        code, out = run_gate("package.json", {"npm": (report, 1)})
        self.assertEqual((code, out["outcome"]), (1, "fail"))
        self.assertEqual([v["advisory"] for v in out["violations"]], ["via ghost"])

    def test_requirement_missing_from_the_report_is_incomplete(self):
        code, out = run_gate("requirements.txt", {"pip-audit": (pip_report([]), 0)}, requirements="# pinned\nExample_Pkg[extra]==1.0 ; python_version>'3'\n")
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("example-pkg", out["incomplete_reasons"][0])

    def test_requirement_covered_by_the_report_passes(self):
        report = pip_report([{"name": "example-pkg", "version": "1.0", "vulns": []}])
        code, out = run_gate("requirements.txt", {"pip-audit": (report, 0)}, requirements="example.pkg==1.0\n")
        self.assertEqual((code, out["outcome"]), (0, "pass"))

    def test_alias_that_is_not_text_is_incomplete(self):
        report = pip_report([{"name": "fastcsv", "version": "1.0", "vulns": [{"id": "beta", "fix_versions": [], "aliases": [["GHSA-x"]], "severity": "high"}]}])
        code, out = run_gate("requirements.txt", {"pip-audit": (report, 1)})
        self.assertEqual((code, out["outcome"]), (2, "incomplete"))
        self.assertIn("beta", out["incomplete_reasons"][0])


result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(GateTests))
sys.exit(0 if result.wasSuccessful() else 1)
~~~
