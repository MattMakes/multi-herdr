use std::path::Path;

use horch_core::roster::{Roster, Teammate};

pub(crate) fn insert_teammate(roster: &mut Roster, teammate: Teammate) {
    let folder = tempfile::tempdir().unwrap();
    overlay_teammate(roster, folder.path(), teammate);
}

pub(crate) fn overlay_teammate(roster: &mut Roster, folder: &Path, teammate: Teammate) {
    let own = Teammate {
        harness_defaults: Vec::new(),
        ..teammate
    };
    let front = serde_json::to_string(&own).unwrap();
    let text = format!("---\n{front}\n---\n{}\n", own.persona);
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join(format!("{}.md", own.name)), text).unwrap();
    roster.overlay(folder).unwrap();
    assert!(
        roster.load_warnings().is_empty(),
        "{:?}",
        roster.load_warnings()
    );
}
