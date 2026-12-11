use std::path::Path;

use horch_core::roster::Roster;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;

struct Row {
    query: String,
    fits: Vec<String>,
    tune: bool,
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
    assert!(cols[2] == "tune" || cols[2] == "holdout", "{line}");
    Row {
        query: cols[0].to_owned(),
        fits: cols[1].split(' ').map(str::to_owned).collect(),
        tune: cols[2] == "tune",
    }
}

fn split(tune: bool) -> Vec<Row> {
    rows().into_iter().filter(|r| r.tune == tune).collect()
}

fn bundled_searcher() -> Searcher {
    let catalog = SkillCatalog::bundled().unwrap();
    let roster = Roster::builtin().unwrap();
    let inputs = Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap();
    Searcher::new(&inputs)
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

fn assert_floor(tune: bool, precision: f64, with_fit: usize) {
    let rows = split(tune);
    let searcher = bundled_searcher();
    let got = measure(&searcher, &rows);
    let shown = format!(
        "{got:?} precision {:.2}\n{}",
        got.precision(),
        report(&searcher, &rows)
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
fn the_fixture_holds_30_labelled_queries_split_15_and_15() {
    let all = rows();
    assert_eq!(all.len(), 30);
    assert!(all
        .iter()
        .all(|r| !r.query.is_empty() && (1..=4).contains(&r.fits.len())));
    assert_eq!(all.iter().filter(|r| r.tune).count(), 15);
    let roster = Roster::builtin().unwrap();
    for name in all.iter().flat_map(|r| &r.fits) {
        assert!(roster.get(name).is_some(), "{name} is not a teammate");
    }
}

#[test]
fn start_together_meets_the_floor_on_the_tune_queries() {
    assert_floor(true, 0.5, 12);
}

#[test]
fn start_together_meets_the_floor_on_the_holdout_queries() {
    assert_floor(false, 0.3, 9);
}
