use super::*;
use crate::routing::runs_on::{Computer, ThisComputer};
use crate::taskledger::teams::Way;
use crate::workflows::graph::tests::{graph, node, pair};
use crate::workflows::graph::{
    Edge, Fallback, Helper, Node, Planner, Seat, TeamMember, TeamNode, MAX_DESCRIPTION, MAX_EDGES,
    MAX_FILE_BYTES, MAX_INSTRUCTIONS, MAX_NAME, MAX_NODES,
};
use crate::workflows::testkit::{roster, skills};

const BUG_FIX: &str = "wf-bug-fix";

fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        built_in: WorkflowCatalog::bundled(),
        named: NamedWorkflows::in_data_root(dir.path()),
        skills: skills().clone(),
        roster: roster().clone(),
        computer: ThisComputer::new(Box::new(Computer::with_every_harness)),
    };
    (dir, library)
}

fn stored(library: &Library, id: &str) -> Graph {
    library.named.read(id).unwrap().graph.unwrap()
}

fn largest_team() -> TeamNode {
    let prose = "😀".repeat(MAX_INSTRUCTIONS);
    let word = "😀".repeat(100);
    let seat = Seat {
        harness: Some(word.clone()),
        model: Some(word.clone()),
        effort: Some(word.clone()),
        approved: true,
    };
    let helper = Helper {
        teammate: word.clone(),
        skills: vec![word.clone(); 3],
        instructions: prose.clone(),
        runs_on: seat.clone(),
        fallback: Fallback {
            teammate: Some(word.clone()),
            runs_on: seat.clone(),
        },
    };
    let member = TeamMember {
        teammate: word.clone(),
        count: 255,
        up_to: Some(255),
        skills: vec![word; 3],
        runs_on: seat,
    };
    TeamNode {
        goal: prose,
        members: vec![member; 12],
        way: Way::Together,
        planner: Planner::Lead(Box::new(helper.clone())),
        at_least: Some(255),
        combine: Some(helper),
    }
}

fn largest() -> Graph {
    let id = |at: usize| format!("node_{at:0>27}");
    let nodes = (0..MAX_NODES).map(|at| Node {
        instructions: "😀".repeat(MAX_INSTRUCTIONS),
        x: Some(-123_456.789_012_345),
        y: Some(0.123_456_789_012_345),
        ..node(&id(at), "tdd")
    });
    let mut full = graph(nodes.collect(), &[]);
    let pairs = (0..MAX_NODES).flat_map(|to| (0..to).map(move |from| (from, to)));
    full.edges = pairs
        .take(MAX_EDGES)
        .map(|(from, to)| Edge {
            from: id(from),
            to: id(to),
        })
        .collect();
    full.name = format!("a{}", "😀".repeat(MAX_NAME - 1));
    full.description = "😀".repeat(MAX_DESCRIPTION);
    full
}

#[test]
fn each_built_in_workflow_is_copied_exported_and_imported_without_a_problem() {
    let (_dir, library) = library();
    for id in library.built_in.ids() {
        let file = library.export(&id).unwrap();
        let name = format!("Of {}", id.replace('-', " "));
        let imported = library.import(&file.text, &name).unwrap();
        assert_eq!(imported.problems, [], "{id}");
        let copied = library.copy(&id, &format!("{name} again")).unwrap();
        assert_eq!(copied.problems, [], "{id}");
        let (imported, copied) = (stored(&library, &imported.id), stored(&library, &copied.id));
        assert_eq!(imported.fork_of.as_deref(), Some(id.as_str()));
        assert_eq!(imported.nodes, copied.nodes, "{id}");
        assert_eq!(imported.edges, copied.edges, "{id}");
    }
}

#[test]
fn an_export_of_a_named_workflow_is_its_file_and_a_copy_of_a_copy_keeps_the_original() {
    let (_dir, library) = library();
    let first = library.copy(BUG_FIX, "Mine").unwrap();
    let file = library.export(&first.id).unwrap();
    assert_eq!(file.name, "mine.workflow.json");
    assert_eq!(file.text, library.named.read("mine").unwrap().text);
    let second = library.copy("mine", "Mine 2").unwrap();
    let (first, second) = (stored(&library, "mine"), stored(&library, &second.id));
    assert_eq!(second.fork_of.as_deref(), Some(BUG_FIX));
    assert_eq!(second.fork_revision, first.fork_revision);
    assert_eq!(second.nodes, first.nodes);
}

