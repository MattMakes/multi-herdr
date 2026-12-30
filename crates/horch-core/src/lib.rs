#![warn(unreachable_pub)]

pub mod browser;
pub mod clock;
pub mod compaction;
pub mod digest;
pub mod execution;
pub mod exeid;
pub mod fsx;
pub mod harness;
pub mod heartbeat;
pub mod hooks;
pub mod hosttools;
pub mod ids;
pub mod langrules;
pub mod messaging;
pub mod procid;
pub mod project_notes;
pub mod prompts;
mod random;
pub mod review;
pub mod roster;
pub mod routing;
pub mod runtime;
pub mod skill_graph;
pub mod skills;
pub mod sweep;
pub mod taskledger;
pub mod telemetry;
pub mod usage;
pub mod vcs;
pub mod workflows;
pub mod workspace;
pub mod yaml;

pub fn mint_uuid() -> String {
    ids::Uuid::new_v4().to_string()
}

#[cfg(all(test, unix))]
pub(crate) mod test_support;

#[cfg(all(test, unix))]
#[path = "../../horch-marketplace/tests/support/fixture_git.rs"]
mod fixture_git;

#[cfg(test)]
mod testkit;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minted_uuids_are_lowercase_and_unique() {
        let a = mint_uuid();
        let b = mint_uuid();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(a, a.to_lowercase());
    }
}
