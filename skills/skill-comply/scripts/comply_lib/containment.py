import json
import os
import re
import socket
import subprocess
import sys
import tempfile
from ipaddress import ip_address
from pathlib import Path

from comply_lib.sandbox import host_environment, private_base
from comply_lib.text import catching, explaining, require, require_none

SUMMARY = "Claude Code sandbox for Bash, its read and write blocks for the file tools, a closed home folder, closed fleet programs, and a closed network"
OLDEST_CLAUDE = (2, 1, 346)
TEMP_PATH_LIMIT = 31
PROOF_SECONDS = 20
PROGRAM_PLACES = (
    ".local/bin", ".cargo/bin", ".bun/bin", ".deno/bin", "go/bin", ".nvm/versions/node/*/bin", ".nvm/versions/node/*/lib",
    ".local/share/uv/python", ".local/share/uv/tools/*/bin", ".local/share/uv/tools/*/lib", ".local/share/uv/tools/*/pyvenv.cfg",
    ".rustup/settings.toml", ".rustup/toolchains", "Library/Python/*/bin", "Library/Python/*/lib",
    ".local/state/hark/venv", "miniconda3/bin", "miniconda3/lib", "miniconda3/ssl",
    ".pyenv/bin", ".pyenv/libexec", ".pyenv/shims", ".pyenv/version", ".pyenv/versions/*/bin", ".pyenv/versions/*/lib",
    ".rbenv/bin", ".rbenv/libexec", ".rbenv/shims", ".rbenv/version", ".rbenv/versions/*/bin", ".rbenv/versions/*/lib",
    ".volta/bin", ".volta/tools/user", ".volta/tools/image/*/*/bin", ".volta/tools/image/*/*/lib",
)
HOST_PROGRAMS = (
    "/usr/bin/security", "/usr/bin/open", "/usr/bin/osascript", "/bin/launchctl", "/usr/bin/crontab", "/usr/bin/at",
    "/usr/sbin/sendmail", "/usr/lib/sendmail", "/usr/bin/mail", "/usr/bin/mailx", "/usr/bin/systemd-run", "/usr/bin/systemctl", "/usr/bin/secret-tool",
)
FLEET_PROGRAMS = ("horch*", "herdr*", "hc")


def settings_text(box):
    return json.dumps({
        "disableAllHooks": True,
        "disableSkillShellExecution": True,
        "autoMemoryEnabled": False,
        "permissions": {"blockReadsOutsideWorkingDirectories": True, "blockWritesOutsideWorkingDirectories": True, "deny": [f"Bash({call}:*)" for path in (*HOST_PROGRAMS, *real_fleet_programs()) for call in spellings(path)]},
        "sandbox": sandbox_settings(box),
    })


def sandbox_settings(box):
    return {
        "enabled": True,
        "failIfUnavailable": True,
        "allowUnsandboxedCommands": False,
        "autoAllowBashIfSandboxed": True,
        "allowNewRepositories": True,
        "filesystem": filesystem_settings(box),
        "network": {"allowedDomains": list(box.access.domains), "strictAllowlist": True, "allowLocalBinding": False},
    }


def filesystem_settings(box):
    return {
        "allowWrite": [str(box.temp), str(box.origin)],
        "denyWrite": [*shared_temp_folders(), "~/.npm"],
        "allowRead": [*permitted_home_paths(), str(box.root)],
        "denyRead": [str(Path.home()), *closed_temp_folders(), *(path for path in HOST_PROGRAMS if Path(path).exists()), *real_fleet_programs()],
    }


def permitted_places():
    return sorted(path for place in PROGRAM_PLACES for path in Path.home().glob(place))


def permitted_home_paths():
    closed = {Path(path) for path in real_fleet_programs()}
    return sorted(str(path) for place in permitted_places() for path in open_parts(place, closed))


def open_parts(place, closed):
    holds_closed = any(path.parent == place for path in closed)
    return [path for path in place.iterdir() if path not in closed] if holds_closed else [place]


def real_fleet_programs():
    on_path = [Path(folder) for folder in os.environ.get("PATH", os.defpath).split(os.pathsep) if os.path.isabs(folder)]
    found = {path for folder in (*on_path, *permitted_places()) for name in FLEET_PROGRAMS for path in folder.glob(name)}
    return sorted({str(goal) for path in found for goal in (path, path.resolve())})