#[test]
fn a_check_of_an_import_saves_nothing_and_suggests_a_free_name() {
    let (dir, library) = library();
    library.named.create(pair()).unwrap();
    let text = library.export("ship-a-feature").unwrap().text;
    let folder = dir.path().join("workflows");
    let files = || std::fs::read_dir(&folder).unwrap().count();
    let before = files();
    let checked = library.check_import(&text).unwrap();
    assert_eq!(checked.suggested_name, "Ship a feature copy");
    assert_eq!(files(), before);
    let taken = library.import(&text, "Ship a feature").unwrap_err();
    assert!(matches!(taken, StoreError::IdIsTaken { .. }), "{taken}");
    let saved = library.import(&text, &checked.suggested_name).unwrap();
    assert_eq!(saved.id, "ship-a-feature-copy");
}

#[test]
fn the_largest_graph_that_a_save_takes_is_exported_and_imported() {
    let (_dir, library) = library();
    let full = largest();
    let saved = library.save(full.clone(), None, SavedBy::Operator).unwrap();
    let file = library.export(&saved.id).unwrap();
    assert!(file.text.len() > MAX_FILE_BYTES / 2, "{}", file.text.len());
    let checked = library.check_import(&file.text).unwrap();
    let imported = library.import(&file.text, "Second").unwrap();
    assert_eq!(checked.problems, saved.problems);
    let read = stored(&library, &imported.id);
    assert_eq!((read.nodes, read.edges), (full.nodes, full.edges));
}

#[test]
fn a_file_that_no_import_would_take_is_refused_by_a_save() {
    let (_dir, library) = library();
    let mut full = largest();
    for node in &mut full.nodes {
        *node = Node {
            id: node.id.clone(),
            team: Some(largest_team()),
            ..Node::default()
        };
    }
    full.require_form().unwrap();
    let refused = library.save(full, None, SavedBy::Operator).unwrap_err();
    let StoreError::Refused { source } = refused else {
        panic!("{refused}");
    };
    let limit = format!("the limit is {MAX_FILE_BYTES}");
    assert!(source.to_string().contains(&limit), "{source}");
    assert!(library.named.list().unwrap().is_empty());
}

#[test]
fn a_save_refuses_the_hidden_character_that_an_import_refuses() {
    let (_dir, library) = library();
    let mut hidden = pair();
    hidden.nodes[0].instructions = "a\u{202e}b".into();
    let text = serde_json::to_string(&hidden).unwrap();
    let import = library.import(&text, "Hidden").unwrap_err();
    let save = library.save(hidden, None, SavedBy::Operator).unwrap_err();
    for refused in [import, save] {
        let StoreError::Refused { source } = refused else {
            panic!("{refused:?}");
        };
        assert!(source.to_string().contains("U+202E"), "{source}");
    }
    assert!(library.named.list().unwrap().is_empty());
}

#[test]
fn the_text_of_a_phase_is_shown_for_a_copy_and_for_its_original() {
    let (_dir, library) = library();
    let copy = library.copy(BUG_FIX, "Mine").unwrap();
    let nodes = |id: &str| library.detail(id).unwrap().graph.unwrap()["nodes"].clone();
    let (original, copy) = (nodes(BUG_FIX), nodes(&copy.id));
    let gate = |nodes: &Value| {
        nodes
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["gate"].is_object())
    };
    assert!(gate(&original), "{original}");
    for (copied, node) in copy
        .as_array()
        .unwrap()
        .iter()
        .zip(original.as_array().unwrap())
    {
        for key in KEYS_TO_READ.iter().chain(&["phase", "skills", "teammate"]) {
            assert_eq!(copied[key], node[key], "{key} of {}", node["id"]);
        }
    }
}

fn approved_fable() -> Graph {
    let mut graph = pair();
    graph.nodes[0].teammate = "opus".into();
    graph.nodes[0].runs_on = Seat {
        model: Some("fable".into()),
        approved: true,
        ..Seat::default()
    };
    graph
}

