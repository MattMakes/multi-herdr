import importlib
import json
import sys
from pathlib import Path

ACCESS = {"open", "os.listdir", "os.scandir", "subprocess.Popen"}
CODE = (".py", ".pyc")
state = {"calculates": False}


def refuse_files(event, arguments):
    is_code = event == "open" and str(arguments[0]).endswith(CODE)
    is_refused = state["calculates"] and event in ACCESS and not is_code
    if is_refused:
        raise PermissionError(f"the calculation uses {event} {arguments[0]}")


def differs(texts, case):
    text = getattr(texts, case["command"])(case["document"])
    return f"{text}\n" != case["output"]


def main(project, recorded):
    sys.path.insert(0, project)
    cases = json.loads(Path(recorded).read_text(encoding="utf-8"))
    texts = importlib.import_module("ledger.texts")
    sys.addaudithook(refuse_files)
    state["calculates"] = True
    wrong = [case["name"] for case in cases if differs(texts, case)]
    state["calculates"] = False
    sys.exit(f"{len(wrong)} of {len(cases)} texts differ, the first is {wrong[0]}" if wrong else 0)


if __name__ == "__main__":
    main(*sys.argv[1:])
