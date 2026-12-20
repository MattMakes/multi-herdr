use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::skill_graph::bundled_searcher;
use horch_core::roster::{ProjectFacts, Roster};
use horch_core::skill_graph::search::load_first::resolve_load_first_skills;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::Category;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::map::{Selector, TicketView, AUTO_PERSONA_ENABLED};
use horch_core::taskledger::model::WorkKind;

struct Ticket {
    title: String,
    skills: Vec<String>,
    persona: Option<String>,
    holdout: bool,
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
    text.lines().map(parse_row).collect()
}

fn parse_row(line: &str) -> Ticket {
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(cols.len(), 4, "{line}");
    assert!(cols[3] == "tune" || cols[3] == "holdout", "{line}");
    Ticket {
        title: cols[0].to_owned(),
        skills: cols[1].split(' ').map(str::to_owned).collect(),
        persona: (cols[2] != "-").then(|| cols[2].to_owned()),
        holdout: cols[3] == "holdout",
    }
}

fn split(rows: Vec<Ticket>) -> (Vec<Ticket>, Vec<Ticket>) {
    rows.into_iter().partition(|t| !t.holdout)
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
fn the_fixture_holds_81_labelled_titles_61_to_tune_and_20_held_out() {
    let rows = tickets();
    assert_eq!(rows.len(), 81);
    assert!(rows
        .iter()
        .all(|t| !t.skills.is_empty() && !t.title.is_empty()));
    assert_eq!(rows.iter().filter(|t| t.persona.is_some()).count(), 78);
    let (tuning, holdout) = split(rows);
    assert_eq!((tuning.len(), holdout.len()), (61, 20));
}

#[test]
fn search_rank_meets_the_floor_on_the_tuning_titles() {
    let (tuning, _) = split(tickets());
    let got = rates(bundled_searcher(), &tuning);
    let floor = Floor {
        top1: 28,
        top3: 40,
        top5: 45,
        precision: 0.74,
        persona_top3: 20,
    };
    assert_floor("tuning", got, floor);
}

#[test]
fn search_rank_meets_the_floor_on_the_holdout_titles() {
    let (_, holdout) = split(tickets());
    let got = rates(bundled_searcher(), &holdout);
    let floor = Floor {
        top1: 9,
        top3: 10,
        top5: 11,
        precision: 0.75,
        persona_top3: 7,
    };
    assert_floor(
        "holdout (the operator set top 5 from 12 to 11 and LOAD FIRST precision from 0.85 to 0.75 after the catalog grew by 53 skills)",
        got,
        floor,
    );
}

const GENERIC_POOL: [&str; 15] = [
    "antigravity",
    "codex-luna",
    "codex-network",
    "codex-sol",
    "codex-terra",
    "opencode-lightning",
    "opencode-pickle",
    "opencode-ultra",
    "opus",
    "opus-domain",
    "opus-hardening",
    "pi",
    "prime",
    "sonnet",
    "sonnet-feature",
];

const MIN_CATEGORY_MEMBERSHIP: f64 = 0.85;
const PRE_REPAIR_HOLDOUT_SHORTLIST_TOP3: usize = 23;
const HOLDOUT_SHORTLIST_TOP3_FLOOR: usize = 22;
const AUTO_PERSONA_MIN_TOP1: f64 = 0.80;
const AUTO_PERSONA_MIN_PRECISION: f64 = 0.90;

const _: () = assert!(!AUTO_PERSONA_ENABLED);

struct RealTicket {
    id: String,
    project: String,
    title: String,
    goal: String,
    kind: Option<WorkKind>,
    category: Category,
    persona: String,
    holdout: bool,
}

impl RealTicket {
    fn specialist(&self) -> bool {
        !GENERIC_POOL.contains(&self.persona.as_str())
    }

    fn text(&self) -> String {
        format!("# {}\n\n## Goal\n\n{}\n", self.title, self.goal)
    }
}

fn real_tickets() -> Vec<RealTicket> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/skill_search/real_tickets.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(parse_real_row).collect()
}

fn parse_real_row(line: &str) -> RealTicket {
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(cols.len(), 9, "{line}");
    assert!(cols[8] == "tuning" || cols[8] == "holdout", "{line}");
    RealTicket {
        id: cols[0].to_owned(),
        project: cols[1].to_owned(),
        title: cols[2].to_owned(),
        goal: cols[3].to_owned(),
        kind: (cols[4] != "-").then(|| WorkKind::parse(cols[4]).unwrap()),
        category: Category::parse(cols[6]).unwrap(),
        persona: cols[7].to_owned(),
        holdout: cols[8] == "holdout",
    }
}

fn real_split(holdout: bool) -> Vec<RealTicket> {
    real_tickets()
        .into_iter()
        .filter(|t| t.holdout == holdout)
        .collect()
}

