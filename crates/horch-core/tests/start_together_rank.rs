use std::path::Path;

use crate::skill_graph::bundled_searcher;
use horch_core::roster::Roster;
use horch_core::skill_graph::search::{SearchRequest, Searcher};

const SETS: [&str; 3] = ["tune", "added", "holdout"];

struct Row {
    query: String,
    fits: Vec<String>,
    set: String,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Measure {
    named: usize,
    named_fit: usize,
    empty: usize,
    with_fit: usize,
}

impl Measure {
    fn precision(&self) -> f64 {
        if self.named == 0 {
            0.0
        } else {
            self.named_fit as f64 / self.named as f64
        }
    }
}

fn rows() -> Vec<Row> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/skill_search/start_together.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(parse_row).collect()
}

fn parse_row(line: &str) -> Row {
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(cols.len(), 3, "{line}");
    assert!(SETS.contains(&cols[2]), "{line}");
    Row {
        query: cols[0].to_owned(),
        fits: cols[1].split(' ').map(str::to_owned).collect(),
        set: cols[2].to_owned(),
    }
}

fn split(set: &str) -> Vec<Row> {
    rows().into_iter().filter(|r| r.set == set).collect()
}

fn start_together(searcher: &Searcher, query: &str) -> Vec<String> {
    let mut request = SearchRequest::new(query);
    request.eligibility = true;
    searcher.search(&request).unwrap().start_together
}

fn measure(searcher: &Searcher, rows: &[Row]) -> Measure {
    let mut m = Measure::default();
    for row in rows {
        let set = start_together(searcher, &row.query);
        let fit = set.iter().filter(|name| row.fits.contains(name)).count();
        m.named += set.len();
        m.named_fit += fit;
        m.empty += usize::from(set.is_empty());
        m.with_fit += usize::from(fit > 0);
    }
    m
}

fn report(searcher: &Searcher, rows: &[Row]) -> String {
    rows.iter()
        .map(|row| {
            let set = start_together(searcher, &row.query);
            format!("{} | fits {:?} | set {:?}", row.query, row.fits, set)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn assert_floor(rows: &[Row], precision: f64, with_fit: usize) {
    let searcher = bundled_searcher();
    let got = measure(searcher, rows);
    let shown = format!(
        "{got:?} precision {:.2}\n{}",
        got.precision(),
        report(searcher, rows)
    );
    assert!(
        got.precision() >= precision,
        "precision below {precision}: {shown}"
    );
    assert!(
        got.with_fit >= with_fit,
        "rows with a teammate that fits below {with_fit}: {shown}"
    );
}

#[test]
fn the_fixture_holds_45_labelled_queries_in_3_sets_of_15() {
    let all = rows();
    assert_eq!(all.len(), 45);
    assert!(all
        .iter()
        .all(|r| !r.query.is_empty() && (1..=4).contains(&r.fits.len())));
    for set in SETS {
        assert_eq!(split(set).len(), 15, "{set}");
    }
    let roster = Roster::builtin().unwrap();
    for name in all.iter().flat_map(|r| &r.fits) {
        assert!(roster.get(name).is_some(), "{name} is not a teammate");
    }
}

#[test]
fn start_together_meets_the_floor_on_the_tune_queries() {
    assert_floor(&split("tune"), 0.75, 13);
}

#[test]
fn start_together_meets_the_floor_on_the_added_tune_queries() {
    assert_floor(&split("added"), 0.20, 5);
}

#[test]
fn start_together_meets_the_floor_on_the_holdout_queries() {
    assert_floor(&split("holdout"), 0.52, 8);
}

#[test]
fn start_together_meets_the_floor_on_all_45_queries() {
    assert_floor(&rows(), 0.46, 26);
}
