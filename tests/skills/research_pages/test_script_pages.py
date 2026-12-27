from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

SKILLS = Path(__file__).resolve().parents[3] / "skills"
SKILLS_WITH_SCRIPT_PAGES = (
    "document-preview",
    "document-reading",
    "experiment-reproduction",
    "isolated-experiment-runs",
    "long-text-digest",
    "metric-search-loop",
    "model-hub-lookup",
    "paper-reading",
    "scholarly-search",
    "session-lookup",
    "web-evidence-search",
)
TESTS_THAT_READ_THEIR_PAGE = {"hub_lookup", "find_sessions"}
PARALLEL_SUITES = 4
SUITE_SECONDS = 300


class ScriptPagesTest(unittest.TestCase):
    def test_the_suite_of_every_script_page_passes(self):
        with tempfile.TemporaryDirectory() as root:
            suites = [
                suite
                for skill in SKILLS_WITH_SCRIPT_PAGES
                for suite in unpack_skill(skill, Path(root, skill))
            ]
            with ThreadPoolExecutor(PARALLEL_SUITES) as pool:
                results = list(pool.map(run_suite, suites))
        for (suite, _), result in zip(suites, results):
            with self.subTest(suite=suite.name):
                output = result.stdout + result.stderr
                self.assertEqual(result.returncode, 0, output)
                self.assertRegex(output, r"(?m)^(Ran [1-9]\d* tests?|ok: )")


def unpack_skill(skill, folder):
    folder.mkdir()
    pages = sorted((SKILLS / skill / "references").glob("script-*.md"))
    if not pages:
        raise AssertionError(f"{skill} has no script page")
    return [unpack_page(page, folder) for page in pages]


def unpack_page(page, folder):
    text = page.read_text(encoding="utf-8")
    name = page.stem.removeprefix("script-").replace("-", "_")
    language = "python" if "\n```python\n" in text else "sh"
    blocks = re.findall(rf"^```{language}\n(.*?)^```$", text, re.MULTILINE | re.DOTALL)
    if len(blocks) != 2:
        raise AssertionError(f"{page} has {len(blocks)} {language} blocks, not a script and its test")
    suffix = ".py" if language == "python" else ".sh"
    script, suite = folder / f"{name}{suffix}", folder / f"test_{name}{suffix}"
    script.write_text(blocks[0], encoding="utf-8")
    suite.write_text(blocks[1], encoding="utf-8")
    if language == "sh":
        return suite, ["sh", str(suite), str(script)]
    page_argument = [str(page)] if name in TESTS_THAT_READ_THEIR_PAGE else []
    return suite, [sys.executable, "-B", str(suite), *page_argument]


def run_suite(suite_and_command):
    suite, command = suite_and_command
    return subprocess.run(
        command,
        cwd=suite.parent,
        capture_output=True,
        text=True,
        timeout=SUITE_SECONDS,
    )


if __name__ == "__main__":
    unittest.main()
