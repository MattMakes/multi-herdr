use std::process::Command;
use std::time::Duration;

use super::schema::Phase;
use crate::runtime::process::scrub_child_env;
use crate::workspace::exec::output_within;

const NO_PROJECT: &str = "/";
const PROBE_LIMIT: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: &'static str,
    pub programs: &'static [&'static str],
    probe: &'static str,
}

const UI_PROP_TESTER: &str = "ui-prop-tester";
const UI_PROP_TESTER_INSTALL: &str =
    "cargo install --path crates/ui-prop-tester   (run it in a multi-herdr checkout)";
const UI_PROP_TESTER_PROBE: &str = r#"
if [ -n "${UI_PROP_TESTER_BIN:-}" ]; then
  [ -x "$UI_PROP_TESTER_BIN" ]
  exit
fi
found="$(command -v ui-prop-tester)" && ! grep -q UI_PROP_TESTER_SOURCE "$found" && exit 0
cached="${UI_PROP_TESTER_HOME:-$HOME/.local/state/horch/ui-prop-tester}/bin/ui-prop-tester"
for checkout in "${UI_PROP_TESTER_SOURCE:-}" "$(git rev-parse --show-toplevel 2>/dev/null)"; do
  source="$checkout/crates/ui-prop-tester"
  if [ -n "$checkout" ] && [ -f "$source/Cargo.toml" ]; then
    command -v cargo && exit 0
    [ -x "$cached" ] && [ -z "$(find "$source/src" "$source/Cargo.toml" -newer "$cached" -print -quit)" ]
    exit
  fi
done
[ -x "$cached" ]
"#;

const METAL_TOOLCHAIN: &str = "metal-toolchain";
const METAL_TOOLCHAIN_INSTALL: &str = "xcodebuild -downloadComponent MetalToolchain";
const METAL_TOOLCHAIN_PROBE: &str = r#"
[ "$(uname -s)" != Darwin ] || ! "${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}/usr/bin/xcodebuild" -showComponent MetalToolchain 2>/dev/null | grep -q '^Status: uninstalled'
"#;

pub static TOOLS: [Tool; 13] = [
    Tool {
        name: "node",
        programs: &["node", "npm", "npx"],
        probe: "node --version",
    },
    Tool {
        name: "chrome",
        programs: &["google-chrome", "chromium"],
        probe: "test -x '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' || command -v google-chrome || command -v chromium || command -v chromium-browser",
    },
    Tool {
        name: "python3",
        programs: &["python3"],
        probe: "python3 --version",
    },
    Tool {
        name: "cargo",
        programs: &["cargo", "rustc"],
        probe: "cargo --version",
    },
    Tool {
        name: "cargo-mutants",
        programs: &["cargo-mutants"],
        probe: "cargo mutants --version",
    },
    Tool {
        name: "sqlite3",
        programs: &["sqlite3"],
        probe: "sqlite3 --version",
    },
    Tool {
        name: "ffmpeg",
        programs: &["ffmpeg", "ffprobe"],
        probe: "ffmpeg -version && ffprobe -version",
    },
    Tool {
        name: "xcode",
        programs: &["swift", "xcodebuild", "xcrun"],
        probe: "xcodebuild -version",
    },
    Tool {
        name: "godot",
        programs: &["godot"],
        probe: "command -v godot || test -d /Applications/Godot.app || test -d /Applications/Godot_mono.app",
    },
    Tool {
        name: "blender",
        programs: &["blender"],
        probe: "command -v blender || test -d /Applications/Blender.app",
    },
    Tool {
        name: "unreal",
        programs: &["UnrealEditor", "UnrealEditor-Cmd"],
        probe: "command -v UnrealEditor || ls -d '/Users/Shared/Epic Games'/UE_*",
    },
    Tool {
        name: UI_PROP_TESTER,
        programs: &[UI_PROP_TESTER],
        probe: UI_PROP_TESTER_PROBE,
    },
    Tool {
        name: METAL_TOOLCHAIN,
        programs: &["xcodebuild"],
        probe: METAL_TOOLCHAIN_PROBE,
    },
];

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

pub fn of_phase(phase: &Phase) -> Option<String> {
    let uses_it = phase.skills.iter().any(|skill| skill == UI_PROP_TESTER);
    uses_it.then(|| UI_PROP_TESTER.to_string())
}

pub fn install_hint(name: &str) -> String {
    match name {
        UI_PROP_TESTER => format!(". Install it with: {UI_PROP_TESTER_INSTALL}"),
        METAL_TOOLCHAIN => format!(". The operator installs it with: {METAL_TOOLCHAIN_INSTALL}"),
        _ => String::new(),
    }
}

