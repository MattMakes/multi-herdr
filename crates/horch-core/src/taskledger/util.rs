use anyhow::Result;
use rusqlite::Connection;

use super::model::{Actor, EventKind};

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn now() -> String {
    crate::clock::now_stamp()
}

pub fn seconds_between(from: &str, to: &str) -> Option<i64> {
    let a = crate::clock::parse(from)?;
    let b = crate::clock::parse(to)?;
    Some((b - a).num_seconds())
}

#[derive(Debug, Clone, Default)]
pub struct About<'a> {
    pub run: Option<&'a str>,
    pub task: Option<&'a str>,
    pub worker: Option<&'a str>,
}

pub fn event(
    conn: &Connection,
    about: &About<'_>,
    actor: Actor,
    kind: EventKind,
    text: &str,
) -> Result<()> {
    event_at(conn, &now(), about, actor, kind, text)
}

pub fn event_at(
    conn: &Connection,
    at: &str,
    about: &About<'_>,
    actor: Actor,
    kind: EventKind,
    text: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO events (at, run_id, task_id, worker_id, actor, kind, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            at,
            about.run,
            about.task,
            about.worker,
            actor.as_str(),
            kind.as_str(),
            text
        ],
    )?;
    Ok(())
}

pub fn host_name() -> String {
    crate::runtime::machine::host_name()
}

pub fn paths_overlap(a: &str, b: &str) -> bool {
    let a = a.trim_end_matches('/');
    let b = b.trim_end_matches('/');
    let rest = b.strip_prefix(a).or_else(|| a.strip_prefix(b));
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub fn json_list(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".into())
}

pub fn parse_json_list(text: Option<&str>) -> Vec<String> {
    text.and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap_is_by_path_component() {
        assert!(paths_overlap("src/a", "src/a"));
        assert!(paths_overlap("src/a", "src/a/b.rs"));
        assert!(paths_overlap("src/a/b.rs", "src/a/"));
        assert!(!paths_overlap("src/a", "src/ab"));
        assert!(!paths_overlap("src/a.rs", "src/b.rs"));
    }

    #[test]
    fn overlap_is_the_same_in_both_orders_at_the_edges() {
        for (a, b, overlap) in [
            ("src/a/", "src/a", true),
            ("src/a", "src/a/b.rs", true),
            ("src/a/", "src/a/b.rs", true),
            ("src/a", "src/ab", false),
            ("src/a/", "src/ab/c.rs", false),
            ("", "", true),
            ("", "src/a", false),
            ("", "/src/a", true),
        ] {
            assert_eq!(paths_overlap(a, b), overlap, "{a:?} {b:?}");
            assert_eq!(paths_overlap(b, a), overlap, "{b:?} {a:?}");
        }
    }

    #[test]
    fn seconds_between_stamps() {
        assert_eq!(
            seconds_between("2026-10-27T10:00:00Z", "2026-10-27T10:10:00Z"),
            Some(600)
        );
        assert_eq!(seconds_between("x", "2026-10-27T10:10:00Z"), None);
    }
}
