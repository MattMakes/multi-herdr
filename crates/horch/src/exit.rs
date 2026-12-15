use horch_core::skill_graph::SkillGraphValidationError;

pub const SUCCESS: u8 = 0;
pub const FAILURE: u8 = 1;
pub const COLLECTOR_HELD: u8 = 2;
pub const REFUSED: u8 = 3;

pub fn for_skill_graph(error: &SkillGraphValidationError) -> u8 {
    match error {
        SkillGraphValidationError::Invalid { .. } => FAILURE,
    }
}
