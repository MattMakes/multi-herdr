use super::*;
use horch_core::skill_graph::logic_of;

fn catalog_of(f: &Fixture) -> horch_core::skills::SkillCatalog {
    f.inputs().catalog
}

fn logic_found(f: &Fixture, id: &str) -> horch_core::skill_graph::SkillLogic {
    logic_of(&catalog_of(f), id)
        .unwrap()
        .unwrap_or_else(|| panic!("skill {id} has a logic graph but logic_of found none"))
}

#[test]
fn the_logic_of_a_fresh_skill_carries_both_digests_and_is_not_stale() {
    let f = Fixture::standard();
    let found = logic_found(&f, "alpha");
    let digest = content_digest_dir(&f.skills.join("alpha")).unwrap().hex();
    assert_eq!(found.logic.skill, "alpha");
    assert_eq!(found.recorded, digest);
    assert_eq!(found.actual, digest);
    assert!(!found.is_stale());
}

#[test]
fn the_logic_of_a_skill_whose_files_changed_is_stale() {
    let f = Fixture::standard();
    std::fs::write(
        f.skills.join("alpha/references/guide.md"),
        "# Tests\nChanged\n",
    )
    .unwrap();
    let found = logic_found(&f, "alpha");
    assert_ne!(found.recorded, found.actual);
    assert!(found.is_stale());
}

#[test]
fn a_recorded_digest_with_the_sha256_prefix_is_not_stale() {
    let f = Fixture::standard();
    let digest = content_digest_dir(&f.skills.join("alpha")).unwrap().hex();
    std::fs::write(
        f.logic_path("alpha"),
        ALPHA_LOGIC.replace("DIGEST", &format!("sha256:{digest}")),
    )
    .unwrap();
    let found = logic_found(&f, "alpha");
    assert!(!found.is_stale());
}

#[test]
fn a_skill_without_a_logic_graph_has_no_logic() {
    let f = Fixture::standard();
    f.skill("gamma", None);
    assert!(logic_of(&catalog_of(&f), "gamma").unwrap().is_none());
}

#[test]
fn the_logic_of_an_unknown_skill_is_an_error() {
    let f = Fixture::standard();
    let err = logic_of(&catalog_of(&f), "nope").unwrap_err();
    assert!(format!("{err:#}").contains("no skill 'nope'"), "{err:#}");
}

#[test]
fn a_logic_graph_that_does_not_parse_is_an_error_naming_the_skill() {
    let f = Fixture::standard();
    std::fs::write(f.logic_path("alpha"), "skill: [alpha\n").unwrap();
    let err = logic_of(&catalog_of(&f), "alpha").unwrap_err();
    assert!(format!("{err:#}").contains("skill 'alpha'"), "{err:#}");
}
