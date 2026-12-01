use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::context::EnvSource;
use super::process;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pi: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prime: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antigravity: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub herdr: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hc: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub herdr_app: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sqlite3: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ollama: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chrome: Option<PathBuf>,
}

type Slot = fn(&mut BinOverrides) -> &mut Option<PathBuf>;

impl BinOverrides {
    const SLOTS: [(&'static str, Slot); 13] = [
        ("HORCH_CLAUDE_BIN", |o| &mut o.claude),
        ("HORCH_CODEX_BIN", |o| &mut o.codex),
        ("HORCH_OPENCODE_BIN", |o| &mut o.opencode),
        ("HORCH_PI_BIN", |o| &mut o.pi),
        ("HORCH_PRIME_BIN", |o| &mut o.prime),
        ("HORCH_ANTIGRAVITY_BIN", |o| &mut o.antigravity),
        ("HORCH_HERDR_BIN", |o| &mut o.herdr),
        ("HORCH_HC_BIN", |o| &mut o.hc),
        ("HORCH_HERDR_APP_BIN", |o| &mut o.herdr_app),
        ("HORCH_SQLITE3_BIN", |o| &mut o.sqlite3),
        ("HORCH_OLLAMA_BIN", |o| &mut o.ollama),
        ("HORCH_GIT_BIN", |o| &mut o.git),
        ("HORCH_CHROME_BIN", |o| &mut o.chrome),
    ];

    #[cfg(test)]
    pub(crate) const VARS: [&'static str; 13] = {
        let mut names = [""; 13];
        let mut i = 0;
        while i < 13 {
            names[i] = Self::SLOTS[i].0;
            i += 1;
        }
        names
    };

    pub fn from_env(env: &dyn EnvSource) -> BinOverrides {
        let mut out = BinOverrides::default();
        for (key, slot) in Self::SLOTS {
            if let Some(value) = super::paths::nonempty_path(env, key) {
                *slot(&mut out) = Some(value);
            }
        }
        out
    }

    pub fn env_pairs(&self) -> Vec<(&'static str, PathBuf)> {
        let mut copy = self.clone();
        Self::SLOTS
            .into_iter()
            .filter_map(|(key, slot)| slot(&mut copy).take().map(|v| (key, v)))
            .collect()
    }

    pub fn merge(&mut self, other: &BinOverrides) {
        let mut other = other.clone();
        for (_, slot) in Self::SLOTS {
            if let Some(value) = slot(&mut other).take() {
                *slot(self) = Some(value);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self == &BinOverrides::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessBins {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub opencode: PathBuf,
    pub pi: PathBuf,
    pub prime: PathBuf,
    pub antigravity: PathBuf,
    pub herdr: PathBuf,
    pub hc: PathBuf,
    pub herdr_app: PathBuf,
    pub sqlite3: PathBuf,
    pub ollama: PathBuf,
    pub git: PathBuf,
}

impl HarnessBins {
    pub fn resolve(o: &BinOverrides, path: Option<&OsStr>, pathext: Option<&str>) -> HarnessBins {
        HarnessBins {
            claude: claude_bin(o, path, pathext),
            codex: codex_bin(o),
            opencode: opencode_bin(o),
            pi: pi_bin(o),
            prime: prime_bin(o),
            antigravity: antigravity_bin(o),
            herdr: herdr_bin(o, path, pathext),
            hc: hc_bin(o, path, pathext),
            herdr_app: herdr_app_bin(o, path, pathext),
            sqlite3: sqlite3_bin(o),
            ollama: ollama_bin(o),
            git: git_bin(o),
        }
    }
}

fn or_default(value: &Option<PathBuf>, name: &str) -> PathBuf {
    value.clone().unwrap_or_else(|| PathBuf::from(name))
}

pub fn claude_bin(o: &BinOverrides, path: Option<&OsStr>, pathext: Option<&str>) -> PathBuf {
    o.claude.clone().unwrap_or_else(|| {
        if process::which(path, pathext, "cpx").is_some() {
            PathBuf::from("cpx")
        } else {
            PathBuf::from("claude")
        }
    })
}

pub fn codex_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.codex, "codex")
}

pub(crate) fn opencode_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.opencode, "opencode")
}

pub(crate) fn pi_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.pi, "pi")
}

pub(crate) fn prime_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.prime, "prime-agent")
}

pub(crate) fn antigravity_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.antigravity, "agy")
}

pub fn herdr_bin(o: &BinOverrides, path: Option<&OsStr>, pathext: Option<&str>) -> PathBuf {
    sandbox_host_bin(&o.herdr, path, pathext, "herdr")
}

pub fn hc_bin(o: &BinOverrides, path: Option<&OsStr>, pathext: Option<&str>) -> PathBuf {
    sandbox_host_bin(&o.hc, path, pathext, "hc")
}

