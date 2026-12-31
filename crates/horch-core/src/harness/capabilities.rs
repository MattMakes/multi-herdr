#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillExposure {
    None,
    PluginDir,
    SkillFlag,
    ConfigPaths,
    CodexHome,
}

impl SkillExposure {
    pub fn as_str(self) -> &'static str {
        match self {
            SkillExposure::None => "none",
            SkillExposure::PluginDir => "plugin-dir",
            SkillExposure::SkillFlag => "skill-flag",
            SkillExposure::ConfigPaths => "config-paths",
            SkillExposure::CodexHome => "codex-home",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactCommand {
    WithInstructions,
    Bare,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerRule {
    WindowMinusReserve { reserve: u64 },
    CodexLimit,
    PerModel,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactionCaps {
    pub command: CompactCommand,
    pub max_sends: u8,
    pub trigger: TriggerRule,
    pub failure_lines: &'static [&'static str],
}

impl CompactionCaps {
    pub fn has_command(self) -> bool {
        self.command != CompactCommand::Unknown && self.max_sends > 0
    }

    pub fn takes_instructions(self) -> bool {
        self.command == CompactCommand::WithInstructions
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesChannel {
    NativeFiles,
    Prompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub caller_minted_session: bool,
    pub resumes: bool,
    pub effort: &'static [&'static str],
    pub skill_exposure: SkillExposure,
    pub tool_lists: bool,
    pub tool_denylist: bool,
    pub extensions_flag: bool,
    pub tool_selection: bool,
    pub headless: bool,
    pub hook_session_end: bool,
    pub compaction: CompactionCaps,
    pub rules_channel: RulesChannel,
    pub native_hooks: bool,
}

impl Capabilities {
    pub(crate) fn discovers_session(&self) -> bool {
        self.resumes && !self.caller_minted_session
    }
}

const CLAUDE_FAILURES: &[&str] = &[
    "Error during compaction: ",
    "Not enough messages to compact.",
    "Compaction canceled.",
];

const CODEX_FAILURES: &[&str] = &["thread/compact/start failed in TUI"];

const OPENCODE_FAILURES: &[&str] = &[
    "Conversation history too large to compact",
    "Session too large to compact",
];

const PI_FAILURES: &[&str] = &["Error: Compaction failed: ", "Error: Compaction cancelled"];

const PRIME_FAILURES: &[&str] = &[
    "Error: Compaction failed: ",
    "Error: Compaction cancelled",
    "Already compacted",
    "Session is too short to compact",
];

pub(crate) const CLAUDE: Capabilities = Capabilities {
    caller_minted_session: true,
    resumes: true,
    effort: &["low", "medium", "high", "xhigh", "max"],
    skill_exposure: SkillExposure::PluginDir,
    tool_lists: true,
    tool_denylist: true,
    extensions_flag: false,
    tool_selection: false,
    headless: true,
    hook_session_end: true,
    compaction: CompactionCaps {
        command: CompactCommand::WithInstructions,
        max_sends: 1,
        trigger: TriggerRule::WindowMinusReserve { reserve: 33_000 },
        failure_lines: CLAUDE_FAILURES,
    },
    rules_channel: RulesChannel::NativeFiles,
    native_hooks: true,
};

pub(crate) const CODEX: Capabilities = Capabilities {
    caller_minted_session: false,
    resumes: true,
    effort: &["none", "low", "medium", "high", "xhigh", "max"],
    skill_exposure: SkillExposure::CodexHome,
    tool_lists: false,
    tool_denylist: false,
    extensions_flag: false,
    tool_selection: false,
    headless: false,
    hook_session_end: true,
    compaction: CompactionCaps {
        command: CompactCommand::Bare,
        max_sends: 3,
        trigger: TriggerRule::CodexLimit,
        failure_lines: CODEX_FAILURES,
    },
    rules_channel: RulesChannel::Prompt,
    native_hooks: true,
};

pub(crate) const OPENCODE: Capabilities = Capabilities {
    caller_minted_session: false,
    resumes: true,
    effort: &["none", "minimal", "low", "medium", "high", "xhigh", "max"],
    skill_exposure: SkillExposure::ConfigPaths,
    tool_lists: false,
    tool_denylist: false,
    extensions_flag: false,
    tool_selection: false,
    headless: false,
    hook_session_end: false,
    compaction: CompactionCaps {
        command: CompactCommand::Bare,
        max_sends: 3,
        trigger: TriggerRule::PerModel,
        failure_lines: OPENCODE_FAILURES,
    },
    rules_channel: RulesChannel::Prompt,
    native_hooks: false,
};

const PI_FAMILY_EFFORT: &[&str] = &["off", "minimal", "low", "medium", "high", "xhigh", "max"];

pub(crate) const PI: Capabilities = Capabilities {
    caller_minted_session: true,
    resumes: true,
    effort: PI_FAMILY_EFFORT,
    skill_exposure: SkillExposure::SkillFlag,
    tool_lists: true,
    tool_denylist: true,
    extensions_flag: true,
    tool_selection: true,
    headless: false,
    hook_session_end: true,
    compaction: CompactionCaps {
        command: CompactCommand::WithInstructions,
        max_sends: 1,
        trigger: TriggerRule::WindowMinusReserve { reserve: 16_384 },
        failure_lines: PI_FAILURES,
    },
    rules_channel: RulesChannel::Prompt,
    native_hooks: true,
};

pub(crate) const PRIME: Capabilities = Capabilities {
    caller_minted_session: false,
    resumes: true,
    effort: PI_FAMILY_EFFORT,
    skill_exposure: SkillExposure::SkillFlag,
    tool_lists: true,
    tool_denylist: false,
    extensions_flag: false,
    tool_selection: false,
    headless: false,
    hook_session_end: false,
    compaction: CompactionCaps {
        command: CompactCommand::WithInstructions,
        max_sends: 1,
        trigger: TriggerRule::WindowMinusReserve { reserve: 16_384 },
        failure_lines: PRIME_FAILURES,
    },
    rules_channel: RulesChannel::Prompt,
    native_hooks: false,
};

pub(crate) const ANTIGRAVITY: Capabilities = Capabilities {
    caller_minted_session: false,
    resumes: true,
    effort: &["low", "medium", "high"],
    skill_exposure: SkillExposure::None,
    tool_lists: false,
    tool_denylist: false,
    extensions_flag: false,
    tool_selection: false,
    headless: false,
    hook_session_end: false,
    compaction: CompactionCaps {
        command: CompactCommand::Unknown,
        max_sends: 0,
        trigger: TriggerRule::Unknown,
        failure_lines: &[],
    },
    rules_channel: RulesChannel::Prompt,
    native_hooks: true,
};

pub(crate) const NONE: Capabilities = Capabilities {
    caller_minted_session: false,
    resumes: false,
    effort: &[],
    skill_exposure: SkillExposure::None,
    tool_lists: false,
    tool_denylist: false,
    extensions_flag: false,
    tool_selection: false,
    headless: false,
    hook_session_end: false,
    compaction: CompactionCaps {
        command: CompactCommand::Unknown,
        max_sends: 0,
        trigger: TriggerRule::Unknown,
        failure_lines: &[],
    },
    rules_channel: RulesChannel::Prompt,
    native_hooks: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::HarnessKind;

    #[test]
    fn skill_exposure_names_are_kebab_case() {
        let names = [
            (SkillExposure::None, "none"),
            (SkillExposure::PluginDir, "plugin-dir"),
            (SkillExposure::SkillFlag, "skill-flag"),
            (SkillExposure::ConfigPaths, "config-paths"),
            (SkillExposure::CodexHome, "codex-home"),
        ];
        for (exposure, name) in names {
            assert_eq!(exposure.as_str(), name);
        }
    }

    #[test]
    fn arc_10_extensions_flag_and_tool_selection_only_for_pi() {
        for (name, caps) in [
            ("claude", CLAUDE),
            ("codex", CODEX),
            ("opencode", OPENCODE),
            ("pi", PI),
            ("prime", PRIME),
            ("antigravity", ANTIGRAVITY),
            ("none", NONE),
        ] {
            assert_eq!(caps.extensions_flag, name == "pi", "{name}");
            assert_eq!(caps.tool_selection, name == "pi", "{name}");
        }
    }

    #[test]
    fn only_claude_reads_rule_files_natively() {
        for (name, caps) in [
            ("claude", CLAUDE),
            ("codex", CODEX),
            ("opencode", OPENCODE),
            ("pi", PI),
            ("prime", PRIME),
            ("antigravity", ANTIGRAVITY),
            ("none", NONE),
        ] {
            let native = caps.rules_channel == RulesChannel::NativeFiles;
            assert_eq!(native, name == "claude", "{name}");
        }
    }

    #[test]
    fn only_harnesses_that_run_our_hooks_in_a_pane_have_native_hooks() {
        for kind in [
            HarnessKind::Claude,
            HarnessKind::Codex,
            HarnessKind::OpenCode,
            HarnessKind::Pi,
            HarnessKind::Prime,
            HarnessKind::Antigravity,
            HarnessKind::None,
        ] {
            let expected = match kind {
                HarnessKind::Claude
                | HarnessKind::Codex
                | HarnessKind::Pi
                | HarnessKind::Antigravity => true,
                HarnessKind::OpenCode | HarnessKind::Prime | HarnessKind::None => false,
            };
            assert_eq!(kind.capabilities().native_hooks, expected, "{kind}");
        }
    }

    #[test]
    fn the_session_end_hook_follows_each_harness() {
        for (name, caps, session_end) in [
            ("claude", CLAUDE, true),
            ("codex", CODEX, true),
            ("antigravity", ANTIGRAVITY, false),
            ("pi", PI, true),
            ("opencode", OPENCODE, false),
            ("prime", PRIME, false),
            ("none", NONE, false),
        ] {
            assert_eq!(caps.hook_session_end, session_end, "{name}");
        }
    }
}
