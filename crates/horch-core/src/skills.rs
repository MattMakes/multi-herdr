use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::roster::{Phase, Teammate};

pub(crate) mod activation;
pub mod briefing;
pub mod catalog;
pub(crate) mod materialize;
pub mod overlay;
pub mod reading;
pub mod resolution;
pub(crate) mod selection;
mod stable;
pub mod workflow;

pub use activation::{InvocationPolicy, ResolvedSkillRef, SkillActivationPlan};
pub use briefing::BriefingContext;
pub use catalog::{CatalogSource, SkillCatalog};
pub use materialize::MaterializedSkills;
pub use overlay::SkillsOverlay;
pub use resolution::{harness_support, SkillResolution, SupportCheck};
pub(crate) use selection::phase_skills;
pub use selection::selected;
pub use stable::skill_dir as stable_skill_dir;

include!(concat!(env!("OUT_DIR"), "/bundled_skills.rs"));

#[derive(Debug)]
struct Metadata {
    name: String,
    description: String,
}

fn catalog() -> Result<BTreeMap<String, (Metadata, usize)>> {
    Ok(SkillCatalog::bundled()?
        .entries()
        .map(|e| {
            let meta = Metadata {
                name: e.id.to_string(),
                description: e.description.clone(),
            };
            (e.id.to_string(), (meta, e.skill_file_bytes))
        })
        .collect())
}

pub fn describe(phase: Option<Phase>) -> Result<Value> {
    let all = catalog()?;
    let names: Vec<&str> = match phase {
        Some(p) => phase_skills(p).to_vec(),
        None => all.keys().map(String::as_str).collect(),
    };
    let mut items = Vec::new();
    let mut metadata_bytes = 0;
    for name in names {
        let (meta, bytes) = all
            .get(name)
            .with_context(|| format!("missing bundled skill '{name}'"))?;
        metadata_bytes += meta.name.len() + meta.description.len();
        items.push(
            json!({"name": meta.name, "description": meta.description, "skill_file_bytes": bytes}),
        );
    }
    Ok(
        json!({"phase": phase, "skills": items, "metadata_bytes": metadata_bytes,
        "metadata_tokens_estimate": metadata_bytes.div_ceil(4),
        "estimate_note": "Names and descriptions only; bytes/4 estimate excludes harness wrappers, paths, ambient skills and tools. Full bodies load on demand."}),
    )
}

#[derive(Debug)]
pub struct Bundle {
    root: PathBuf,
    catalog: SkillCatalog,
    plan: SkillActivationPlan,
    _files: Option<MaterializedSkills>,
}

impl Bundle {
    pub fn install(state_root: &Path, teammate: &Teammate) -> Result<Option<Self>> {
        Self::install_from(
            state_root,
            teammate,
            SkillCatalog::bundled()?,
            &crate::mint_uuid(),
            None,
        )
    }

    pub(crate) fn install_from(
        state_root: &Path,
        teammate: &Teammate,
        catalog: SkillCatalog,
        execution_id: &str,
        home: Option<&Path>,
    ) -> Result<Option<Self>> {
        let resolution = SkillResolution::read(catalog, Some(teammate), home, harness_support)?;
        let plan = resolution.plan(teammate)?;
        let catalog = resolution.into_catalog();
        let files = MaterializedSkills::materialize(&plan, &catalog, state_root, execution_id)?;
        if let Some(files) = files {
            Ok(Some(Self {
                root: files.root.clone(),
                catalog,
                plan,
                _files: Some(files),
            }))
        } else if catalog.skipped_operator().is_empty() {
            Ok(None)
        } else {
            Ok(Some(Self {
                root: state_root.join("skill-bundles").join(execution_id),
                catalog,
                plan,
                _files: None,
            }))
        }
    }

    pub fn plan(&self) -> &SkillActivationPlan {
        &self.plan
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }

