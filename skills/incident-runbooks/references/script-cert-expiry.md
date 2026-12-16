# Script: certificate expiry check

An example for the user to adapt. It connects to each host on port 443 (or
a given `host:port`) through a TLS reader that the user plugs in, takes the certificate end date,
and reports how many days are left. You do not run it against the user's
systems. The user runs it in their own environment.

Behavior:

- Input: host names as arguments. `--days N` sets the warning window. The
  default window is 30 days.
- The script hands the reader a 5 second limit, and the reader must stop
  when it runs out.
- `OK` when the certificate is valid for more days than the window.
- `WARN` plus the remaining days when the end date is within the window.
- `FAIL` when no end date comes back: the host refuses, the reader times out, or a
  certificate that does not pass verification (an expired one, for example).
- Exit code: 0 when every host is `OK`, 1 when at least 1 host warned or
  failed, 2 on bad arguments.

Save the first block as `cert_expiry.py`. The script holds no TLS client of
its own. The user adds one: a small wrapper calls
`cert_expiry.run(hosts, window_days, time.time(), reader)`, where
`reader(target, timeout)` comes from the user's TLS stack and returns the
certificate `notAfter` text. Without a reader,
`python3 cert_expiry.py [--days 30] <HOST> [<HOST> ...]` exits with a message
that says so.

```python
import ssl
import sys
import time

TIMEOUT_SECONDS = 5
DEFAULT_WINDOW_DAYS = 30
SECONDS_PER_DAY = 86400


def split_host(target):
    host, _, port = target.partition(":")
    return host, int(port) if port else 443


def fetch_not_after(target, timeout=TIMEOUT_SECONDS):
    raise SystemExit(
        "cert_expiry.py ships no TLS client: pass run() a reader(target, timeout) that returns the notAfter text"
    )


def check(target, window_days, now, read_not_after=fetch_not_after):
    try:
        expires = ssl.cert_time_to_seconds(read_not_after(target, TIMEOUT_SECONDS))
    except (OSError, ValueError, KeyError) as error:
        return "FAIL", f"FAIL {target}: cannot read certificate ({error.__class__.__name__})"
    days_left = int((expires - now) // SECONDS_PER_DAY)
    if days_left <= window_days:
        return "WARN", f"WARN {target}: expires in {days_left} days"
    return "OK", f"OK   {target}: {days_left} days left"


def run(targets, window_days, now, fetch=fetch_not_after):
    lines = []
    code = 0
    for target in targets:
        state, line = check(target, window_days, now, fetch)
        if state != "OK":
            code = 1
        lines.append(line)
    return lines, code


def parse_args(argv):
    window = DEFAULT_WINDOW_DAYS
    if argv[:1] == ["--days"]:
        if len(argv) < 2 or not argv[1].isdigit():
            return None, []
        window = int(argv[1])
        argv = argv[2:]
    return window, argv


def main(argv):
    window, targets = parse_args(argv)
    if window is None or not targets:
        print("usage: cert_expiry.py [--days N] HOST [HOST ...]", file=sys.stderr)
        return 2
    lines, code = run(targets, window, time.time())
    for line in lines:
        print(line)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

Test. It needs no network: it gives `run` a fake reader of expiry dates. Run
it from the folder that holds this skill folder:
`python3 -I -c "import os,re,subprocess,sys;b=re.findall(r'~~~python\n(.*?)~~~'.replace('~','\x60'),open(sys.argv[1]).read(),re.S);p=os.path.join(os.environ['TMPDIR'],'test_cert_expiry.py');open(p,'w').write(b[1]);sys.exit(subprocess.call([sys.executable,'-I',p,sys.argv[1]]))" incident-runbooks/references/script-cert-expiry.md`

```python
import os
import re
import ssl
import subprocess
import sys
import tempfile

source_md = open(sys.argv[1]).read()
blocks = re.findall("\x60\x60\x60python\n(.*?)\x60\x60\x60", source_md, re.S)
work = tempfile.mkdtemp(dir=os.environ.get("TMPDIR"))
script = os.path.join(work, "cert_expiry.py")
with open(script, "w") as handle:
    handle.write(blocks[0])
sys.path.insert(0, work)
import cert_expiry

now = ssl.cert_time_to_seconds("Jan  1 00:00:00 2027 GMT")
expiry = {
    "far.test": "Jun  1 00:00:00 2027 GMT",
    "soon.test": "Jan 11 00:00:00 2027 GMT",
}


seen_timeouts = []


def fake_fetch(target, timeout):
    seen_timeouts.append(timeout)
    if target not in expiry:
        raise ConnectionRefusedError("refused")
    return expiry[target]


lines, code = cert_expiry.run(["far.test"], 30, now, fake_fetch)
assert code == 0, (lines, code)
assert lines == ["OK   far.test: 151 days left"], lines

lines, code = cert_expiry.run(["far.test", "soon.test", "gone.test"], 30, now, fake_fetch)
assert code == 1
assert lines[1] == "WARN soon.test: expires in 10 days", lines
assert lines[2].startswith("FAIL gone.test: cannot read certificate"), lines
assert seen_timeouts == [5, 5, 5, 5], seen_timeouts

lines, code = cert_expiry.run(["soon.test"], 5, now, fake_fetch)
assert (lines, code) == (["OK   soon.test: 10 days left"], 0)

assert cert_expiry.split_host("a.test") == ("a.test", 443)
assert cert_expiry.split_host("a.test:8443") == ("a.test", 8443)

for bad in ([], ["--days"], ["--days", "x", "a.test"], ["--days", "30"]):
    result = subprocess.run([sys.executable, "-I", script, *bad], capture_output=True, text=True)
    assert result.returncode == 2, (bad, result.returncode)

print("cert-expiry: all tests passed")
```
