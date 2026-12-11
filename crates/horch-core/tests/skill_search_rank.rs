use std::path::Path;

use horch_core::roster::{ProjectFacts, Roster};
use horch_core::skill_graph::search::load_first::resolve_load_first_skills;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;

struct Ticket {
    title: String,
    skills: Vec<String>,
    persona: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Rates {
    top1: usize,
    top3: usize,
    top5: usize,
    named: usize,
    named_correct: usize,
    persona_rows: usize,
    persona_top3: usize,
}

impl Rates {
    fn precision(&self) -> f64 {
        if self.named == 0 {
            0.0
        } else {
            self.named_correct as f64 / self.named as f64
        }
    }
}

fn tickets() -> Vec<Ticket> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/skill_search/tickets.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows: Vec<Ticket> = text.lines().map(parse_row).collect();
    rows.sort_by(|a, b| a.title.cmp(&b.title));
    rows
}

fn parse_row(line: &str) -> Ticket {
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(cols.len(), 3, "{line}");
    Ticket {
        title: cols[0].to_owned(),
        skills: cols[1].split(' ').map(str::to_owned).collect(),
        persona: (cols[2] != "-").then(|| cols[2].to_owned()),
    }
}

fn split(rows: Vec<Ticket>) -> (Vec<Ticket>, Vec<Ticket>) {
    let (mut tuning, mut holdout) = (Vec::new(), Vec::new());
    for (i, row) in rows.into_iter().enumerate() {
        if i % 2 == 0 {
            tuning.push(row);
        } else {
            holdout.push(row);
        }
    }
    (tuning, holdout)
}

fn repository_facts() -> ProjectFacts {
    ProjectFacts::from_names([
        "Cargo.toml",
        "Cargo.lock",
        "crates",
        "horch",
        "horch-core",
        "skills",
        "teammates",
        "docs",
        "scripts",
        "tests",
        "justfile",
        "README.md",
        "CHANGELOG.md",
        "AGENTS.md",
        "GLOSSARY.md",
    ])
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

fn rank_of(found: &[String], expected: &[String]) -> Option<usize> {
    found.iter().position(|id| expected.contains(id))
}

fn score_ticket(searcher: &Searcher, facts: &ProjectFacts, t: &Ticket, r: &mut Rates) {
    let mut request = SearchRequest::new(&t.title);
    request.project = Some(facts.clone());
    request.skill_limit = 5;
    let response = searcher.search(&request).unwrap();
    let ids: Vec<String> = response.skills.iter().map(|h| h.id.clone()).collect();
    let rank = rank_of(&ids, &t.skills);
    r.top1 += usize::from(rank.is_some_and(|at| at < 1));
    r.top3 += usize::from(rank.is_some_and(|at| at < 3));
    r.top5 += usize::from(rank.is_some());
    if let Some(persona) = &t.persona {
        r.persona_rows += 1;
        let top3 = response
            .teammates
            .iter()
            .take(3)
            .any(|h| &h.name == persona);
        r.persona_top3 += usize::from(top3);
    }
    let named = resolve_load_first_skills(
        &[],
        &t.title,
        "",
        t.persona.as_deref(),
        Some(facts),
        searcher,
    )
    .unwrap();
    r.named += named.len();
    r.named_correct += named.iter().filter(|id| t.skills.contains(id)).count();
}

fn rates(searcher: &Searcher, rows: &[Ticket]) -> Rates {
    let facts = repository_facts();
    let mut r = Rates::default();
    for t in rows {
        score_ticket(searcher, &facts, t, &mut r);
    }
    r
}

struct Floor {
    top1: usize,
    top3: usize,
    top5: usize,
    precision: f64,
    persona_top3: usize,
}

fn assert_floor(set: &str, got: Rates, floor: Floor) {
    let shown = format!("{set}: {got:?} precision {:.2}", got.precision());
    assert!(
        got.top1 >= floor.top1,
        "{shown}: top 1 below {}",
        floor.top1
    );
    assert!(
        got.top3 >= floor.top3,
        "{shown}: top 3 below {}",
        floor.top3
    );
    assert!(
        got.top5 >= floor.top5,
        "{shown}: top 5 below {}",
        floor.top5
    );
    assert!(
        got.precision() >= floor.precision,
        "{shown}: LOAD FIRST precision below {}",
        floor.precision
    );
    assert!(
        got.persona_top3 >= floor.persona_top3,
        "{shown}: persona top 3 below {}",
        floor.persona_top3
    );
}

#[test]
fn the_fixture_holds_40_labelled_titles_split_20_and_20() {
    let rows = tickets();
    assert_eq!(rows.len(), 40);
    assert!(rows
        .iter()
        .all(|t| !t.skills.is_empty() && !t.title.is_empty()));
    assert_eq!(rows.iter().filter(|t| t.persona.is_some()).count(), 39);
    let (tuning, holdout) = split(rows);
    assert_eq!((tuning.len(), holdout.len()), (20, 20));
}

#[test]
fn search_rank_meets_the_floor_on_the_tuning_titles() {
    let (tuning, _) = split(tickets());
    let got = rates(&bundled_searcher(), &tuning);
    let floor = Floor {
        top1: 6,
        top3: 6,
        top5: 6,
        precision: 0.5,
        persona_top3: 5,
    };
    assert_floor("tuning", got, floor);
}

#[test]
fn search_rank_meets_the_floor_on_the_holdout_titles() {
    let (_, holdout) = split(tickets());
    let got = rates(&bundled_searcher(), &holdout);
    let floor = Floor {
        top1: 5,
        top3: 6,
        top5: 7,
        precision: 0.5,
        persona_top3: 5,
    };
    assert_floor("holdout", got, floor);
}
