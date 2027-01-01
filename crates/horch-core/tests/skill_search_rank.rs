use std::collections::BTreeMap;
use std::path::Path;

use crate::skill_graph::bundled_searcher;
use horch_core::roster::{ProjectFacts, Roster};
use horch_core::routing::runs_on::Computer;
use horch_core::skill_graph::search::load_first::resolve_load_first_skills;
use horch_core::skill_graph::search::{rank_workflows, SearchRequest, SearchedWorkflow, Searcher};
use horch_core::skill_graph::Category;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::map::{Selector, TicketView, AUTO_PERSONA_ENABLED};
use horch_core::taskledger::model::WorkKind;
use horch_core::workflows::catalog::WorkflowCatalog;
use horch_core::workflows::schema::Workflow;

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
fn every_persona_of_the_benchmark_titles_is_in_the_roster() {
    let roster = Roster::builtin().unwrap();
    for name in tickets().iter().filter_map(|t| t.persona.as_ref()) {
        assert!(roster.get(name).is_some(), "{name} is not a teammate");
    }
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

fn skills_not_first(query_of: impl Fn(&str) -> String) -> Vec<String> {
    let searcher = bundled_searcher();
    let is_first = |id: &str| {
        let mut request = SearchRequest::new(&query_of(id));
        request.skill_limit = 1;
        let found = searcher.search(&request).unwrap().skills;
        found.first().is_some_and(|hit| hit.id == id)
    };
    let ids = searcher.graph().skills.keys();
    ids.filter(|id| !is_first(id)).cloned().collect()
}

fn spaced_upper_case(id: &str) -> String {
    format!(" {} ", id.replace('-', "  ").to_ascii_uppercase())
}

#[test]
fn the_id_of_each_bundled_skill_finds_it_in_place_1() {
    let missed = skills_not_first(str::to_owned);
    assert!(missed.is_empty(), "{} ids: {missed:?}", missed.len());
}

#[test]
fn the_id_of_a_skill_with_spaces_and_upper_case_finds_it_in_place_1() {
    let missed = skills_not_first(spaced_upper_case);
    assert!(missed.is_empty(), "{} ids: {missed:?}", missed.len());
}

fn bundled_workflows() -> Vec<Workflow> {
    let catalog = WorkflowCatalog::bundled();
    catalog
        .ids()
        .iter()
        .map(|id| catalog.load(id).unwrap())
        .collect()
}

fn without_skills(workflows: &[Workflow]) -> Vec<SearchedWorkflow<'_>> {
    let searched = |workflow| SearchedWorkflow {
        workflow,
        skills: Vec::new(),
    };
    workflows.iter().map(searched).collect()
}

fn workflows_not_first(workflows: &[Workflow], query_of: impl Fn(&str) -> String) -> Vec<&str> {
    let searched = without_skills(workflows);
    let is_first = |id: &str| {
        let found = rank_workflows(&searched, &query_of(id));
        found.first().is_some_and(|hit| hit.id == id)
    };
    let ids = workflows.iter().map(|w| w.id.as_str());
    ids.filter(|id| !is_first(id)).collect()
}

#[test]
fn the_id_of_each_bundled_workflow_finds_it_in_place_1() {
    let workflows = bundled_workflows();
    assert_eq!(
        workflows_not_first(&workflows, str::to_owned),
        [""; 0],
        "as written"
    );
    assert_eq!(
        workflows_not_first(&workflows, spaced_upper_case),
        [""; 0],
        "with spaces and upper case"
    );
}

#[test]
fn a_workflow_id_of_common_words_finds_it_before_a_workflow_with_a_higher_score() {
    let mut workflows = bundled_workflows();
    workflows[0].id = "do-it".into();
    workflows[1].id = "video".into();
    assert_eq!(workflows_not_first(&workflows, spaced_upper_case), [""; 0]);
    assert_eq!(workflows_not_first(&workflows, str::to_owned), [""; 0]);
}

struct WorkflowRequest {
    text: String,
    workflow: String,
    holdout: bool,
}

