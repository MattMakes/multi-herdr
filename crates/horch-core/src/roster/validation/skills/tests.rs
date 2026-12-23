use super::*;
use crate::roster::parser::parse_teammate;

const EXPECTED_SKILLS_WHEN: &str = "w3-sw: skills_when '***' names unknown skill 'planning'\n\
w3-sw: 'planning' is both in skills and in skills_when '***'\n\
w3-sw: skills_when '*.rs' names unknown skill 'nosuch'\n\
w3-sw: 'debug' is both in skills_when '*.rs' and in disabled_skills\n\
w3-sw: skill 'skill-creator' belongs to the orchestrator only\n\
w3-sw: skills_when 'empty' names no skill";

#[test]
fn w3_rule_families_keep_their_text_and_order() {
    let pin = |name: &str, got: Vec<String>, expected: &str| {
        let expected: Vec<&str> = expected.lines().collect();
        assert_eq!(got, expected, "{name}: {got:#?}");
    };
    let r = Roster::builtin().unwrap();

    let mut t = r.require("opus").unwrap().clone();
    t.name = "w3-sw".into();
    t.skills = vec!["planning".into()];
    t.disabled_skills = vec!["horch:debug".into()];
    t.skills_when = [
        ("***".to_string(), vec!["planning".to_string()]),
        ("empty".to_string(), vec![]),
        (
            "*.rs".to_string(),
            vec!["nosuch".into(), "debug".into(), "skill-creator".into()],
        ),
    ]
    .into();
    pin(
        "SKILLS_WHEN",
        r.skills_when_problems(&t),
        EXPECTED_SKILLS_WHEN,
    );
}

#[test]
fn roster_check_holds_skills_when_to_the_catalog() {
    let r = Roster::builtin().unwrap();
    let mut opus = r.require("opus").unwrap().clone();
    opus.skills = vec!["tdd".into()];
    opus.disabled_skills = vec!["horch:debug".into()];
    opus.skills_when = [
        ("*.csproj".to_string(), vec!["missing-skill".into()]),
        ("src/*.cs".to_string(), vec!["tdd".into()]),
        ("*.sln".to_string(), vec![]),
        (
            "*.gd".to_string(),
            vec!["debug".into(), "orchestrate".into()],
        ),
    ]
    .into();
    let problems = r.check_teammate(&opus);
    for want in [
        "opus: skills_when '*.csproj' names unknown skill 'missing-skill'",
        "opus: skills_when pattern 'src/*.cs' contains a path separator",
        "opus: 'tdd' is both in skills and in skills_when 'src/*.cs'",
        "opus: skills_when '*.sln' names no skill",
        "opus: 'debug' is both in skills_when '*.gd' and in disabled_skills",
        "opus: skill 'orchestrate' belongs to the orchestrator only",
    ] {
        assert!(
            problems.iter().any(|p| p.contains(want)),
            "{want}: {problems:?}"
        );
    }

    let mut opus = r.require("opus").unwrap().clone();
    opus.skills_when = [("*.csproj".to_string(), vec!["debug".into()])].into();
    let problems = r.check_teammate(&opus);
    assert!(
        problems.iter().all(|p| !p.contains("skills_when")),
        "{problems:?}"
    );
    opus.disable_skills = true;
    assert!(r
        .check_teammate(&opus)
        .iter()
        .any(|p| p.contains("opus: skills_when adds skills, but skills cannot load")));
}

fn category_lines(problems: Vec<String>) -> Vec<String> {
    problems
        .into_iter()
        .filter(|p| p.contains("categor"))
        .collect()
}

fn worker(categories: &[Category]) -> Teammate {
    let mut t = Roster::builtin()
        .unwrap()
        .require("rust-developer")
        .unwrap()
        .clone();
    t.name = "fu-b03".into();
    t.categories = categories.to_vec();
    t
}

fn rules_for(t: &Teammate) -> Vec<String> {
    category_lines(Roster::builtin().unwrap().check_teammate(t))
}

#[test]
fn fu_b03_the_builtin_roster_has_no_category_problem() {
    assert_eq!(
        category_lines(Roster::builtin().unwrap().check()),
        Vec::<String>::new()
    );
}

#[test]
fn fu_b03_a_teammate_with_1_or_2_categories_passes() {
    assert!(rules_for(&worker(&[Category::Rust])).is_empty());
    assert!(rules_for(&worker(&[Category::Rust, Category::Backend])).is_empty());
}

#[test]
fn fu_b03_a_teammate_that_is_not_generic_without_categories_fails() {
    assert_eq!(
        rules_for(&worker(&[])),
        ["fu-b03: categories is empty; a teammate that is not generic needs 1 or 2"]
    );
}

#[test]
fn fu_b03_more_than_2_categories_fail() {
    let t = worker(&[Category::Rust, Category::Backend, Category::Web]);
    assert_eq!(
        rules_for(&t),
        ["fu-b03: categories has 3 values; a teammate holds at most 2"]
    );
}

#[test]
fn fu_b03_a_duplicate_category_fails() {
    assert_eq!(
        rules_for(&worker(&[Category::Rust, Category::Rust])),
        ["fu-b03: categories names rust twice"]
    );
}

#[test]
fn fu_b03_categories_on_a_generic_teammate_fail() {
    let mut t = worker(&[Category::General]);
    t.generic = true;
    assert_eq!(
        rules_for(&t),
        ["fu-b03: a generic teammate takes no categories; delete the categories line"]
    );
}

#[test]
fn fu_b03_an_unknown_category_fails_parsing() {
    let text =
        "---\nname: a\nbrief_description: b\nagent: claude\ncategories: [cooking]\n---\nbody\n";
    assert!(parse_teammate("a", text).is_err());
}

#[test]
fn fu_b03_a_category_no_teammate_holds_fails_except_general() {
    let mut r = Roster::builtin().unwrap();
    r.teammates.retain(|_, t| {
        !t.categories.contains(&Category::Audio) && !t.categories.contains(&Category::General)
    });
    assert_eq!(
        category_lines(r.check()),
        ["category audio has no offered or non-generic teammate; label 1 in teammates/"]
    );
}
