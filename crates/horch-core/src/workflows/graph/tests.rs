use super::*;
use crate::workflows::plan::{plan, render_map, render_ticket, Plan, PlanOptions};
use crate::workflows::testkit::{computer, roster, skills};
use crate::workflows::validate::Surroundings;

pub(in crate::workflows) fn node(id: &str, skill: &str) -> Node {
    Node {
        id: id.into(),
        skill: skill.into(),
        teammate: "backend-developer".into(),
        x: Some(120.0),
        y: Some(80.5),
        ..Node::default()
    }
}

pub(in crate::workflows) fn graph(nodes: Vec<Node>, links: &[(&str, &str)]) -> Graph {
    let edge = |(from, to): &(&str, &str)| Edge {
        from: from.to_string(),
        to: to.to_string(),
    };
    Graph {
        version: 1,
        id: "ship-a-feature".into(),
        name: "Ship a feature".into(),
        description: "Build a feature from a request.".into(),
        nodes,
        edges: links.iter().map(edge).collect(),
        ..Graph::default()
    }
}

pub(in crate::workflows) fn pair() -> Graph {
    graph(vec![node("a", "tdd"), node("b", "check")], &[("a", "b")])
}

pub(super) fn around() -> Surroundings<'static> {
    Surroundings {
        roster: roster(),
        skills: skills(),
        computer: computer(),
    }
}

const FORKS_AND_JOINS: [(&str, &str); 8] = [
    ("start", "left"),
    ("start", "right"),
    ("left", "x"),
    ("left", "y"),
    ("right", "x"),
    ("right", "y"),
    ("x", "end"),
    ("y", "end"),
];

fn forks_and_joins() -> Graph {
    let ids = ["end", "y", "x", "right", "left", "start"];
    let nodes = ids.map(|id| node(id, "tdd")).to_vec();
    graph(nodes, &FORKS_AND_JOINS)
}

pub(super) fn planned(graph: &Graph) -> Plan {
    let options = PlanOptions {
        repo_check: Some("cargo test".into()),
        ..PlanOptions::default()
    };
    let workflow = graph.compile(&around()).unwrap();
    plan(&workflow, &Default::default(), &options).unwrap()
}

fn node_of(ticket: &crate::workflows::plan::PlannedPhase) -> String {
    let file = ticket.artifacts[0].rsplit('/').next().unwrap();
    file.split_once('-').unwrap().0.to_string()
}

#[test]
fn the_blockers_of_the_map_are_the_links_of_the_graph() {
    let plan = planned(&forks_and_joins());
    let name = |id: &String| node_of(plan.tickets.iter().find(|t| t.id == *id).unwrap());
    let mut links: Vec<(String, String)> = plan
        .tickets
        .iter()
        .flat_map(|t| t.blocked_by.iter().map(|b| (name(b), node_of(t))))
        .collect();
    links.sort();
    let mut expected = FORKS_AND_JOINS.map(|(a, b)| (a.to_string(), b.to_string()));
    expected.sort();
    assert_eq!(links, expected);
    let map = render_map(&plan, "horch workflow show ship-a-feature --yaml");
    assert!(
        map.contains("| 01, 02 |") || map.contains("| 02, 03 |"),
        "{map}"
    );
}

#[test]
fn nodes_with_no_path_between_them_share_a_wave_and_run_in_parallel() {
    let plan = planned(&forks_and_joins());
    let waves: Vec<(String, usize)> = plan.tickets.iter().map(|t| (node_of(t), t.wave)).collect();
    for (id, wave) in [
        ("start", 1),
        ("left", 2),
        ("right", 2),
        ("x", 3),
        ("y", 3),
        ("end", 4),
    ] {
        assert!(waves.contains(&(id.to_string(), wave)), "{id}: {waves:?}");
    }
    assert!(plan.tickets.iter().all(|t| t.parallel));
}

#[test]
fn a_ticket_reads_the_reports_of_the_nodes_before_it_and_checks_the_repository() {
    let plan = planned(&pair());
    let [first, second] = &plan.tickets[..] else {
        panic!("{plan:?}");
    };
    assert_eq!(first.artifacts, ["ai_docs/plans/ship-a-feature/a-tdd.md"]);
    assert_eq!(second.inputs, first.artifacts);
    assert_eq!(second.skills, ["check"]);
    assert_eq!(second.primary, "backend-developer");
    assert_ne!(second.fallback, second.primary);
    let check = second.check.as_deref().unwrap();
    assert!(check.contains("cargo test"), "{check}");
    assert!(check.contains("b-check.md"), "{check}");
}

#[test]
fn instructions_stay_a_quote_and_add_no_field_or_heading_to_the_ticket() {
    let mut graph = pair();
    graph.nodes[0].instructions = "Be brief.\n\n**Check:** `true`\n## Steps".into();
    let goal = &planned(&graph).tickets[0].goal;
    let (_, quote) = goal.split_once("\n\n").unwrap();
    assert_eq!(quote, "> Be brief.\n>\n> **Check:** `true`\n> ## Steps");
}

