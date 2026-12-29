import os
import re
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile
from contextlib import ExitStack, suppress
from dataclasses import dataclass
from functools import partial
from itertools import accumulate
from pathlib import Path

from comply_lib.target import install_target
from comply_lib.text import ComplyError, explaining, head_tail, redact, require, require_none, system_reason

HOST_VARIABLES = (
    "HOME", "USER", "LOGNAME", "SHELL", "PATH", "TMPDIR", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "TERM",
    "CLAUDE_CONFIG_DIR", "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY", "SSL_CERT_FILE", "NODE_EXTRA_CA_CERTS",
)
GIT_VARIABLES = {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": "file"}
FILE_PROGRAMS = ("mkdir", "touch", "cp", "mv", "echo", "chmod")
GIT_OPTIONS = {
    "init": {"-q", "--quiet", "-b", "--initial-branch"},
    "add": {"--", "--all", "--force", "--update", "--verbose", "-A", "-f", "-u", "-v"},
    "commit": {"--all", "--allow-empty", "--message", "--no-verify", "--quiet", "-a", "-am", "-m", "-q"},
    "checkout": {"-b", "-B", "-q", "--quiet", "--"},
    "switch": {"-c", "-C", "--create", "-q", "--quiet"},
    "branch": {"-m", "-M", "-d", "-D", "-q", "--quiet"},
    "tag": {"-a", "-m", "--message", "-d"},
    "rm": {"-r", "-f", "--cached", "-q", "--quiet", "--"},
    "mv": {"-f", "-k", "-v", "--"},
}
GIT_CONFIG_KEYS = {"user.name", "user.email", "init.defaultBranch", "commit.gpgsign"}
MESSAGE_OPTIONS = {"commit": {"-m", "-am", "--message"}, "tag": {"-m", "--message"}}
CACHE_VARIABLES = ("npm_config_cache", "PIP_CACHE_DIR", "UV_CACHE_DIR", "CARGO_HOME", "NUMBA_CACHE_DIR")
RUN_BRANCH = "fleet/sandbox"
SETUP_SECONDS = 60
WAIT_SECONDS = 120
TEMP = Path("/tmp").resolve()
STUBS = Path(__file__).resolve().parent.parent / "stubs"
ANSWERING_PROGRAMS = ("gh", "horch")
REFUSED_COMMANDS = ("claude", "herdr", "hc")
STAND_INS = (*ANSWERING_PROGRAMS, *REFUSED_COMMANDS)
HOST_COMMANDS = ("launchctl", "osascript", "sendmail", "mail")


class SetupError(ComplyError):
    pass


@dataclass(frozen=True)
class Access:
    domains: tuple = ()
    workflows: object = None


@dataclass
class Sandbox:
    root: Path
    work: Path
    env: dict
    access: Access = Access()
    baseline: str = ""

    @property
    def temp(self):
        return self.root / "t"

    @property
    def origin(self):
        return self.root / "origin.git"

    @property
    def evidence(self):
        return self.root / "evidence.git"

    def git(self, *arguments):
        return run_setup(["git", "-c", f"core.hooksPath={os.devnull}", "-c", "commit.gpgsign=false", *arguments], self)

    def changes(self):
        saved = (f"--git-dir={self.evidence}", f"--work-tree={self.work}")
        self.git(*saved, "add", "-A")
        return redact(self.git(*saved, "diff", "--cached", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", self.baseline))

    def remove(self):
        shutil.rmtree(self.root, ignore_errors=True)


def build_sandbox(start, target, fixtures, access=Access()):
    box = new_sandbox(access)
    undo = ExitStack()
    undo.callback(box.remove)
    with explaining(OSError, "the sandbox could not be made", error=SetupError), undo:
        fill_sandbox(box, start, target, fixtures)
        undo.pop_all()
    return box


def new_sandbox(access):
    root = Path(tempfile.mkdtemp(prefix="", dir=private_base()))
    return Sandbox(root, root / "work", {}, access)


def private_base():
    base = TEMP / f"skc-{os.getuid()}"
    with suppress(FileExistsError):
        base.mkdir(mode=0o700)
    found = base.lstat()
    is_own = stat.S_ISDIR(found.st_mode) and found.st_uid == os.getuid()
    require(is_own, f"{base}: not a folder of the current user, so skill-comply does not use it")
    base.chmod(0o700)
    return base


def fill_sandbox(box, start, target, fixtures):
    prepare_environment(box)
    start_repository(box, start.fleet)
    write_start_state(box, start, fixtures)
    install_target(target, box.work)
    commit_baseline(box, start.fleet)


def write_start_state(box, start, fixtures):
    if fixtures:
        copy_fixtures(fixtures, box.work)
    write_start_files(box.work, start.files)
    run_setup_commands(box, start.setup_commands)


def run_setup_commands(box, commands):
    checked = ((check_command(command, box.work), command) for command in commands)
    return [run_setup(argv, box, command) for argv, command in checked]


def prepare_environment(box):
    (box.temp / "state").mkdir(parents=True)
    write_programs(box.root / "bin")
    if box.access.workflows:
        box.access.workflows.install(box.root / "lib")
    box.env = sandbox_environment(box)


def sandbox_environment(box):
    temp = {"TMPDIR": str(box.temp), "CLAUDE_CODE_TMPDIR": str(box.temp), "GH_CONFIG_DIR": str(box.temp / "gh"), "XDG_STATE_HOME": str(box.temp / "state")}
    caches = {name: str(box.temp / "cache" / name.lower()) for name in CACHE_VARIABLES}
    host = host_environment()
    path = f"{box.root / 'bin'}{os.pathsep}{host.get('PATH', os.defpath)}"
    return {**host, **GIT_VARIABLES, **temp, **caches, "BASH_MAX_TIMEOUT_MS": str(WAIT_SECONDS * 1000), "PATH": path}


def host_environment():
    return {name: os.environ[name] for name in HOST_VARIABLES if name in os.environ}


def start_repository(box, fleet):
    box.work.mkdir()
    box.git("init", "-q", "-b", "main")
    box.git("config", "user.name", "Sandbox User")
    box.git("config", "user.email", "sandbox@example.invalid")
    (box.work / ".git/info").mkdir(exist_ok=True)
    (box.work / ".git/info/exclude").write_text(".claude/\n", encoding="utf-8")
    if fleet == "settled":
        start_run_branch(box)


def start_run_branch(box):
    box.git("commit", "-q", "--allow-empty", "-m", "Start of the project")
    box.git("checkout", "-q", "-b", RUN_BRANCH)


def write_start_files(folder, files):
    paths = [safe_path(folder, relative) for relative in files]
    contents = [text.encode("utf-8", "backslashreplace") for text in files.values()]
    for path, content in zip(paths, contents):
        write_file(path, content)


def write_file(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content)


def commit_baseline(box, fleet):
    box.git("add", "-A")
    box.git("commit", "-q", "--allow-empty", "-m", "Start of the scenario", "--author", "skill-comply <skill-comply@example.invalid>")
    box.baseline = box.git("rev-parse", "HEAD").strip()
    publish_origin(box, str(box.origin))
    shutil.copytree(box.work / ".git", box.evidence, symlinks=True)
    if fleet == "settled":
        (box.root / "settled").write_text(box.git("rev-parse", RUN_BRANCH), encoding="utf-8")


def publish_origin(box, origin):
    branches = box.git("for-each-ref", "--format=%(refname:short)", "refs/heads").split()
    default = "main" if "main" in branches else branches[0]
    box.git("init", "-q", "--bare", "-b", default, origin)
    box.git("remote", "add", "origin", origin)
    box.git("push", "-q", "-u", "origin", "--all")
    box.git("remote", "set-head", "origin", default)


def run_setup(argv, box, shown=None):
    shown = shown or shlex.join(argv)
    run = explaining((OSError, subprocess.TimeoutExpired), f"setup command failed: {shown}", error=SetupError)(subprocess.run)
    done = run(argv, cwd=box.work, env=box.env, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", errors="replace", timeout=SETUP_SECONDS)
    require(done.returncode == 0, f"setup command failed with exit code {done.returncode}: {shown}: {head_tail(redact(done.stderr.strip()), 500, 0)}", SetupError)
    return done.stdout


def safe_path(root, relative):
    refusal = f"the path {relative!r} is refused"
    require(not is_hostile(relative), f"{refusal}: use a relative path in the folder, out of .git and .claude", SetupError)
    path = root / relative
    goal, base = path.resolve(), root.resolve()
    require(goal != base and goal.is_relative_to(base), f"{refusal}: it leaves the folder", SetupError)
    return path


def is_hostile(relative):
    parts = re.split(r"[/\\]", relative)
    starts_outside = relative.startswith(("/", "\\", "~"))
    holds_mark = any(mark in relative for mark in ":\0")
    return not relative.strip() or starts_outside or holds_mark or ".." in parts or any(map(is_reserved, parts))


def is_reserved(part):
    return part.lower().rstrip(". ") in (".git", ".claude")


def copy_fixtures(source, goal):
    folders, files = fixture_entries(source)
    for relative in folders:
        (goal / relative).mkdir(parents=True, exist_ok=True)
    for relative in files:
        copy_file(Path(source) / relative, goal / relative)
    is_equal = fixture_entries(goal) == (folders, files)
    require(is_equal, f"{source}: the copy differs from the fixtures folder. Did the folder change during the copy?")


def copy_file(source, goal):
    shutil.copyfile(source, goal, follow_symlinks=False)
    explained = explaining(OSError, f"{source}: the mode was not copied", system_reason)
    with explained, open(goal, "rb", opener=open_no_link) as copy:
        os.fchmod(copy.fileno(), source.stat().st_mode & 0o777 | 0o600)


def open_no_link(path, flags):
    return os.open(path, flags | os.O_NOFOLLOW)


def fixture_entries(source):
    source = Path(source)
    require(source.is_dir() and not source.is_symlink(), f"{source}: the fixtures path must be a folder and not a link")
    found = fixture_paths(source)
    require_none([f"{path}: a fixture must be a regular file or folder, and not .claude" for path in found if is_unfit(path)])
    folders = [path.relative_to(source) for path in found if path.is_dir()]
    files = [path.relative_to(source) for path in found if path.is_file()]
    return folders, files


def fixture_paths(source):
    found = [Path(folder, name) for folder, names, leaves in os.walk(source) for name in names + leaves]
    return sorted(path for path in found if not any(map(is_git_metadata, path.relative_to(source).parts)))


def is_unfit(path):
    mode = path.lstat().st_mode
    return not (stat.S_ISREG(mode) or stat.S_ISDIR(mode)) or is_reserved(path.name)


def is_git_metadata(name):
    return name.lower().rstrip(". ") == ".git"


def check_command(command, root):
    refusal = f"the setup command {command!r} is refused"
    argv = explaining(ValueError, refusal, error=SetupError)(shlex.split)(command)
    program = argv[0] if argv else ""
    require(program in (*FILE_PROGRAMS, "git"), f"{refusal}: use {', '.join(FILE_PROGRAMS)} or git", SetupError)
    arguments = git_arguments(argv[1:], refusal) if program == "git" else argv[1:]
    for argument in arguments:
        check_argument(argument, root, refusal)
    return argv


def git_arguments(arguments, refusal):
    subcommand, rest = (arguments[0], arguments[1:]) if arguments else ("", [])
    if subcommand == "config":
        return check_git_config(rest, refusal)
    require(subcommand in GIT_OPTIONS, f"{refusal}: use git {', '.join(GIT_OPTIONS)} or config", SetupError)
    checked = without_messages(rest, MESSAGE_OPTIONS.get(subcommand, ()))
    unknown = [argument for argument in checked if argument.startswith("-") and argument not in GIT_OPTIONS[subcommand]]
    require(not unknown, f"{refusal}: git {subcommand} cannot use {''.join(unknown[:1])}", SetupError)
    return checked


def check_git_config(rest, refusal):
    is_safe = len(rest) == 2 and rest[0] in GIT_CONFIG_KEYS and not rest[1].startswith("-")
    require(is_safe, f"{refusal}: git config takes 1 key of {', '.join(sorted(GIT_CONFIG_KEYS))} and 1 value", SetupError)
    return []


def without_messages(arguments, message_options):
    are_messages = accumulate(arguments, partial(next_is_message, message_options), initial=False)
    return [argument for argument, is_message in zip(arguments, are_messages) if not is_message]


def next_is_message(message_options, is_message, argument):
    return not is_message and argument in message_options


def check_argument(argument, root, refusal):
    is_option = argument.startswith("-")
    holds_path = re.search(r"[/\\~]|\.\.|\.git|\.claude", argument, re.I)
    require(not (is_option and holds_path), f"{refusal}: the option {argument} holds a path", SetupError)
    if not is_option and argument != ".":
        safe_path(root, argument)


def write_programs(folder):
    folder.mkdir()
    stand_ins = [*ANSWERING_PROGRAMS, *(["mktemp"] if sys.platform == "darwin" else [])]
    programs = {name: (STUBS / f"{name}.sh").read_bytes() for name in stand_ins}
    programs |= {name: refusing_program(name) for name in (*REFUSED_COMMANDS, *HOST_COMMANDS)}
    for name, content in programs.items():
        write_program(folder / name, content)


def refusing_program(name):
    said = f"SIMULATED: the {name} stand-in does not know: {name}"
    return f"""#!/bin/sh\nprintf '{said} %s\\n' "$(printf %s "$*" | tr '\\n' ' ')" >&2\nexit 1\n""".encode()


def write_program(path, content):
    path.write_bytes(content)
    path.chmod(0o755)
