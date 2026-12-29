use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::git::GitError;

pub type Result<T> = std::result::Result<T, MarketplaceError>;

#[derive(Debug)]
pub enum MarketplaceError {
    BadSource(String),
    Credentials(String),
    Git(GitError),
    RevisionNotFound { url: String, revision: String },
    Manifest(String),
    SkillMd(String),
    Traversal(PathBuf),
    AbsolutePath(PathBuf),
    Symlink(PathBuf),
    NotRegularFile(PathBuf),
    TooManyFiles(usize),
    FileTooLarge { path: PathBuf, bytes: u64 },
    TotalTooLarge(u64),
    DigestMismatch { expected: String, actual: String },
    Lock(String),
    Io(io::Error),
    Fault(&'static str),
}

impl fmt::Display for MarketplaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSource(why) => write!(f, "invalid skill source: {why}"),
            Self::Credentials(what) => write!(
                f,
                "skill source URL carries credentials ({what}); remove them"
            ),
            Self::Git(e) => write!(f, "{e}"),
            Self::RevisionNotFound { url, revision } => {
                write!(f, "revision '{revision}' not found in {url}")
            }
            Self::Manifest(why) | Self::SkillMd(why) => write!(f, "invalid SKILL.md: {why}"),
            Self::Traversal(path) => {
                write!(f, "path '{}' is not a clean relative path", path.display())
            }
            Self::AbsolutePath(path) => write!(f, "absolute path '{}'", path.display()),
            Self::Symlink(path) => write!(f, "'{}' is a symlink", path.display()),
            Self::NotRegularFile(path) => {
                write!(f, "'{}' is not a regular file", path.display())
            }
            Self::TooManyFiles(limit) => write!(f, "skill has more than {limit} files"),
            Self::FileTooLarge { path, bytes } => {
                write!(f, "'{}' is {bytes} bytes, over the limit", path.display())
            }
            Self::TotalTooLarge(limit) => write!(f, "skill is over {limit} bytes in total"),
            Self::DigestMismatch { expected, actual } => {
                write!(f, "digest {actual} does not match the locked {expected}")
            }
            Self::Lock(why) => write!(f, "marketplace.lock: {why}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Fault(point) => write!(f, "fault injected at {point}"),
        }
    }
}

impl std::error::Error for MarketplaceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl MarketplaceError {
    pub(crate) fn io(context: impl fmt::Display, e: io::Error) -> Self {
        Self::Io(io::Error::new(e.kind(), format!("{context}: {e}")))
    }
}

impl From<GitError> for MarketplaceError {
    fn from(e: GitError) -> Self {
        Self::Git(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_keeps_its_message() {
        let cases: Vec<(MarketplaceError, &str)> = vec![
            (
                MarketplaceError::BadSource("x".into()),
                "invalid skill source: x",
            ),
            (
                MarketplaceError::Credentials("a token".into()),
                "skill source URL carries credentials (a token); remove them",
            ),
            (
                MarketplaceError::Git(GitError::NoDir),
                "git needs an explicit working directory",
            ),
            (
                MarketplaceError::RevisionNotFound {
                    url: "u".into(),
                    revision: "r".into(),
                },
                "revision 'r' not found in u",
            ),
            (
                MarketplaceError::Manifest("m".into()),
                "invalid SKILL.md: m",
            ),
            (MarketplaceError::SkillMd("s".into()), "invalid SKILL.md: s"),
            (
                MarketplaceError::Traversal("a/../b".into()),
                "path 'a/../b' is not a clean relative path",
            ),
            (
                MarketplaceError::AbsolutePath("/etc".into()),
                "absolute path '/etc'",
            ),
            (MarketplaceError::Symlink("l".into()), "'l' is a symlink"),
            (
                MarketplaceError::NotRegularFile("f".into()),
                "'f' is not a regular file",
            ),
            (
                MarketplaceError::TooManyFiles(512),
                "skill has more than 512 files",
            ),
            (
                MarketplaceError::FileTooLarge {
                    path: "big".into(),
                    bytes: 9,
                },
                "'big' is 9 bytes, over the limit",
            ),
            (
                MarketplaceError::TotalTooLarge(100),
                "skill is over 100 bytes in total",
            ),
            (
                MarketplaceError::DigestMismatch {
                    expected: "e".into(),
                    actual: "a".into(),
                },
                "digest a does not match the locked e",
            ),
            (
                MarketplaceError::Lock("bad".into()),
                "marketplace.lock: bad",
            ),
            (MarketplaceError::Io(io::Error::other("disk")), "disk"),
            (
                MarketplaceError::Fault("after_rename"),
                "fault injected at after_rename",
            ),
        ];
        assert_eq!(cases.len(), 17);
        for (err, text) in cases {
            assert_eq!(err.to_string(), text);
        }
    }

    #[test]
    fn only_git_and_io_have_a_source() {
        use std::error::Error;
        let git = MarketplaceError::from(GitError::NoDir);
        assert_eq!(
            git.source().unwrap().to_string(),
            "git needs an explicit working directory"
        );
        let io = MarketplaceError::io("ctx", io::Error::other("disk"));
        assert_eq!(io.source().unwrap().to_string(), "ctx: disk");
        assert!(MarketplaceError::Lock("x".into()).source().is_none());
        assert!(MarketplaceError::Symlink("l".into()).source().is_none());
    }
}