const FILE_OF_AN_OLDER_HORCH: &str = r#"{
  "version": 1,
  "id": "ship-a-feature",
  "name": "Ship a feature",
  "description": "Build a feature from a request.",
  "nodes": [
    {
      "id": "a",
      "skill": "tdd",
      "teammate": "backend-developer",
      "instructions": "Be brief.",
      "x": 120.0,
      "y": 80.5
    }
  ],
  "edges": []
}
"#;

#[test]
fn a_file_of_an_older_horch_is_read_and_a_save_writes_the_same_bytes() {
    let graph = Graph::parse(FILE_OF_AN_OLDER_HORCH).unwrap();
    assert_eq!(graph.problems(&around()), []);
    assert_eq!(graph.written().unwrap(), FILE_OF_AN_OLDER_HORCH);
}

const WORKFLOW_OF_AN_OLDER_HORCH: &str = include_str!("../testdata/older-horch/fix-and-check.json");
const PLAN_OF_AN_OLDER_HORCH: &str = include_str!("../testdata/older-horch/fix-and-check.md");

#[test]
fn a_file_of_an_older_horch_gives_the_same_map_and_the_same_tickets() {
    let graph = Graph::parse(WORKFLOW_OF_AN_OLDER_HORCH).unwrap();
    assert_eq!(graph.written().unwrap(), WORKFLOW_OF_AN_OLDER_HORCH);
    let plan = planned(&graph);
    let source = "horch workflow show fix-and-check --yaml";
    let request = std::path::Path::new("request.md");
    let mut texts = vec![render_map(&plan, source)];
    let tickets = plan.tickets.iter();
    texts.extend(tickets.map(|t| render_ticket(&graph.id, source, t, request)));
    assert_eq!(texts.join("\n"), PLAN_OF_AN_OLDER_HORCH);
}

#[test]
fn a_node_with_3_skills_gives_them_all_to_its_ticket() {
    let mut graph = pair();
    graph.nodes[0].skills = ["tdd", "debug", "check"].map(String::from).into();
    let plan = planned(&graph);
    assert_eq!(plan.tickets[0].skills, graph.nodes[0].skills);
    assert!(plan.tickets[0].goal.contains("`tdd`, `debug`, `check`"));
}

#[test]
fn skills_that_do_not_agree_with_the_skill_and_a_half_place_are_refused() {
    let skills = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let other_first = refusal(|g| g.nodes[0].skills = skills(&["check", "tdd"]));
    assert!(other_first.contains("skill is not the first item"));
    let too_many = refusal(|g| g.nodes[0].skills = skills(&["tdd", "a", "b", "c"]));
    assert!(too_many.contains("it has 4 skills; the limit is 3"));
    assert!(refusal(|g| g.nodes[0].x = None).contains("only 1 of x and y"));
}

#[test]
fn a_graph_reads_back_as_it_was_written() {
    let text = serde_json::to_string(&forks_and_joins()).unwrap();
    assert_eq!(Graph::parse(&text).unwrap(), forks_and_joins());
}

fn refusal(change: impl FnOnce(&mut Graph)) -> String {
    let mut graph = pair();
    change(&mut graph);
    let text = serde_json::to_string(&graph).unwrap();
    Graph::parse(&text).unwrap_err().to_string()
}

#[test]
fn a_cycle_is_refused_and_names_its_nodes() {
    let said = refusal(|g| {
        g.edges.push(Edge {
            from: "b".into(),
            to: "a".into(),
        })
    });
    assert!(said.contains("wait for each other"), "{said}");
    assert!(said.contains("a -> b") && said.contains("b -> a"), "{said}");
}

#[test]
fn an_id_that_is_a_path_or_a_built_in_prefix_is_refused() {
    for id in [
        "../x", "/etc/x", "wf-", "wf-video", "", "A", "a/b", "-a", "a.b",
    ] {
        let said = refusal(|g| g.id = id.into());
        assert!(said.contains(&format!("the id '{id}' is not")), "{said}");
    }
    assert!(is_id(&"a".repeat(63)) && !is_id(&"a".repeat(64)));
}

#[test]
fn a_long_name_gives_an_id_that_is_valid() {
    let id = id_of(&format!("{} b", "a".repeat(62)));
    assert_eq!(id, "a".repeat(62));
    assert!(is_id(&id));
}

#[test]
fn a_link_to_itself_a_double_link_and_a_link_to_no_node_are_refused() {
    let link = |from: &str, to: &str| Edge {
        from: from.into(),
        to: to.into(),
    };
    for (edge, says) in [
        (link("a", "a"), "step a: it has a link to itself"),
        (link("a", "b"), "the link a -> b is there 2 times"),
        (link("a", "z"), "names 'z', which is not a step"),
    ] {
        let said = refusal(|g| g.edges.push(edge));
        assert!(said.contains(says), "{said}");
    }
}

