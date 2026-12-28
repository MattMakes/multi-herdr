from __future__ import annotations

import bz2
import gzip
import hashlib
import io
import json
import lzma
import os
import re
import resource
import shutil
import signal
import stat
import subprocess
import tarfile
import tempfile
import threading
import time
import tomllib
import zipfile
import zlib
from collections import Counter
from xml.etree import ElementTree
from xml.parsers import expat
from contextlib import contextmanager
from operator import itemgetter
from pathlib import Path, PurePosixPath
from typing import NamedTuple

from .. import acquire, evidence, index, licensing, supply
from ..acquire import BadSource, Caps, Refused, Skipped
from . import app_scan

MB = 1024 * 1024
APP_CAPS = Caps(total_bytes=1024 * MB, files=200_000, file_bytes=100 * MB, depth=64)
READ_CAP = 16 * MB
ARCHIVE_SUFFIXES = (".zip", ".tar", ".tar.gz", ".tgz")
ACCEPTED_FORMS = """accepted source forms:
  an existing local directory
  a local archive ending in .zip, .tar, .tar.gz or .tgz
  a git URL: https://<host>/<path>, ssh://<host>/<path>, git@<host>:<path> or file:///<path>"""

_URL_FORM = re.compile(r"^(?P<scheme>https|ssh|file)://\S+$")
_SCP_FORM = re.compile(r"^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+:[A-Za-z0-9._/~-]+$")
_URL_CREDENTIALS = re.compile(r"(?P<scheme>[A-Za-z][A-Za-z0-9+.-]*://)[^/@\s]+@")

VENDOR_DIRS = frozenset(("node_modules", "vendor", "third_party", "third-party", "bower_components",
                         "site-packages", "Pods", "external"))
GENERATED_DIRS = frozenset(("dist", "build", "out", "target", "__pycache__", ".next", ".nuxt", "coverage",
                            ".gradle", "obj"))
GENERATED_NAMES = frozenset(("package-lock.json", "yarn.lock", "pnpm-lock.yaml", "Cargo.lock", "poetry.lock",
                             "go.sum", "composer.lock", "Gemfile.lock", "Pipfile.lock", "uv.lock"))
GENERATED_SUFFIXES = (".min.js", ".min.css", ".map", ".pyc")
TEST_DIRS = frozenset(("test", "tests", "__tests__", "spec", "specs"))
TEST_NAME = re.compile(r"^test_.*\.py$|_test\.(py|go)$|\.(test|spec)\.[jt]sx?$|Tests?\.(java|kt|cs)$|_spec\.rb$")
MANIFEST_NAMES = frozenset(("package.json", "Cargo.toml", "pyproject.toml", "go.mod", "pom.xml", "build.gradle",
                            "build.gradle.kts", "composer.json", "Package.swift"))
MANIFEST_SUFFIXES = (".gemspec", ".csproj")
LICENCE_PREFIXES = ("license", "licence", "copying")
LICENCE_DIRS = frozenset(("licenses", "licences"))
NOTICE_PREFIXES = ("notice", "third_party_notice", "third-party-notice", "disclaimer")
LIBRARY_GPL = "gnu library general public license"
GITMODULE_PATH = re.compile(r"^[ \t]*path[ \t]*=([^\n]*)$", re.M)
CODE_LANGS = {**index.LANGS, ".html": "html", ".css": "css", ".scss": "scss", ".vue": "vue",
              ".svelte": "svelte", ".kts": "kotlin", ".cxx": "cpp", ".hh": "cpp", ".mm": "objc"}
DATA_LANGS = {".json": "json", ".yaml": "yaml", ".yml": "yaml", ".toml": "toml", ".xml": "xml", ".ini": "ini",
              ".cfg": "ini", ".md": "markdown", ".rst": "rst", ".txt": "text", ".gradle": "groovy",
              ".gemspec": "ruby", ".csproj": "xml"}
CONFIG_SUFFIXES = frozenset((".json", ".yaml", ".yml", ".toml", ".xml", ".ini", ".cfg", ".conf", ".properties",
                             ".env", ".plist"))
CONFIG_NAMES = frozenset(("Makefile", "Dockerfile", ".gitignore", ".gitattributes", ".editorconfig",
                          ".dockerignore", ".npmrc", ".nvmrc", "Procfile", "Justfile", "justfile"))
