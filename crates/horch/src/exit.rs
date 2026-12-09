use horch_core::memory::model::MemoryError;

pub const SUCCESS: u8 = 0;
pub const FAILURE: u8 = 1;
pub const COLLECTOR_HELD: u8 = 2;
pub const REFUSED: u8 = 3;

pub fn memory_refusal(e: &anyhow::Error) -> Option<&MemoryError> {
    e.downcast_ref::<MemoryError>().filter(|m| {
        matches!(
            m,
            MemoryError::MemoryDisabled
                | MemoryError::Validation(_)
                | MemoryError::InsufficientLessons { .. }
        )
    })
}

pub fn memory_hint(refusal: &MemoryError) -> Option<&'static str> {
    match refusal {
        MemoryError::MemoryDisabled => {
            Some("the operator turns memory on with: horch memory session on")
        }
        _ => None,
    }
}
