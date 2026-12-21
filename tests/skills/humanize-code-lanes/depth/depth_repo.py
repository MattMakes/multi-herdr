import os
from pathlib import Path
import subprocess

GIT_ENV = {
    "GIT_CONFIG_GLOBAL": os.devnull,
    "GIT_CONFIG_NOSYSTEM": "1",
    "GIT_AUTHOR_NAME": "Fixture",
    "GIT_AUTHOR_EMAIL": "fixture@example.invalid",
    "GIT_COMMITTER_NAME": "Fixture",
    "GIT_COMMITTER_EMAIL": "fixture@example.invalid",
}
LOCAL_CONFIG = ["-c", "commit.gpgsign=false", "-c", "core.hooksPath=" + os.devnull]
FILLER_FILES = 30


def core(version):
    return f"""pub struct Engine {{
    pub speed: u32,
    cache: Vec<u32>,
}}

pub enum Mode {{
    Fast,
    Slow,
    Off,
}}

pub const LIMIT: u32 = {version};

pub fn run(engine: &Engine, mode: Mode) -> u32 {{
    let base = scale(engine.speed);
    step(base) + LIMIT
}}

pub fn unused_api(a: u32) -> u32 {{
    a + 1
}}

fn scale(x: u32) -> u32 {{
    x * 2
}}

#[cfg(test)]
mod tests {{
    use super::*;

    #[test]
    fn scale_doubles() {{
        assert_eq!(scale(2), 4);
        assert!(std::env::var("SCALE").is_err());
    }}
}}
"""


APP = """pub fn main_entry() -> u32 {
    let engine = Engine { speed: 1, cache: Vec::new() };
    run(&engine, Mode::Fast)
}

#[cfg(test)]
mod tests {
    #[test]
    fn calls_the_unused_api() {
        assert_eq!(unused_api(1), LIMIT);
    }
}
"""


def route(version):
    return f"""pub fn step(value: u32) -> u32 {{
    finish(value) + {version}
}}
"""


def sink(version):
    return f"""pub fn finish(value: u32) -> u32 {{
    deeper(value + {version})
}}
"""


def paired(version):
    return f"""pub fn paired_total() -> u32 {{
    {version}
}}
"""


DEEP = """pub fn deeper(value: u32) -> u32 { value * 3 }
"""

RELAY = """pub fn relay_one(value: u32) -> u32 {
    deeper(value)
}

pub fn relay_two(value: u32) -> u32 {
    finish(value)
}

pub fn relay_sum(value: u32) -> u32 {
    let a = deeper(value);
    a + finish(value)
}
"""

IO_LOCAL = """pub fn load(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}
"""

IO_REMOTE = """pub fn launch() -> bool {
    std::process::Command::new("true").status().is_ok()
}
"""

RANKED = {
    "ranked/thin.rs": "pub fn thin(a: u32, b: u32, c: u32) -> u32 { a }\n",
    "ranked/mid.rs": "pub fn mid(value: u32) -> u32 { value * 3 }\n",
    "ranked/thick.rs": "pub fn thick(a: u32) -> u32 { let b = a * 2; let c = b + 1; c * b }\n",
}


def first_state():
    return {
        "src/core.rs": core(1),
        "src/app.rs": APP,
        "src/route.rs": route(1),
        "src/sink.rs": sink(1),
        "src/paired.rs": paired(1),
        "src/deep.rs": DEEP,
        "src/relay.rs": RELAY,
        "src/io_local.rs": IO_LOCAL,
        "src/io_remote.rs": IO_REMOTE,
        **RANKED,
    }


def together(version):
    return {"src/core.rs": core(version), "src/route.rs": route(version), "src/paired.rs": paired(version)}


def wide(version):
    fillers = {f"filler/f{number:02d}.txt": f"{version}\n" for number in range(FILLER_FILES)}
    return {"src/core.rs": core(version), "src/route.rs": route(version), **fillers}


def commits():
    return [first_state(), together(2), together(3), together(4), wide(5), {"src/core.rs": core(6), "src/sink.rs": sink(6)}]


def git(root, *args, step=0):
    env = dict(os.environ, **GIT_ENV)
    env["GIT_AUTHOR_DATE"] = env["GIT_COMMITTER_DATE"] = f"2026-01-01T00:{step:02d}:00+0000"
    subprocess.run(["git", *LOCAL_CONFIG, *args], cwd=root, env=env, check=True, capture_output=True)


def build_depth_repo(root):
    root = Path(root)
    root.mkdir()
    git(root, "init", "-q", "-b", "main")
    for number, files in enumerate(commits(), start=1):
        commit_files(root, files, number)
    return root


def commit_files(root, files, number):
    for path, text in files.items():
        write_file(Path(root, path), text)
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", f"c{number}", step=number)


def write_file(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
