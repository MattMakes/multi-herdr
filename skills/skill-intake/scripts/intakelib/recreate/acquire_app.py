from __future__ import annotations

import hashlib
import os
import re
import shutil
import tarfile
from collections import Counter
from pathlib import Path, PurePosixPath

from .. import acquire, evidence, index, licensing, supply
from ..acquire import BadSource, Caps, Refused, Skipped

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
_SHA = re.compile(r"^[0-9a-f]{40}$")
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
NOTICE_PREFIX = "notice"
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


def scrub(text: str) -> str:
    return _URL_CREDENTIALS.sub(lambda m: m.group("scheme"), text)


def parse(text: str, ref: str | None) -> acquire.Source:
    if not text or text != text.strip():
        raise BadSource("empty source or surrounding spaces")
    local = Path(os.path.expanduser(text))
    if local.exists():
        if ref:
            raise BadSource("--ref applies to a git URL only")
        return _local(text, local)
    if _URL_FORM.match(text) or _SCP_FORM.match(text):
        return acquire.Source("git", scrub(text), url=text, ref=acquire._check_ref(ref) if ref else None)
    raise BadSource(f"unknown source {evidence.escape(scrub(text))!r}")


def _local(text: str, local: Path) -> acquire.Source:
    if local.is_dir():
        return acquire.Source("local", text, path=local.resolve())
    if local.is_file() and local.name.lower().endswith(ARCHIVE_SUFFIXES):
        return acquire.Source("archive", text, path=local.resolve())
    raise BadSource(f"{evidence.escape(text)!r} exists but is not a folder or a supported archive")


def clone(src: acquire.Source, dest: Path) -> str:
    cfg = acquire._git_config(src.url.startswith("file://"))
    sha = src.ref if src.ref and _SHA.match(src.ref) else None
    args = ["clone", "--depth", "1", "--no-recurse-submodules", "--single-branch", "--quiet"]
    if src.ref and not sha:
        args += ["--branch", src.ref]
    try:
        acquire._git([*args, "--", src.url, str(dest)], cfg)
        if sha:
            acquire._git(["fetch", "--depth", "1", "--quiet", "origin", sha], cfg, cwd=dest)
            acquire._git(["checkout", "--quiet", "--detach", sha], cfg, cwd=dest)
        return acquire._git(["rev-parse", "HEAD"], cfg, cwd=dest)
    except BadSource as e:
        raise BadSource(scrub(str(e))) from None


def fetch(src: acquire.Source, quarantine: Path, caps: Caps) -> tuple[Skipped, str | None]:
    q = quarantine / "src"
    staging = quarantine / ".staging"
    try:
        if src.kind == "git":
            commit = clone(src, staging)
            q.mkdir()
            return acquire.copy_tree(staging, q, caps, skip_git=True), commit
        if src.kind == "local":
            q.mkdir()
            return acquire.copy_tree(src.path, q, caps, skip_git=True), None
        staging.mkdir()
        extract_archive(src.path, staging, caps)
        os.replace(staging, q)
        return Skipped(), None
    finally:
        if staging.exists():
            acquire.make_writable(staging)
            shutil.rmtree(staging, ignore_errors=True)


def extract_archive(archive: Path, dest: Path, caps: Caps) -> None:
    if archive.name.lower().endswith(".zip"):
        acquire.extract(archive, dest, caps)
        return
    try:
        with tarfile.open(archive, "r:*") as tf:
            members = check_tar(tf, caps, archive.stat().st_size)
            for member in members:
                _extract_member(tf, member, dest, caps)
    except (tarfile.TarError, EOFError, OSError) as e:
        raise Refused("ACQ-01", f"not a readable tar archive ({type(e).__name__})") from None


def _tar_name(member: tarfile.TarInfo) -> str:
    name = member.name.replace("\\", "/")
    if name.startswith("/") or re.match(r"^[A-Za-z]:", name):
        raise Refused("ACQ-01", "absolute path or drive letter in an entry", member.name)
    parts = [p for p in name.split("/") if p not in ("", ".")]
    if ".." in parts:
        raise Refused("ACQ-01", "a '..' segment in an entry", member.name)
    return "/".join(parts)


def check_tar(tf: tarfile.TarFile, caps: Caps, archive_bytes: int) -> list[tarfile.TarInfo]:
    budget = acquire._Budget(caps)
    files, total = [], 0
    for member in tf:
        name = _tar_name(member)
        if not (member.isreg() or member.isdir()):
            raise Refused("ACQ-01", "a link or special-file entry", member.name)
        if not name or member.isdir():
            if name:
                budget.path(name)
            continue
        total += member.size
        if total > caps.total_bytes:
            raise Refused("ACQ-01", f"uncompressed size over {caps.total_bytes} bytes")
        budget.file(name, member.size)
        files.append(member)
    if total > acquire.RATIO_MIN_SIZE and total > acquire.RATIO_LIMIT * max(archive_bytes, 1):
        raise Refused("ACQ-01", f"compression ratio over {acquire.RATIO_LIMIT}:1")
    return files


