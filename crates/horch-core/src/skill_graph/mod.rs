pub mod gaps;
pub mod graph;
pub mod loader;
pub mod schema;
pub mod search;
pub mod validate;

pub use gaps::{build_gap_report, GapEntry, GapKind, GapReport, TelemetrySummary};
pub use graph::{assemble, LinkType, SkillGraph, Strength};
pub use loader::{Inputs, SkillsFrom, TeammatesFrom};
pub use schema::{LinkClass, Severity};
pub use validate::{check, CheckReport, Targets};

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
