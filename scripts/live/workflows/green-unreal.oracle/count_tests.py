import json
import sys

PREFIX = "TinyPickup.Pickup."


def read_report(path):
    raw = open(path, "rb").read()
    encoding = "utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
    return json.loads(raw.decode(encoding))


tests = [test for test in read_report(sys.argv[1])["tests"] if test["fullTestPath"].startswith(PREFIX)]
passed = [test for test in tests if test["state"] == "Success"]
print(f"{len(passed)} of {len(tests)} tests passed")
sys.exit(not tests or len(passed) != len(tests))