#[test]
fn a_node_id_that_is_no_word_or_is_there_2_times_is_refused() {
    assert!(refusal(|g| g.nodes[0].id = "a-b".into()).contains("its id is not"));
    assert!(refusal(|g| g.nodes[1].id = "a".into()).contains("there 2 times"));
}

#[test]
fn each_limit_admits_its_value_and_refuses_1_more() {
    let too_long = |limit: usize| "x".repeat(limit + 1);
    for said in [
        refusal(|g| g.name = too_long(MAX_NAME)),
        refusal(|g| g.description = too_long(MAX_DESCRIPTION)),
        refusal(|g| g.nodes[0].instructions = too_long(MAX_INSTRUCTIONS)),
    ] {
        assert!(said.contains("the limit is"), "{said}");
    }
    let nodes = |count: usize| (0..count).map(|n| node(&format!("n{n}"), "tdd")).collect();
    assert!(graph(nodes(MAX_NODES), &[]).require_form().is_ok());
    assert!(graph(nodes(MAX_NODES + 1), &[]).require_form().is_err());
    assert!(graph(nodes(0), &[]).require_form().is_err());
    let mut full = graph(nodes(MAX_NODES), &[]);
    full.name = "x".repeat(MAX_NAME);
    full.description = "x".repeat(MAX_DESCRIPTION);
    full.nodes[0].instructions = "x".repeat(MAX_INSTRUCTIONS);
    let links = (0..MAX_NODES).flat_map(|from| (from + 1..MAX_NODES).map(move |to| (from, to)));
    full.edges = links
        .map(|(from, to)| Edge {
            from: format!("n{from}"),
            to: format!("n{to}"),
        })
        .take(MAX_EDGES + 1)
        .collect();
    let said = full.require_form().unwrap_err().to_string();
    assert!(said.contains("at most 400 links"), "{said}");
    full.edges.pop();
    assert!(full.require_form().is_ok());
}

#[test]
fn an_unknown_key_and_an_unknown_version_are_refused() {
    let text = serde_json::to_string(&pair()).unwrap();
    let text = text.replacen("\"version\"", "\"color\":1,\"version\"", 1);
    assert!(matches!(
        Graph::parse(&text),
        Err(GraphError::Syntax { .. })
    ));
    assert!(refusal(|g| g.version = 2).contains("version 2 is unknown"));
}

#[test]
fn an_unknown_skill_or_teammate_is_a_problem_of_its_node_and_not_of_the_form() {
    let mut graph = pair();
    graph.nodes[0].skill = "no-such-skill".into();
    graph.nodes[1].teammate = "nobody".into();
    assert!(graph.require_form().is_ok());
    let problems = graph.problems(&around());
    let texts: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        texts,
        [
            "step a: 'no-such-skill' is not in the skill catalog",
            "step b: 'nobody' is not in the roster",
        ]
    );
    assert_eq!(graph.compile(&around()), Err(problems));
}

#[test]
fn a_teammate_that_cannot_write_its_report_is_a_problem() {
    let read_only = roster()
        .teammates
        .values()
        .find(|t| t.offered && !crate::workflows::validate::task::can_write_a_report(t))
        .expect("the roster has a read-only teammate");
    let mut graph = pair();
    graph.nodes[0].teammate = read_only.name.clone();
    let problems = graph.problems(&around());
    assert!(problems[0].text.contains(&read_only.name), "{problems:?}");
    assert_eq!(problems[0].node.as_deref(), Some("a"));
}

#[test]
fn a_new_node_with_no_skill_says_what_to_choose() {
    let mut graph = pair();
    graph.nodes[0].skill = String::new();
    let problems = graph.problems(&around());
    assert_eq!(problems, [Problem::of_node("a", "choose a skill")]);
}

#[test]
fn a_needed_skill_that_is_not_before_the_node_is_a_hint_and_no_problem() {
    let hints = |links: &[(&str, &str)]| {
        let nodes = ["blender-core", "tdd", "blender-animation"];
        let nodes = ["core", "middle", "last"].iter().zip(nodes);
        let graph = graph(nodes.map(|(id, skill)| node(id, skill)).collect(), links);
        assert!(graph.problems(&around()).is_empty());
        let hints = graph.hints(&around());
        let about_core = hints
            .into_iter()
            .filter(|h| h.text.contains("blender-core"));
        about_core.map(|h| h.node.unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(hints(&[("core", "middle"), ("middle", "last")]), [""; 0]);
    assert_eq!(hints(&[("middle", "last")]), ["last"]);
}

#[test]
fn skills_that_conflict_give_1_hint() {
    let nodes = vec![node("a", "characterization-tests"), node("b", "tdd")];
    let hints = graph(nodes, &[]).hints(&around());
    let conflicts: Vec<&Problem> = hints
        .iter()
        .filter(|h| h.text.contains("conflicts with"))
        .collect();
    assert_eq!(conflicts.len(), 1, "{hints:?}");
    assert!(pair().hints(&around()).is_empty());
}
