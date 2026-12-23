use std::path::{Path, PathBuf};

use crate::harness::HarnessKind;
use crate::runtime::HarnessBins;

pub const HC_STATUS_HARNESSES: &[HarnessKind] = &[
    HarnessKind::Claude,
    HarnessKind::Codex,
    HarnessKind::Antigravity,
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostCliReads {
    pub links: Vec<PathBuf>,
    pub targets: Vec<PathBuf>,
}

const MAX_LINK_HOPS: usize = 40;

pub fn host_cli_reads(
    backend: crate::runtime::Backend,
    bins: &HarnessBins,
    path: Option<&std::ffi::OsStr>,
    pathext: Option<&str>,
) -> HostCliReads {
    let clis = match backend {
        crate::runtime::Backend::Herdr => vec![&bins.herdr],
        crate::runtime::Backend::Hc => vec![&bins.hc, &bins.herdr_app],
    };
    let mut reads = HostCliReads::default();
    for found in clis
        .into_iter()
        .filter_map(|bin| locate_cli(bin, path, pathext))
    {
        reads.follow(found);
    }
    reads
}

fn locate_cli(
    bin: &Path,
    path: Option<&std::ffi::OsStr>,
    pathext: Option<&str>,
) -> Option<PathBuf> {
    let found = if bin.is_absolute() {
        bin.to_path_buf()
    } else {
        crate::runtime::process::which(path, pathext, bin.to_str()?)?
    };
    found.is_absolute().then_some(found)
}

impl HostCliReads {
    fn follow(&mut self, start: PathBuf) {
        let mut pending = start;
        for _ in 0..MAX_LINK_HOPS {
            let Some((link, resolved)) = first_link(&pending) else {
                break;
            };
            push_new(&mut self.links, link);
            pending = resolved;
        }
        if let Ok(real) = std::fs::canonicalize(&pending) {
            let target = app_bundle(&real).unwrap_or(real);
            push_new(&mut self.targets, target);
        }
    }
}

fn first_link(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut prefix = PathBuf::new();
    let mut rest = path.components();
    while let Some(component) = rest.next() {
        match component {
            std::path::Component::ParentDir => {
                prefix.pop();
            }
            std::path::Component::CurDir => {}
            other => prefix.push(other),
        }
        if let Ok(target) = std::fs::read_link(&prefix) {
            let base = prefix.parent().unwrap_or(Path::new("/"));
            let mut resolved = base.join(target);
            resolved.extend(rest);
            return Some((prefix, resolved));
        }
    }
    None
}

fn app_bundle(real: &Path) -> Option<PathBuf> {
    real.ancestors()
        .filter(|dir| dir.extension().is_some_and(|ext| ext == "app"))
        .last()
        .map(Path::to_path_buf)
}

fn push_new(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

#[cfg(test)]
mod tests;
