use horch_core::roster::{Roster, Teammate};

pub(crate) fn insert_teammate(roster: &mut Roster, teammate: Teammate) {
    let folder = tempfile::tempdir().unwrap();
    let front = serde_json::to_string(&teammate).unwrap();
    let text = format!("---\n{front}\n---\n{}\n", teammate.persona);
    let file = folder.path().join(format!("{}.md", teammate.name));
    std::fs::write(file, text).unwrap();
    roster.overlay(folder.path()).unwrap();
    assert!(
        roster.load_warnings().is_empty(),
        "{:?}",
        roster.load_warnings()
    );
}
