# Script: remove_containers.py

Stops and removes the containers that this skill started for 1 experiment. It
runs on the host. Save the Python block as `remove_containers.py` in `tools/`.

```text
python3 remove_containers.py <records> --experiment <name>
```

- `<records>` is the `records/` folder that `docker_args.py` got. Each
  `.cid` file there holds the id of 1 container, written by Docker when it
  made the container.
- It removes a container only when its id is in such a file. A label is not
  enough: a container takes over the labels of its image, so a container of the
  user can carry the same ones.
- It names each other container with the labels of the experiment, and leaves
  it alone. Tell the user about it.
- Exit 0: no container of this skill is left. Exit 1: a removal failed. Exit 2:
  an id file is damaged, or Docker does not answer, and nothing was removed.

```python
import argparse
import pathlib
import re
import subprocess
import sys

OWNER = "isolated-experiment-runs"
CONTAINER_ID = re.compile(r"[0-9a-f]{64}")


class Refused(Exception):
    pass


def started_ids(records):
    ids = set()
    for path in sorted(records.glob("*.cid")):
        text = path.read_text(encoding="utf-8").strip()
        if not CONTAINER_ID.fullmatch(text):
            raise Refused(f"no container id in {path}")
        ids.add(text)
    return ids


def labelled(experiment):
    listing = subprocess.run(
        [
            "docker", "ps", "--all", "--no-trunc",
            "--filter", f"label=research-run.owner={OWNER}",
            "--filter", f"label=research-run.experiment={experiment}",
            "--format", "{{.ID}} {{.Names}}",
        ],
        capture_output=True,
        text=True,
    )
    if listing.returncode != 0:
        raise Refused(f"docker ps failed: {listing.stderr.strip()}")
    return dict(line.split(" ", 1) for line in listing.stdout.splitlines())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("records", type=pathlib.Path)
    parser.add_argument("--experiment", required=True)
    args = parser.parse_args()
    try:
        ids = started_ids(args.records)
        before = labelled(args.experiment)
        for container in before.keys() & ids:
            subprocess.run(["docker", "stop", container], stdout=subprocess.DEVNULL)
            subprocess.run(["docker", "rm", "--volumes", container], stdout=subprocess.DEVNULL)
        after = labelled(args.experiment)
    except (Refused, OSError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    for container, name in before.items():
        if container not in ids:
            print(f"left alone, not started by this skill: {name}")
        elif container in after:
            print(f"still there: {name}", file=sys.stderr)
        else:
            print(f"removed: {name}")
    return 1 if after.keys() & ids else 0


if __name__ == "__main__":
    sys.exit(main())
```
