pub mod gaps;
pub mod graph;
pub mod loader;
pub mod render;
pub mod schema;
pub mod search;
pub mod validate;

pub use gaps::{build_gap_report, GapEntry, GapKind, GapReport, TelemetrySummary};
pub use graph::{assemble, LinkType, Origin, SkillGraph, Strength};
pub use loader::{Inputs, SkillsFrom, TeammatesFrom};
pub use schema::{Category, LinkClass, Severity, UnknownCategory};
pub use validate::{check, CheckReport, Targets};

#[derive(Debug, Clone)]
pub struct SkillLogic {
    pub logic: schema::LogicGraph,
    pub recorded: String,
    pub actual: String,
}

impl SkillLogic {
    pub fn is_stale(&self) -> bool {
        self.recorded
            .strip_prefix("sha256:")
            .unwrap_or(&self.recorded)
            != self.actual
    }
}

pub fn logic_of(
    catalog: &crate::skills::SkillCatalog,
    id: &str,
) -> anyhow::Result<Option<SkillLogic>> {
    use anyhow::Context;
    let entry = catalog
        .lookup(id)
        .with_context(|| format!("no skill '{id}' in the catalog"))?;
    if !crate::skills::reading::files(catalog, id)?
        .iter()
        .any(|f| f == schema::LOGIC_FILE)
    {
        return Ok(None);
    }
    let bytes = crate::skills::reading::read(catalog, id, schema::LOGIC_FILE)?;
    let logic = parse_logic(&bytes).with_context(|| {
        format!(
            "skill '{id}': {} is not a valid logic graph",
            schema::LOGIC_FILE
        )
    })?;
    Ok(Some(SkillLogic {
        recorded: logic.source_digest.trim().to_owned(),
        actual: entry.content_digest.hex(),
        logic,
    }))
}

fn parse_logic(bytes: &[u8]) -> anyhow::Result<schema::LogicGraph> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock, PoisonError};
    static PARSED: OnceLock<Mutex<HashMap<Vec<u8>, schema::LogicGraph>>> = OnceLock::new();
    let parsed = PARSED.get_or_init(Mutex::default);
    let known = parsed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(bytes)
        .cloned();
    if let Some(logic) = known {
        return Ok(logic);
    }
    let logic: schema::LogicGraph = horch_marketplace::yaml::from_str(std::str::from_utf8(bytes)?)?;
    parsed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(bytes.to_vec(), logic.clone());
    Ok(logic)
}

#[derive(Debug)]
pub enum SkillGraphValidationError {
    Invalid { problems: usize },
}

impl std::fmt::Display for SkillGraphValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SkillGraphValidationError::Invalid { problems } => {
                write!(f, "the skill graph has {problems} problem(s)")
            }
        }
    }
}

impl std::error::Error for SkillGraphValidationError {}
