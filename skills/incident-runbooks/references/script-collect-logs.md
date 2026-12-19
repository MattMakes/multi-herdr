# Script: incident log collection

An example for the user to adapt. It gathers 30 minutes of evidence for 1
incident into 1 private archive. You do not run it against the user's
systems. The user runs it in their own environment, with their own access.

Behavior:

- Input: the incident id as the only argument. The id may hold only letters,
  digits, `-` and `_`. Any other id stops the script with exit code 2 before
  it writes anything. This blocks ids such as `../x` or `a/b`.
- Targets: the user sets each approved target of this incident explicitly:
  `KUBE_CONTEXT`, `KUBE_NAMESPACE`, `APP_SELECTOR`, `PGHOST`,
  `PGDATABASE`, `PLATFORM_HOST` and `PLATFORM_UNIT`. A missing one stops the script with exit code 2 before it
  writes anything. The script never falls back to a default cluster context
  or database.
- It makes a new temporary folder that only the current user can read.
- It collects, each into its own file:
  - application logs of the last 30 minutes (`kubectl logs` in the named
    context and namespace, filtered by `APP_SELECTOR`)
  - platform logs of the last 30 minutes (`journalctl`), only for the unit
    `PLATFORM_UNIT` and only when the script runs on `PLATFORM_HOST`;
    on any other host it skips them and records why in `notes.txt`
  - a resource snapshot (`kubectl get` and `kubectl top`, same context and
    namespace)
  - the busy database connections (`psql` on `PGHOST` and `PGDATABASE`)
- The database summary selects only process id, state, wait type, wait event,
  start time and duration. The SQL statement column is left out on purpose:
  statements may carry secrets or personal data.
- A missing tool or a failed collector adds a line to `notes.txt` and the
  script goes on.
- At the end it compresses the folder to 1 `.tar.gz` file and deletes the folder.
  It prints the path of that file and warns that its content is restricted.
- It then prints the status and exits with it: `status: complete` (exit 0)
  when every collector succeeded, `status: partial` (exit 3) when some
  failed, `status: failed` (exit 1) when none succeeded.

Adapt the collectors to the user's platform. Keep the id check, the
explicit targets, the private folder, the 30 minute window, the column list
and the status.

Save the first block as `collect_logs.sh` and run
`KUBE_CONTEXT=<CONTEXT> KUBE_NAMESPACE=<NAMESPACE> APP_SELECTOR=<LABEL_SELECTOR> PGHOST=<DB_HOST> PGDATABASE=<DB_NAME> PLATFORM_HOST=<HOST> PLATFORM_UNIT=<UNIT> sh collect_logs.sh <INCIDENT_ID>`.

```sh
#!/bin/sh
set -u

incident_id="${1:-}"
case "$incident_id" in
  "" | *[!A-Za-z0-9_-]*)
    echo "error: the incident id may hold only letters, digits, - and _" >&2
    exit 2
    ;;
esac

for name in KUBE_CONTEXT KUBE_NAMESPACE APP_SELECTOR PGHOST PGDATABASE PLATFORM_HOST PLATFORM_UNIT; do
  eval "value=\${$name:-}"
  if [ -z "$value" ]; then
    echo "error: set $name to the approved target of this incident" >&2
    exit 2
  fi
done

umask 077
if ! work=$(mktemp -d "${TMPDIR:-/tmp}/ir-${incident_id}-XXXXXXXX"); then exit 1; fi
window="30 min ago"
activity_sql="SELECT a.pid AS process_id, a.state AS session_state, a.wait_event_type AS wait_kind, a.wait_event, a.query_start AS began_at, now() - a.query_start AS running_for FROM pg_stat_activity a WHERE a.state IS NULL OR a.state <> 'idle' ORDER BY 6 DESC NULLS LAST"
succeeded=0
failed=0

collect() {
  out="$work/$1"
  shift
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "not available: $1" >> "$work/notes.txt"
    failed=$((failed + 1))
    return
  fi
  if "$@" >> "$out" 2>&1; then
    succeeded=$((succeeded + 1))
  else
    echo "collector failed: $*" >> "$work/notes.txt"
    failed=$((failed + 1))
  fi
}

collect app-logs.txt kubectl --context "$KUBE_CONTEXT" --namespace "$KUBE_NAMESPACE" logs --selector "$APP_SELECTOR" --since=30m --all-containers=true --prefix=true
this_host=$(hostname 2>/dev/null || true)
if [ "$this_host" = "$PLATFORM_HOST" ]; then
  collect platform-logs.txt journalctl --unit "$PLATFORM_UNIT" --since "$window" --no-pager
else
  echo "platform logs skipped: this host is $this_host, not the approved host $PLATFORM_HOST" >> "$work/notes.txt"
  failed=$((failed + 1))
fi
collect resources.txt kubectl --context "$KUBE_CONTEXT" --namespace "$KUBE_NAMESPACE" get pods,nodes -o wide
collect resources.txt kubectl --context "$KUBE_CONTEXT" --namespace "$KUBE_NAMESPACE" top pods
collect db-sessions.txt psql -X -A -h "$PGHOST" -d "$PGDATABASE" -c "$activity_sql"

archive="$work.tar.gz"
COPYFILE_DISABLE=1 tar -C "$(dirname "$work")" -czf "$archive" "$(basename "$work")" || exit 1
rm -r "$work"

echo "archive: $archive"
echo "WARNING: this archive is restricted incident data. Do not publish or share it outside the response team."
if [ "$succeeded" -eq 0 ]; then
  echo "status: failed: no collector succeeded, see notes.txt"
  exit 1
fi
if [ "$failed" -gt 0 ]; then
  echo "status: partial: $failed collector(s) failed, see notes.txt"
  exit 3
fi
echo "status: complete"
```

