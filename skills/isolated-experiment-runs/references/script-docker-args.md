# Script: docker_args.py

Prints 1 complete `docker run` command with every limit in place, and starts
nothing. It refuses a combination that would break a rule of this skill. Save
the Python block as `docker_args.py` in `tools/`.

```text
python3 docker_args.py <kind> --experiment <name> --id <id> --image <digest>
  --user <uid>:<gid> --records <records> [folders] [limits]
  -- <program> <argument> ...
```

| Kind | Network | Folders it accepts (writable ones in bold) |
|---|---|---|
| `fetch` | on | `--lock`, `--scripts`, **`--downloads`** (must be empty) |
| `install` | off | `--lock`, `--downloads`, `--scripts`, **`--deps`** |
| `run` | off | `--code`, `--data`, `--deps`, `--scripts`, **`--out`** (must be empty) |
| `keep` | off | the same as `run`. The container idles until it is stopped |

- Inside the container each folder has the name of its option: `/code`,
  `/data`, `/deps`, `/lock`, `/downloads`, `/scripts`, `/out`.
- `--records` is the `records/` folder of the experiment. Docker writes the id
  of the new container to `<records>/<name>-<id>.cid`. The time limit and the
  cleanup act on that id only. No container sees this folder.
- A folder is refused when it is the home folder or above it, when it lies in
  a credential folder such as `.ssh` or `.config`, or when a control socket or
  an unreadable folder lies anywhere below it.
