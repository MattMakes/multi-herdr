pub(crate) mod grid;
pub(crate) mod launch;
pub(crate) mod measure;
pub(crate) mod messaging;
pub(crate) mod project;
pub(crate) mod session;
pub(crate) mod tool;

use std::process::ExitCode;

use anyhow::Result;

pub(crate) type Ctx = horch_core::runtime::RuntimeContext;

pub(crate) fn done(r: Result<()>) -> Result<ExitCode> {
    r.map(|()| ExitCode::SUCCESS)
}

pub(crate) fn joined(parts: &[String]) -> String {
    parts.join(" ")
}
