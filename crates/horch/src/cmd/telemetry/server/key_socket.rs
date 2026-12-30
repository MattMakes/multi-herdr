use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use horch_core::messaging::broker::closed_folder;

use super::Ctx;

const SOCKET: &str = "page-key.sock";

pub fn write_link(state_root: &Path, served: &str, page: &str) -> Option<String> {
    let link = ask(&path(state_root)?)?;
    let key = link.trim_end().strip_prefix(served)?;
    key.starts_with('#').then(|| format!("{page}{key}"))
}

pub fn path(state_root: &Path) -> Option<PathBuf> {
    Some(closed_folder(state_root)?.join(SOCKET))
}

#[cfg(unix)]
pub type KeySocket = horch_core::messaging::report::Server;

#[cfg(not(unix))]
pub type KeySocket = ();

#[cfg(unix)]
pub fn serve(ctx: Arc<Ctx>) -> Result<KeySocket> {
    use anyhow::Context;

    let path = path(&ctx.state_root)
        .with_context(|| format!("{} has no name", ctx.state_root.display()))?;
    let link = move |_, _: &_| super::security::link(&ctx.info.url, ctx.lock.token());
    KeySocket::serve(path, 0, Box::new(link))
}

#[cfg(not(unix))]
pub fn serve(_ctx: Arc<Ctx>) -> Result<KeySocket> {
    anyhow::bail!("the key needs a Unix host; set an override with 'horch quota set'")
}

#[cfg(unix)]
fn ask(socket: &Path) -> Option<String> {
    use std::io::Read;
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;

    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(super::IDLE)).ok()?;
    stream.shutdown(Shutdown::Write).ok()?;
    let mut link = String::new();
    stream.read_to_string(&mut link).ok()?;
    Some(link)
}

#[cfg(not(unix))]
fn ask(_socket: &Path) -> Option<String> {
    None
}
