pub mod catalog;
pub mod error;
pub mod fsx;
pub mod git;
pub mod installer;
pub mod integrity;
pub mod lockfile;
pub mod manifest;
pub mod model;
pub mod resolver;
pub mod source;
pub mod store;
pub mod yaml;

#[cfg(all(test, unix))]
#[path = "../tests/support/fixture_git.rs"]
mod fixture_git;

pub use catalog::{BundledFile, BundledSkill, Catalog};
pub use error::{MarketplaceError, Result};
pub use git::{GitError, GitOutput, GitRunner};
pub use installer::{FaultPoint, InstallOptions, Installer, Step};
pub use lockfile::{LockEntry, Lockfile};
pub use manifest::SkillManifest;
pub use model::{parse_source, GitRevision, SkillId, SkillSource, SkillVersion};
pub use resolver::{ResolvedOrigin, ResolvedSource, Resolver};
pub use store::Store;