ASSET_KINDS = {
    "image": (".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".ico", ".bmp", ".avif"),
    "font": (".woff", ".woff2", ".ttf", ".otf", ".eot"),
    "audio": (".mp3", ".wav", ".ogg", ".flac", ".m4a", ".aac"),
    "video": (".mp4", ".webm", ".mov", ".avi", ".mkv"),
    "copy": (".md", ".rst", ".txt"),
}
FINGERPRINT_ROLES = ("source", "test")
POLICY_OMISSIONS = ("vendor",)
MAX_IDENTIFIERS = 2_000_000
MAX_SHINGLES = 4_000_000
MAX_FINGERPRINT_BYTES = 1 << 26
MAX_TOKEN_TEXT = 256 * MB


def scrub(text: str) -> str:
    return _URL_CREDENTIALS.sub(lambda m: m.group("scheme"), text)


def _check_text(text: str) -> None:
    if not text or text != text.strip():
        raise BadSource("empty source or surrounding spaces")


def parse(text: str, ref: str | None) -> acquire.Source:
    _check_text(text)
    local = Path(os.path.expanduser(text))
    if local.exists():
        return _local(text, local, ref)
    return _git_source(text, ref)


def _local_kind(local: Path) -> str:
    if local.is_dir():
        return "local"
    if local.is_file() and local.name.lower().endswith(ARCHIVE_SUFFIXES):
        return "archive"
    raise BadSource(f"{evidence.escape(str(local))!r} exists but is not a folder or a supported archive")


def _local(text: str, local: Path, ref: str | None) -> acquire.Source:
    if ref:
        raise BadSource("--ref applies to a git URL only")
    return acquire.Source(_local_kind(local), text, path=local.resolve())


def _git_source(text: str, ref: str | None) -> acquire.Source:
    if not (_URL_FORM.match(text) or _SCP_FORM.match(text)):
        raise BadSource(f"unknown source {evidence.escape(scrub(text))!r}")
    return acquire.Source("git", scrub(text), url=text, ref=acquire._check_ref(ref) if ref else None)


FETCH_ARGS = ("fetch", "--depth", "1", "--no-tags", "--no-recurse-submodules", "--quiet")
RAW_COMMIT = re.compile(r"[0-9a-fA-F]{40}|[0-9a-fA-F]{64}")
GIT_TIMEOUT = 600
POLL_SECONDS = 0.2
EXIT_SECONDS = 5
GIT_ISOLATION = {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_ATTR_NOSYSTEM": "1"}
LINK_TEXT_MAX = 4096
TREE_RECORD_MAX = 64 * 1024
CHUNK = 65536
MODE_LINK, MODE_GITLINK, FILE_MODES = "120000", "160000", ("100644", "100755")


class _Git:
    def __init__(self, src: acquire.Source, work: Path) -> None:
        self.cfg = [*acquire._git_config(src.url.startswith("file://")), "-c", "maintenance.auto=false"]
        self.repo = work / "repo"
        home = work / "home"
        self.template = work / "template"
        home.mkdir(parents=True)
        self.template.mkdir()
        self.env = {**acquire._git_env(), **GIT_ISOLATION, "HOME": str(home), "XDG_CONFIG_HOME": str(home)}

    def argv(self, args: list[str]) -> list[str]:
        return ["git", *self.cfg, *args]

    def run(self, args: list[str]) -> bytes:
        r = subprocess.run(self.argv(args), cwd=self.repo, env=self.env, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=GIT_TIMEOUT)
        if r.returncode != 0:
            raise BadSource(scrub(f"git {args[0]} failed: {evidence.escape(os.fsdecode(r.stderr).strip())}"))
        return r.stdout


def _size(path: Path) -> int:
    try:
        return path.lstat().st_size
    except FileNotFoundError:
        return 0


def _used_bytes(root: Path) -> int:
    return sum(_size(p) for p in root.rglob("*")) if root.exists() else 0


def _over(watch: Path, cap: int, deadline: float) -> bool:
    return _used_bytes(watch) > cap or time.monotonic() > deadline


def _stop_group(proc: subprocess.Popen) -> None:
    try:
        os.killpg(proc.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    except PermissionError as refused:
        try:
            proc.wait(timeout=EXIT_SECONDS)
        except subprocess.TimeoutExpired:
            raise refused from None
    proc.wait()


def _wait_capped(proc: subprocess.Popen, watch: Path, cap: int) -> None:
    deadline = time.monotonic() + GIT_TIMEOUT
    while proc.poll() is None and not _over(watch, cap, deadline):
        time.sleep(POLL_SECONDS)
    stopped = proc.poll() is None
    _stop_group(proc)
    if stopped or proc.returncode == -signal.SIGXFSZ or _used_bytes(watch) > cap:
        raise Refused("ACQ-04", f"git transfer over {cap} bytes or {GIT_TIMEOUT} seconds")


def _file_limit(cap: int):
    def limit() -> None:
        resource.setrlimit(resource.RLIMIT_FSIZE, (cap + 1, cap + 1))
    return limit


def _transfer(git: _Git, args: list[str], cwd: Path | None, cap: int) -> None:
    with tempfile.TemporaryFile() as err:
        proc = subprocess.Popen(git.argv(args), cwd=cwd, env=git.env, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=err, process_group=0, preexec_fn=_file_limit(cap))
        _wait_capped(proc, git.repo, cap)
        if proc.returncode != 0:
            err.seek(0)
            detail = evidence.escape(os.fsdecode(err.read(CHUNK)).strip())
            raise BadSource(scrub(f"git {args[0]} failed: {detail}"))


def _object_format(src: acquire.Source, git: _Git) -> str:
    lines = git.run(["ls-remote", "--", src.url, "HEAD", *([src.ref] if src.ref else [])]).splitlines()
    ids = [line.split(b"\t", 1)[0].strip() for line in lines]
    return "sha256" if any(len(i) == 64 for i in ids) else "sha1"


def _fetch(src: acquire.Source, git: _Git, cap: int) -> None:
    try:
        _transfer(git, [*FETCH_ARGS, "--", src.url, src.ref or "HEAD"], git.repo, cap)
    except BadSource as e:
        if src.ref and RAW_COMMIT.fullmatch(src.ref):
            raise BadSource("a raw commit ID is not supported for a remote with no commit on HEAD; "
                            f"use a branch or tag name; {e}") from None
        raise


def clone(src: acquire.Source, git: _Git, cap: int) -> str:
    git.repo.mkdir()
    git.run(["init", "--quiet", f"--template={git.template}", f"--object-format={_object_format(src, git)}"])
    _fetch(src, git, cap)
    return git.run(["rev-parse", "--verify", "FETCH_HEAD^{commit}"]).decode("ascii").strip()


class TreeEntry(NamedTuple):
    mode: str
    sha: str
    size: int
    path: str


def _tree_entry(raw: bytes) -> TreeEntry:
    head, _, name = raw.partition(b"\t")
    mode, _kind, sha, size = head.decode("ascii").split()
    return TreeEntry(mode, sha, int(size) if size.isdigit() else 0, os.fsdecode(name))


def _records(stream):
    pending = b""
    while chunk := stream.read(CHUNK):
        *done, pending = (pending + chunk).split(b"\0")
        if len(pending) > TREE_RECORD_MAX:
            raise Refused("ACQ-01", "a git tree record is too long")
        yield from (raw for raw in done if raw)
    if pending:
        yield pending


def _ls_tree(git: _Git, commit: str) -> subprocess.Popen:
    return subprocess.Popen(git.argv(["ls-tree", "-r", "-l", "-z", "--full-tree", commit]), cwd=git.repo,
                            env=git.env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                            process_group=0)


def _expire(proc: subprocess.Popen, expired: threading.Event) -> None:
    expired.set()
    _stop_group(proc)


@contextmanager
def _deadline(proc: subprocess.Popen, what: str):
    expired = threading.Event()
    timer = threading.Timer(GIT_TIMEOUT, _expire, (proc, expired))
    timer.start()
    try:
        yield
    finally:
        timer.cancel()
        if expired.is_set():
            raise Refused("ACQ-04", f"git {what} over {GIT_TIMEOUT} seconds")


def _reap(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        proc.kill()
        proc.wait()
    proc.stdout.close()


def tree_entries(git: _Git, commit: str, caps: Caps) -> list[TreeEntry]:
    proc = _ls_tree(git, commit)
    try:
        with _deadline(proc, "ls-tree"):
            admitted = admit_tree(map(_tree_entry, _records(proc.stdout)), caps)
            proc.wait()
    finally:
        _reap(proc)
    if proc.returncode != 0:
        raise BadSource(f"git ls-tree failed with exit code {proc.returncode}")
    return admitted


def _safe_rel(rel: str) -> str:
    parts = PurePosixPath(rel).parts
    if not parts or rel.startswith("/") or ".." in parts or ".git" in parts:
        raise Refused("ACQ-01", "an unsafe path in the git tree", rel)
    return rel


def _admit_entry(e: TreeEntry, budget) -> TreeEntry:
    _safe_rel(e.path)
    if e.mode in FILE_MODES:
        budget.file(e.path, e.size)
    elif e.mode in (MODE_LINK, MODE_GITLINK):
        budget.path(e.path)
    else:
        raise Refused("ACQ-01", f"an unknown git mode {e.mode}", e.path)
    return e


def admit_tree(entries, caps: Caps) -> list[TreeEntry]:
    budget = acquire._Budget(caps)
    return [_admit_entry(e, budget) for e in entries]


def _blob_size(header: list[bytes], rel: str) -> int:
    if len(header) != 3 or header[1] != b"blob" or not header[2].isdigit():
        raise Refused("ACQ-01", "a git object cannot be read", rel)
    return int(header[2])


class _Blobs:
    def __init__(self, git: _Git) -> None:
        self.proc = subprocess.Popen(git.argv(["cat-file", "--batch"]), cwd=git.repo, env=git.env,
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                     process_group=0)

    def _open(self, e: TreeEntry, limit: int) -> int:
        self.proc.stdin.write(f"{e.sha}\n".encode("ascii"))
        self.proc.stdin.flush()
        size = _blob_size(self.proc.stdout.readline().split(), e.path)
        if size > limit:
            raise Refused("ACQ-04", f"file over {limit} bytes", e.path)
        return size

    def copy(self, e: TreeEntry, limit: int, out) -> None:
        left = self._open(e, limit)
        while left:
            chunk = self.proc.stdout.read(min(CHUNK, left))
            if not chunk:
                raise Refused("ACQ-01", "a git object ends early", e.path)
            out.write(chunk)
            left -= len(chunk)
        self.proc.stdout.read(1)

    def text(self, e: TreeEntry) -> str:
        sink = io.BytesIO()
        self.copy(e, LINK_TEXT_MAX, sink)
        return os.fsdecode(sink.getvalue())

    def close(self) -> None:
        self.proc.stdin.close()
        self.proc.kill()
        self.proc.wait()


def _write_blob(blobs: _Blobs, e: TreeEntry, q: Path, caps: Caps) -> None:
    target = q / PurePosixPath(e.path)
    target.parent.mkdir(parents=True, exist_ok=True)
    with open(target, "xb") as out:
        blobs.copy(e, caps.file_bytes, out)
    os.chmod(target, 0o644)


class Fetched(NamedTuple):
    skipped: Skipped
    commit: str | None = None
    archive_sha256: str | None = None
    gitlinks: tuple[tuple[str, str], ...] = ()


def _place(blobs: _Blobs, e: TreeEntry, q: Path, caps: Caps, skipped: Skipped) -> tuple[str, str] | None:
    if e.mode == MODE_LINK:
        skipped.items.append(("ACQ-02", e.path, blobs.text(e)))
    elif e.mode == MODE_GITLINK:
        (q / PurePosixPath(e.path)).mkdir(parents=True, exist_ok=True)
        return e.path, e.sha
    else:
        _write_blob(blobs, e, q, caps)
    return None


def _place_all(git: _Git, entries: list[TreeEntry], q: Path, caps: Caps, skipped: Skipped) -> tuple:
    blobs = _Blobs(git)
    try:
        with _deadline(blobs.proc, "cat-file"):
            return tuple(sorted(filter(None, (_place(blobs, e, q, caps, skipped) for e in entries))))
    finally:
        blobs.close()


def materialize(git: _Git, entries: list[TreeEntry], q: Path, caps: Caps, commit: str | None = None) -> Fetched:
    skipped = Skipped()
    return Fetched(skipped, commit, None, _place_all(git, entries, q, caps, skipped))


def _fetch_git(src: acquire.Source, q: Path, staging: Path, caps: Caps) -> Fetched:
    git = _Git(src, staging)
    commit = clone(src, git, caps.total_bytes)
    entries = tree_entries(git, commit, caps)
    q.mkdir()
    return materialize(git, entries, q, caps, commit)


class _LocalCopy:
    def __init__(self, dest: Path, caps: Caps) -> None:
        self.dest, self.caps = dest, caps
        self.budget = acquire._Budget(caps)
        self.written = 0
        self.skipped = Skipped()

    def walk(self, d: Path, rel: PurePosixPath) -> None:
        with os.scandir(d) as it:
            names = sorted(e.name for e in it)
        for name in names:
            self.visit(d / name, rel / name)

    def visit(self, path: Path, rel: PurePosixPath) -> None:
        st = os.lstat(path)
        if stat.S_ISLNK(st.st_mode):
            self.skipped.items.append(("ACQ-02", rel.as_posix(), os.readlink(path)))
        elif stat.S_ISDIR(st.st_mode):
            self.folder(path, rel)
        elif stat.S_ISREG(st.st_mode):
            self.file(path, rel, st)
        else:
            self.skipped.items.append(("ACQ-03", rel.as_posix(), acquire._kind(st.st_mode)))

    def folder(self, path: Path, rel: PurePosixPath) -> None:
        if rel.name == ".git":
            return
        self.budget.path(rel.as_posix())
        (self.dest / rel).mkdir()
        self.walk(path, rel)

    def file(self, path: Path, rel: PurePosixPath, st: os.stat_result) -> None:
        self.budget.file(rel.as_posix(), st.st_size)
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as fin:
            _same_file(os.fstat(fin.fileno()), st, rel.as_posix())
            limit = min(self.caps.file_bytes, self.caps.total_bytes - self.written)
            with open(self.dest / rel, "xb") as fout:
                self.written += acquire._stream(fin, fout, limit, rel.as_posix())
        os.chmod(self.dest / rel, 0o644)


def _same_file(opened: os.stat_result, seen: os.stat_result, rel: str) -> None:
    if not stat.S_ISREG(opened.st_mode) or (opened.st_dev, opened.st_ino) != (seen.st_dev, seen.st_ino):
        raise Refused("ACQ-01", "a file changed during acquisition", rel)


def copy_local(root: Path, dest: Path, caps: Caps) -> Skipped:
    copier = _LocalCopy(dest, caps)
    copier.walk(root, PurePosixPath())
    return copier.skipped


def _fetch_local(src: acquire.Source, q: Path, staging: Path, caps: Caps) -> Fetched:
    q.mkdir()
    return Fetched(copy_local(src.path, q, caps))


def _copy_hashed(fin, fout, limit: int) -> str:
    digest, total = hashlib.sha256(), 0
    while chunk := fin.read(CHUNK):
        total += len(chunk)
        if total > limit:
            raise Refused("ACQ-04", f"archive over {limit} bytes")
        digest.update(chunk)
        fout.write(chunk)
    return digest.hexdigest()


def hold_archive(archive: Path, held: Path, caps: Caps) -> str:
    fd = os.open(archive, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as fin, open(held, "xb") as fout:
        if not stat.S_ISREG(os.fstat(fin.fileno()).st_mode):
            raise Refused("ACQ-01", "the archive is not a regular file")
        return _copy_hashed(fin, fout, archive_allowance(caps))


def _fetch_archive(src: acquire.Source, q: Path, staging: Path, caps: Caps) -> Fetched:
    held = q.parent / ".input"
    held.mkdir()
    try:
        sha = hold_archive(src.path, held / src.path.name, caps)
        staging.mkdir()
        extract_archive(held / src.path.name, staging, caps)
    finally:
        shutil.rmtree(held, ignore_errors=True)
    os.replace(staging, q)
    return Fetched(Skipped(), None, sha)


FETCHERS = {"git": _fetch_git, "local": _fetch_local, "archive": _fetch_archive}


def _remove_staging(staging: Path) -> None:
    if staging.exists():
        acquire.make_writable(staging)
        shutil.rmtree(staging, ignore_errors=True)


def fetch(src: acquire.Source, quarantine: Path, caps: Caps) -> Fetched:
    staging = quarantine / ".staging"
    try:
        return FETCHERS[src.kind](src, quarantine / "src", staging, caps)
    finally:
        _remove_staging(staging)


BLOCK = 512
META_TYPES = frozenset((b"x", b"g", b"L", b"K"))
DATA_TYPES = frozenset((b"0", b"\0", b"7", b"S"))
META_MAX = 1024 * 1024
ENTRY_OVERHEAD = 3 * BLOCK
DECODERS = ((b"\x1f\x8b", gzip.GzipFile), (b"BZh", bz2.BZ2File), (b"\xfd7zXZ\x00", lzma.LZMAFile))
ZIP_END, ZIP64_LOCATOR, ZIP64_END = b"PK\x05\x06", b"PK\x06\x07", b"PK\x06\x06"
ZIP_CENTRAL, ZIP_RECORD, ZIP_LENGTHS = b"PK\x01\x02", 46, (28, 30, 32)
ZIP_TAIL = 65557
ZIP64_LOCATOR_SIZE, ZIP64_RECORD_SIZE = 20, 56
ZIP64_TRAILER = ZIP64_LOCATOR_SIZE + ZIP64_RECORD_SIZE
ZIP_STREAM_ERRORS = (zlib.error, lzma.LZMAError, EOFError)
ZIP_METHODS = frozenset((zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED, zipfile.ZIP_BZIP2, zipfile.ZIP_LZMA))


def archive_allowance(caps: Caps) -> int:
    return caps.total_bytes + caps.files * ENTRY_OVERHEAD + META_MAX


def _check_input(archive: Path, caps: Caps) -> int:
    size = archive.stat().st_size
    if size > archive_allowance(caps):
        raise Refused("ACQ-04", f"archive over {archive_allowance(caps)} bytes")
    return size


def extract_archive(archive: Path, dest: Path, caps: Caps) -> None:
    _check_input(archive, caps)
    if archive.name.lower().endswith(".zip"):
        _extract_zip(archive, dest, caps)
    else:
        _extract_tar(archive, dest, caps)


def _zip_tail(f) -> tuple[bytes, int]:
    size = f.seek(0, os.SEEK_END)
    start = max(0, size - ZIP_TAIL)
    f.seek(start)
    return f.read(), start


class ZipDirectory(NamedTuple):
    entries: int
    size: int
    offset: int


def _number(raw: bytes, start: int, end: int) -> int:
    return int.from_bytes(raw[start:end], "little")


def _zip64_directory(f, end_at: int) -> ZipDirectory | None:
    f.seek(max(0, end_at - ZIP64_LOCATOR_SIZE))
    if not f.read(ZIP64_LOCATOR_SIZE).startswith(ZIP64_LOCATOR):
        return None
    f.seek(max(0, end_at - ZIP64_TRAILER))
    record = f.read(ZIP64_RECORD_SIZE)
    if not record.startswith(ZIP64_END):
        raise Refused("ACQ-01", "not a readable zip archive (no zip64 end record)")
    return ZipDirectory(_number(record, 32, 40), _number(record, 40, 48), _number(record, 48, 56))


def _end_record(tail: bytes, at: int) -> ZipDirectory:
    if at < 0 or len(tail) < at + 22:
        raise Refused("ACQ-01", "not a readable zip archive (no end record)")
    return ZipDirectory(_number(tail, at + 10, at + 12), _number(tail, at + 12, at + 16),
                        _number(tail, at + 16, at + 20))


def _is_zip64(found: ZipDirectory) -> bool:
    return found.entries == 0xFFFF or 0xFFFFFFFF in (found.size, found.offset)


def _physical(found: ZipDirectory, directory_end: int) -> ZipDirectory:
    start = directory_end - found.size
    if start < found.offset:
        raise Refused("ACQ-01", "not a readable zip archive (the central directory does not fit before its end)")
    return found._replace(offset=start)


def _zip_directory(f) -> ZipDirectory:
    tail, start = _zip_tail(f)
    at = tail.rfind(ZIP_END)
    found = _end_record(tail, at)
    wide = _zip64_directory(f, start + at)
    if wide is not None:
        return _physical(wide, start + at - ZIP64_TRAILER)
    if _is_zip64(found):
        raise Refused("ACQ-01", "not a readable zip archive (no zip64 locator)")
    return _physical(found, start + at)


def _skip_central_record(f) -> int:
    head = f.read(ZIP_RECORD)
    if len(head) < ZIP_RECORD or not head.startswith(ZIP_CENTRAL):
        raise Refused("ACQ-01", "not a readable zip archive (a broken central directory)")
    skip = sum(_number(head, i, i + 2) for i in ZIP_LENGTHS)
    f.seek(skip, os.SEEK_CUR)
    return ZIP_RECORD + skip


def _count_central_records(f, found: ZipDirectory, caps: Caps) -> None:
    f.seek(found.offset)
    left, count = found.size, 0
    while left > 0:
        count += 1
        _check_entry_count(count, caps)
        left -= _skip_central_record(f)


def check_zip_directory(archive: Path, caps: Caps) -> None:
    with open(archive, "rb") as f:
        found = _zip_directory(f)
        _check_entry_count(found.entries, caps)
        _count_central_records(f, found, caps)


def _check_zip_entries(zf: zipfile.ZipFile, caps: Caps) -> list[str]:
    infos = zf.infolist()
    _check_entry_count(len(infos), caps)
    for info in infos:
        _check_zip_info(info)
    return [i.filename.replace("\\", "/").rstrip("/") for i in infos if i.is_dir()]


def _check_zip_info(info: zipfile.ZipInfo) -> None:
    if info.flag_bits & 1:
        raise Refused("ACQ-01", "an encrypted entry", info.filename)
    if info.compress_type not in ZIP_METHODS:
        raise Refused("ACQ-01", f"an unsupported compression method {info.compress_type}", info.filename)


def _check_entry_count(count: int, caps: Caps) -> None:
    if count > caps.files:
        raise Refused("ACQ-04", f"more than {caps.files} entries")


def _zip_folders(archive: Path, caps: Caps) -> list[str]:
    try:
        with zipfile.ZipFile(archive) as zf:
            return _check_zip_entries(zf, caps)
    except (zipfile.BadZipFile, OSError) as e:
        raise Refused("ACQ-01", f"not a readable zip archive ({type(e).__name__})") from None


def _decompress_zip(archive: Path, dest: Path, caps: Caps) -> None:
    try:
        acquire.extract(archive, dest, caps)
    except ZIP_STREAM_ERRORS as e:
        raise Refused("ACQ-01", f"a zip entry cannot be decompressed ({type(e).__name__})") from None


def _extract_zip(archive: Path, dest: Path, caps: Caps) -> None:
    check_zip_directory(archive, caps)
    folders = _zip_folders(archive, caps)
    _decompress_zip(archive, dest, caps)
    for name in folders:
        (dest / PurePosixPath(name)).mkdir(parents=True, exist_ok=True)


class _Capped:
    def __init__(self, raw, limit: int) -> None:
        self.raw, self.left, self.limit = raw, limit, limit

    def read(self, size: int) -> bytes:
        data = self.raw.read(size)
        self.left -= len(data)
        if self.left < 0:
            raise Refused("ACQ-04", f"decoded archive over {self.limit} bytes")
        return data


@contextmanager
def _decoded(archive: Path, caps: Caps):
    with open(archive, "rb") as raw:
        magic = raw.read(6)
        raw.seek(0)
        decoder = next((d for m, d in DECODERS if magic.startswith(m)), None)
        stream = decoder(fileobj=raw) if decoder else raw
        with stream:
            yield _Capped(stream, archive_allowance(caps))


def _header_size(field: bytes) -> int:
    if field[0] & 0x80:
        return int.from_bytes(field[1:], "big")
    try:
        return int(field.strip(b"\0 ") or b"0", 8)
    except ValueError:
        raise Refused("ACQ-01", "not a readable tar archive (bad size field)") from None


def _skip(stream, count: int) -> None:
    while count > 0:
        chunk = stream.read(min(CHUNK, count))
        if not chunk:
            raise Refused("ACQ-01", "not a readable tar archive (it ends early)")
        count -= len(chunk)


def _metadata_size(size: int) -> int:
    if size > META_MAX:
        raise Refused("ACQ-04", f"a tar metadata entry over {META_MAX} bytes")
    return size


def metadata_budget(caps: Caps) -> int:
    return META_MAX + caps.files * ENTRY_OVERHEAD


class _HeaderCount:
    def __init__(self, caps: Caps) -> None:
        self.caps, self.entries, self.metadata = caps, 0, 0

    def _charge_metadata(self, size: int) -> int:
        self.metadata += _metadata_size(size)
        if self.metadata > metadata_budget(self.caps):
            raise Refused("ACQ-04", f"tar metadata entries over {metadata_budget(self.caps)} bytes in total")
        return size

    def charge(self, kind: bytes, size: int) -> int:
        if kind in META_TYPES:
            return self._charge_metadata(size)
        self.entries += 1
        _check_entry_count(self.entries, self.caps)
        return size if kind in DATA_TYPES else 0


def scan_tar_headers(stream, caps: Caps) -> None:
    count = _HeaderCount(caps)
    while True:
        block = stream.read(BLOCK)
        if len(block) < BLOCK or not block.strip(b"\0"):
            return
        data = count.charge(block[156:157], _header_size(block[124:136]))
        _skip(stream, -(-data // BLOCK) * BLOCK)


def _extract_tar(archive: Path, dest: Path, caps: Caps) -> None:
    try:
        with _decoded(archive, caps) as stream:
            scan_tar_headers(stream, caps)
        with _decoded(archive, caps) as stream, tarfile.open(fileobj=stream, mode="r|") as tf:
            _check_ratio(extract_tar(tf, dest, caps), archive.stat().st_size)
    except (tarfile.TarError, EOFError, OSError, zlib.error, lzma.LZMAError) as e:
        raise Refused("ACQ-01", f"not a readable tar archive ({type(e).__name__})") from None


def _tar_name(member: tarfile.TarInfo) -> str:
    name = member.name.replace("\\", "/")
    if name.startswith("/") or re.match(r"^[A-Za-z]:", name):
        raise Refused("ACQ-01", "absolute path or drive letter in an entry", member.name)
    parts = [p for p in name.split("/") if p not in ("", ".")]
    if ".." in parts:
        raise Refused("ACQ-01", "a '..' segment in an entry", member.name)
    return "/".join(parts)


def _admit(member: tarfile.TarInfo, budget) -> str:
    name = _tar_name(member)
    if not (member.isreg() or member.isdir()):
        raise Refused("ACQ-01", "a link or special-file entry", member.name)
    if name:
        budget.file(name, member.size if member.isreg() else 0)
    return name


def _check_ratio(total: int, archive_bytes: int) -> None:
    if total > acquire.RATIO_MIN_SIZE and total > acquire.RATIO_LIMIT * max(archive_bytes, 1):
        raise Refused("ACQ-01", f"compression ratio over {acquire.RATIO_LIMIT}:1")


def extract_tar(tf: tarfile.TarFile, dest: Path, caps: Caps) -> int:
    budget = acquire._Budget(caps)
    for member in tf:
        name = _admit(member, budget)
        if member.isdir():
            (dest / PurePosixPath(name)).mkdir(parents=True, exist_ok=True)
        elif name:
            _extract_member(tf, member, dest / PurePosixPath(name), caps)
    return budget.bytes


def _extract_member(tf: tarfile.TarFile, member: tarfile.TarInfo, target: Path, caps: Caps) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    fin = tf.extractfile(member)
    if fin is None:
        raise Refused("ACQ-01", "an entry cannot be extracted", member.name)
    with fin, open(target, "xb") as fout:
        acquire._stream(fin, fout, min(caps.file_bytes, member.size), member.name)
    os.chmod(target, 0o644)


def _lower_name(rel: str) -> str:
    return PurePosixPath(rel).name.lower()


def _in_licence_dir(path: PurePosixPath) -> bool:
    return path.suffix.lower() not in CODE_LANGS and any(p.lower() in LICENCE_DIRS for p in path.parts[:-1])


def _named(rel: str, prefixes: tuple[str, ...]) -> bool:
    return _lower_name(rel).startswith(prefixes) and PurePosixPath(rel).suffix.lower() not in CODE_LANGS


def is_licence(rel: str) -> bool:
    return _named(rel, LICENCE_PREFIXES) or _in_licence_dir(PurePosixPath(rel))


def is_notice(rel: str) -> bool:
    return _named(rel, NOTICE_PREFIXES)


def is_manifest(rel: str) -> bool:
    name = PurePosixPath(rel).name
    return name in MANIFEST_NAMES or name.endswith(MANIFEST_SUFFIXES)


def language(rel: str) -> str:
    suffix = PurePosixPath(rel).suffix.lower()
    return CODE_LANGS.get(suffix) or DATA_LANGS.get(suffix) or "other"


def asset_kind(rel: str) -> str | None:
    suffix = PurePosixPath(rel).suffix.lower()
    return next((kind for kind, suffixes in ASSET_KINDS.items() if suffix in suffixes), None)


def _is_vendor(path: PurePosixPath) -> bool:
    return any(p in VENDOR_DIRS for p in path.parts[:-1])


def _is_generated(path: PurePosixPath) -> bool:
    return (any(p in GENERATED_DIRS for p in path.parts[:-1]) or path.name in GENERATED_NAMES
            or path.name.lower().endswith(GENERATED_SUFFIXES))


def _is_package_file(path: PurePosixPath) -> bool:
    rel = path.as_posix()
    return is_licence(rel) or is_notice(rel) or is_manifest(rel)


def _is_test(path: PurePosixPath) -> bool:
    return any(p in TEST_DIRS for p in path.parts[:-1]) or bool(TEST_NAME.search(path.name))


def _is_code(path: PurePosixPath) -> bool:
    return path.suffix.lower() in CODE_LANGS


def _is_config(path: PurePosixPath) -> bool:
    return path.suffix.lower() in CONFIG_SUFFIXES or path.name in CONFIG_NAMES


def _is_asset(path: PurePosixPath) -> bool:
    return asset_kind(path.as_posix()) is not None


ROLE_RULES = (
    ("vendor", _is_vendor),
    ("generated", _is_generated),
    ("manifest", _is_package_file),
    ("test", _is_test),
    ("source", _is_code),
    ("config", _is_config),
    ("asset", _is_asset),
)


def role(rel: str) -> str:
    path = PurePosixPath(rel)
    return next((name for name, matches in ROLE_RULES if matches(path)), "unknown")


def walk(root: Path):
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames.sort()
        rel_dir = Path(dirpath).relative_to(root).as_posix()
        if rel_dir != ".":
            yield "d", rel_dir, Path(dirpath)
        for name in sorted(filenames):
            path = Path(dirpath) / name
            if not path.is_symlink():
                yield "f", path.relative_to(root).as_posix(), path


def tree_digest(entries: list[tuple[str, str, str]]) -> str:
    ordered = sorted(entries, key=lambda e: e[1].encode("utf-8", "surrogateescape"))
    h = hashlib.sha256()
    for kind, rel, payload in ordered:
        h.update(f"{kind}\0{rel}\0{payload}\n".encode("utf-8", "surrogateescape"))
    return h.hexdigest()


def _skipped_entry(rule: str, rel: str, detail: str) -> tuple[str, str, str]:
    kind = "l" if rule == "ACQ-02" else "x"
    return kind, rel, hashlib.sha256(detail.encode("utf-8", "surrogateescape")).hexdigest()


class Fingerprints:
    def __init__(self) -> None:
        self.identifiers: set[str] = set()
        self.shingles: set[str] = set()
        self.fingerprinted: list[str] = []
        self.omitted: list[dict] = []
        self.truncated = False
        self.size = 0
        self.text = 0

    def _fill(self, target: set[str], items, limit: int) -> None:
        for item in items:
            if item in target:
                continue
            size = len(item.encode())
            if len(target) >= limit or self.size + size > MAX_FINGERPRINT_BYTES:
                self.truncated = True
                return
            target.add(item)
            self.size += size

    def _admit_text(self, rel: str, text: str) -> None:
        self.text += len(text.encode())
        if self.text > MAX_TOKEN_TEXT:
            raise Refused("ACQ-04", f"the code to fingerprint is over {MAX_TOKEN_TEXT} bytes", rel)

    def add(self, rel: str, text: str, size: int) -> bool:
        from . import gate2
        if size > gate2.REFERENCE_LIMIT:
            self.omit(rel, "over_reference_limit")
            return False
        self._add(rel, text.encode("utf-8", "replace").decode("utf-8"))
        return True

    def _add(self, rel: str, text: str) -> None:
        self._admit_text(rel, text)
        self.fingerprinted.append(rel)
        names = (n for n in index.IDENT_RE.finditer(text) if index.is_distinctive(n.group()))
        self._fill(self.identifiers, (n.group() for n in names), MAX_IDENTIFIERS)
        self._fill(self.shingles, index.shingles(text), MAX_SHINGLES)

    def omit(self, rel: str, reason: str) -> None:
        self.omitted.append({"path": evidence.escape(rel), "reason": reason})

    def coverage(self) -> dict:
        gaps = [o for o in self.omitted if o["reason"] not in POLICY_OMISSIONS]
        return {"complete": not gaps and not self.truncated, "truncated": self.truncated,
                "fingerprinted": sorted(evidence.escape(p) for p in self.fingerprinted),
                "omitted": sorted(self.omitted, key=itemgetter("path"))}

    def as_json(self) -> dict:
        return {"shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
                "identifiers": sorted(self.identifiers), "shingles": sorted(self.shingles),
                "coverage": self.coverage()}


def read_text(path: Path, limit: int) -> str | None:
    with open(path, "rb") as f:
        data = f.read(limit + 1)
    if len(data) > limit or b"\0" in data[:8192]:
        return None
    return data.decode("utf-8", errors="replace")


def file_entry(rel: str, path: Path, read_cap: int) -> dict:
    size = path.stat().st_size
    sha = acquire.sha256_file(path) if size <= read_cap else None
    return {"path": rel, "bytes": size, "sha256": sha, "language": language(rel), "role": role(rel)}


def _print_policy(item: dict) -> str | None:
    if item["role"] in POLICY_OMISSIONS:
        return item["role"] if _is_code(PurePosixPath(item["path"])) else ""
    if item["role"] in FINGERPRINT_ROLES or _is_code(PurePosixPath(item["path"])):
        return None
    return ""


class TreeScan:
    def __init__(self, read_cap: int) -> None:
        self.read_cap = read_cap
        self.dirs: list[str] = []
        self.files: list[dict] = []
        self.prints = Fingerprints()
        self.quiet: dict[str, tuple[Path, dict]] = {}

    def visit(self, kind: str, rel: str, path: Path) -> None:
        if kind == "d":
            self.dirs.append(rel)
        else:
            self.file(rel, path)

    def file(self, rel: str, path: Path) -> None:
        item = file_entry(rel, path, self.read_cap)
        self.files.append(item)
        reason = _print_policy(item)
        if reason is None:
            self.fingerprint(rel, path, item)
        elif reason:
            self.prints.omit(rel, reason)
        else:
            self.quiet[rel] = path, item

    def runnable(self, targets: set[str], broken: list[str]) -> None:
        for rel in sorted(targets & self.quiet.keys()):
            self.fingerprint(rel, *self.quiet[rel])
        for rel in broken:
            self.prints.omit(rel, "entry_manifest_unread")

    def fingerprint(self, rel: str, path: Path, item: dict) -> None:
        text = read_text(path, self.read_cap) if item["sha256"] is not None else None
        if text is None:
            self.prints.omit(rel, "unread")
        else:
            self.prints.add(rel, text, item["bytes"])

    def unread(self) -> list[str]:
        return sorted(f["path"] for f in self.files if f["sha256"] is None)

    def digest_entries(self, skipped: Skipped) -> list[tuple[str, str, str]]:
        return ([("d", rel, "") for rel in self.dirs] + [("f", f["path"], f["sha256"]) for f in self.files]
                + [_skipped_entry(*s) for s in skipped.items])


def coverage(unread: list[str], skipped: Skipped, submodules: list[str], errors: list[dict]) -> dict:
    return {"complete": not unread and not submodules and not errors, "unread": unread, "submodules": submodules,
            "skipped": [{"rule": r, "path": evidence.escape(p)} for r, p, _ in skipped.items],
            "manifest_errors": errors}


def _no_entity(*_args) -> None:
    raise ValueError("the manifest declares an XML entity")


def xml_document(text: str) -> dict:
    parser = expat.ParserCreate()
    parser.EntityDeclHandler = _no_entity
    try:
        parser.Parse(text, True)
    except expat.ExpatError as e:
        raise ValueError(str(e)) from None
    return {}


STRUCTURED_MANIFESTS = {"package.json": json.loads, "composer.json": json.loads,
                        "pyproject.toml": tomllib.loads, "Cargo.toml": tomllib.loads, "pom.xml": xml_document}
XML_SUFFIXES = (".csproj",)


def _parser(rel: str):
    name = PurePosixPath(rel).name
    return xml_document if name.endswith(XML_SUFFIXES) else STRUCTURED_MANIFESTS.get(name)


def _manifest_error(root: Path, item: dict, read_cap: int) -> str | None:
    parse = _parser(item["path"])
    text = read_text(root / item["path"], read_cap) if item["sha256"] is not None else None
    if text is None:
        return "the manifest is not read: it is over the read cap or binary"
    try:
        data = parse(text) if parse else {}
        app_scan.require_shallow(data)
    except (ValueError, RecursionError):
        return "the manifest does not parse"
    return None if isinstance(data, dict) else "the manifest is not an object"


def manifest_errors(root: Path, files: list[dict], read_cap: int) -> list[dict]:
    rows = ((f["path"], _manifest_error(root, f, read_cap)) for f in files if is_manifest(f["path"]))
    return [{"path": evidence.escape(rel), "reason": reason} for rel, reason in sorted(rows) if reason]


def _module_path(raw: str) -> str | None:
    path = PurePosixPath(raw.strip().strip("\"'"))
    parts = [p for p in path.parts if p != "."]
    if not parts or path.is_absolute() or ".." in parts:
        return None
    return "/".join(parts)


def _holds_file(folder: str, paths: list[str]) -> bool:
    return any(p == folder or p.startswith(folder + "/") for p in paths)


def _named_modules(root: Path, scan: TreeScan, paths: list[str], gitlinks: tuple[tuple[str, str], ...]) -> set:
    text = read_text(root / ".gitmodules", scan.read_cap) if ".gitmodules" in paths else None
    return {_module_path(m) for m in GITMODULE_PATH.findall(text or "")} | {rel for rel, _ in gitlinks}


def _empty_submodules(root: Path, scan: TreeScan, gitlinks: tuple[tuple[str, str], ...]) -> list[str]:
    paths = [f["path"] for f in scan.files]
    named = _named_modules(root, scan, paths, gitlinks)
    return sorted(evidence.escape(m) for m in named if m and not _holds_file(m, paths))


def _tree_sha(scan: TreeScan, skipped: Skipped, gitlinks: tuple[tuple[str, str], ...]) -> str | None:
    if scan.unread():
        return None
    return tree_digest(scan.digest_entries(skipped) + [("g", rel, sha) for rel, sha in gitlinks])


def _tree_coverage(root: Path, scan: TreeScan, skipped: Skipped, gitlinks: tuple[tuple[str, str], ...]) -> dict:
    return coverage(scan.unread(), skipped, _empty_submodules(root, scan, gitlinks),
                    manifest_errors(root, scan.files, scan.read_cap))


def _scanned(root: Path, read_cap: int, entry_targets) -> TreeScan:
    scan = TreeScan(read_cap)
    for entry in walk(root):
        scan.visit(*entry)
    scan.runnable(*entry_targets(root, scan.files, read_cap))
    return scan


def scan_tree(root: Path, skipped: Skipped, read_cap: int, entry_targets,
              gitlinks: tuple[tuple[str, str], ...] = ()) -> dict:
    scan = _scanned(root, read_cap, entry_targets)
    return {"files": sorted(scan.files, key=itemgetter("path")), "fingerprints": scan.prints.as_json(),
            "tree_sha256": _tree_sha(scan, skipped, gitlinks), "coverage": _tree_coverage(root, scan, skipped, gitlinks)}


def primary_language(files: list[dict]) -> str | None:
    counts = Counter(f["language"] for f in files if f["role"] == "source")
    if not counts:
        return None
    return min(counts, key=lambda lang: (-counts[lang], lang))


def summary_counts(files: list[dict], key: str) -> dict:
    counts = Counter(f[key] for f in files if f[key] != "other")
    return {k: counts[k] for k in sorted(counts)}


def _local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _fields(node: ElementTree.Element) -> dict[str, str]:
    return {**{_local_tag(c.tag): (c.text or "").strip() for c in node}, **node.attrib}


def _maven_dep(fields: dict[str, str]) -> tuple[str, str, str] | None:
    if not fields.get("artifactId"):
        return None
    name = ":".join(p for p in (fields.get("groupId"), fields["artifactId"]) if p)
    return "maven", name, fields.get("version", "")


def _nuget_dep(fields: dict[str, str]) -> tuple[str, str, str] | None:
    return ("nuget", fields["Include"], fields.get("Version", "")) if fields.get("Include") else None


XML_DEPS = ((re.compile(r"^pom\.xml$"), "dependency", _maven_dep),
            (re.compile(r"\.csproj$"), "PackageReference", _nuget_dep))


def _xml_root(text: str) -> ElementTree.Element | None:
    try:
        xml_document(text)
        return ElementTree.fromstring(text)
    except (ValueError, ElementTree.ParseError):
        return None


def _xml_nodes(text: str, tag: str) -> list[ElementTree.Element]:
    root = _xml_root(text)
    return [] if root is None else [n for n in root.iter() if _local_tag(n.tag) == tag]


def _xml_deps(name: str, text: str) -> list[tuple[str, str, str]] | None:
    found = next(((tag, read) for pattern, tag, read in XML_DEPS if pattern.search(name)), None)
    if found is None:
        return None
    rows = (found[1](_fields(n)) for n in _xml_nodes(text, found[0]))
    return [row for row in rows if row]


OWN_PARSERS = (
    (re.compile(r"^build\.gradle(\.kts)?$"), "gradle", re.compile(
        r"\b(?:implementation|api|compileOnly|runtimeOnly|testImplementation|annotationProcessor)"
        r"\s*\(?\s*['\"](?P<name>[^'\":]+:[^'\":]+)(?::(?P<spec>[^'\"]*))?['\"]")),
    (re.compile(r"\.gemspec$"), "gem", re.compile(
        r"\badd_(?:runtime_|development_)?dependency\s*\(?\s*['\"](?P<name>[^'\"]+)['\"]"
        r"(?:\s*,\s*['\"](?P<spec>[^'\"]*)['\"])?")),
    (re.compile(r"^Package\.swift$"), "swift", re.compile(
        r"\.package\(\s*url:\s*\"(?P<name>[^\"]+)\"\s*,\s*(?:[A-Za-z]+:\s*)?\"(?P<spec>[^\"]*)\"")),
)


def _match_dep(m: re.Match) -> tuple[str, str]:
    parts = m.groupdict()
    name = ":".join(p for p in (parts.get("group"), parts["name"]) if p)
    return name, parts["spec"] or ""


def _own_deps(name: str, text: str) -> list[tuple[str, str, str]]:
    from_xml = _xml_deps(name, text)
    if from_xml is not None:
        return from_xml
    for file_name, eco, pattern in OWN_PARSERS:
        if file_name.search(name):
            return [(eco, *_match_dep(m)) for m in pattern.finditer(text)]
    return []


def manifest_deps(name: str, text: str) -> list[tuple[str, str, str]]:
    try:
        found = supply.manifest_deps(name, text, text.splitlines())
    except RecursionError:
        return []
    return _own_deps(name, text) if found is None else [(d.eco, d.name, d.spec) for d in found]


def _manifest_texts(root: Path, files: list[dict], wanted, read_cap: int):
    for f in files:
        if f["sha256"] is None or not wanted(f["path"]):
            continue
        text = read_text(root / f["path"], read_cap)
        if text is not None:
            yield f["path"], text


def dependencies(root: Path, files: list[dict], read_cap: int) -> list[dict]:
    rows = set()
    for rel, text in _manifest_texts(root, files, is_manifest, read_cap):
        for eco, name, spec in manifest_deps(PurePosixPath(rel).name, text):
            rows.add((rel, eco, evidence.escape(scrub(str(name))), evidence.escape(scrub(str(spec)))))
    return [{"manifest": m, "ecosystem": e, "name": n, "spec": s} for m, e, n, s in sorted(rows)]


DECLARED_LICENCE = (
    (re.compile(r"^composer\.json$"), re.compile(r"\"license\"\s*:\s*\[?\s*\"([^\"]{1,64})\"")),
    (re.compile(r"\.gemspec$"), re.compile(r"""\.licen[cs]es?\s*=\s*\[?\s*['"]([^'"]{1,64})['"]""")),
    (re.compile(r"\.csproj$"), re.compile(r"<PackageLicenseExpression>([^<]{1,64})</PackageLicenseExpression>")),
    (re.compile(r"^pom\.xml$"), re.compile(r"<licenses>\s*<license>\s*<name>([^<]{1,200})</name>", re.S)),
)
LICENCE_FLAGS = {"permissive": None, "copyleft": "copyleft", "none": "unknown-licence", "restrictive": "restrictive"}


def _declared_value(name: str, text: str) -> str | None:
    for file_name, pattern in DECLARED_LICENCE:
        m = pattern.search(text) if file_name.search(name) else None
        if m:
            return m.group(1).strip()
    return None


def _text_value(value) -> str | None:
    if isinstance(value, dict):
        value = value.get("type") or value.get("text")
    return value.strip() if isinstance(value, str) and value.strip() else None


def _json_licence(text: str) -> str | None:
    data = json.loads(text)
    app_scan.require_shallow(data)
    return _text_value(data.get("license")) if isinstance(data, dict) else None


def _toml_licence(section: str):
    def read(text: str) -> str | None:
        table = tomllib.loads(text).get(section)
        return _text_value(table.get("license")) if isinstance(table, dict) else None
    return read


MANIFEST_LICENCE_READERS = {"package.json": _json_licence, "pyproject.toml": _toml_licence("project"),
                            "Cargo.toml": _toml_licence("package")}


def _manifest_licence(path: Path, text: str) -> str | None:
    reader = MANIFEST_LICENCE_READERS.get(path.name)
    if reader is None:
        return _declared_value(path.name, text)
    try:
        return reader(text)
    except (ValueError, AttributeError, RecursionError):
        return None


def _versions(names: str, *suffixes: str) -> list[str]:
    return [f"{name}{suffix}" for name in names.split() for suffix in ("", *suffixes)]


GNU_SUFFIXES = ("-only", "-or-later", "+")
PERMISSIVE_IDS = ("MIT MIT-0 X11 ISC 0BSD BSD-2-Clause BSD-3-Clause Apache-1.1 Apache-2.0 Unlicense CC0-1.0 "
                  "CC-BY-3.0 CC-BY-4.0 Zlib BSL-1.0 Python-2.0 PSF-2.0 NCSA BlueOak-1.0.0 UPL-1.0 PostgreSQL")
COPYLEFT_IDS = (*_versions("GPL-2.0 GPL-3.0 LGPL-2.0 LGPL-2.1 LGPL-3.0 AGPL-3.0", *GNU_SUFFIXES),
                *"MPL-1.1 MPL-2.0 EPL-1.0 EPL-2.0 CC-BY-SA-3.0 CC-BY-SA-4.0 EUPL-1.1 EUPL-1.2 OSL-3.0 CDDL-1.0".split())
RESTRICTIVE_IDS = "UNLICENSED PROPRIETARY CC-BY-ND-4.0 CC-BY-NC-4.0 CC-BY-NC-ND-4.0 CC-BY-NC-SA-4.0 BUSL-1.1 SSPL-1.0"
SPDX_IDS = {**{i.upper(): "permissive" for i in PERMISSIVE_IDS.split()},
            **{i.upper(): "copyleft" for i in COPYLEFT_IDS},
            **{i.upper(): "restrictive" for i in RESTRICTIVE_IDS.split()}}
SPDX_EXCEPTIONS = frozenset(e.upper() for e in (
    "LLVM-exception", "Classpath-exception-2.0", "GCC-exception-3.1", "GCC-exception-2.0", "Autoconf-exception-3.0",
    "Bison-exception-2.2", "Font-exception-2.0", "OpenJDK-assembly-exception-1.0", "Linux-syscall-note",
    "Qt-LGPL-exception-1.1", "389-exception", "u-boot-exception-2.0"))
SPDX_TOKEN = re.compile(r"\s*(\(|\)|[A-Za-z0-9.+:-]+)")
SPDX_OPERATORS = {"AND": max, "OR": min}
SPDX_KEYWORDS = frozenset((*SPDX_OPERATORS, "WITH", ")"))


class _BadExpression(Exception):
    pass


class SpdxExpression:
    def __init__(self, text: str) -> None:
        self.tokens = self._split(text)
        self.at = 0

    @staticmethod
    def _split(text: str) -> list[str]:
        tokens, pos = [], 0
        while text[pos:].strip():
            m = SPDX_TOKEN.match(text, pos)
            if not m:
                raise _BadExpression(text)
            tokens.append(m.group(1))
            pos = m.end()
        return tokens

    def _next(self) -> str:
        if self.at >= len(self.tokens):
            raise _BadExpression("the expression ends early")
        self.at += 1
        return self.tokens[self.at - 1]

    def _peek(self) -> str | None:
        return self.tokens[self.at] if self.at < len(self.tokens) else None

    def _atom(self) -> int:
        token = self._next()
        return self._group() if token == "(" else _leaf_rank(token)

    def _group(self) -> int:
        rank = self._operation("OR")
        if self._next() != ")":
            raise _BadExpression("a parenthesis is not closed")
        return rank

    def _with(self) -> int:
        rank = self._atom()
        if self._peek() == "WITH":
            self._next()
            if self._next().upper() not in SPDX_EXCEPTIONS:
                raise _BadExpression("an unknown licence exception")
        return rank

    def _operation(self, op: str) -> int:
        inner = self._with if op == "AND" else lambda: self._operation("AND")
        ranks = [inner()]
        while self._peek() == op:
            self._next()
            ranks.append(inner())
        return SPDX_OPERATORS[op](ranks)

    def rank(self) -> int:
        rank = self._operation("OR")
        if self._peek() is not None:
            raise _BadExpression("text after the expression")
        return rank


def _leaf_rank(token: str) -> int:
    if token in SPDX_KEYWORDS:
        raise _BadExpression(token)
    return licensing.RANK[_licence_id_class(token)]


def _licence_id_class(token: str) -> str:
    return SPDX_IDS.get(token.upper(), "none")


def spdx_class(value: str) -> str | None:
    try:
        rank = SpdxExpression(value).rank()
    except _BadExpression:
        return None
    return next(cls for cls, r in licensing.RANK.items() if r == rank)


def _classify_declared(value: str) -> tuple[str, str]:
    cls = spdx_class(value)
    if cls is None:
        cls = "none" if SPDX_OPERATOR_WORD.search(value) else licensing.classify_text(value)[0]
    return cls, evidence.escape(value)


SPDX_OPERATOR_WORD = re.compile(r"\b(AND|OR|WITH)\b|[()]")


def _licence_row(rel: str, cls: str, spdx: str | None) -> dict:
    return {"path": rel, "class": cls, "spdx": spdx}


def _classify_licence_text(text: str) -> tuple[str, str | None]:
    cls, spdx = licensing.classify_text(text)
    if cls == "copyleft" and LIBRARY_GPL in " ".join(text.lower().split()):
        return cls, "LGPL-2.0"
    return cls, spdx


def _notice_only(rel: str) -> bool:
    return is_notice(rel) and not is_licence(rel)


def _notice_licences(root: Path, files: list[dict], read_cap: int) -> dict:
    rows = (_licence_row(rel, *_classify_licence_text(text))
            for rel, text in _manifest_texts(root, files, _notice_only, read_cap))
    return {row["path"]: row for row in rows if row["class"] != "none"}


def _licence_texts(root: Path, files: list[dict], read_cap: int) -> dict:
    return {rel: _licence_row(rel, *_classify_licence_text(text))
            for rel, text in _manifest_texts(root, files, is_licence, read_cap)}


def _file_licences(root: Path, files: list[dict], read_cap: int) -> dict:
    return {**_notice_licences(root, files, read_cap), **_licence_texts(root, files, read_cap)}


def _declared_licences(root: Path, files: list[dict], read_cap: int) -> dict:
    rows = {}
    for rel, text in _manifest_texts(root, files, is_manifest, read_cap):
        value = _manifest_licence(root / rel, text)
        if value:
            rows[rel] = _licence_row(rel, *_classify_declared(value))
    return rows


def _licence_rows(root: Path, files: list[dict], read_cap: int) -> list[dict]:
    rows = {**_file_licences(root, files, read_cap), **_declared_licences(root, files, read_cap)}
    return [rows[k] for k in sorted(rows)]


def _notices(files: list[dict]) -> list[str]:
    return sorted(f["path"] for f in files if is_notice(f["path"]))


def _worst(rows: list[dict]) -> tuple[str, str | None]:
    cls = max((r["class"] for r in rows), key=licensing.RANK.__getitem__)
    return cls, next((r["spdx"] for r in rows if r["class"] == cls and r["spdx"]), None)


def licence_report(root: Path, files: list[dict], read_cap: int) -> dict:
    rows = _licence_rows(root, files, read_cap)
    notices = _notices(files)
    if not rows:
        return {"class": "none", "spdx": None, "flag": "no-licence", "files": [], "notices": notices}
    cls, spdx = _worst(rows)
    return {"class": cls, "spdx": spdx, "flag": LICENCE_FLAGS[cls], "files": rows, "notices": notices}


def _png_size(head: bytes) -> tuple[int, int] | None:
    if len(head) < 24 or not head.startswith(b"\x89PNG\r\n\x1a\n") or head[12:16] != b"IHDR":
        return None
    return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")


def _gif_size(head: bytes) -> tuple[int, int] | None:
    if len(head) < 10 or head[:6] not in (b"GIF87a", b"GIF89a"):
        return None
    return int.from_bytes(head[6:8], "little"), int.from_bytes(head[8:10], "little")


IMAGE_READERS = {"png": _png_size, "gif": _gif_size}


def _image_size(path: Path, fmt: str) -> dict:
    with open(path, "rb") as f:
        head = f.read(32)
    reader = IMAGE_READERS.get(fmt)
    size = reader(head) if reader else None
    if size is None or min(size) < 1:
        return {}
    return {"width": size[0], "height": size[1]}


def _constraints(root: Path, item: dict, kind: str) -> dict:
    fmt = PurePosixPath(item["path"]).suffix.lower().lstrip(".")
    readable = kind == "image" and item["sha256"] is not None
    return {"format": fmt, **(_image_size(root / item["path"], fmt) if readable else {})}


def _asset_entry(root: Path, item: dict) -> dict:
    kind = asset_kind(item["path"])
    return {"slot_id": f"{kind}/{item['path']}", "kind": kind, "path": item["path"], "bytes": item["bytes"],
            "sha256": item["sha256"], "constraints": _constraints(root, item, kind)}


def asset_manifest(root: Path, files: list[dict]) -> list[dict]:
    return [_asset_entry(root, f) for f in files if f["role"] == "asset"]
