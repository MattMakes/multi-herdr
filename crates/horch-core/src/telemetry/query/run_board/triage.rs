use super::facts;
use super::types::TriageVerdict;
use super::Index;

pub(super) fn verdict(index: &Index<'_>) -> TriageVerdict {
    TriageVerdict {
        hours_by_state: facts::fact_run_state_spans(index),
    }
}
