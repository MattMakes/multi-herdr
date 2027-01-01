use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::Result;
use horch_core::runtime::{Backend, EnvSource, ProcessEnv, RuntimeContext};

pub fn context() -> Result<RuntimeContext> {
    context_with_backend(None)
}

pub fn context_with_backend(explicit_backend: Option<&str>) -> Result<RuntimeContext> {
    let ctx = context_from(&ProcessEnv, explicit_backend)?;
    horch_core::clock::install(ctx.settings.now, ctx.settings.now_unparsable.as_deref());
    Ok(ctx)
}

fn context_from(env: &dyn EnvSource, explicit_backend: Option<&str>) -> Result<RuntimeContext> {
    match explicit_backend {
        None => RuntimeContext::from_env(env),
        Some(flag) => RuntimeContext::from_env(&BackendFlag {
            env,
            backend: flag.parse()?,
        }),
    }
}

struct BackendFlag<'a> {
    env: &'a dyn EnvSource,
    backend: Backend,
}

impl EnvSource for BackendFlag<'_> {
    fn var(&self, key: &str) -> Option<String> {
        if key == "HORCH_BACKEND" {
            return Some(self.backend.to_string());
        }
        self.env.var(key)
    }

    fn var_os(&self, key: &str) -> Option<OsString> {
        if key == "HORCH_BACKEND" {
            return Some(self.backend.as_str().into());
        }
        self.env.var_os(key)
    }

    fn current_dir(&self) -> Option<PathBuf> {
        self.env.current_dir()
    }

    fn current_exe(&self) -> Option<PathBuf> {
        self.env.current_exe()
    }

    fn temp_dir(&self) -> PathBuf {
        self.env.temp_dir()
    }
}

#[cfg(test)]
mod tests {
    use horch_core::runtime::MapEnv;

    use super::*;

    fn operator_env() -> MapEnv {
        MapEnv {
            exe: Some("/bin/horch".into()),
            ..MapEnv::new("/repo")
                .with("HOME", "/home/op")
                .with("PATH", "/bin")
                .with("HERDR_PANE_ID", "p_1")
                .with("CODEX_HOME", "/codex")
        }
    }

    #[test]
    fn hcb_01_the_flag_wins_over_the_variable() {
        let env = operator_env()
            .with("HORCH_BACKEND", "herdr")
            .with("HC_TERMINAL_ID", "t1");
        let ctx = context_from(&env, Some("hc")).unwrap();
        assert_eq!(ctx.herdr.backend, Backend::Hc);
        assert_eq!(ctx.herdr.pane.unwrap().as_str(), "t1");
    }

    #[test]
    fn hcb_01_an_empty_variable_counts_as_not_set() {
        let env = MapEnv::new("/")
            .with("HORCH_BACKEND", "")
            .with("HC_TERMINAL_ID", "t1");
        let ctx = context_from(&env, None).unwrap();
        assert_eq!(ctx.herdr.backend, Backend::Hc);
    }

    #[test]
    fn hcb_01_an_unknown_or_empty_flag_is_refused() {
        for flag in ["tmux", ""] {
            let error = context_from(&operator_env(), Some(flag)).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("unknown backend '{flag}' (expected herdr or hc)")
            );
        }
    }

    #[test]
    fn hcb_01_the_flag_changes_only_the_pane_host_of_the_context() {
        let plain = context_from(&operator_env(), None).unwrap();
        let mut flagged = context_from(&operator_env(), Some("hc")).unwrap();
        assert_eq!(flagged.herdr.backend, Backend::Hc);
        assert_eq!(flagged.herdr.pane, None);
        flagged.herdr = plain.herdr.clone();
        assert_eq!(flagged, plain);
    }
}
