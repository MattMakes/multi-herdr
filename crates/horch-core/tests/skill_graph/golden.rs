use std::collections::{BTreeMap, BTreeSet};

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Needs {
    Bm25,
    Forms,
}

#[derive(Debug)]
pub(super) struct GoldenQuery {
    pub(super) id: String,
    pub(super) query: String,
    pub(super) needs: Needs,
    pub(super) skills: Vec<String>,
    pub(super) teammates: Vec<String>,
}

fn fixture_text(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/skill_search")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn rows<'a>(text: &'a str, header: &str) -> impl Iterator<Item = Vec<&'a str>> {
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(header), "the header of the fixture");
    lines.map(|line| line.split('\t').collect())
}

fn names(cell: &str) -> Vec<String> {
    if cell == "-" {
        return Vec::new();
    }
    cell.split(' ').map(str::to_owned).collect()
}

fn needs_of(cell: &str, id: &str) -> Needs {
    match cell {
        "bm25" => Needs::Bm25,
        "forms" => Needs::Forms,
        other => panic!("{id}: needs is {other:?}, not bm25 or forms"),
    }
}

pub(super) fn golden_queries() -> Vec<GoldenQuery> {
    rows(
        &fixture_text("golden.tsv"),
        "id\tquery\tneeds\tskills\tteammates",
    )
    .map(|cols| {
        assert_eq!(cols.len(), 5, "{cols:?}");
        GoldenQuery {
            id: cols[0].to_owned(),
            query: cols[1].to_owned(),
            needs: needs_of(cols[2], cols[0]),
            skills: names(cols[3]),
            teammates: names(cols[4]),
        }
    })
    .collect()
}

fn before_ranking() -> BTreeMap<String, Vec<Vec<String>>> {
    let mut by_id: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for cols in rows(&fixture_text("before.tsv"), "id\tskills\tteammates") {
        assert_eq!(cols.len(), 3, "{cols:?}");
        by_id
            .entry(cols[0].to_owned())
            .or_default()
            .push(names(cols[1]));
    }
    by_id
}

#[test]
fn the_frozen_ranking_has_1_row_of_5_skills_for_each_golden_query() {
    let golden: BTreeSet<String> = golden_queries().into_iter().map(|q| q.id).collect();
    let before = before_ranking();
    let captured: BTreeSet<String> = before.keys().cloned().collect();
    assert_eq!(captured, golden, "before.tsv and golden.tsv name other ids");
    for (id, captured) in &before {
        assert_eq!(
            captured.len(),
            1,
            "{id}: {} rows in before.tsv",
            captured.len()
        );
        assert_eq!(captured[0].len(), 5, "{id}: {:?}", captured[0]);
    }
}

#[test]
fn the_golden_queries_are_distinct_and_hold_both_kinds() {
    let golden = golden_queries();
    let mut queries: Vec<&str> = golden.iter().map(|q| q.query.as_str()).collect();
    queries.sort_unstable();
    queries.dedup();
    assert_eq!(queries.len(), golden.len(), "2 rows hold the same query");
    let forms = golden.iter().filter(|q| q.needs == Needs::Forms).count();
    assert!(forms >= 5, "{forms} forms rows");
    assert!(
        golden.len() - forms >= 5,
        "{} bm25 rows",
        golden.len() - forms
    );
}

fn bundled_searcher() -> Searcher {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = horch_core::roster::Roster::builtin().unwrap();
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap();
    Searcher::new(&inputs)
}

#[test]
fn every_bm25_golden_query_has_its_skills_in_the_top_3() {
    let searcher = bundled_searcher();
    let mut misses = Vec::new();
    for q in golden_queries()
        .into_iter()
        .filter(|q| q.needs == Needs::Bm25)
    {
        let response = searcher.search(&SearchRequest::new(&q.query)).unwrap();
        let top: Vec<&str> = ids(&response).into_iter().take(3).collect();
        if !q.skills.iter().all(|s| top.contains(&s.as_str())) {
            misses.push(format!("{}: {:?} not all in {top:?}", q.id, q.skills));
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn every_golden_expectation_names_a_bundled_skill_and_a_builtin_teammate() {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = horch_core::roster::Roster::builtin().unwrap();
    for q in golden_queries() {
        assert!(!q.skills.is_empty(), "{}: no expected skill", q.id);
        for skill in &q.skills {
            assert!(
                catalog.lookup(skill).is_some(),
                "{}: no skill {skill}",
                q.id
            );
        }
        for teammate in &q.teammates {
            assert!(
                roster.get(teammate).is_some(),
                "{}: no teammate {teammate}",
                q.id
            );
        }
    }
}
