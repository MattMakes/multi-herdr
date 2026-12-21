use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub lane: String,
    pub id: String,
    pub kind: String,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub metric: Option<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    lane: Option<String>,
    candidates: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    lane: Option<String>,
    id: String,
    #[serde(rename = "type")]
    kind: String,
    path: String,
    start_line: u32,
    end_line: u32,
    #[serde(default)]
    evidence: Evidence,
}

#[derive(Deserialize, Default)]
struct Evidence {
    #[serde(default)]
    metric: Option<String>,
}

const COMPLEXITY_LANE: &str = "C";

pub fn parse(text: &str) -> Result<Vec<Candidate>> {
    let file: File = serde_json::from_str(text).context("parsing the candidate file")?;
    let file_lane = file.lane.unwrap_or_default();
    Ok(file
        .candidates
        .into_iter()
        .map(|entry| Candidate {
            lane: entry.lane.unwrap_or_else(|| file_lane.clone()),
            id: entry.id,
            kind: entry.kind,
            path: entry.path,
            start_line: entry.start_line,
            end_line: entry.end_line,
            metric: entry.evidence.metric,
        })
        .collect())
}

impl Candidate {
    pub fn key(&self) -> String {
        match &self.metric {
            Some(metric) if self.lane == COMPLEXITY_LANE => {
                format!("{}:{}:{metric}", self.lane, self.kind)
            }
            _ => format!("{}:{}", self.lane, self.kind),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANE_S: &str = r#"{"lane": "S", "candidates": [
        {"id": "S-001", "type": "two-jobs", "path": "src/a.rs", "start_line": 3, "end_line": 9, "function": "save_and_notify", "evidence": {}},
        {"lane": "A", "id": "A-002", "type": "shallow", "path": "src/b.rs", "start_line": 1, "end_line": 2, "function": null, "evidence": {"depth": 0.2}}
    ]}"#;

    #[test]
    fn a_candidate_file_parses_with_the_lane_of_the_file() {
        let found = parse(LANE_S).unwrap();
        assert_eq!(
            found[0],
            Candidate {
                lane: "S".into(),
                id: "S-001".into(),
                kind: "two-jobs".into(),
                path: "src/a.rs".into(),
                start_line: 3,
                end_line: 9,
                metric: None,
            }
        );
        assert_eq!(found[1].lane, "A");
        assert_eq!(found[1].key(), "A:shallow");
        assert_eq!(found[0].key(), "S:two-jobs");
    }

    #[test]
    fn the_key_of_a_lane_c_candidate_names_its_metric() {
        let text = r#"{"lane": "C", "candidates": [
            {"lane": "C", "id": "C-003", "type": "complex", "path": "src/c.rs", "start_line": 1, "end_line": 40, "evidence": {"metric": "cognitive", "value": 31}},
            {"lane": "C", "id": "C-004", "type": "complex", "path": "src/c.rs", "start_line": 50, "end_line": 60, "evidence": {}}
        ]}"#;
        let found = parse(text).unwrap();
        assert_eq!(found[0].metric.as_deref(), Some("cognitive"));
        assert_eq!(found[0].key(), "C:complex:cognitive");
        assert_eq!(found[1].key(), "C:complex");
    }
}
