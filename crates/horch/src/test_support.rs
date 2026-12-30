use std::path::Path;

use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::workspace::PaneHost;

#[path = "../../horch-core/tests/common/insert_teammate.rs"]
mod insert_teammate;

pub(crate) use insert_teammate::insert_teammate;

pub(crate) fn herdr_at(bin: &Path) -> PaneHost {
    let env = MapEnv::new("/").with("HORCH_HERDR_BIN", &bin.to_string_lossy());
    PaneHost::of(&RuntimeContext::from_env(&env).unwrap())
}

pub(crate) fn write_warmed(path: &Path, script: &str, args: &[&str]) -> std::process::Output {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..100 {
        match std::process::Command::new(path).args(args).output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => panic!("warm {}: {e}", path.display()),
        }
    }
    panic!("{} stayed busy", path.display());
}
