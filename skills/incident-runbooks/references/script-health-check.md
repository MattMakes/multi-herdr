# Script: health check

An example for the user to adapt. It probes each health URL once and reports
which ones answer with a 2xx status. You do not run it against the user's
systems. The user runs it in their own environment.

Behavior:

- Input: one or more URLs as arguments.
- Each probe stops after 5 seconds.
- A 2xx status is healthy. Any other status is a failure and is printed.
- A refused connection, a DNS error or a timeout is a failure with no status,
  printed as `---`.
- Output: 1 line per URL, `OK` or `FAIL`, then the status, then the URL.
- Exit code: 0 when every URL is healthy, 1 when at least 1 failed, 2 when no
  URL was given.

Save the first block as `health_check.py`. The script holds no HTTP client
of its own. The user adds one: a small wrapper calls
`health_check.run(urls, opener)`, where `opener(url, timeout)` comes from the
user's HTTP library and must give up after `timeout` seconds. For a non-2xx
answer the opener returns a response with that `status`, or raises
`health_check.StatusError(code)`. Without an opener,
`python3 health_check.py <URL> [<URL> ...]` exits with a message that says so.

```python
import sys


class StatusError(Exception):
    def __init__(self, code):
        super().__init__(code)
        self.code = code


def no_client(url, timeout):
    raise SystemExit(
        "health_check.py ships no HTTP client: pass run() an opener(url, timeout) from your own stack"
    )


TIMEOUT_SECONDS = 5


def probe(url, opener=no_client, timeout=TIMEOUT_SECONDS):
    try:
        with opener(url, timeout=timeout) as response:
            status = response.status
    except StatusError as error:
        return False, error.code
    except OSError:
        return False, None
    return 200 <= status < 300, status


def format_line(url, healthy, status):
    marker = "OK  " if healthy else "FAIL"
    shown = "---" if status is None else str(status)
    return f"{marker} {shown} {url}"


def run(urls, opener=no_client):
    lines = []
    failed = 0
    for url in urls:
        healthy, status = probe(url, opener)
        if not healthy:
            failed += 1
        lines.append(format_line(url, healthy, status))
    return lines, 1 if failed else 0


def main(argv):
    if not argv:
        print("usage: health_check.py URL [URL ...]", file=sys.stderr)
        return 2
    lines, code = run(argv)
    for line in lines:
        print(line)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

Test. It needs no network: it gives `run` a fake opener. Run it from the
folder that holds this skill folder:
`python3 -I -c "import os,re,subprocess,sys;b=re.findall(r'~~~python\n(.*?)~~~'.replace('~','\x60'),open(sys.argv[1]).read(),re.S);p=os.path.join(os.environ['TMPDIR'],'test_health_check.py');open(p,'w').write(b[1]);sys.exit(subprocess.call([sys.executable,'-I',p,sys.argv[1]]))" incident-runbooks/references/script-health-check.md`

```python
import os
import re
import subprocess
import sys
import tempfile

source_md = open(sys.argv[1]).read()
blocks = re.findall("\x60\x60\x60python\n(.*?)\x60\x60\x60", source_md, re.S)
work = tempfile.mkdtemp(dir=os.environ.get("TMPDIR"))
script = os.path.join(work, "health_check.py")
with open(script, "w") as handle:
    handle.write(blocks[0])
sys.path.insert(0, work)
import health_check


class FakeResponse:
    def __init__(self, status):
        self.status = status

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


seen_timeouts = []


def fake_opener(url, timeout):
    seen_timeouts.append(timeout)
    if url.endswith("/down"):
        raise ConnectionRefusedError("connection refused")
    if url.endswith("/slow"):
        raise TimeoutError("timed out")
    if url.endswith("/broken"):
        raise health_check.StatusError(503)
    return FakeResponse(200)


lines, code = health_check.run(
    ["http://a.test/ok", "http://b.test/ok", "http://c.test/down"], fake_opener
)
assert code == 1, code
assert lines[0] == "OK   200 http://a.test/ok", lines
assert lines[1] == "OK   200 http://b.test/ok", lines
assert lines[2] == "FAIL --- http://c.test/down", lines
assert seen_timeouts == [5, 5, 5], seen_timeouts

lines, code = health_check.run(["http://d.test/broken", "http://e.test/slow"], fake_opener)
assert code == 1
assert lines == ["FAIL 503 http://d.test/broken", "FAIL --- http://e.test/slow"], lines

lines, code = health_check.run(["http://f.test/ok"], fake_opener)
assert (lines, code) == (["OK   200 http://f.test/ok"], 0)

result = subprocess.run([sys.executable, "-I", script], capture_output=True, text=True)
assert result.returncode == 2, result.returncode
assert "usage" in result.stderr

print("health-check: all tests passed")
```