def _extract_member(tf: tarfile.TarFile, member: tarfile.TarInfo, dest: Path, caps: Caps) -> None:
    target = dest / PurePosixPath(_tar_name(member))
    target.parent.mkdir(parents=True, exist_ok=True)
    fin = tf.extractfile(member)
    if fin is None:
        raise Refused("ACQ-01", "an entry cannot be extracted", member.name)
    with fin, open(target, "xb") as fout:
        acquire._stream(fin, fout, min(caps.file_bytes, member.size), member.name)
    os.chmod(target, 0o644)


def _lower_name(rel: str) -> str:
    return PurePosixPath(rel).name.lower()


def is_licence(rel: str) -> bool:
    return _lower_name(rel).startswith(LICENCE_PREFIXES)


def is_notice(rel: str) -> bool:
    return _lower_name(rel).startswith(NOTICE_PREFIX)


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

    def add(self, text: str) -> None:
        self.identifiers.update(n for n in index.IDENT_RE.findall(text) if index.is_distinctive(n))
        self.shingles |= index.shingles(text)

    def as_json(self) -> dict:
        return {"shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
                "identifiers": sorted(self.identifiers), "shingles": sorted(self.shingles)}


def read_text(path: Path, limit: int) -> str | None:
    with open(path, "rb") as f:
        data = f.read(limit + 1)
    if len(data) > limit or b"\0" in data[:8192]:
        return None
    return data.decode("utf-8", errors="replace")


def scan_tree(root: Path, skipped: Skipped, read_cap: int) -> dict:
    files, unread, entries, prints = [], [], [], Fingerprints()
    for kind, rel, path in walk(root):
        if kind == "d":
            entries.append(("d", rel, ""))
            continue
        size = path.stat().st_size
        sha = acquire.sha256_file(path) if size <= read_cap else None
        if sha is None:
            unread.append(rel)
        else:
            entries.append(("f", rel, sha))
        item = {"path": rel, "bytes": size, "sha256": sha, "language": language(rel), "role": role(rel)}
        files.append(item)
        if sha is not None and item["role"] in FINGERPRINT_ROLES:
            text = read_text(path, read_cap)
            if text is not None:
                prints.add(text)
    entries += [_skipped_entry(*s) for s in skipped.items]
    complete = not unread
    return {
        "files": sorted(files, key=lambda f: f["path"]), "fingerprints": prints.as_json(),
        "tree_sha256": tree_digest(entries) if complete else None,
        "coverage": {"complete": complete, "unread": unread,
                     "skipped": [{"rule": r, "path": evidence.escape(p)} for r, p, _ in skipped.items]},
    }


def primary_language(files: list[dict]) -> str | None:
    counts = Counter(f["language"] for f in files if f["role"] == "source")
    if not counts:
        return None
    return min(counts, key=lambda lang: (-counts[lang], lang))


def summary_counts(files: list[dict], key: str) -> dict:
    counts = Counter(f[key] for f in files if f[key] != "other")
    return {k: counts[k] for k in sorted(counts)}


OWN_PARSERS = (
    (re.compile(r"^pom\.xml$"), "maven", re.compile(
        r"<dependency>\s*<groupId>(?P<group>[^<]+)</groupId>\s*<artifactId>(?P<name>[^<]+)</artifactId>"
        r"(?:\s*<version>(?P<spec>[^<]*)</version>)?", re.S)),
    (re.compile(r"^build\.gradle(\.kts)?$"), "gradle", re.compile(
        r"\b(?:implementation|api|compileOnly|runtimeOnly|testImplementation|annotationProcessor)"
        r"\s*\(?\s*['\"](?P<name>[^'\":]+:[^'\":]+)(?::(?P<spec>[^'\"]*))?['\"]")),
    (re.compile(r"\.gemspec$"), "gem", re.compile(
        r"\badd_(?:runtime_|development_)?dependency\s*\(?\s*['\"](?P<name>[^'\"]+)['\"]"
        r"(?:\s*,\s*['\"](?P<spec>[^'\"]*)['\"])?")),
    (re.compile(r"\.csproj$"), "nuget", re.compile(
        r"<PackageReference\s+Include=\"(?P<name>[^\"]+)\"(?:\s+Version=\"(?P<spec>[^\"]*)\")?")),
    (re.compile(r"^Package\.swift$"), "swift", re.compile(
        r"\.package\(\s*url:\s*\"(?P<name>[^\"]+)\"\s*,\s*(?:[A-Za-z]+:\s*)?\"(?P<spec>[^\"]*)\"")),
)


