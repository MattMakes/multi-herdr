# Script: docker_args.py

Prints 1 complete `docker run` command with every limit in place, and starts
nothing. It refuses a combination that would break a rule of this skill. Save
the first block as `docker_args.py` in `tools/`, and the second as
`test_docker_args.py` beside it.

```text
python3 docker_args.py <kind> --experiment <name> --id <id> --image <digest>
  --user <uid>:<gid> [folders] [limits] -- <program> <argument> ...
```

| Kind | Network | Folders it accepts (writable ones in bold) |
|---|---|---|
| `fetch` | on | `--lock`, `--scripts`, **`--downloads`** (must be empty) |
| `install` | off | `--lock`, `--downloads`, `--scripts`, **`--deps`** |
| `run` | off | `--code`, `--data`, `--deps`, `--scripts`, **`--out`** (must be empty) |
| `keep` | off | the same as `run`. The container idles until it is stopped |

- Inside the container each folder has the name of its option: `/code`,
  `/data`, `/deps`, `/lock`, `/downloads`, `/scripts`, `/out`.
- Limits: `--memory` (4g), `--cpus` (2), `--pids` (256), `--tmp-size` (512m)
  and `--shm-size` (Docker's own default).
- `--gpu <id>` can be repeated. Only `run` and `keep` accept it.
- `--env NAME=value` can be repeated. A bare name would copy the host's value,
  so it is refused, and so is a name that looks like a credential.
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


class Refused(Exception):
    pass


def need(condition, message):
    if not condition:
        raise Refused(message)


def inside(child, parent):
    return os.path.commonpath([child, parent]) == parent


def host_folder(option, path):
    real = os.path.realpath(path)
    home = os.path.realpath(os.path.expanduser("~"))
    need(os.path.isdir(real), f"--{option} is not a folder: {path}")
    need(not re.search(r"[,\"\n]", real), f"--{option} has a character Docker misreads")
    need(not inside(home, real), f"--{option} is the home folder or a folder above it")
    for entry in os.scandir(real):
        mode = entry.stat(follow_symlinks=False).st_mode
        need(not stat.S_ISSOCK(mode), f"--{option} holds a control socket")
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
    for option, path in chosen.items():
        if option != writable:
            clash = inside(path, chosen[writable]) or inside(chosen[writable], path)
            need(not clash, f"--{writable} and --{option} overlap")
    if args.kind in START_EMPTY:
        need(not os.listdir(chosen[writable]), f"--{writable} is not empty")
    return chosen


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
    for option in ("experiment", "id", "image", "user"):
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

```python
import os
import shlex
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "docker_args.py")
DIGEST = "python@sha256:" + "b" * 64


class DockerArgs(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = os.path.realpath(holder.name)
        for name in ("code", "data", "deps", "lock", "downloads", "scripts", "out"):
            os.mkdir(os.path.join(self.root, name))

    def tool(self, kind, *extra, folders=(), program=("python", "/code/a.py"), **change):
        base = {"experiment": "plants", "id": "r1", "image": DIGEST, "user": "1000:1000"}
        argv = [sys.executable, TOOL, kind]
        for option, value in {**base, **change}.items():
            argv += [f"--{option}", value]
        for name in folders:
            argv += [f"--{name}", os.path.join(self.root, name)]
        argv += extra
        if program:
            argv += ["--", *program]
        return subprocess.run(argv, capture_output=True, text=True)

    def command(self, *args, **kwargs):
        result = self.tool(*args, **kwargs)
        self.assertEqual(result.returncode, 0, result.stderr)
        return shlex.split(result.stdout)

    def refuse(self, text, *args, **kwargs):
        result = self.tool(*args, **kwargs)
        self.assertEqual(result.returncode, 2, result.stdout)
        self.assertIn(text, result.stderr)

    def values(self, command, option):
        return [command[i + 1] for i, item in enumerate(command) if item == option]

    def assert_limits(self, command, network):
        self.assertEqual(self.values(command, "--network"), [network])
        self.assertEqual(self.values(command, "--user"), ["1000:1000"])
        self.assertEqual(self.values(command, "--cap-drop"), ["ALL"])
        self.assertEqual(self.values(command, "--security-opt"), ["no-new-privileges=true"])
        self.assertEqual(self.values(command, "--memory"), ["4g"])
        self.assertEqual(self.values(command, "--cpus"), ["2"])
        self.assertEqual(self.values(command, "--pids-limit"), ["256"])
        self.assertIn("--read-only", command)
        self.assertIn(
            "research-run.owner=isolated-experiment-runs", self.values(command, "--label")
        )

    def writable(self, command):
        mounts = self.values(command, "--mount")
        return [m.split("target=")[1] for m in mounts if not m.endswith(",readonly")]

    def test_run_is_offline_and_writes_only_to_out(self):
        command = self.command("run", folders=["code", "data", "deps", "out"])
        self.assert_limits(command, "none")
        self.assertEqual(self.writable(command), ["/out"])
        self.assertIn("--rm", command)
        self.assertEqual(command[-4:], ["--entrypoint", "python", DIGEST, "/code/a.py"])

    def test_fetch_is_online_and_never_sees_the_project(self):
        command = self.command("fetch", folders=["lock", "downloads"])
        self.assert_limits(command, "bridge")
        self.assertEqual(self.writable(command), ["/downloads"])
        self.refuse("does not accept --code", "fetch", folders=["code", "downloads"])

    def test_install_is_offline(self):
        command = self.command("install", folders=["lock", "downloads", "deps"])
        self.assert_limits(command, "none")
        self.assertEqual(self.writable(command), ["/deps"])

    def test_keep_idles_with_the_same_limits(self):
        command = self.command("keep", folders=["code", "out"], program=())
        self.assert_limits(command, "none")
        self.assertIn("--detach", command)
        self.assertEqual(command[-3:], ["sleep", DIGEST, "infinity"])
        self.refuse("takes no program", "keep", folders=["out"])

    def test_gpu_only_for_experiments(self):
        one = self.command("run", "--gpu", "0", folders=["out"])
        self.assertEqual(self.values(one, "--gpus"), ["device=0"])
        self.assert_limits(one, "none")
        two = self.command("run", "--gpu", "0", "--gpu", "1", folders=["out"])
        self.assertEqual(self.values(two, "--gpus"), ['"device=0,1"'])
        self.refuse("must name 1 GPU", "run", "--gpu", "all", folders=["out"])
        self.refuse("gets no GPU", "install", "--gpu", "0", folders=["downloads", "deps"])

    def test_network_for_a_run_needs_the_approval_text(self):
        online = self.command("run", "--allow-network", "user, for the API", folders=["out"])
        self.assertEqual(self.values(online, "--network"), ["bridge"])
        self.refuse("as text", "run", "--allow-network", " ", folders=["out"])
        self.refuse("1 run only", "keep", "--allow-network", "x", folders=["out"], program=())

    def test_tags_root_and_host_values_are_refused(self):
        self.refuse("not a tag", "run", folders=["out"], image="python:3.11")
        self.refuse("not be root", "run", folders=["out"], user="0:0")
        self.refuse("NAME=value", "run", "--env", "HOME", folders=["out"])
        self.refuse("credential", "run", "--env", "API_TOKEN=x", folders=["out"])

    def test_unsafe_folders_are_refused(self):
        self.refuse("needs --out", "run", folders=["code"])
        self.refuse("above it", "run", folders=["out"], code=os.path.expanduser("~"))
        self.refuse("above it", "run", folders=["out"], code="/")
        self.refuse("overlap", "run", folders=["out"], code=self.root)
        with open(os.path.join(self.root, "out", "old.txt"), "w", encoding="utf-8"):
            pass
        self.refuse("not empty", "run", folders=["out"])


if __name__ == "__main__":
    unittest.main()
```
