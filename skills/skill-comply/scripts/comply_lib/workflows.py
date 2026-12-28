import os
import re
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from comply_lib.target import content_digest, files_that_call
from comply_lib.text import catching, explaining, require

WORKFLOW_CALL = re.compile(rb"\bhorch workflow\b")
TOO_OLD = "{}: this horch does not have `horch workflow show --dir`, which the target needs. Build horch from the checkout of the target, and name it with --horch <path>. No subject started"


@dataclass(frozen=True)
class Workflows:
    program: Path
    folder: Path | None
    version: str

    def install(self, folder):
        folder.mkdir()
        link_or_copy(self.program, folder / "horch")
        if self.folder:
            shutil.copytree(self.folder, folder / "workflows")

    @property
    def text(self):
        return f"{self.version}, {content_digest(self.folder) if self.folder else 'its bundled files'}"


def find_workflows(target, given):
    if not files_that_call(target, WORKFLOW_CALL):
        return None
    program = Path(given or shutil.which("horch") or "horch").resolve()
    shown = answer(program, "workflow", "show", "--help")
    require(shown.returncode == 0 and "--dir" in shown.stdout, TOO_OLD.format(program))
    return Workflows(program, checkout_files(target), answer(program, "--version").stdout.strip())


def checkout_files(target):
    folder = target.path.parent.parent / "workflows"
    return folder if target.kind == "skill" and folder.is_dir() else None


def answer(program, *arguments):
    explained = explaining((OSError, subprocess.TimeoutExpired), program)(run_alone)
    empty_home = tempfile.TemporaryDirectory(prefix="skill-comply-horch-")
    with empty_home as home:
        return explained([str(program), *arguments], home)


def run_alone(command, home):
    env = {"HOME": home, "HORCH_LEDGER_DB": f"{home}/ledger.sqlite3", "PATH": os.environ.get("PATH", os.defpath)}
    return subprocess.run(command, cwd=home, env=env, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", errors="replace", timeout=60)


def link_or_copy(source, goal):
    linking = catching(OSError)
    linking(os.link)(source, goal)
    if linking.error:
        shutil.copy(source, goal)
