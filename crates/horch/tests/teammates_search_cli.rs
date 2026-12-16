use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;

const SKILLS: &[(&str, &str)] = &[
    ("kiwi-check", "Check kiwi ripeness."),
    ("kiwi-peel", "Peel kiwi skins."),
];

const TEAMMATES: &[(&str, &str, &str)] = &[
    (
        "hidden-dev",
        "Kiwi ripeness checks.",
        "offered: false\nskills: [kiwi-check, kiwi-peel]\n",
    ),
    (
        "unreal-dev",
        "Kiwi ripeness checks.",
        "offer_when: [\"*.uproject\"]\nskills: [kiwi-check, kiwi-peel]\n",
    ),
    (
        "strong-dev",
        "A teammate that looks for the ripeness of a kiwi, a pear, a plum, an apple, a mango, a grape, a melon, a lemon, a peach and a fig in a garden, a shop or a market.",
        "skills: [kiwi-check, kiwi-peel]\n",
    ),
    (
        "weak-dev",
        "A search teammate.",
        "available_skills: [kiwi-check]\n",
    ),
    (
        "any-dev",
        "Kiwi ripeness of any kind.",
        "generic: true\nskills: [kiwi-check]\n",
    ),
];

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "state", "data", "roster", "teammates", "project"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("project/Cargo.toml"), "").unwrap();
        for (id, description) in SKILLS {
            let dir = root.join("skills").join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {id}\ndescription: {description}\n---\n# {id}\n"),
            )
            .unwrap();
        }
        for (name, brief, front) in TEAMMATES {
            std::fs::write(
                root.join("teammates").join(format!("{name}.md")),
                format!("---\nname: {name}\nbrief_description: {brief}\nagent: claude\nmodel: opus\n{front}---\nbody\n"),
            )
            .unwrap();
        }
        Fixture { _tmp: tmp, root }
    }

    fn path(&self, rel: &str) -> String {
        self.root.join(rel).display().to_string()
    }

    fn horch(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.root.join("project"))
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_TEAMMATES_DIR", self.root.join("roster"))
            .output()
            .unwrap()
    }

    fn search(&self, query: &str, args: &[&str]) -> Output {
        let skills = self.path("skills");
        let teammates = self.path("teammates");
        let mut all = vec!["teammates", "search", query];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--skills-dir", &skills, "--teammates-dir", &teammates]);
        self.horch(&all)
    }

    fn json(&self, query: &str, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.push("--json");
        let out = self.search(query, &all);
        assert!(out.status.success(), "{}", text(&out));
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn names(v: &Value, key: &str) -> Vec<String> {
    v[key]
        .as_array()
        .unwrap_or_else(|| panic!("no {key} in {v}"))
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

fn line_at(stdout: &str, needle: &str) -> usize {
    stdout
        .lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line with {needle:?} in\n{stdout}"))
}

#[test]
fn teammates_search_prints_classes_fallbacks_left_out_and_skills_in_json() {
    let f = Fixture::new();
    let out = f.search("kiwi ripeness", &["--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let raw = String::from_utf8(out.stdout).unwrap();
    let at = |key: &str| {
        raw.find(&format!("\n  \"{key}\":"))
            .unwrap_or_else(|| panic!("no top-level {key} in {raw}"))
    };
    assert!(
        at("teammates") < at("fallbacks")
            && at("fallbacks") < at("left_out")
            && at("left_out") < at("skills")
            && at("skills") < at("start_together"),
        "{raw}"
    );
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(names(&v, "teammates"), ["strong-dev", "weak-dev"], "{v}");
    assert_eq!(v["teammates"][0]["class"], "eligible", "{v}");
    assert_eq!(v["teammates"][1]["class"], "related", "{v}");
    assert_eq!(names(&v, "fallbacks"), ["any-dev"], "{v}");
    assert_eq!(v["left_out"]["count"], 2, "{v}");
    assert_eq!(v["left_out"]["reason"], "not_offered", "{v}");
    assert_eq!(v.as_object().unwrap().len(), 5, "{v}");
    assert_eq!(v["skills"][0]["id"], "kiwi-check", "{v}");
}

#[test]
fn teammates_search_prints_the_sections_in_order_in_text() {
    let f = Fixture::new();
    let out = f.search("kiwi ripeness", &[]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let strong = line_at(&stdout, "strong-dev");
    let weak = line_at(&stdout, "weak-dev");
    let fallbacks = line_at(&stdout, "fallbacks (1):");
    let left_out = line_at(&stdout, "2 teammates left out: not_offered");
    let skills = line_at(&stdout, "skills (");
    assert!(
        strong < weak && weak < fallbacks && fallbacks < left_out && left_out < skills,
        "{stdout}"
    );
    let strong_line = stdout.lines().nth(strong).unwrap();
    assert!(strong_line.contains("eligible"), "{strong_line}");
    assert!(
        strong_line.contains("kiwi-check (expects)"),
        "{strong_line}"
    );
    assert!(
        stdout.lines().nth(weak).unwrap().contains("related"),
        "{stdout}"
    );
    assert!(stdout
        .lines()
        .nth(fallbacks + 1)
        .unwrap()
        .contains("any-dev"));
    assert!(
        !stdout.contains("hidden-dev") && !stdout.contains("unreal-dev"),
        "{stdout}"
    );
}

#[test]
fn mut_39_limit_sets_the_number_of_teammates_and_not_of_skills() {
    let f = Fixture::new();
    let v = f.json("kiwi ripeness", &["--limit", "1"]);
    assert_eq!(names(&v, "teammates"), ["strong-dev"], "{v}");
    assert_eq!(v["skills"].as_array().unwrap().len(), 2, "{v}");
}

#[test]
fn mut_39_file_adds_the_ticket_text_to_the_query() {
    let f = Fixture::new();
    let ticket = f.root.join("ticket.md");
    std::fs::write(&ticket, "# Ticket\n\n## Goal\n\nSort the kiwi ripeness.\n").unwrap();
    let v = f.json("papaya", &["--file", ticket.to_str().unwrap()]);
    assert_eq!(names(&v, "teammates"), ["strong-dev", "weak-dev"], "{v}");
}

#[test]
fn teammates_search_with_no_match_exits_0_with_empty_lists() {
    let f = Fixture::new();
    let v = f.json("zqxv", &[]);
    assert_eq!(v["teammates"], Value::Array(Vec::new()), "{v}");
    assert_eq!(v["fallbacks"], Value::Array(Vec::new()), "{v}");
    assert_eq!(v["skills"], Value::Array(Vec::new()), "{v}");
    assert_eq!(v["left_out"]["count"], 2, "{v}");
}

#[test]
fn teammates_search_refuses_an_unreadable_file() {
    let f = Fixture::new();
    let missing = f.path("no-ticket.md");
    let out = f.search("kiwi", &["--file", &missing]);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&missing),
        "{}",
        text(&out)
    );
}

#[test]
fn teammates_search_warns_on_an_unreadable_project_and_offers_every_teammate() {
    let f = Fixture::new();
    let missing = f.path("no-project");
    let out = f.search("kiwi ripeness", &["--project", &missing, "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("warning:"))
        .collect();
    assert_eq!(warnings.len(), 1, "{stderr}");
    assert!(warnings[0].contains(&missing), "{stderr}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        names(&v, "teammates").contains(&"unreal-dev".to_owned()),
        "{v}"
    );
    assert_eq!(v["left_out"]["count"], 1, "{v}");
}

#[test]
fn teammates_search_reads_the_project_flag() {
    let f = Fixture::new();
    std::fs::write(f.root.join("project/Game.uproject"), "").unwrap();
    let unreal = f.json("kiwi ripeness", &[]);
    assert!(
        names(&unreal, "teammates").contains(&"unreal-dev".to_owned()),
        "{unreal}"
    );
    let other = f.root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let v = f.json("kiwi ripeness", &["--project", other.to_str().unwrap()]);
    assert!(
        !names(&v, "teammates").contains(&"unreal-dev".to_owned()),
        "{v}"
    );
}

#[test]
fn mut_43_the_teammate_scaffold_prints_the_check_command_for_the_new_name() {
    let f = Fixture::new();
    let dir = f.path("scaffold");
    let out = f.horch(&["teammates", "--new", "lamp-fixer", "--dir", &dir]);
    assert!(out.status.success(), "{}", text(&out));
    let written = f.root.join("scaffold/lamp-fixer.md");
    assert!(written.is_file(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let hint: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("horch skills graph check"))
        .collect();
    assert_eq!(
        hint,
        ["Then check that search finds it: horch skills graph check --teammate lamp-fixer"],
        "{}",
        text(&out)
    );
}

const CLOSING_LINE: &str = "Start each candidate for which you can name its part of the work: \
    write 1 ticket for each part, then spawn what horch ledger plan-workers names.";

fn with_pair_dev(f: &Fixture) {
    std::fs::write(
        f.root.join("teammates/pair-dev.md"),
        "---\nname: pair-dev\nbrief_description: Kiwi ripeness crates.\nagent: claude\nmodel: opus\nskills: [kiwi-check]\n---\nbody\n",
    )
    .unwrap();
}

fn stdout_of(f: &Fixture, query: &str) -> String {
    let out = f.search(query, &[]);
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn mut_76_text_prints_the_set_after_the_teammates_and_the_closing_line_for_2() {
    let f = Fixture::new();
    with_pair_dev(&f);
    let stdout = stdout_of(&f, "kiwi ripeness");
    let header = line_at(&stdout, "Candidates to start together (2):");
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(line_at(&stdout, "weak-dev") < header, "{stdout}");
    assert!(header < line_at(&stdout, "fallbacks ("), "{stdout}");
    assert!(lines[header + 1].contains("pair-dev"), "{stdout}");
    assert!(
        lines[header + 1].contains("brief_description matches kiwi"),
        "{stdout}"
    );
    assert!(lines[header + 2].contains("strong-dev"), "{stdout}");
    assert!(
        lines[header + 2].contains("kiwi-peel (expects)"),
        "{stdout}"
    );
    assert_eq!(lines[header + 3], CLOSING_LINE, "{stdout}");
}

#[test]
fn mut_76_text_prints_no_closing_line_for_1_teammate() {
    let f = Fixture::new();
    let stdout = stdout_of(&f, "kiwi ripeness");
    let header = line_at(&stdout, "Candidates to start together (1):");
    assert!(
        stdout
            .lines()
            .nth(header + 1)
            .unwrap()
            .contains("strong-dev"),
        "{stdout}"
    );
    assert!(!stdout.contains(CLOSING_LINE), "{stdout}");
}

#[test]
fn mut_77_json_lists_the_start_together_names_in_rank_order() {
    let f = Fixture::new();
    let v = f.json("kiwi ripeness", &[]);
    assert_eq!(
        v["start_together"],
        serde_json::json!(["strong-dev"]),
        "{v}"
    );
    with_pair_dev(&f);
    let v = f.json("kiwi ripeness", &[]);
    assert_eq!(
        v["start_together"],
        serde_json::json!(["pair-dev", "strong-dev"]),
        "{v}"
    );
}

#[test]
fn mut_78_text_names_the_confident_skills_on_1_line() {
    let f = Fixture::new();
    let stdout = stdout_of(&f, "kiwi ripeness");
    let named: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("Skills to name in the tickets:"))
        .collect();
    assert_eq!(
        named,
        ["Skills to name in the tickets: kiwi-check."],
        "{stdout}"
    );
    assert!(line_at(&stdout, "kiwi-peel") < line_at(&stdout, "Skills to name"));
}

#[test]
fn teammates_check_flag_still_validates_the_roster() {
    let f = Fixture::new();
    let out = f.horch(&["teammates", "--check"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("roster ok: "), "{stdout}");
    assert!(stdout.contains(" teammates, "), "{stdout}");
}