def _match_dep(m: re.Match) -> tuple[str, str]:
    parts = m.groupdict()
    name = ":".join(p for p in (parts.get("group"), parts["name"]) if p)
    return name, parts["spec"] or ""


def manifest_deps(name: str, text: str) -> list[tuple[str, str, str]]:
    found = supply.manifest_deps(name, text, text.splitlines())
    if found is not None:
        return [(d.eco, d.name, d.spec) for d in found]
    for file_name, eco, pattern in OWN_PARSERS:
        if file_name.search(name):
            return [(eco, *_match_dep(m)) for m in pattern.finditer(text)]
    return []


def _manifest_texts(root: Path, files: list[dict], wanted, read_cap: int):
    for f in files:
        if f["sha256"] is None or f["role"] != "manifest" or not wanted(f["path"]):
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


_COMPOSER_GEM_LICENCE = re.compile(r"""\.licen[cs]es?\s*=\s*\[?\s*['"]([^'"]{1,64})['"]""")
_CSPROJ_LICENCE = re.compile(r"<PackageLicenseExpression>([^<]{1,64})</PackageLicenseExpression>")
_POM_LICENCE = re.compile(r"<licenses>\s*<license>\s*<name>([^<]{1,200})</name>", re.S)


def _manifest_licence(path: Path, text: str) -> str | None:
    name = path.name
    if name in ("package.json", "pyproject.toml", "Cargo.toml"):
        return licensing._manifest_licence(path)
    if name == "composer.json":
        m = re.search(r"\"license\"\s*:\s*\[?\s*\"([^\"]{1,64})\"", text)
    elif name.endswith(".gemspec"):
        m = _COMPOSER_GEM_LICENCE.search(text)
    elif name.endswith(".csproj"):
        m = _CSPROJ_LICENCE.search(text)
    elif name == "pom.xml":
        m = _POM_LICENCE.search(text)
    else:
        m = None
    return m.group(1).strip() if m else None


def _classify_declared(value: str) -> tuple[str, str]:
    cls = licensing.classify_spdx(value)
    if cls == "none":
        cls = licensing.classify_text(value)[0]
    return cls, evidence.escape(value)


def _licence_rows(root: Path, files: list[dict], read_cap: int) -> list[dict]:
    rows = {}
    for rel, text in _manifest_texts(root, files, is_licence, read_cap):
        cls, spdx = licensing.classify_text(text)
        rows[rel] = {"path": rel, "class": cls, "spdx": spdx}
    for rel, text in _manifest_texts(root, files, is_manifest, read_cap):
        value = _manifest_licence(root / rel, text)
        if value:
            cls, spdx = _classify_declared(value)
            rows[rel] = {"path": rel, "class": cls, "spdx": spdx}
    return [rows[k] for k in sorted(rows)]


def licence_report(root: Path, files: list[dict], read_cap: int) -> dict:
    rows = _licence_rows(root, files, read_cap)
    notices = sorted(f["path"] for f in files if f["role"] == "manifest" and is_notice(f["path"]))
    if not rows:
        return {"class": "none", "spdx": None, "flag": "no-licence", "files": [], "notices": notices}
    cls = max((r["class"] for r in rows), key=lambda c: licensing.RANK[c])
    spdx = next((r["spdx"] for r in rows if r["class"] == cls and r["spdx"]), None)
    flag = {"permissive": None, "copyleft": "copyleft", "none": "unknown-licence", "restrictive": "restrictive"}[cls]
    return {"class": cls, "spdx": spdx, "flag": flag, "files": rows, "notices": notices}


def _image_size(path: Path, fmt: str) -> dict:
    with open(path, "rb") as f:
        head = f.read(32)
    if fmt == "png" and head.startswith(b"\x89PNG\r\n\x1a\n") and head[12:16] == b"IHDR":
        return {"width": int.from_bytes(head[16:20], "big"), "height": int.from_bytes(head[20:24], "big")}
    if fmt == "gif" and head[:6] in (b"GIF87a", b"GIF89a"):
        return {"width": int.from_bytes(head[6:8], "little"), "height": int.from_bytes(head[8:10], "little")}
    return {}


def asset_manifest(root: Path, files: list[dict]) -> list[dict]:
    out = []
    for f in files:
        kind = asset_kind(f["path"]) if f["role"] == "asset" else None
        if kind is None:
            continue
        fmt = PurePosixPath(f["path"]).suffix.lower().lstrip(".")
        constraints = {"format": fmt}
        if kind == "image" and f["sha256"] is not None:
            constraints.update(_image_size(root / f["path"], fmt))
        out.append({"slot_id": f"{kind}/{f['path']}", "kind": kind, "path": f["path"], "bytes": f["bytes"],
                    "sha256": f["sha256"], "constraints": constraints})
    return out
