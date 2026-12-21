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

START = {
    "a_k": 2, "b_k": 2, "a_off": 10, "b_off": 10, "beta": "beta", "codes": ["one"],
    "gamma_l": 1, "gamma_b": 1, "load_a": 1, "load_b": 1, "young": False,
}

STEPS = [
    {"a_k": 3, "b_k": 3, "codes": ["one", "two"]},
    {"a_off": 11, "b_off": 11},
    {"a_k": 4},
    {"beta": "beta2"},
    {"gamma_l": 2, "codes": ["one", "two", "three"]},
    {"gamma_l": 3},
    {"gamma_l": 4},
    {"gamma_b": 2},
    {"gamma_b": 3},
    {"gamma_b": 4},
    {"load_a": 2},
    {"load_b": 2},
    {"young": True},
]


def twin(name, items, limit, total, k, offset):
    return f"""
pub fn {name}({items}: &[u32], {limit}: u32) -> u32 {{
    let mut {total} = 0;
    for item in {items} {{
        if *item > {limit} {{
            {total} += item * {k};
        }}
    }}
    let shown = clamp({total}) + {offset};
    shown
}}
"""


def splitter(name, path, limit, l_value, b_value):
    return f"""
pub fn {name}({path}: &str, {limit}: usize) -> usize {{
    let raw = read_text({path});
    let trimmed = raw.trim();
    let lines = trimmed.lines().count();
    let mut budget = {limit};
    budget -= {b_value};
    report(budget);
    lines + {l_value}
}}
"""


def loader(name, effect, offset):
    return f"""
pub fn {name}(path: &str) -> usize {{
    let text = read_text(path);
    let count = text.lines().filter(|l| !l.is_empty()).count();
    {effect};
    count + {offset}
}}
"""


def young(name, separator):
    return f"""
pub fn {name}(words: &[String]) -> String {{
    let mut out = String::new();
    for word in words {{
        out.push_str(word);
        out.push('{separator}');
    }}
    out.trim_end_matches('{separator}').to_string()
}}
"""


def delta(codes):
    arms = "".join(f'        {i + 1} => "{code}",\n' for i, code in enumerate(codes))
    return f"""
pub fn delta(code: u32) -> &'static str {{
    match code {{
{arms}        _ => "none",
    }}
}}
"""


def partner(codes):
    listed = ", ".join(f'"{code}"' for code in codes)
    return f"""
pub fn partner(name: &str) -> u32 {{
    let names = [{listed}];
    names.iter().position(|n| *n == name).map_or(0, |i| i as u32 + 1)
}}
"""


STATIC_PART = """
pub fn render(text: &str, loud: bool) -> String {
    if loud {
        return text.to_uppercase();
    }
    text.to_string()
}

pub fn shout() -> String {
    render("x", true)
}

pub fn entry(x: u32) -> u32 {
    let a = step_one(x);
    let b = step_two(a);
    step_three(b)
}

fn step_one(x: u32) -> u32 {
    x + 1
}

fn step_two(x: u32) -> u32 {
    x * 2
}

fn step_three(x: u32) -> u32 {
    x - 3
}

pub fn forward(value: u32) -> u32 {
    double(value)
}

fn double(x: u32) -> u32 {
    x * 2
}
"""


def lib_source(state):
    young_parts = [young("young_a", ","), young("young_b", "|")] if state["young"] else []
    return "".join([*twin_parts(state), *changing_parts(state), STATIC_PART, *young_parts])


def twin_parts(state):
    return [
        twin("alpha", "items", "limit", "total", state["a_k"], state["a_off"]),
        twin(state["beta"], "values", "bound", "sum", state["b_k"], state["b_off"]),
    ]


def changing_parts(state):
    return [
        splitter("gamma", "path", "limit", state["gamma_l"], state["gamma_b"]),
        splitter("gamma2", "file", "cap", 1, 1),
        loader("load_a", 'println!("{}", count)', state["load_a"]),
        loader("load_b", "store_count(count)", state["load_b"]),
        delta(state["codes"]),
    ]


def git(root, *args, step=0):
    env = dict(os.environ, **GIT_ENV)
    env["GIT_AUTHOR_DATE"] = env["GIT_COMMITTER_DATE"] = f"2026-01-01T00:{step:02d}:00+0000"
    subprocess.run(["git", *LOCAL_CONFIG, *args], cwd=root, env=env, check=True, capture_output=True)


def write_state(root, state):
    (root / "src").mkdir(exist_ok=True)
    (root / "src/lib.rs").write_text(lib_source(state))
    (root / "src/other.rs").write_text(partner(state["codes"]))


def build_history_repo(root):
    root = Path(root)
    root.mkdir()
    git(root, "init", "-q", "-b", "main")
    state = dict(START)
    commit_state(root, state, 1)
    for number, change in enumerate(STEPS, start=2):
        state.update(change)
        commit_state(root, state, number)
    return root


def commit_state(root, state, number):
    write_state(root, state)
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", f"c{number}", step=number)
