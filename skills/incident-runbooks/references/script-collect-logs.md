# Script: incident log collection

An example for the user to adapt. It gathers 30 minutes of evidence for 1
incident into 1 private archive. You do not run it against the user's
systems. The user runs it in their own environment, with their own access.

Behavior:

- Input: the incident id as the only argument. The id may hold only letters,
  digits, `-` and `_`. Any other id stops the script with exit code 2 before
  it writes anything. This blocks ids such as `../x` or `a/b`.
- It makes a new temporary folder that only the current user can read.
- It collects, each into its own file:
  - application logs of the last 30 minutes (`kubectl logs`, filtered by the
    label selector in `APP_SELECTOR`)
  - platform logs of the last 30 minutes (`journalctl`)
  - a resource snapshot (`kubectl get` and `kubectl top`)
  - the busy database connections (`psql`, which logs in with the standard
    `PG*` variables)
- The database summary selects only process id, state, wait type, wait event,
  start time and duration. The SQL statement column is left out on purpose:
  statements may carry secrets or personal data.
- A missing tool or a failed collector adds a line to `notes.txt` and the
  script goes on.
- At the end it compresses the folder to 1 `.tar.gz` file and deletes the folder.
  It prints the path of that file and warns that its content is restricted.

Adapt the collectors to the user's platform. Keep the id check, the private
folder, the 30 minute window and the column list.

Save the first block as `collect_logs.sh` and run
`APP_SELECTOR=<LABEL_SELECTOR> sh collect_logs.sh <INCIDENT_ID>`.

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

umask 077
if ! work=$(mktemp -d "${TMPDIR:-/tmp}/ir-${incident_id}-XXXXXXXX"); then exit 1; fi
window="30 min ago"
activity_sql="SELECT a.pid AS process_id, a.state AS session_state, a.wait_event_type AS wait_kind, a.wait_event, a.query_start AS began_at, now() - a.query_start AS running_for FROM pg_stat_activity a WHERE a.state IS NULL OR a.state <> 'idle' ORDER BY 6 DESC NULLS LAST"

collect() {
  out="$work/$1"
  shift
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "not available: $1" >> "$work/notes.txt"
    return
  fi
  if ! "$@" >> "$out" 2>&1; then
    echo "collector failed: $*" >> "$work/notes.txt"
  fi
}

collect app-logs.txt kubectl logs --selector "${APP_SELECTOR:-app}" --since=30m --all-containers=true --prefix=true
collect platform-logs.txt journalctl --since "$window" --no-pager
collect resources.txt kubectl get pods,nodes -o wide
collect resources.txt kubectl top pods
collect db-sessions.txt psql -X -A -c "$activity_sql"

archive="$work.tar.gz"
COPYFILE_DISABLE=1 tar -C "$(dirname "$work")" -czf "$archive" "$(basename "$work")" || exit 1
rm -r "$work"

echo "archive: $archive"
echo "WARNING: this archive is restricted incident data. Do not publish or share it outside the response team."
```

Test. It uses stub commands, so it needs no cluster, no journal and no
database. Run it from the folder that holds this skill folder:
`python3 -I -c "import os,re,subprocess,sys;b=re.findall(r'~~~python\n(.*?)~~~'.replace('~','\x60'),open(sys.argv[1]).read(),re.S);p=os.path.join(os.environ['TMPDIR'],'test_collect_logs.py');open(p,'w').write(b[0]);sys.exit(subprocess.call([sys.executable,'-I',p,sys.argv[1]]))" incident-runbooks/references/script-collect-logs.md`

```python
import os
import re
import stat
import subprocess
import sys
import tarfile
import tempfile

source_md = open(sys.argv[1]).read()
script_text = re.findall("\x60\x60\x60sh\n(.*?)\x60\x60\x60", source_md, re.S)[0]
base = tempfile.mkdtemp(dir=os.environ.get("TMPDIR"))
script = os.path.join(base, "collect_logs.sh")
with open(script, "w") as handle:
    handle.write(script_text)

stubs = os.path.join(base, "stubs")
os.mkdir(stubs)
for name in ("kubectl", "journalctl", "psql"):
    path = os.path.join(stubs, name)
    with open(path, "w") as handle:
        handle.write('#!/bin/sh\necho "' + name + ' $*"\n')
    os.chmod(path, 0o755)

scratch = os.path.join(base, "scratch")
os.mkdir(scratch)
env = dict(os.environ, PATH=stubs + os.pathsep + os.environ["PATH"], TMPDIR=scratch)

for bad in ["../../etc", "a/b", "inc 1", "x;y", ""]:
    result = subprocess.run(["sh", script, bad], capture_output=True, text=True, env=env)
    assert result.returncode == 2, (bad, result.returncode)
    assert os.listdir(scratch) == [], (bad, os.listdir(scratch))

result = subprocess.run(["sh", script, "INC-2026_11"], capture_output=True, text=True, env=env)
assert result.returncode == 0, result.stderr
match = re.search(r"^archive: (.+)$", result.stdout, re.M)
assert match, result.stdout
archive = match.group(1)
assert "restricted" in result.stdout
assert os.path.isfile(archive)
assert stat.S_IMODE(os.stat(archive).st_mode) & 0o077 == 0
assert [entry for entry in os.listdir(scratch) if not entry.endswith(".tar.gz")] == []

with tarfile.open(archive) as packed:
    files = {os.path.basename(m.name): m for m in packed.getmembers() if m.isfile()}
    assert set(files) == {"app-logs.txt", "platform-logs.txt", "resources.txt", "db-sessions.txt"}, set(files)
    read = lambda name: packed.extractfile(files[name]).read().decode()
    assert "--since=30m" in read("app-logs.txt")
    assert "30 min ago" in read("platform-logs.txt")
    sessions = read("db-sessions.txt")
    assert "pg_stat_activity" in sessions and "wait_event" in sessions
    assert re.search(r"\bquery\b", sessions) is None, sessions

print("collect-logs: all tests passed")
```