    pub fn briefing_in(&self, teammate: &Teammate, home: Option<&Path>) -> String {
        let namespace = teammate.agent.adapter().skill_namespace();
        let mut plugin_lines = Vec::new();
        if namespace.is_some() {
            if let Ok(plugins) = crate::harness::claude_plugins::resolve_all_in(teammate, home) {
                for (plugin, wanted) in plugins {
                    for skill in wanted {
                        let description = plugin.description(&skill).unwrap_or_default();
                        plugin_lines.push(format!("- {}:{skill}: {description}", plugin.name));
                    }
                }
            }
        }
        let declared: Vec<String> = teammate
            .skills
            .iter()
            .map(String::as_str)
            .chain(selection::operator_names(teammate))
            .map(str::to_owned)
            .collect();
        briefing::render(
            &self.plan,
            &self.catalog,
            &BriefingContext {
                phase: teammate.phase,
                declared: &declared,
                namespace,
                plugin_lines: &plugin_lines,
                skills_dir: &self.skills_dir(),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activated(t: &Teammate) -> Result<Vec<String>> {
        let resolution =
            SkillResolution::read(SkillCatalog::bundled()?, Some(t), None, |_| Ok(()))?;
        let plan = resolution.plan(t)?;
        Ok(plan
            .activated_ids()
            .into_iter()
            .map(str::to_owned)
            .collect())
    }

    #[test]
    fn skills_catalog_is_portable_and_every_phase_resolves() {
        let catalog = catalog().unwrap();
        assert!(catalog.len() >= 16, "{}", catalog.len());
        let phased: BTreeSet<&str> = [
            Phase::Research,
            Phase::Plan,
            Phase::Implementation,
            Phase::Validation,
        ]
        .into_iter()
        .flat_map(|p| phase_skills(p).iter().copied())
        .collect();
        let by_name_only: Vec<&str> = catalog
            .keys()
            .map(String::as_str)
            .filter(|n| !phased.contains(n))
            .collect();
        for name in &crate::roster::ORCHESTRATOR_ONLY_SKILLS {
            assert!(by_name_only.contains(name), "{name}");
        }
        for phase in [
            Phase::Research,
            Phase::Plan,
            Phase::Implementation,
            Phase::Validation,
        ] {
            let t = Teammate {
                phase: Some(phase),
                ..Teammate::default()
            };
            assert!(!activated(&t).unwrap().is_empty());
        }
        for (path, body) in BUNDLED_SKILL_FILES {
            assert!(!Path::new(path).is_absolute());
            assert!(!path.split('/').any(|p| p == ".."));
            if path.ends_with("SKILL.md") {
                let body = std::str::from_utf8(body).unwrap();
                assert!(!body.contains("${CLAUDE_PLUGIN_ROOT}"), "{path}");
                assert!(!body.contains("/Users/"), "{path}");
            }
        }
    }

    #[test]
    fn skills_phase_selection_is_scoped_and_explicit_skills_are_deduplicated() {
        let t = Teammate {
            phase: Some(Phase::Plan),
            skills: vec!["create-plan".into(), "trace".into()],
            ..Teammate::default()
        };
        let names = activated(&t).unwrap();
        assert_eq!(names, ["create-plan", "handoff", "pre-flight", "trace"]);
        assert!(!names.contains(&"execute".into()));
        let bad = Teammate {
            skills: vec!["../escape".into()],
            ..Teammate::default()
        };
        assert!(activated(&bad).is_err());
        let disabled = Teammate {
            disable_skills: true,
            ..t
        };
        assert!(activated(&disabled).is_err());
    }

    #[test]
    fn skills_bundles_are_independent_and_cleanup_only_their_own_files() {
        let tmp = tempfile::tempdir().unwrap();
        let t = Teammate {
            phase: Some(Phase::Plan),
            ..Teammate::default()
        };
        let a = Bundle::install(tmp.path(), &t).unwrap().unwrap();
        let b = Bundle::install(tmp.path(), &t).unwrap().unwrap();
        let gone = a.root.clone();
        assert_ne!(a.root, b.root);
        assert!(a.skills_dir().join("create-plan/SKILL.md").exists());
        assert!(!a.skills_dir().join("execute").exists());
        let brief = a.briefing_in(&t, None);
        assert!(brief.contains("horch:create-plan"));
        assert!(!brief.contains("# Create"));
        assert!(
            !brief.contains("expected to use"),
            "no skills: listed: {brief}"
        );
        drop(a);
        assert!(!gone.exists());
        assert!(b.skills_dir().join("create-plan/SKILL.md").exists());
    }

    #[test]
    fn skills_briefing_names_expected_skills_with_descriptions() {
        let tmp = tempfile::tempdir().unwrap();
        let roster = crate::roster::Roster::builtin().unwrap();
        let t = roster.require("backend-developer").unwrap();
        let bundle = Bundle::install(tmp.path(), t).unwrap().unwrap();
        let brief = bundle.briefing_in(t, None);
        let all = catalog().unwrap();
        for skill in ["tdd", "api-contracts"] {
            let description = all[skill]
                .0
                .description
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            assert!(
                brief.contains(&format!("- horch:{skill}: {description}")),
                "{skill} missing from:\n{brief}"
            );
        }
        let also = brief
            .lines()
            .find(|l| l.starts_with("Also available in this phase: "))
            .unwrap_or_else(|| panic!("{brief}"));
        assert!(also.contains("horch:execute"), "{also}");
        assert!(
            !also.contains("horch:tdd"),
            "an expected skill is not repeated: {also}"
        );
        assert!(
            !brief.contains(&all["execute"].0.description),
            "only expected skills carry descriptions"
        );

        let codex = roster.require("codex-reviewer").unwrap();
        if !cfg!(windows) {
            let bundle = Bundle::install(tmp.path(), codex).unwrap().unwrap();
            assert!(bundle
                .briefing_in(codex, None)
                .contains("\n- code-review: "));
        }
    }

    #[test]
    fn skills_claude_overlay_retains_explicit_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let t = Teammate { phase: Some(Phase::Plan), settings: Some(r#"{"permissions":{"deny":["Bash(rm *)"]},"statusLine":{"type":"command","command":"keep"}}"#.into()), ..Teammate::default() };
        let bundle = Bundle::install(tmp.path(), &t).unwrap().unwrap();
        let configured = t.agent.adapter().expose_skills(&t, &bundle, None).unwrap();
        let value: Value = serde_json::from_str(configured.settings.as_ref().unwrap()).unwrap();
        assert_eq!(value["permissions"]["deny"], json!(["Bash(rm *)"]));
        assert_eq!(value["statusLine"]["command"], "keep");
        assert_eq!(value["disableBundledSkills"], true);
        assert_eq!(value["disableWorkflows"], true);
        assert_eq!(value["syncClaudeAiSkills"], false);
    }

    #[test]
    fn skills_orchestrate_is_attached_by_name_to_the_orchestrator_only() {
        let roster = crate::roster::Roster::builtin().unwrap();
        assert_eq!(
            activated(roster.require("orchestrator").unwrap()).unwrap(),
            [
                "create-plan",
                "ddd-orchestrate",
                "decision-options",
                "game-overhaul-brief",
                "grill",
                "handoff",
                "make-videos",
                "orchestrate",
                "pre-flight",
                "ship-run",
                "skill-creator",
                "wf-architecture-optimization",
                "wf-create-app",
                "wf-create-website",
                "wf-design-code-architecture",
                "wf-improve-app",
                "wf-improve-code-quality",
                "wf-improve-website",
                "wf-remove-technical-debt",
                "video-produce"
            ]
        );
        assert_eq!(
            activated(roster.require("orchestrator-codex").unwrap()).unwrap(),
            [
                "create-plan",
                "ddd-orchestrate",
                "decision-options",
                "game-overhaul-brief",
                "grill",
                "handoff",
                "make-videos",
                "orchestrate",
                "pre-flight",
                "ship-run",
                "wf-architecture-optimization",
                "wf-create-app",
                "wf-create-website",
                "wf-design-code-architecture",
                "wf-improve-app",
                "wf-improve-code-quality",
                "wf-improve-website",
                "wf-remove-technical-debt",
                "video-produce"
            ]
        );
        assert_eq!(
            activated(roster.require("staff-engineer").unwrap()).unwrap(),
            [
                "api-contracts",
                "book-clean-code",
                "book-ddia-systems",
                "book-pragmatic-programmer",
                "book-software-design-philosophy",
                "codebase-design",
                "create-plan",
                "data-migrations",
                "decision-options",
                "handoff",
                "improve-codebase-architecture",
                "pre-flight",
                "retro",
                "schema-design-graph",
                "schema-design-nosql",
                "schema-design-relational",
                "system-design",
                "threat-model",
                "wf-architecture-optimization",
                "wf-create-app",
                "wf-create-website",
                "wf-design-code-architecture",
                "wf-improve-app",
                "wf-improve-code-quality",
                "wf-improve-website",
                "wf-release-readiness",
                "wf-remove-technical-debt",
                "tdd"
            ]
        );
    }

    #[test]
    fn skills_claude_overlay_carries_the_skill_switches() {
        let tmp = tempfile::tempdir().unwrap();
        let t = Teammate {
            phase: Some(Phase::Plan),
            settings: Some(r#"{"skillOverrides":{"keep":"name-only"}}"#.into()),
            disabled_skills: vec!["dev-prime".into()],
            ..Teammate::default()
        };
        assert!(t.inherit_plugins, "the switch must not depend on plugins");
        let bundle = Bundle::install(tmp.path(), &t).unwrap().unwrap();
        let value: Value = serde_json::from_str(
            t.agent
                .adapter()
                .expose_skills(&t, &bundle, None)
                .unwrap()
                .settings
                .as_ref()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(value["syncClaudeAiSkills"], false);
        assert_eq!(value["remoteControlAtStartup"], false);
        assert_eq!(
            value["skillOverrides"],
            json!({
                "keep": "name-only",
                "dev-prime": "off",
                "skill-creator": "off",
                "anthropic-skills:skill-creator": "off"
            })
        );

        let opted_in = Teammate {
            inherit_claudeai_skills: true,
            disabled_skills: Vec::new(),
            ..t
        };
        let value: Value = serde_json::from_str(
            opted_in
                .agent
                .adapter()
                .expose_skills(&opted_in, &bundle, None)
                .unwrap()
                .settings
                .as_ref()
                .unwrap(),
        )
        .unwrap();
        assert!(value.get("syncClaudeAiSkills").is_none(), "{value}");
        assert_eq!(
            value["skillOverrides"],
            json!({
                "keep": "name-only",
                "skill-creator": "off",
                "anthropic-skills:skill-creator": "off"
            })
        );
    }

    #[test]
    fn install_from_has_no_bundle_a_hollow_one_or_a_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let install = |t: &Teammate, id: &str| {
            Bundle::install_from(&state, t, SkillCatalog::bundled().unwrap(), id, None).unwrap()
        };

        assert!(install(&Teammate::default(), "none").is_none());
        assert!(!state.exists(), "no bundle, no directory");

        let skipped = Teammate {
            operator_skills: Some(crate::roster::OperatorSkills {
                dir: tmp.path().join("exported").to_string_lossy().into_owned(),
                names: vec!["no-such-skill".into()],
            }),
            ..Teammate::default()
        };
        let hollow = install(&skipped, "hollow").expect("a bundle for the note");
        assert_eq!(hollow.root(), state.join("skill-bundles").join("hollow"));
        assert!(!hollow.root().exists(), "no directory");
        assert!(hollow.plan().activated.is_empty());
        let brief = hollow.briefing_in(&skipped, None);
        assert!(
            brief.contains("Skipped: operator skill no-such-skill is not installed on this host"),
            "{brief}"
        );
        assert!(!brief.contains("fleet copy"), "{brief}");

        let phased = Teammate {
            phase: Some(Phase::Plan),
            ..Teammate::default()
        };
        let full = install(&phased, "full").expect("a bundle");
        let parent = state.join("skill-bundles").canonicalize().unwrap();
        assert_eq!(full.root(), parent.join("full"));
        assert!(full.skills_dir().join("create-plan/SKILL.md").is_file());
        assert!(full.plan().activated_ids().contains(&"create-plan"));
    }
}