Test. It uses stub commands, so it needs no cluster, no journal and no
database. Run it from the folder that holds this skill folder:
`python3 -I -c "import os,re,shutil,subprocess,sys,tempfile;b=re.findall(r'~~~python\n(.*?)~~~'.replace('~','\x60'),open(sys.argv[1]).read(),re.S);d=tempfile.mkdtemp();p=os.path.join(d,'test.py');open(p,'w').write(b[0]);r=subprocess.call([sys.executable,'-I',p,sys.argv[1]]);shutil.rmtree(d);sys.exit(r)" incident-runbooks/references/script-collect-logs.md`

```python
import atexit
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile

source_md = open(sys.argv[1]).read()
script_text = re.findall("\x60\x60\x60sh\n(.*?)\x60\x60\x60", source_md, re.S)[0]
base = tempfile.mkdtemp()
atexit.register(shutil.rmtree, base, True)
script = os.path.join(base, "collect_logs.sh")
with open(script, "w") as handle:
    handle.write(script_text)

stubs = os.path.join(base, "stubs")
os.mkdir(stubs)
for name in ("kubectl", "journalctl", "psql"):
    path = os.path.join(stubs, name)
    with open(path, "w") as handle:
        handle.write(
            '#!/bin/sh\ncase " ${STUB_FAIL:-} " in *" ' + name + ' "*) exit 1;; esac\necho "' + name + ' $*"\n'
        )
    os.chmod(path, 0o755)
with open(os.path.join(stubs, "hostname"), "w") as handle:
    handle.write("#!/bin/sh\necho app-host-1\n")
os.chmod(os.path.join(stubs, "hostname"), 0o755)

scratch = os.path.join(base, "scratch")
os.mkdir(scratch)
targets = {
    "KUBE_CONTEXT": "prod-east",
    "KUBE_NAMESPACE": "shop",
    "APP_SELECTOR": "app=checkout",
    "PGHOST": "db.internal.test",
    "PGDATABASE": "orders",
    "PLATFORM_HOST": "app-host-1",
    "PLATFORM_UNIT": "checkout.service",
}
env = dict(os.environ, PATH=stubs + os.pathsep + os.environ["PATH"], TMPDIR=scratch, **targets)


def run(incident, **extra):
    return subprocess.run(["sh", script, incident], capture_output=True, text=True, env=dict(env, **extra))


def archive_of(result):
    match = re.search(r"^archive: (.+)$", result.stdout, re.M)
    assert match, result.stdout
    return match.group(1)


for bad in ["../../etc", "a/b", "inc 1", "x;y", ""]:
    result = run(bad)
    assert result.returncode == 2, (bad, result.returncode)
    assert os.listdir(scratch) == [], (bad, os.listdir(scratch))

for key in targets:
    without = dict(env)
    del without[key]
    result = subprocess.run(["sh", script, "INC-1"], capture_output=True, text=True, env=without)
    assert result.returncode == 2, (key, result.returncode)
    assert key in result.stderr, (key, result.stderr)
    assert os.listdir(scratch) == [], (key, os.listdir(scratch))

result = run("INC-2026_11")
assert result.returncode == 0, result.stderr
assert "status: complete" in result.stdout, result.stdout
archive = archive_of(result)
assert "restricted" in result.stdout
assert os.path.isfile(archive)
assert stat.S_IMODE(os.stat(archive).st_mode) & 0o077 == 0
assert [entry for entry in os.listdir(scratch) if not entry.endswith(".tar.gz")] == []

with tarfile.open(archive) as packed:
    files = {os.path.basename(m.name): m for m in packed.getmembers() if m.isfile()}
    assert set(files) == {"app-logs.txt", "platform-logs.txt", "resources.txt", "db-sessions.txt"}, set(files)
    read = lambda name: packed.extractfile(files[name]).read().decode()
    app_logs = read("app-logs.txt")
    assert "--since=30m" in app_logs
    assert "--context prod-east" in app_logs and "--namespace shop" in app_logs, app_logs
    assert "--selector app=checkout" in app_logs, app_logs
    assert "--context prod-east" in read("resources.txt")
    platform_logs = read("platform-logs.txt")
    assert "30 min ago" in platform_logs
    assert "--unit checkout.service" in platform_logs, platform_logs
    sessions = read("db-sessions.txt")
    assert "pg_stat_activity" in sessions and "wait_event" in sessions
    assert "-h db.internal.test" in sessions and "-d orders" in sessions, sessions
    assert re.search(r"\bquery\b", sessions) is None, sessions

result = run("INC-2", STUB_FAIL="psql")
assert result.returncode == 3, (result.returncode, result.stdout)
assert "status: partial" in result.stdout, result.stdout
with tarfile.open(archive_of(result)) as packed:
    notes = [m for m in packed.getmembers() if os.path.basename(m.name) == "notes.txt"]
    assert "collector failed: psql" in packed.extractfile(notes[0]).read().decode()

result = run("INC-4", PLATFORM_HOST="other-host")
assert result.returncode == 3, (result.returncode, result.stdout)
with tarfile.open(archive_of(result)) as packed:
    names = {os.path.basename(m.name): m for m in packed.getmembers() if m.isfile()}
    assert "platform-logs.txt" not in names, set(names)
    assert "not the approved host other-host" in packed.extractfile(names["notes.txt"]).read().decode()

result = run("INC-3", STUB_FAIL="kubectl journalctl psql")
assert result.returncode == 1, (result.returncode, result.stdout)
assert "status: failed" in result.stdout, result.stdout

print("collect-logs: all tests passed")
```
