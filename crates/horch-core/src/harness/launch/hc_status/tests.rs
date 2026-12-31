use super::*;

#[test]
fn hcb_12_spawn_refuses_a_harness_without_status_on_hc() {
    assert_eq!(
        super::HC_STATUS_HARNESSES,
        &[
            HarnessKind::Claude,
            HarnessKind::Codex,
            HarnessKind::Antigravity,
            HarnessKind::Pi,
        ]
    );
    for ok in [
        HarnessKind::Claude,
        HarnessKind::Codex,
        HarnessKind::Antigravity,
        HarnessKind::Pi,
        HarnessKind::None,
    ] {
        assert_eq!(super::refusal_on_hc(ok), None, "{ok:?}");
    }
    for bad in [HarnessKind::OpenCode, HarnessKind::Prime] {
        let msg = super::refusal_on_hc(bad).expect("refused on hc");
        assert_eq!(
            msg,
            format!(
                "{bad} does not report its status under hc, so horch cannot deliver to it there; run this fleet in the herdr TUI"
            )
        );
    }
}