fn workflow_requests() -> Vec<WorkflowRequest> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workflow_search/requests.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().map(parse_workflow_request).collect()
}

fn parse_workflow_request(line: &str) -> WorkflowRequest {
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(cols.len(), 3, "{line}");
    assert!(cols[2] == "tune" || cols[2] == "holdout", "{line}");
    WorkflowRequest {
        text: cols[0].to_owned(),
        workflow: cols[1].to_owned(),
        holdout: cols[2] == "holdout",
    }
}

fn workflow_requests_not_in_the_first_3(requests: &[&WorkflowRequest]) -> Vec<String> {
    let workflows = bundled_workflows();
    let searched = without_skills(&workflows);
    let place_of = |request: &WorkflowRequest| {
        let hits = rank_workflows(&searched, &request.text);
        hits.iter().position(|hit| hit.id == request.workflow)
    };
    requests
        .iter()
        .map(|request| (request, place_of(request)))
        .filter(|(_, place)| place.is_none_or(|at| at >= 3))
        .map(|(request, place)| format!("{} {place:?}: {}", request.workflow, request.text))
        .collect()
}

fn assert_most_are_in_the_first_3(requests: &[&WorkflowRequest], floor: usize) {
    let missed = workflow_requests_not_in_the_first_3(requests);
    let found = requests.len() - missed.len();
    assert!(
        found >= floor,
        "{found} of {} requests find their workflow in the first 3, below {floor}:\n{}",
        requests.len(),
        missed.join("\n")
    );
}

#[test]
fn each_bundled_workflow_has_a_plain_request_in_both_sets() {
    let requests = workflow_requests();
    for workflow in bundled_workflows() {
        for holdout in [false, true] {
            let is_asked = |r: &WorkflowRequest| r.workflow == workflow.id && r.holdout == holdout;
            assert!(
                requests.iter().any(is_asked),
                "{} holdout {holdout}",
                workflow.id
            );
        }
    }
}

#[test]
fn a_service_that_takes_payments_finds_the_backend_workflow_in_the_first_3() {
    let requests = workflow_requests();
    let payments: Vec<&WorkflowRequest> = requests
        .iter()
        .filter(|r| r.text.contains("payments over HTTP"))
        .collect();
    assert_eq!(payments.len(), 2);
    assert_most_are_in_the_first_3(&payments, 2);
}

#[test]
fn the_tuning_requests_find_their_workflow_in_the_first_3() {
    let requests = workflow_requests();
    let tuning: Vec<&WorkflowRequest> = requests.iter().filter(|r| !r.holdout).collect();
    assert_most_are_in_the_first_3(&tuning, 62);
}