pub fn herdr_app_bin(o: &BinOverrides, path: Option<&OsStr>, pathext: Option<&str>) -> PathBuf {
    sandbox_host_bin(&o.herdr_app, path, pathext, "herdr-app")
}

fn sandbox_host_bin(
    override_val: &Option<PathBuf>,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    name: &str,
) -> PathBuf {
    override_val.clone().unwrap_or_else(|| {
        if process::which(path, pathext, name).is_some() {
            PathBuf::from(name)
        } else {
            path.and_then(|p| hidden_on_path(p, name))
                .unwrap_or_else(|| PathBuf::from(name))
        }
    })
}

fn hidden_on_path(path: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|candidate| {
            std::fs::metadata(candidate)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
        })
}

pub fn sqlite3_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.sqlite3, "sqlite3")
}

pub(crate) fn ollama_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.ollama, "ollama")
}

pub fn git_bin(o: &BinOverrides) -> PathBuf {
    or_default(&o.git, "git")
}

const CHROME_INSTALLS: [&str; 10] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/opt/google/chrome/chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/snap/bin/chromium",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
];

const CHROME_NAMES: [&str; 5] = [
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "chrome",
];

pub(crate) fn chrome_installs(home: &Path, local_app_data: Option<&Path>) -> Vec<PathBuf> {
    let user = home.join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let local = local_app_data.map(|d| d.join("Google/Chrome/Application/chrome.exe"));
    CHROME_INSTALLS
        .iter()
        .map(PathBuf::from)
        .chain([user])
        .chain(local)
        .collect()
}

pub(crate) fn chrome_bin(
    o: &BinOverrides,
    installs: &[PathBuf],
    path: Option<&OsStr>,
    pathext: Option<&str>,
) -> Option<PathBuf> {
    o.chrome
        .clone()
        .or_else(|| installs.iter().find(|p| p.is_file()).cloned())
        .or_else(|| {
            CHROME_NAMES
                .iter()
                .find_map(|name| process::which(path, pathext, name))
        })
}

pub const BLENDER_APP: Option<&str> = if cfg!(target_os = "macos") {
    Some("/Applications/Blender.app/Contents/MacOS/Blender")
} else {
    None
};

pub const GODOT_APP: Option<&str> = if cfg!(target_os = "macos") {
    Some("/Applications/Godot.app/Contents/MacOS/Godot")
} else {
    None
};

pub const GODOT_MONO_APP: Option<&str> = if cfg!(target_os = "macos") {
    Some("/Applications/Godot_mono.app/Contents/MacOS/Godot")
} else {
    None
};

