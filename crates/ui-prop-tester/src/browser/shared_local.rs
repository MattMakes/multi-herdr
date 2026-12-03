use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::process::{find_chrome, ChromeProcess, NO_CHROME};
use crate::driver::{BrowserConfig, DriverError};

static PROCESS: SharedLocal = SharedLocal::new();

struct Running {
    executable: PathBuf,
    process: ChromeProcess,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    guards: usize,
}

pub struct SharedLocal {
    executable: Option<PathBuf>,
    state: Mutex<State>,
}

pub struct SharedLocalGuard<'a>(&'a SharedLocal);

impl SharedLocal {
    pub const fn new() -> SharedLocal {
        SharedLocal {
            executable: None,
            state: Mutex::new(State {
                running: None,
                guards: 0,
            }),
        }
    }

    pub fn with_executable(executable: impl Into<PathBuf>) -> SharedLocal {
        SharedLocal {
            executable: Some(executable.into()),
            ..SharedLocal::new()
        }
    }

    pub fn process_wide() -> &'static SharedLocal {
        #[cfg(unix)]
        {
            static REGISTERED: std::sync::Once = std::sync::Once::new();
            REGISTERED.call_once(|| unsafe {
                libc::atexit(stop_at_exit);
            });
        }
        &PROCESS
    }

    pub fn guard(&self) -> SharedLocalGuard<'_> {
        self.lock().guards += 1;
        SharedLocalGuard(self)
    }

    pub fn websocket_url(&self, config: &BrowserConfig) -> Result<String, DriverError> {
        let explicit = config.chrome.as_deref().or(self.executable.as_deref());
        let executable =
            find_chrome(explicit).ok_or_else(|| DriverError::Setup(NO_CHROME.into()))?;
        let mut state = self.lock();
        if let Some(running) = &mut state.running {
            if running.process.is_running() {
                return running.url_for(executable);
            }
        }
        state.running = None;
        let settings = BrowserConfig {
            headless: true,
            chrome: Some(executable.clone()),
            ..config.clone()
        };
        let process = ChromeProcess::launch(&settings).map_err(DriverError::Setup)?;
        let url = process.websocket_url.clone();
        state.running = Some(Running {
            executable,
            process,
        });
        Ok(url)
    }

    pub fn shutdown(&self) {
        self.lock().running = None;
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for SharedLocal {
    fn default() -> SharedLocal {
        SharedLocal::new()
    }
}

impl Running {
    fn url_for(&self, executable: PathBuf) -> Result<String, DriverError> {
        if self.executable == executable {
            return Ok(self.process.websocket_url.clone());
        }
        Err(DriverError::Setup(format!(
            "this process already shares {}; pass --own-chrome to run {}",
            self.executable.display(),
            executable.display()
        )))
    }
}

impl Drop for SharedLocalGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.guards -= 1;
        if state.guards == 0 {
            state.running = None;
        }
    }
}

#[cfg(unix)]
extern "C" fn stop_at_exit() {
    PROCESS.shutdown();
}
