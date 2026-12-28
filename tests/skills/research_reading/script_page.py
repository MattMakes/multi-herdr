from pathlib import Path
import re
import types

SKILLS = Path(__file__).resolve().parents[3] / "skills"


def script_source(skill, page):
    text = (SKILLS / skill / "references" / f"script-{page}.md").read_text(encoding="utf-8")
    blocks = re.findall(r"^```python\n(.*?)^```$", text, re.MULTILINE | re.DOTALL)
    if len(blocks) != 1:
        raise AssertionError(f"{skill}: script-{page}.md has {len(blocks)} Python blocks, not 1")
    return blocks[0]


def load_script(skill, page):
    name = page.replace("-", "_")
    module = types.ModuleType(name)
    exec(compile(script_source(skill, page), f"{name}.py", "exec"), module.__dict__)
    return module