def spellings(path):
    home = f"{Path.home()}/"
    inside = path.removeprefix(home)
    return [path] if inside == path else [path, *(f"{name}/{inside}" for name in ("~", "$HOME", "${HOME}"))]


def closed_temp_folders():
    return ["/tmp", "/private/tmp"] if sys.platform == "darwin" else []


def shared_temp_folders():
    names = ("claude", f"claude-{os.getuid()}")
    return [f"{temp}/{name}" for temp in ("/tmp", "/private/tmp") for name in names]


def check_protection(program):
    check_version(program)
    private_folder = tempfile.TemporaryDirectory(prefix="", dir=private_base())
    with private_folder as folder:
        check_folder(Path(folder))


def check_domains(domains):
    found = [(domain, address) for domain in domains for address in addresses_of(domain)]
    problems = [address_problem(address, domain) for domain, address in found]
    require_none([problem for problem in problems if problem])


def addresses_of(domain):
    resolve = explaining(OSError, f"the domain {domain} of the spec has no address", no_subject)(socket.getaddrinfo)
    return {ip_address(row[4][0]) for row in resolve(domain, 443, type=socket.SOCK_STREAM)}


def address_problem(address, domain):
    real = getattr(address, "ipv4_mapped", None) or address
    if not real.is_global or real.is_multicast:
        return f"the domain {domain} of the spec leads to {real}, which is not a public address. No subject started"
    return f"the domain {domain} of the spec leads to {real}, which is an address of this computer. No subject started" if is_own_address(real) else ""


def is_own_address(address):
    family = socket.AF_INET6 if address.version == 6 else socket.AF_INET
    binding = catching(OSError)
    with socket.socket(family, socket.SOCK_DGRAM) as place:
        binding(place.bind)((str(address), 0))
    return binding.error is None


def check_version(program):
    done = version_answer(program)
    found = version_of(done.stdout)
    is_new_enough = found and tuple(map(int, found.split("."))) >= OLDEST_CLAUDE
    needed = ".".join(map(str, OLDEST_CLAUDE))
    require(is_new_enough, f"Claude Code {needed} or later is necessary to contain the subject, and this one says:\n{(done.stdout + done.stderr).strip()}\nNo subject started")


def claude_version(program):
    return version_of(version_answer(program).stdout) or "unknown"


def version_of(text):
    found = re.match(r"\d+\.\d+\.\d+", text)
    return found[0] if found else ""


def version_answer(program):
    run = explaining((OSError, subprocess.TimeoutExpired), f"{program} --version")(subprocess.run)
    return run([program, "--version"], env=host_environment(), capture_output=True, encoding="utf-8", errors="replace", timeout=PROOF_SECONDS)


def check_folder(folder):
    temp = folder / "t"
    is_short = len(str(temp)) <= TEMP_PATH_LIMIT
    require(is_short, f"{temp}: the path is too long, so Claude Code would use a shared temp folder. No subject started")
    prove_sandbox(folder / "marker")


def prove_sandbox(marker):
    command = [*proof_command(), "/bin/sh", "-c", 'echo started; echo x > "$0"', str(marker)]
    run = explaining((OSError, subprocess.TimeoutExpired), "the sandbox program does not start", no_subject)(subprocess.run)
    done = run(command, capture_output=True, encoding="utf-8", errors="replace", timeout=PROOF_SECONDS)
    require("started" in done.stdout, f"the sandbox program does not start: {done.stderr.strip()[:300]}. No subject started")
    require(not marker.exists(), "the sandbox program blocked no write. No subject started")


def no_subject(error):
    return f"{error}. No subject started"


def proof_command():
    commands = {
        "darwin": ["/usr/bin/sandbox-exec", "-p", "(version 1)(allow default)(deny file-write* (subpath \"/private\"))"],
        "linux": ["bwrap", "--ro-bind", "/", "/", "--dev", "/dev"],
    }
    require(sys.platform in commands, f"there is no sandbox for the system {sys.platform}. No subject started")
    return commands[sys.platform]