fn is_refused_to_a_fleet_pane(library: &Library, graph: Graph, revision: Option<&str>) -> bool {
    match library.save(graph, revision, SavedBy::FleetPane) {
        Ok(_) => false,
        Err(StoreError::NotApprovedByTheOperator { nodes }) => nodes == ["a"],
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn a_fleet_pane_keeps_an_approval_of_the_operator_and_adds_none() {
    let (_dir, library) = library();
    assert!(is_refused_to_a_fleet_pane(&library, approved_fable(), None));
    let first = library
        .save(approved_fable(), None, SavedBy::Operator)
        .unwrap();
    assert_eq!(first.problems, []);
    let file = stored(&library, &first.id);

    let mut other_text = file.clone();
    other_text.description = "Another text.".into();
    let second = library.save(other_text, Some(&first.revision), SavedBy::FleetPane);
    let revision = second.unwrap().revision;
    let changes: [fn(&mut Node); 3] = [
        |node| node.teammate = "researcher".into(),
        |node| node.runs_on.model = Some("mythos".into()),
        |node| node.runs_on.harness = Some("codex".into()),
    ];
    for change in changes {
        let mut changed = file.clone();
        change(&mut changed.nodes[0]);
        assert!(is_refused_to_a_fleet_pane(
            &library,
            changed,
            Some(&revision)
        ));
    }
    let mut on_the_other_node = file.clone();
    on_the_other_node.nodes.swap(0, 1);
    on_the_other_node.nodes[0].id = "a".into();
    on_the_other_node.nodes[1].id = "b".into();
    let moved = library.save(on_the_other_node, Some(&revision), SavedBy::FleetPane);
    assert!(moved
        .unwrap_err()
        .to_string()
        .starts_with("node b: only the operator"));
    let mut without = file;
    without.nodes[0].runs_on.approved = false;
    let draft = library
        .save(without, Some(&revision), SavedBy::FleetPane)
        .unwrap();
    let problem = &draft.problems[0].text;
    assert!(
        problem.contains("needs the approval of the operator"),
        "{problem}"
    );
}

#[test]
fn a_copy_and_an_import_lose_each_approval_and_name_its_node() {
    let (_dir, library) = library();
    let first = library
        .save(approved_fable(), None, SavedBy::Operator)
        .unwrap();
    let file = library.export(&first.id).unwrap();
    assert!(file.text.contains("\"approved\": true"));
    let checked = library.check_import(&file.text).unwrap();
    assert!(!checked.graph.to_string().contains("approved"));
    let copied = library.copy(&first.id, "Copy").unwrap();
    let imported = library.import(&file.text, "Import").unwrap();
    for (id, hints, problems) in [
        ("", checked.hints, checked.problems),
        (copied.id.as_str(), copied.hints, copied.problems),
        (imported.id.as_str(), imported.hints, imported.problems),
    ] {
        assert_eq!(hints[0].node.as_deref(), Some("a"));
        let said = &hints[0].text;
        assert!(
            said.starts_with("the approval of the model fable for opus"),
            "{said}"
        );
        assert_eq!(problems.len(), 1, "{problems:?}");
        if !id.is_empty() {
            assert!(!stored(&library, id).nodes[0].runs_on.approved);
        }
    }
}

#[test]
fn the_choices_of_a_teammate_have_its_default_and_each_harness() {
    let (_dir, library) = library();
    let choices = json!(library.choices("opus").unwrap());
    assert_eq!(choices["default"]["harness"], "claude");
    assert_eq!(choices["fallback"], "codex-sol");
    let harnesses = choices["harnesses"].as_array().unwrap();
    let claude = harnesses.iter().find(|h| h["harness"] == "claude").unwrap();
    assert!(claude["problem"].is_null());
    let models = claude["models"].as_array().unwrap();
    let fable = models.iter().find(|m| m["model"] == "fable").unwrap();
    assert!(fable["needs_approval"]
        .as_str()
        .unwrap()
        .contains("reserved tier"));
    let unknown = library.choices("no-one").unwrap_err();
    assert!(matches!(unknown, StoreError::NoTeammate { .. }));
}

#[test]
fn a_team_that_nobody_plans_is_shown_as_reports_only() {
    let (_dir, library) = library();
    let text = include_str!("../testdata/everything.json");
    let checked = library.check_import(text).unwrap();
    let nodes = checked.graph["nodes"].as_array().unwrap();
    let shown: Vec<bool> = nodes.iter().map(|n| n["reports_only"] == true).collect();
    assert_eq!(shown, [false, false, true, false]);
    let hints = checked.hints.iter();
    let of_try: Vec<&Problem> = hints
        .filter(|h| h.text.starts_with("reports only"))
        .collect();
    assert_eq!(of_try.len(), 1);
    assert_eq!(of_try[0].node.as_deref(), Some("try"));
}
