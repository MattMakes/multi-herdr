use std::env::VarError;
use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

use crate::driver::DriverError;

pub const MAX_CONTEXTS_VARIABLE: &str = "UI_PROP_TESTER_MAX_CONTEXTS";
pub const DEFAULT_MAX_CONTEXTS: NonZeroUsize = NonZeroUsize::new(4).unwrap();

static PROCESS: OnceLock<Result<ContextSemaphore, String>> = OnceLock::new();

#[derive(Default)]
struct State {
    open: usize,
    waiting: usize,
}

struct Shared {
    limit: NonZeroUsize,
    state: Mutex<State>,
    released: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Clone)]
pub struct ContextSemaphore(Arc<Shared>);

pub struct ContextPermit(Arc<Shared>);

impl ContextSemaphore {
    pub fn new(limit: NonZeroUsize) -> ContextSemaphore {
        ContextSemaphore(Arc::new(Shared {
            limit,
            state: Mutex::default(),
            released: Condvar::new(),
        }))
    }

    pub fn process_wide() -> Result<ContextSemaphore, DriverError> {
        PROCESS
            .get_or_init(|| limit_from_env().map(ContextSemaphore::new))
            .clone()
            .map_err(DriverError::Setup)
    }

    pub fn acquire(&self) -> ContextPermit {
        let mut state = self.0.lock();
        state.waiting += 1;
        let mut state = self
            .0
            .released
            .wait_while(state, |state| state.open >= self.0.limit.get())
            .unwrap_or_else(PoisonError::into_inner);
        state.waiting -= 1;
        state.open += 1;
        ContextPermit(self.0.clone())
    }

    pub fn waiting(&self) -> usize {
        self.0.lock().waiting
    }
}

impl Drop for ContextPermit {
    fn drop(&mut self) {
        self.0.lock().open -= 1;
        self.0.released.notify_one();
    }
}

fn limit_from_env() -> Result<NonZeroUsize, String> {
    match std::env::var(MAX_CONTEXTS_VARIABLE) {
        Ok(value) => parse_limit(&value),
        Err(VarError::NotPresent) => Ok(DEFAULT_MAX_CONTEXTS),
        Err(error) => Err(format!("{MAX_CONTEXTS_VARIABLE}: {error}")),
    }
}

pub fn parse_limit(value: &str) -> Result<NonZeroUsize, String> {
    value.trim().parse().map_err(|_| {
        format!("{MAX_CONTEXTS_VARIABLE} needs a whole number of at least 1, not '{value}'")
    })
}