pub fn absent(names: &[String]) -> Vec<&str> {
    std::thread::scope(|scope| {
        let probes: Vec<_> = names
            .iter()
            .filter_map(|name| Some((name.as_str(), find(name)?.probe)))
            .map(|(name, probe)| (name, scope.spawn(move || succeeds(name, probe))))
            .collect();
        probes
            .into_iter()
            .filter_map(|(name, probe)| (!probe.join().unwrap_or(false)).then_some(name))
            .collect()
    })
}

fn succeeds(tool: &str, probe: &str) -> bool {
    output_within(probe_command(tool, probe), PROBE_LIMIT, None)
        .is_ok_and(|out| out.status.success())
}

fn probe_command(tool: &str, probe: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", probe]);
    if tool != UI_PROP_TESTER {
        command.current_dir(NO_PROJECT);
    }
    scrub_child_env(&mut command);
    command
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::harness::launch::FORBIDDEN_ENV;
    use crate::runtime::process::make_executable;
    use crate::workflows::shell;

    const LAUNCHER: &str = include_str!("../../../../skills/ui-prop-tester/scripts/ui-prop-tester");

    #[test]
    fn mut_09_a_toolchain_probe_removes_the_forbidden_keys() {
        let command = probe_command("any", "true");
        let envs: Vec<_> = command.get_envs().collect();
        for key in FORBIDDEN_ENV {
            let is_removed = envs
                .iter()
                .any(|(k, v)| *k == std::ffi::OsStr::new(key) && v.is_none());
            assert!(is_removed, "{key}: {envs:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn no_probe_starts_a_program_of_a_tool_in_the_current_folder() {
        let here = std::env::current_dir().unwrap();
        for tool in &TOOLS {
            let host = tempfile::tempdir().unwrap();
            let log = host.path().join("log");
            let programs = tool.programs.iter().chain(&["cargo", "chromium-browser"]);
            for program in programs {
                let path = host.path().join(program);
                std::fs::write(&path, format!("#!/bin/sh\npwd >>'{}'\n", log.display())).unwrap();
                make_executable(&path).unwrap();
            }
            let mut command = probe_command(tool.name, tool.probe);
            let path = format!("{}:/usr/bin:/bin", host.path().display());
            command.env("PATH", path).output().unwrap();
            let started_in = std::fs::read_to_string(&log).unwrap_or_default();
            let here = here.to_str().unwrap();
            assert!(!started_in.contains(here), "{}: {started_in}", tool.name);
        }
    }

    #[test]
    fn a_probe_passes_only_when_its_command_passes() {
        assert!(succeeds("any", "true"));
        assert!(!succeeds("any", "no-such-program-of-horch --version"));
    }

    struct Host {
        dir: tempfile::TempDir,
        env: Vec<(&'static str, String)>,
    }

    impl Host {
        fn new() -> Host {
            let dir = tempfile::tempdir().unwrap();
            let host = Host {
                env: Vec::new(),
                dir,
            };
            std::fs::create_dir(host.path("work")).unwrap();
            host.program("skill/scripts/ui-prop-tester", LAUNCHER);
            host
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.dir.path().join(relative)
        }

        fn program(&self, relative: &str, text: &str) {
            let path = self.path(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            make_executable(&path).unwrap();
        }

        fn with(mut self, key: &'static str, relative: &str) -> Host {
            self.env
                .push((key, self.path(relative).display().to_string()));
            self
        }

        fn with_program(self, relative: &str) -> Host {
            self.program(relative, "#!/bin/sh\nexit 0\n");
            self
        }

        fn with_checkout(self) -> Host {
            let source = self.path("checkout/crates/ui-prop-tester");
            std::fs::create_dir_all(source.join("src")).unwrap();
            std::fs::write(source.join("Cargo.toml"), "").unwrap();
            self.with("UI_PROP_TESTER_SOURCE", "checkout")
        }

        fn with_cargo(self) -> Host {
            let builds = "#!/bin/sh\nmkdir -p target/release\nprintf '#!/bin/sh\\n' > target/release/ui-prop-tester\nchmod +x target/release/ui-prop-tester\n";
            self.program("bin/cargo", builds);
            self
        }

        fn passes(&self, mut command: Command) -> bool {
            let bin = self.path("bin");
            command
                .env_clear()
                .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
                .env("HOME", self.path("home"))
                .envs(self.env.iter().map(|(key, value)| (key, value)))
                .current_dir(self.path("work"));
            command.output().unwrap().status.success()
        }

        fn probe_and_launcher(&self) -> (bool, bool) {
            let probe = find(UI_PROP_TESTER).unwrap().probe;
            let is_found = self.passes(probe_command(UI_PROP_TESTER, probe));
            let launcher = Command::new(self.path("skill/scripts/ui-prop-tester"));
            (is_found, self.passes(launcher))
        }
    }

    #[test]
    fn the_probe_of_ui_prop_tester_finds_what_its_launcher_finds() {
        let cached = "home/.local/state/horch/ui-prop-tester/bin/ui-prop-tester";
        let launcher_on_path = Host::new();
        launcher_on_path.program("bin/ui-prop-tester", LAUNCHER);
        let stale = Host::new().with_program(cached).with_checkout();
        let newer = std::time::SystemTime::now() + Duration::from_secs(60);
        std::fs::File::create(stale.path("checkout/crates/ui-prop-tester/src/new.rs"))
            .and_then(|file| file.set_modified(newer))
            .unwrap();
        let hosts = [
            ("nothing", Host::new(), false),
            (
                "UI_PROP_TESTER_BIN",
                Host::new()
                    .with_program("own/tester")
                    .with("UI_PROP_TESTER_BIN", "own/tester"),
                true,
            ),
            (
                "a wrong UI_PROP_TESTER_BIN before PATH",
                Host::new()
                    .with_program("bin/ui-prop-tester")
                    .with("UI_PROP_TESTER_BIN", "own/absent"),
                false,
            ),
            ("PATH", Host::new().with_program("bin/ui-prop-tester"), true),
            ("only the launcher on PATH", launcher_on_path, false),
            (
                "a checkout and cargo",
                Host::new().with_checkout().with_cargo(),
                true,
            ),
            (
                "a checkout and no cargo",
                Host::new().with_checkout(),
                false,
            ),
            ("a stale copy and no cargo", stale, false),
            ("a cached copy", Host::new().with_program(cached), true),
        ];
        for (name, host, is_there) in hosts {
            assert_eq!(host.probe_and_launcher(), (is_there, is_there), "{name}");
        }
    }

    #[cfg(unix)]
    const SHOWS_UNINSTALLED: &str =
        "#!/bin/sh\nprintf 'Build Version: 17F109\\nStatus: uninstalled\\n'\n";

    #[cfg(unix)]
    fn metal_probe_on(system: &str, xcodebuild: &str) -> (bool, String) {
        let host = Host::new().with("DEVELOPER_DIR", "xcode");
        let asked = host.path("asked");
        host.program("bin/uname", &format!("#!/bin/sh\necho {system}\n"));
        let logs = format!("#!/bin/sh\necho \"$*\" >>'{}'\n", asked.display());
        let body = xcodebuild.trim_start_matches("#!/bin/sh\n");
        host.program("xcode/usr/bin/xcodebuild", &format!("{logs}{body}"));
        let probe = find("metal-toolchain").unwrap().probe;
        let passes = host.passes(probe_command("metal-toolchain", probe));
        (passes, std::fs::read_to_string(asked).unwrap_or_default())
    }

    #[cfg(unix)]
    #[test]
    fn a_mac_whose_xcode_has_no_metal_toolchain_fails_the_probe() {
        assert!(!metal_probe_on("Darwin", SHOWS_UNINSTALLED).0);
    }

    #[cfg(unix)]
    #[test]
    fn a_mac_whose_xcode_has_the_metal_toolchain_passes_the_probe() {
        let installed = "#!/bin/sh\necho 'Status: installed'\n";
        assert!(metal_probe_on("Darwin", installed).0);
    }

    #[cfg(unix)]
    #[test]
    fn an_xcode_that_cannot_show_a_component_passes_the_metal_probe() {
        let too_old = "#!/bin/sh\nexit 64\n";
        assert!(metal_probe_on("Darwin", too_old).0);
    }

    #[cfg(unix)]
    #[test]
    fn another_system_passes_the_metal_probe_and_asks_no_xcode() {
        let found = metal_probe_on("Linux", SHOWS_UNINSTALLED);
        assert_eq!(found, (true, String::new()));
    }

    #[cfg(unix)]
    #[test]
    fn the_metal_probe_only_asks_xcode_to_show_the_component() {
        let asked = metal_probe_on("Darwin", SHOWS_UNINSTALLED).1;
        assert_eq!(asked, "-showComponent MetalToolchain\n");
    }

    #[test]
    fn each_probe_is_a_command_that_the_shell_reads() {
        for tool in &TOOLS {
            assert!(shell::read(tool.probe).is_ok(), "{}", tool.name);
        }
    }
}
