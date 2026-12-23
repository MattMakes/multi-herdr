use super::*;
use crate::runtime::BinOverrides;

#[cfg(unix)]
struct HostTree {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

#[cfg(unix)]
impl HostTree {
    fn new() -> HostTree {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let tree = HostTree { _tmp: tmp, root };
        tree.program("share/herdr-core/active/Herdr Core.app/Contents/MacOS/herdr-core");
        tree.program("apps/Herdr.app/Contents/MacOS/Herdr");
        tree.program("cellar/herdr/bin/herdr");
        tree.program("bin/other");
        tree.link(
            "share/herdr-core/current",
            &tree.at("share/herdr-core/active/Herdr Core.app"),
        );
        tree.link(
            "bin/hc",
            &tree.at("share/herdr-core/current/Contents/MacOS/herdr-core"),
        );
        tree.link(
            "bin/herdr-app",
            Path::new("../apps/Herdr.app/Contents/MacOS/Herdr"),
        );
        tree.link("bin/herdr", Path::new("../cellar/herdr/bin/herdr"));
        tree
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn program(&self, rel: &str) {
        let path = self.at(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        crate::runtime::process::make_executable(&path).unwrap();
    }

    fn link(&self, rel: &str, target: &Path) {
        std::os::unix::fs::symlink(target, self.at(rel)).unwrap();
    }

    fn reads(&self, backend: crate::runtime::Backend) -> HostCliReads {
        let path = std::env::join_paths([self.at("bin")]).unwrap();
        let bins = HarnessBins::resolve(&BinOverrides::default(), Some(&path), None);
        host_cli_reads(backend, &bins, Some(&path), None)
    }
}

#[cfg(unix)]
#[test]
fn hc_reads_follow_every_link_of_hc_and_herdr_app_to_their_app_bundles() {
    let tree = HostTree::new();
    let reads = tree.reads(crate::runtime::Backend::Hc);
    assert_eq!(
        reads.links,
        vec![
            tree.at("bin/hc"),
            tree.at("share/herdr-core/current"),
            tree.at("bin/herdr-app"),
        ]
    );
    assert_eq!(
        reads.targets,
        vec![
            tree.at("share/herdr-core/active/Herdr Core.app"),
            tree.at("apps/Herdr.app"),
        ]
    );
}

#[cfg(unix)]
#[test]
fn herdr_reads_cover_only_the_herdr_link_and_its_binary() {
    let tree = HostTree::new();
    let reads = tree.reads(crate::runtime::Backend::Herdr);
    assert_eq!(reads.links, vec![tree.at("bin/herdr")]);
    assert_eq!(reads.targets, vec![tree.at("cellar/herdr/bin/herdr")]);
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_resolves_with_no_trailing_separator() {
    let tree = HostTree::new();
    let (link, resolved) = first_link(&tree.at("bin/herdr")).unwrap();
    assert_eq!(link, tree.at("bin/herdr"));
    assert_eq!(
        resolved.as_os_str(),
        tree.at("bin/../cellar/herdr/bin/herdr").as_os_str()
    );
}

#[test]
fn a_host_cli_that_is_not_installed_adds_no_read() {
    let tmp = tempfile::tempdir().unwrap();
    let path = std::env::join_paths([tmp.path()]).unwrap();
    let bins = HarnessBins::resolve(&BinOverrides::default(), Some(&path), None);
    for backend in [crate::runtime::Backend::Hc, crate::runtime::Backend::Herdr] {
        assert_eq!(
            host_cli_reads(backend, &bins, Some(&path), None),
            HostCliReads::default()
        );
    }
}

#[test]
fn hcb_12_spawn_refuses_a_harness_without_status_on_hc() {
    assert_eq!(
        super::HC_STATUS_HARNESSES,
        &[
            HarnessKind::Claude,
            HarnessKind::Codex,
            HarnessKind::Antigravity,
        ]
    );
    for ok in [
        HarnessKind::Claude,
        HarnessKind::Codex,
        HarnessKind::Antigravity,
        HarnessKind::None,
    ] {
        assert_eq!(super::refusal_on_hc(ok), None, "{ok:?}");
    }
    for bad in [HarnessKind::OpenCode, HarnessKind::Pi, HarnessKind::Prime] {
        let msg = super::refusal_on_hc(bad).expect("refused on hc");
        assert_eq!(
            msg,
            format!(
                "{bad} does not report its status under hc, so horch cannot deliver to it there; run this fleet in the herdr TUI"
            )
        );
    }
}
