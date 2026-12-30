use super::*;
use crate::workflows::graph::tests::{graph, node, pair};
use crate::workflows::graph::{
    Edge, Node, MAX_DESCRIPTION, MAX_EDGES, MAX_FILE_BYTES, MAX_INSTRUCTIONS, MAX_NAME, MAX_NODES,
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
    };
    (dir, library)
}

fn stored(library: &Library, id: &str) -> Graph {
    library.named.read(id).unwrap().graph.unwrap()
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
    let saved = library.save(full.clone(), None).unwrap();
    let file = library.export(&saved.id).unwrap();
    assert!(file.text.len() > MAX_FILE_BYTES / 2, "{}", file.text.len());
    let checked = library.check_import(&file.text).unwrap();
    let imported = library.import(&file.text, "Second").unwrap();
    assert_eq!(checked.problems, saved.problems);
    let read = stored(&library, &imported.id);
    assert_eq!((read.nodes, read.edges), (full.nodes, full.edges));
}

#[test]
fn a_save_refuses_the_hidden_character_that_an_import_refuses() {
    let (_dir, library) = library();
    let mut hidden = pair();
    hidden.nodes[0].instructions = "a\u{202e}b".into();
    let text = serde_json::to_string(&hidden).unwrap();
    let import = library.import(&text, "Hidden").unwrap_err();
    let save = library.save(hidden, None).unwrap_err();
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
