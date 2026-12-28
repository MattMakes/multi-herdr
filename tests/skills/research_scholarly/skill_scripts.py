import atexit
import importlib
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SKILL = Path(__file__).resolve().parents[3] / "skills" / "scholarly-search"


def unpack_with_the_command_of_the_skill(folder):
    text = (SKILL / "SKILL.md").read_text(encoding="utf-8")
    command = re.search(r"^```sh\n(for .*?)^```$", text, re.MULTILINE | re.DOTALL)[1]
    command = command.replace("SKILL_DIR", str(SKILL)).replace("WORK_DIR", str(folder))
    subprocess.run(["sh", "-c", command], check=True)


WORK_DIR = Path(tempfile.mkdtemp(prefix="scholarly-search-"))
atexit.register(shutil.rmtree, WORK_DIR, ignore_errors=True)
unpack_with_the_command_of_the_skill(WORK_DIR)
sys.path.insert(0, str(WORK_DIR))

lit_common = importlib.import_module("lit_common")
lit_arxiv = importlib.import_module("lit_arxiv")
lit_catalogs = importlib.import_module("lit_catalogs")
lit_europepmc = importlib.import_module("lit_europepmc")
lit_openalex = importlib.import_module("lit_openalex")
lit_preprints = importlib.import_module("lit_preprints")
lit_pubmed = importlib.import_module("lit_pubmed")
lit_search = importlib.import_module("lit_search")