pub fn host_tool_bin(
    var: Option<&OsStr>,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    name: &str,
    app: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(var) = var.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(var));
    }
    process::which(path, pathext, name)
        .or_else(|| app.filter(|a| a.is_file()).map(Path::to_path_buf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::context::MapEnv;

    #[test]
    fn explicit_override_wins() {
        let env = MapEnv::new("/")
            .with("HORCH_CLAUDE_BIN", "/custom/agent")
            .with("HORCH_CODEX_BIN", "/custom/codex");
        let o = BinOverrides::from_env(&env);
        assert_eq!(claude_bin(&o, None, None), PathBuf::from("/custom/agent"));
        assert_eq!(codex_bin(&o), PathBuf::from("/custom/codex"));
    }

    #[test]
    fn empty_override_is_ignored() {
        let o = BinOverrides::from_env(&MapEnv::new("/").with("HORCH_CODEX_BIN", ""));
        assert_eq!(codex_bin(&o), PathBuf::from("codex"));
        assert!(o.is_empty());
    }

    #[test]
    fn defaults_are_the_plain_names() {
        let b = HarnessBins::resolve(&BinOverrides::default(), None, None);
        assert_eq!(b.claude, PathBuf::from("claude"));
        assert_eq!(b.prime, PathBuf::from("prime-agent"));
        assert_eq!(b.antigravity, PathBuf::from("agy"));
        assert_eq!(b.herdr, PathBuf::from("herdr"));
        assert_eq!(b.hc, PathBuf::from("hc"));
        assert_eq!(b.herdr_app, PathBuf::from("herdr-app"));
        assert_eq!(b.git, PathBuf::from("git"));
    }

    #[cfg(unix)]
    #[test]
    fn chrome_is_the_override_then_an_install_then_path() {
        let tmp = tempfile::tempdir().unwrap();
        let on_path = tmp.path().join("chromium");
        std::fs::write(&on_path, "#!/bin/sh\n").unwrap();
        process::make_executable(&on_path).unwrap();
        let installed = tmp.path().join("Google Chrome");
        std::fs::write(&installed, "").unwrap();
        let path = std::env::join_paths([tmp.path()]).unwrap();
        let installs = [tmp.path().join("absent"), installed.clone()];
        let none = BinOverrides::default();
        let env = MapEnv::new("/").with("HORCH_CHROME_BIN", "/custom/chrome");
        let set = BinOverrides::from_env(&env);

        assert_eq!(
            chrome_bin(&set, &installs, Some(&path), None),
            Some(PathBuf::from("/custom/chrome"))
        );
        assert_eq!(
            chrome_bin(&none, &installs, Some(&path), None),
            Some(installed)
        );
        assert_eq!(chrome_bin(&none, &[], Some(&path), None), Some(on_path));
        assert_eq!(chrome_bin(&none, &[], None, None), None);
    }

    #[cfg(unix)]
    #[test]
    fn cpx_on_path_beats_plain_claude() {
        let tmp = tempfile::tempdir().unwrap();
        let cpx = tmp.path().join("cpx");
        std::fs::write(&cpx, "#!/bin/sh\n").unwrap();
        process::make_executable(&cpx).unwrap();
        let path = std::env::join_paths([tmp.path()]).unwrap();
        let o = BinOverrides::default();
        assert_eq!(claude_bin(&o, Some(&path), None), PathBuf::from("cpx"));
    }

    #[cfg(unix)]
    #[test]
    fn a_herdr_hidden_from_stat_resolves_to_its_absolute_path() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let hidden = tmp.path().join("hidden");
        let readable = tmp.path().join("readable");
        let empty = tmp.path().join("empty");
        for dir in [&hidden, &readable, &empty] {
            std::fs::create_dir(dir).unwrap();
        }
        let herdr = readable.join("herdr");
        std::fs::write(&herdr, "#!/bin/sh\n").unwrap();
        process::make_executable(&herdr).unwrap();
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
        let o = BinOverrides::default();
        let on = |dirs: &[&std::path::Path]| {
            herdr_bin(&o, Some(&std::env::join_paths(dirs).unwrap()), None)
        };

        let resolved = (
            on(&[&empty, &hidden]),
            on(&[&hidden, &readable]),
            on(&[&empty]),
            on(&[std::path::Path::new("relative"), &empty]),
        );
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            resolved.0,
            hidden.join("herdr"),
            "a hidden herdr runs by path"
        );
        assert_eq!(
            resolved.1,
            PathBuf::from("herdr"),
            "a readable herdr keeps the name"
        );
        assert_eq!(
            resolved.2,
            PathBuf::from("herdr"),
            "no herdr keeps the name"
        );
        assert_eq!(
            resolved.3,
            PathBuf::from("herdr"),
            "a relative entry is skipped"
        );
        let overridden = BinOverrides {
            herdr: Some("/fake/herdr".into()),
            ..BinOverrides::default()
        };
        let path = std::env::join_paths([&hidden]).unwrap();
        assert_eq!(
            herdr_bin(&overridden, Some(&path), None),
            PathBuf::from("/fake/herdr")
        );
    }

    #[test]
    fn env_pairs_and_merge_cover_every_override() {
        let mut env = MapEnv::new("/");
        for key in BinOverrides::VARS {
            env = env.with(key, &format!("/fake/{key}"));
        }
        let all = BinOverrides::from_env(&env);
        let pairs = all.env_pairs();
        assert_eq!(pairs.len(), 12);
        for (key, value) in &pairs {
            assert_eq!(value, &PathBuf::from(format!("/fake/{key}")));
        }

        let mut base = BinOverrides {
            claude: Some("/old/claude".into()),
            pi: Some("/old/pi".into()),
            ..BinOverrides::default()
        };
        base.merge(&BinOverrides {
            claude: Some("/new/claude".into()),
            ..BinOverrides::default()
        });
        assert_eq!(base.claude, Some("/new/claude".into()));
        assert_eq!(base.pi, Some("/old/pi".into()));
    }

    #[cfg(unix)]
    #[test]
    fn host_tool_bin_tries_the_variable_then_path_then_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let bin_dir = tmp.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let on_path = bin_dir.join("blender");
        std::fs::write(&on_path, "#!/bin/sh\n").unwrap();
        process::make_executable(&on_path).unwrap();
        let app = tmp.path().join("Blender");
        std::fs::write(&app, "#!/bin/sh\n").unwrap();
        let path = std::env::join_paths([&bin_dir]).unwrap();
        let empty = std::env::join_paths([tmp.path().join("none")]).unwrap();
        let var = OsStr::new("/operator/Blender");

        let found = |var, path: &OsStr, app: Option<&Path>| {
            host_tool_bin(var, Some(path), None, "blender", app)
        };
        assert_eq!(
            found(Some(var), &path, Some(&app)),
            Some(PathBuf::from("/operator/Blender"))
        );
        assert_eq!(found(None, &path, Some(&app)), Some(on_path));
        assert_eq!(
            found(Some(OsStr::new("")), &empty, Some(&app)),
            Some(app.clone())
        );
        assert_eq!(found(None, &empty, Some(&tmp.path().join("gone"))), None);
        assert_eq!(found(None, &empty, None), None);
    }
}