#[test]
fn the_holdout_requests_find_their_workflow_in_the_first_3() {
    let requests = workflow_requests();
    let holdout: Vec<&WorkflowRequest> = requests.iter().filter(|r| r.holdout).collect();
    assert_most_are_in_the_first_3(&holdout, 26);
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

fn held_out_specialist_tasks() -> Vec<RealTicket> {
    real_tickets()
        .into_iter()
        .filter(|t| t.holdout && t.specialist())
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

fn selector_for(project: &str) -> Selector {
    Selector::new(
        SkillCatalog::bundled().unwrap(),
        Roster::builtin().unwrap(),
        Some(project_facts(project)),
        Computer::with_every_harness(),
    )
    .unwrap()
}

fn shortlist_names_the_persona(selector: &Selector, t: &RealTicket) -> bool {
    let text = t.text();
    let list = selector.shortlist(&TicketView {
        text: &text,
        category: Some(t.category),
        skills: &[],
        kind: t.kind,
        primary: None,
    });
    list.picks.iter().any(|p| p.name == t.persona)
}

fn shortlist_misses(rows: &[RealTicket]) -> Vec<&str> {
    let mut selectors: BTreeMap<&str, Selector> = BTreeMap::new();
    let mut misses = Vec::new();
    for t in rows {
        let selector = selectors
            .entry(t.project.as_str())
            .or_insert_with(|| selector_for(&t.project));
        if !shortlist_names_the_persona(selector, t) {
            misses.push(t.id.as_str());
        }
    }
    misses
}

#[test]
fn fu_b14_every_persona_of_the_real_fixture_is_in_the_roster() {
    let roster = Roster::builtin().unwrap();
    for t in real_tickets() {
        assert!(roster.get(&t.persona).is_some(), "{}: {}", t.id, t.persona);
    }
}

#[test]
fn fu_b15_specialist_category_membership_meets_085_on_the_held_out_tasks() {
    let roster = Roster::builtin().unwrap();
    let rows = held_out_specialist_tasks();
    let outside: Vec<&str> = rows
        .iter()
        .filter(|t| {
            !roster
                .get(&t.persona)
                .unwrap()
                .categories
                .contains(&t.category)
        })
        .map(|t| t.id.as_str())
        .collect();
    let membership = (rows.len() - outside.len()) as f64 / rows.len() as f64;
    assert!(
        membership >= MIN_CATEGORY_MEMBERSHIP,
        "specialist category membership {membership:.3} of {} held-out tasks is below {MIN_CATEGORY_MEMBERSHIP}; outside the categories of their teammate: {outside:?}",
        rows.len()
    );
}

#[test]
fn fu_b15_printed_shortlist_top3_holds_the_post_repair_value_on_the_held_out_tasks() {
    let rows = held_out_specialist_tasks();
    let misses = shortlist_misses(&rows);
    let top3 = rows.len() - misses.len();
    assert!(
        top3 >= HOLDOUT_SHORTLIST_TOP3_FLOOR,
        "printed shortlist top 3 names the teammate of {top3} of {} held-out tasks, below {HOLDOUT_SHORTLIST_TOP3_FLOOR}; misses: {misses:?}; the operator set this floor to the post-repair result; the ranking repairs lose 1 row (R002) against the baseline before them (a0a77257e, {PRE_REPAIR_HOLDOUT_SHORTLIST_TOP3})",
        rows.len()
    );
}

struct WellKnownName {
    query: String,
    skill: String,
    place: usize,
    open_reason: Option<String>,
}

fn well_known_names() -> Vec<WellKnownName> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/skill_search/well_known_names.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().skip(1).map(parse_well_known_name).collect()
}

fn parse_well_known_name(line: &str) -> WellKnownName {
    let cols: Vec<&str> = line.split('\t').collect();
    assert_eq!(cols.len(), 4, "{line}");
    WellKnownName {
        query: cols[0].to_owned(),
        skill: cols[1].to_owned(),
        place: cols[2].parse().unwrap(),
        open_reason: (cols[3] != "-").then(|| cols[3].to_owned()),
    }
}

fn found_in_its_place(row: &WellKnownName) -> Result<(), String> {
    let mut request = SearchRequest::new(&row.query);
    request.skill_limit = row.place;
    let hits = bundled_searcher().search(&request).unwrap().skills;
    if hits.iter().any(|hit| hit.id == row.skill) {
        return Ok(());
    }
    let ids: Vec<&str> = hits.iter().map(|hit| hit.id.as_str()).collect();
    Err(format!("{:?}: {} not in {ids:?}", row.query, row.skill))
}

#[test]
fn the_well_known_name_of_a_subject_finds_its_skill() {
    let misses: Vec<String> = well_known_names()
        .iter()
        .filter(|row| row.open_reason.is_none())
        .filter_map(|row| found_in_its_place(row).err())
        .collect();
    assert!(
        misses.is_empty(),
        "{} rows:\n{}",
        misses.len(),
        misses.join("\n")
    );
}

#[test]
fn a_well_known_name_marked_open_is_still_not_found() {
    let repaired: Vec<String> = well_known_names()
        .into_iter()
        .filter(|row| row.open_reason.is_some() && found_in_its_place(row).is_ok())
        .map(|row| row.query)
        .collect();
    assert!(
        repaired.is_empty(),
        "remove the open reason of {repaired:?}"
    );
}
