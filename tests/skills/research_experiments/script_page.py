import atexit
from pathlib import Path
import re
import tempfile

SKILLS = Path(__file__).resolve().parents[3] / "skills"
UNPACKED = tempfile.TemporaryDirectory()
atexit.register(UNPACKED.cleanup)


def unpack_script(skill, name, language="python"):
    page = SKILLS / skill / "references" / f"script-{name}.md"
    text = page.read_text(encoding="utf-8")
    blocks = re.findall(rf"^```{language}\n(.*?)^```$", text, re.MULTILINE | re.DOTALL)
    if len(blocks) != 1:
        raise AssertionError(f"{page} has {len(blocks)} {language} blocks, not 1")
    suffix = ".py" if language == "python" else ".sh"
    script = Path(UNPACKED.name, name.replace("-", "_") + suffix)
    script.write_text(blocks[0], encoding="utf-8")
    return str(script)
