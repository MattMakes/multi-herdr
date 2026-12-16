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
- The window is compared in exact seconds. The shown days are rounded down
  only after that comparison.
- `OK` when the certificate is still valid after the window ends.
- `WARN` plus the remaining days when the end date falls within the window.
- `FAIL` when the end date has passed, or when no verified certificate for
  the host comes back: the host refuses, the reader times out, verification
  fails, or the certificate does not name the host.
- Exit code: 0 when every host is `OK`, 1 when at least 1 host warned or
  failed, 2 on bad arguments.

Save the first block as `cert_expiry.py`. The script holds no TLS client of
its own. The user adds one: a small wrapper calls
`cert_expiry.run(hosts, window_days, time.time(), reader)`, where
`reader(target, timeout)` comes from the user's TLS stack. The reader must
verify the chain and the host name, for example with
`ssl.create_default_context()`, and return the peer certificate as the dict
that `getpeercert()` gives. That dict is empty for an unverified
connection, and an empty dict fails. The script also checks that the
certificate's DNS names cover the host. Without a reader,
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


def fetch_peer_cert(target, timeout=TIMEOUT_SECONDS):
    raise SystemExit(
        "cert_expiry.py ships no TLS client: pass run() a reader(target, timeout) that returns the verified peer certificate"
    )


def names_host(cert, host):
    for kind, name in cert.get("subjectAltName", ()):
        if kind != "DNS":
            continue
        if name == host:
            return True
        if name.startswith("*.") and "." in host and host.split(".", 1)[1] == name[2:]:
            return True
    return False


def check(target, window_days, now, read_peer_cert=fetch_peer_cert):
    host, _ = split_host(target)
    try:
        cert = read_peer_cert(target, TIMEOUT_SECONDS)
        if not names_host(cert, host):
            raise ValueError("certificate does not name the host")
        expires = ssl.cert_time_to_seconds(cert["notAfter"])
    except (OSError, ValueError, KeyError) as error:
        return "FAIL", f"FAIL {target}: cannot read certificate ({error.__class__.__name__})"
    seconds_left = expires - now
    if seconds_left <= 0:
        return "FAIL", f"FAIL {target}: expired"
    days_left = int(seconds_left // SECONDS_PER_DAY)
    if seconds_left <= window_days * SECONDS_PER_DAY:
        return "WARN", f"WARN {target}: expires in {days_left} days"
    return "OK", f"OK   {target}: {days_left} days left"


def run(targets, window_days, now, fetch=fetch_peer_cert):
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

Test. It needs no network: it gives `run` a fake reader of peer certificates. Run
it from the folder that holds this skill folder:
`python3 -I -c "import os,re,shutil,subprocess,sys,tempfile;b=re.findall(r'~~~python\n(.*?)~~~'.replace('~','\x60'),open(sys.argv[1]).read(),re.S);d=tempfile.mkdtemp();p=os.path.join(d,'test.py');open(p,'w').write(b[1]);r=subprocess.call([sys.executable,'-I',p,sys.argv[1]]);shutil.rmtree(d);sys.exit(r)" incident-runbooks/references/script-cert-expiry.md`

```python
import atexit
import os
import re
import shutil
import ssl
import subprocess
import sys
import tempfile

source_md = open(sys.argv[1]).read()
blocks = re.findall("\x60\x60\x60python\n(.*?)\x60\x60\x60", source_md, re.S)
work = tempfile.mkdtemp()
atexit.register(shutil.rmtree, work, True)
script = os.path.join(work, "cert_expiry.py")
with open(script, "w") as handle:
    handle.write(blocks[0])
sys.path.insert(0, work)
import cert_expiry

now = ssl.cert_time_to_seconds("Jan  1 00:00:00 2027 GMT")


def cert(not_after, *names):
    return {"notAfter": not_after, "subjectAltName": tuple(("DNS", name) for name in names)}


certs = {
    "far.test": cert("Jun  1 00:00:00 2027 GMT", "far.test"),
    "soon.test": cert("Jan 11 00:00:00 2027 GMT", "soon.test"),
    "late.test": cert("Dec 31 00:00:00 2026 GMT", "late.test"),
    "edge.test": cert("Jan 31 12:00:00 2027 GMT", "edge.test"),
    "wild.test:8443": cert("Jun  1 00:00:00 2027 GMT", "*.test"),
    "a.wild.test": cert("Jun  1 00:00:00 2027 GMT", "*.wild.test"),
    "wrong.test": cert("Jun  1 00:00:00 2027 GMT", "other.test"),
    "unverified.test": {},
}


seen_timeouts = []


def fake_fetch(target, timeout):
    seen_timeouts.append(timeout)
    if target not in certs:
        raise ConnectionRefusedError("refused")
    return certs[target]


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

lines, code = cert_expiry.run(["late.test"], 30, now, fake_fetch)
assert code == 1
assert lines[0].startswith("FAIL late.test: expired"), lines

lines, code = cert_expiry.run(["edge.test"], 30, now, fake_fetch)
assert (lines, code) == (["OK   edge.test: 30 days left"], 0)

lines, code = cert_expiry.run(["a.wild.test", "wild.test:8443"], 30, now, fake_fetch)
assert code == 0, lines

for target in ("wrong.test", "unverified.test"):
    lines, code = cert_expiry.run([target], 30, now, fake_fetch)
    assert code == 1, (target, lines)
    assert lines[0].startswith(f"FAIL {target}: cannot read certificate"), lines

assert cert_expiry.split_host("a.test") == ("a.test", 443)
assert cert_expiry.split_host("a.test:8443") == ("a.test", 8443)

for bad in ([], ["--days"], ["--days", "x", "a.test"], ["--days", "30"]):
    result = subprocess.run([sys.executable, "-I", script, *bad], capture_output=True, text=True)
    assert result.returncode == 2, (bad, result.returncode)

print("cert-expiry: all tests passed")
```
