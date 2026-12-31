use crate::harness::HarnessKind;

pub const HC_STATUS_HARNESSES: &[HarnessKind] = &[
    HarnessKind::Claude,
    HarnessKind::Codex,
    HarnessKind::Antigravity,
    HarnessKind::Pi,
];

pub fn refusal_on_hc(kind: HarnessKind) -> Option<String> {
    if kind == HarnessKind::None || HC_STATUS_HARNESSES.contains(&kind) {
        None
    } else {
        Some(format!(
            "{kind} does not report its status under hc, so horch cannot deliver to it there; run this fleet in the herdr TUI"
        ))
    }
}

#[cfg(test)]
mod tests;
