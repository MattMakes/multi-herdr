use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::process;
use super::shared_local::SharedLocal;
use crate::driver::{BrowserConfig, DriverError};

const ENDPOINT_VARIABLE: &str = "HORCH_BROWSER_ENDPOINT";
const NO_HORCH_VARIABLE: &str = "UI_PROP_TESTER_NO_HORCH";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    External(String),
    OwnChrome,
    ProcessLocal(String),
    Shared(String),
}

pub trait EndpointProvider {
    fn resolve(&self, config: &BrowserConfig) -> Result<Endpoint, DriverError>;
}

pub struct SystemEndpoints<'a> {
    pub endpoint: Option<String>,
    pub horch: Option<PathBuf>,
    pub local: &'a SharedLocal,
}

impl SystemEndpoints<'static> {
    pub fn from_env() -> SystemEndpoints<'static> {
        let no_horch = std::env::var(NO_HORCH_VARIABLE).as_deref() == Ok("1");
        SystemEndpoints {
            endpoint: std::env::var(ENDPOINT_VARIABLE)
                .ok()
                .filter(|url| !url.is_empty()),
            horch: (!no_horch).then(|| PathBuf::from("horch")),
            local: SharedLocal::process_wide(),
        }
    }
}

impl EndpointProvider for SystemEndpoints<'_> {
    fn resolve(&self, config: &BrowserConfig) -> Result<Endpoint, DriverError> {
        if let Some(url) = &config.remote_debugger {
            return Ok(Endpoint::External(url.clone()));
        }
        if config.own_chrome {
            return Ok(Endpoint::OwnChrome);
        }
        if config.chrome.is_some() {
            return self.process_local(config);
        }
        if let Some(url) = &self.endpoint {
            verify(url)
                .map_err(|error| DriverError::Setup(format!("{ENDPOINT_VARIABLE}: {error}")))?;
            return Ok(Endpoint::Shared(url.clone()));
        }
        if let Some(horch) = &self.horch {
            if let Some(url) = horch_endpoint(horch).map_err(DriverError::Setup)? {
                return Ok(Endpoint::Shared(url));
            }
        }
        self.process_local(config)
    }
}

impl SystemEndpoints<'_> {
    fn process_local(&self, config: &BrowserConfig) -> Result<Endpoint, DriverError> {
        self.local.websocket_url(config).map(Endpoint::ProcessLocal)
    }
}

fn authority(url: &str) -> Result<&str, String> {
    url.strip_prefix("ws://")
        .and_then(|rest| rest.split('/').next())
        .ok_or_else(|| format!("'{url}' is not a ws:// URL"))
}

fn path(url: &str) -> Option<&str> {
    url.strip_prefix("ws://")?.split_once('/').map(|(_, p)| p)
}

fn verify(url: &str) -> Result<(), String> {
    let live = process::browser_websocket_url(&format!("http://{}", authority(url)?))?;
    if path(&live) == path(url) {
        return Ok(());
    }
    Err(format!(
        "{url} is stale; the browser there answers at {live}"
    ))
}

fn horch_endpoint(horch: &Path) -> Result<Option<String>, String> {
    let output = match Command::new(horch)
        .args(["browser", "endpoint"])
        .stdin(Stdio::null())
        .output()
    {
        Ok(output) => output,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot run {}: {error}", horch.display())),
    };
    if !output.status.success() {
        return Err(format!(
            "`horch browser endpoint` failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    authority(&url).map_err(|error| format!("`horch browser endpoint`: {error}"))?;
    Ok(Some(url))
}
