use std::process::Command;
use std::time::Duration;

use crate::runtime::process::scrub_child_env;
use crate::workspace::exec::output_within;

const PROBE_LIMIT: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: &'static str,
    pub programs: &'static [&'static str],
    probe: &'static str,
}

pub static TOOLS: [Tool; 11] = [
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
];

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

pub fn absent<'a>(names: &'a [String]) -> Vec<&'a str> {
    std::thread::scope(|scope| {
        let probes: Vec<_> = names
            .iter()
            .filter_map(|name| Some((name.as_str(), find(name)?.probe)))
            .map(|(name, probe)| (name, scope.spawn(move || succeeds(probe))))
            .collect();
        probes
            .into_iter()
            .filter_map(|(name, probe)| (!probe.join().unwrap_or(false)).then_some(name))
            .collect()
    })
}

fn succeeds(probe: &str) -> bool {
    output_within(probe_command(probe), PROBE_LIMIT, None).is_ok_and(|out| out.status.success())
}

fn probe_command(probe: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", probe]);
    scrub_child_env(&mut command);
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::launch::FORBIDDEN_ENV;
    use crate::workflows::shell;

    #[test]
    fn mut_09_a_toolchain_probe_removes_the_forbidden_keys() {
        let command = probe_command("true");
        let envs: Vec<_> = command.get_envs().collect();
        for key in FORBIDDEN_ENV {
            let is_removed = envs
                .iter()
                .any(|(k, v)| *k == std::ffi::OsStr::new(key) && v.is_none());
            assert!(is_removed, "{key}: {envs:?}");
        }
    }

    #[test]
    fn a_probe_passes_only_when_its_command_passes() {
        assert!(succeeds("true"));
        assert!(!succeeds("no-such-program-of-horch --version"));
    }

    #[test]
    fn each_probe_is_a_command_that_the_shell_reads() {
        for tool in &TOOLS {
            assert!(shell::read(tool.probe).is_ok(), "{}", tool.name);
        }
    }
}
