use super::{Call, Ended};

pub(super) fn run(_call: &Call<'_>) -> Ended {
    Ended::Passed(None)
}
