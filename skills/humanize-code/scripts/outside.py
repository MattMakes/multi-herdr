import re

from history import Git
from workspace import adapter_for, functions_in_text


class OutsideFiles:
    def __init__(self, root, scope_paths):
        listed = Git(root).run(["ls-files", "-co", "--exclude-standard", "--deduplicate"]).splitlines()
        files = [path for path in sorted(listed) if adapter_for(path) and path not in scope_paths and (root / path).is_file()]
        self.texts = {path: (root / path).read_text(errors="replace") for path in files}

    def naming(self, names):
        pattern = re.compile(rf"\b(?:{'|'.join(map(re.escape, sorted(names)))})\b") if names else None
        return {path: text for path, text in self.texts.items() if pattern and pattern.search(text)}

    def functions_naming(self, names):
        return [record for path, text in self.naming(names).items() for record in functions_in_text(text, path)]