- Limits: `--memory` (4g), `--cpus` (2), `--pids` (256), `--tmp-size` (512m)
  and `--shm-size` (Docker's own default).
- `--gpu <id>` can be repeated. Only `run` and `keep` accept it.
- `--env NAME=value` can be repeated. A bare name would copy the host's value,
  so it is refused, and so is a name that looks like a credential.
  The script itself sets only fixed values, and it empties the proxy variables
  that a Docker client can add from its own configuration.
- `--allow-network "<who approved it and why>"` works for `run` only.
- Exit 0 prints the command. Exit 2 prints the reason for a refusal.

```python
import argparse
import os
import re
import shlex
import stat
import sys

OWNER = "isolated-experiment-runs"
RUN_FOLDERS = {"code": "ro", "data": "ro", "deps": "ro", "scripts": "ro", "out": "rw"}
KINDS = {
    "fetch": {"lock": "ro", "scripts": "ro", "downloads": "rw"},
    "install": {"lock": "ro", "downloads": "ro", "scripts": "ro", "deps": "rw"},
    "run": RUN_FOLDERS,
    "keep": RUN_FOLDERS,
}
START_EMPTY = {"fetch": "downloads", "run": "out", "keep": "out"}
FOLDERS = ["code", "data", "deps", "lock", "downloads", "scripts", "out"]
IMAGE = re.compile(r"([a-z0-9][a-zA-Z0-9._:/-]*@)?sha256:[0-9a-f]{64}")
SLUG = re.compile(r"[a-z0-9][a-z0-9-]{0,40}")
GPU = re.compile(r"[0-9]+|(GPU|MIG)-[A-Za-z0-9-]+")
SIZE = re.compile(r"[1-9][0-9]*[mg]")
SECRET_ENV = re.compile(r"TOKEN|SECRET|PASSW|CREDENTIAL|KEY", re.I)
PROXIES = ["HTTP_PROXY", "HTTPS_PROXY", "FTP_PROXY", "ALL_PROXY", "NO_PROXY"]
CREDENTIAL_FOLDERS = {
    ".aws", ".azure", ".config", ".docker", ".gcloud", ".gnupg", ".kube", ".ssh",
}


class Refused(Exception):
    pass


def need(condition, message):
    if not condition:
        raise Refused(message)


def inside(child, parent):
    return os.path.commonpath([child, parent]) == parent


def unreadable(error):
    raise Refused(f"cannot look for a control socket: {error}")


def holds_socket(folder):
    return any(
        stat.S_ISSOCK(os.lstat(os.path.join(parent, name)).st_mode)
        for parent, _, names in os.walk(folder, onerror=unreadable)
        for name in names
    )


def host_folder(option, path):
    real = os.path.realpath(path)
    home = os.path.realpath(os.path.expanduser("~"))
    need(os.path.isdir(real), f"--{option} is not a folder: {path}")
    need(not re.search(r"[,\"\n]", real), f"--{option} has a character Docker misreads")
    need(not inside(home, real), f"--{option} is the home folder or a folder above it")
    need(
        CREDENTIAL_FOLDERS.isdisjoint(real.split(os.sep)),
        f"--{option} lies in a folder for credentials",
    )
    need(not holds_socket(real), f"--{option} holds a control socket")
    return real


def folders(args):
    allowed = KINDS[args.kind]
    chosen = {}
    for option in FOLDERS:
        path = getattr(args, option)
        if path is not None:
            need(option in allowed, f"{args.kind} does not accept --{option}")
            chosen[option] = host_folder(option, path)
    writable = next(name for name, mode in allowed.items() if mode == "rw")
    need(writable in chosen, f"{args.kind} needs --{writable}")
    records = host_folder("records", args.records)
    for option, path in chosen.items():
        need(not inside(records, path), f"--records and --{option} overlap")
        if option != writable:
            clash = inside(path, chosen[writable]) or inside(chosen[writable], path)
            need(not clash, f"--{writable} and --{option} overlap")
    if args.kind in START_EMPTY:
        need(not os.listdir(chosen[writable]), f"--{writable} is not empty")
    return chosen


def id_file(args):
    path = os.path.join(os.path.realpath(args.records), f"{args.experiment}-{args.id}.cid")
    need(not os.path.exists(path), f"choose another --id: {path} exists")
    return path


def check(args, program):
    need(SLUG.fullmatch(args.experiment), "--experiment: lower-case letters, digits, dashes")
    need(SLUG.fullmatch(args.id), "--id: lower-case letters, digits, dashes")
    need(IMAGE.fullmatch(args.image), "--image must be a sha256 digest, not a tag")
    ids = re.fullmatch(r"([0-9]+):([0-9]+)", args.user)
    need(ids, "--user must be <uid>:<gid> in digits")
    need(int(ids[1]) and int(ids[2]), "--user must not be root")
    for option in ("memory", "tmp_size", "shm_size"):
        value = getattr(args, option)
        need(value is None or SIZE.fullmatch(value), f"--{option}: use a size like 512m or 4g")
    need(args.cpus > 0 and args.pids > 0, "--cpus and --pids must be above 0")
    need(not args.gpu or args.kind in ("run", "keep"), f"{args.kind} gets no GPU")
    need(all(GPU.fullmatch(gpu) for gpu in args.gpu), "--gpu must name 1 GPU")
    if args.allow_network is not None:
        need(args.kind == "run", "--allow-network works for 1 run only")
        need(args.allow_network.strip(), "--allow-network needs the approval as text")
    for pair in args.env:
        need(re.match(r"[A-Za-z_][A-Za-z0-9_]*=", pair), f"--env needs NAME=value: {pair}")
        need(not SECRET_ENV.search(pair.split("=")[0]), "--env must not carry a credential")
    if args.kind == "keep":
        need(not program, "keep takes no program: start each iteration with docker exec")
    else:
        need(program, "no program after --")


def environment(args, chosen):
    values = ["HOME=/tmp", "TMPDIR=/tmp", "PYTHONDONTWRITEBYTECODE=1"]
    values += [name + "=" for proxy in PROXIES for name in (proxy, proxy.lower())]
    if "deps" in chosen:
        values += ["PYTHONPATH=/deps", "NODE_PATH=/deps/node_modules"]
    return values + args.env


def compose(args, program):
    check(args, program)
    chosen = folders(args)
    online = args.kind == "fetch" or args.allow_network is not None
    command = ["docker", "run", "--pull", "never"]
    command += ["--detach"] if args.kind == "keep" else ["--rm"]
    command += [
        "--init",
        "--name", f"research-{args.experiment}-{args.id}",
        "--cidfile", id_file(args),
        "--label", f"research-run.owner={OWNER}",
        "--label", f"research-run.experiment={args.experiment}",
        "--network", "bridge" if online else "none",
        "--user", args.user,
        "--cap-drop", "ALL",
        "--security-opt", "no-new-privileges=true",
        "--read-only",
        "--tmpfs", f"/tmp:rw,nosuid,nodev,mode=1777,size={args.tmp_size}",
        "--memory", args.memory,
        "--memory-swap", args.memory,
        "--cpus", f"{args.cpus:g}",
        "--pids-limit", str(args.pids),
    ]
    if args.shm_size:
        command += ["--shm-size", args.shm_size]
    if len(args.gpu) == 1:
        command += ["--gpus", f"device={args.gpu[0]}"]
    elif args.gpu:
        command += ["--gpus", '"device={}"'.format(",".join(args.gpu))]
    for option, path in chosen.items():
        mount = f"type=bind,source={path},target=/{option}"
        read_only = KINDS[args.kind][option] == "ro"
        command += ["--mount", mount + (",readonly" if read_only else "")]
    for value in environment(args, chosen):
        command += ["--env", value]
    command += ["--workdir", "/code" if "code" in chosen else "/tmp"]
    program = ["sleep", "infinity"] if args.kind == "keep" else program
    return command + ["--entrypoint", program[0], args.image, *program[1:]]


def parse(argv):
    split = argv.index("--") if "--" in argv else len(argv)
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("kind", choices=KINDS)
    for option in ("experiment", "id", "image", "user", "records"):
        parser.add_argument(f"--{option}", required=True)
    for option in FOLDERS:
        parser.add_argument(f"--{option}")
    parser.add_argument("--memory", default="4g")
    parser.add_argument("--cpus", type=float, default=2)
    parser.add_argument("--pids", type=int, default=256)
    parser.add_argument("--tmp-size", default="512m")
    parser.add_argument("--shm-size")
    parser.add_argument("--gpu", action="append", default=[])
    parser.add_argument("--env", action="append", default=[])
    parser.add_argument("--allow-network")
    return parser.parse_args(argv[:split]), argv[split + 1:]


def main():
    args, program = parse(sys.argv[1:])
    try:
        command = compose(args, program)
    except Refused as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    print(shlex.join(command))
    return 0


if __name__ == "__main__":
    sys.exit(main())
```