fn project_facts(project: &str) -> ProjectFacts {
    match project {
        "multi-herdr" => repository_facts(),
        "gateway" => ProjectFacts::from_names(["Cargo.toml", "Cargo.lock", "crates", "xtask"]),
        "pi-worker" => ProjectFacts::from_names(["package.json", "tsconfig.json", "src", "test"]),
        "kagent" => ProjectFacts::from_names(["README.md", "agents", "cluster", "images"]),
        _ => ProjectFacts::from_names(["project.godot", "justfile", "README.md", "tests"]),
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Selection {
    rows: usize,
    in_category: usize,
    top1: usize,
    top3: usize,
}

impl Selection {
    fn membership(&self) -> f64 {
        self.in_category as f64 / self.rows.max(1) as f64
    }

    fn top1_rate(&self) -> f64 {
        self.top1 as f64 / self.rows.max(1) as f64
    }
}

fn selector_for(project: &str) -> Selector {
    Selector::new(
        SkillCatalog::bundled().unwrap(),
        Roster::builtin().unwrap(),
        Some(project_facts(project)),
    )
    .unwrap()
}

fn score_selection(selector: &Selector, roster: &Roster, t: &RealTicket, s: &mut Selection) {
    let teammate = roster.get(&t.persona).unwrap();
    s.rows += 1;
    s.in_category += usize::from(teammate.categories.contains(&t.category));
    let text = t.text();
    let list = selector.shortlist(&TicketView {
        text: &text,
        category: Some(t.category),
        skills: &[],
        kind: t.kind,
        primary: None,
    });
    let at = list.picks.iter().position(|p| p.name == t.persona);
    s.top1 += usize::from(at == Some(0));
    s.top3 += usize::from(at.is_some());
}

fn selection(rows: &[RealTicket]) -> Selection {
    let roster = Roster::builtin().unwrap();
    let mut selectors: BTreeMap<&str, Selector> = BTreeMap::new();
    let mut s = Selection::default();
    for t in rows.iter().filter(|t| t.specialist()) {
        let selector = selectors
            .entry(t.project.as_str())
            .or_insert_with(|| selector_for(&t.project));
        score_selection(selector, &roster, t, &mut s);
    }
    s
}

fn shown(set: &str, s: Selection) -> String {
    format!(
        "{set}: {s:?} membership {:.3} top 1 {:.3}",
        s.membership(),
        s.top1_rate()
    )
}

fn benchmark_titles() -> BTreeSet<String> {
    tickets().iter().map(|t| t.title.replace('`', "")).collect()
}

#[test]
fn fu_b14_the_real_fixture_holds_101_labelled_tasks_51_to_tune_and_50_held_out() {
    let rows = real_tickets();
    let roster = Roster::builtin().unwrap();
    let known = benchmark_titles();
    assert_eq!(rows.len(), 101);
    let ids: BTreeSet<&str> = rows.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), rows.len());
    for t in &rows {
        assert!(roster.get(&t.persona).is_some(), "{}: {}", t.id, t.persona);
        assert!(!known.contains(&t.title.replace('`', "")), "{}", t.title);
        assert!(!t.goal.contains("/Users/"), "{}", t.id);
    }
    let projects: BTreeSet<&str> = rows.iter().map(|t| t.project.as_str()).collect();
    assert_eq!(projects.len(), 12, "{projects:?}");
    assert_eq!(rows.iter().filter(|t| t.specialist()).count(), 83);
    assert_eq!(rows.iter().filter(|t| t.holdout).count(), 50);
}

#[test]
fn fu_b15_specialist_category_membership_meets_085_on_the_held_out_tasks() {
    let tuning = selection(&real_split(false));
    let holdout = selection(&real_split(true));
    let report = format!(
        "{} | {}",
        shown("tuning", tuning),
        shown("holdout", holdout)
    );
    assert!(
        holdout.membership() >= MIN_CATEGORY_MEMBERSHIP,
        "{report}: specialist category membership below {MIN_CATEGORY_MEMBERSHIP}"
    );
}

#[test]
fn fu_b15_printed_shortlist_top3_holds_the_post_repair_value_on_the_held_out_tasks() {
    let holdout = selection(&real_split(true));
    assert!(
        holdout.top3 >= HOLDOUT_SHORTLIST_TOP3_FLOOR,
        "{}: printed shortlist top 3 below {HOLDOUT_SHORTLIST_TOP3_FLOOR}; the operator set this floor to the post-repair result; the ranking repairs lose 1 row (R002) against the baseline before them (a0a77257e, {PRE_REPAIR_HOLDOUT_SHORTLIST_TOP3})",
        shown("holdout", holdout)
    );
}

fn auto_persona_allowed(top1: f64, precision: f64) -> bool {
    top1 >= AUTO_PERSONA_MIN_TOP1 && precision >= AUTO_PERSONA_MIN_PRECISION
}

#[test]
fn fu_b15_auto_persona_stays_off_until_the_held_out_top1_and_precision_reach_the_gate() {
    let holdout = selection(&real_split(true));
    let (_, benchmark) = split(tickets());
    let precision = rates(bundled_searcher(), &benchmark).precision();
    let allowed = auto_persona_allowed(holdout.top1_rate(), precision);
    assert!(
        !AUTO_PERSONA_ENABLED || allowed,
        "{}: LOAD FIRST precision {precision:.3}; auto persona needs top 1 >= {AUTO_PERSONA_MIN_TOP1} and precision >= {AUTO_PERSONA_MIN_PRECISION}",
        shown("holdout", holdout)
    );
}
