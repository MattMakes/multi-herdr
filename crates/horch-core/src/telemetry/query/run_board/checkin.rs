use super::facts;
use super::types::CheckinVerdict;
use super::Index;

pub(super) fn verdict(index: &Index<'_>) -> CheckinVerdict {
    CheckinVerdict {
        needs_you: facts::fact_operator_gates(index),
        open_questions: facts::fact_open_questions(index),
    }
}
