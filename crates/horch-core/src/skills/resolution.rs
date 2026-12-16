use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;

use super::activation::{plan_activation, InvocationPolicy, ResolvedSkillRef, SkillActivationPlan};
use super::catalog::{CatalogEntry, SkillCatalog};
use crate::roster::Teammate;
use crate::skill_graph::schema::{LinkClass, SkillEdgeType};

pub type SupportCheck = fn(&Teammate) -> Result<()>;

pub fn harness_support(teammate: &Teammate) -> Result<()> {
    teammate.agent.adapter().ensure_skills_supported()
}

#[derive(Debug, Clone)]
pub struct SkillResolution {
    catalog: SkillCatalog,
    supported: SupportCheck,
}

impl SkillResolution {
    pub fn read(
        base: SkillCatalog,
        teammate: Option<&Teammate>,
        home: Option<&Path>,
        supported: SupportCheck,
    ) -> Result<Self> {
        let catalog = match teammate {
            Some(t) => base.with_host_skills(t, home)?,
            None => base,
        };
        Ok(Self { catalog, supported })
    }

    pub fn plan(&self, teammate: &Teammate) -> Result<SkillActivationPlan> {
        let (offered, unknown): (Vec<String>, Vec<String>) = teammate
            .available_skills
            .iter()
            .cloned()
            .partition(|name| self.catalog.lookup(name).is_some());
        let kept;
        let teammate = if unknown.is_empty() {
            teammate
        } else {
            for name in &unknown {
                eprintln!("{}", unknown_offered_note(&teammate.name, name));
            }
            kept = Teammate {
                available_skills: offered,
                ..teammate.clone()
            };
            &kept
        };
        let mut plan = plan_activation(teammate, teammate.phase, &self.catalog)?;
        if !plan.activated.is_empty() {
            (self.supported)(teammate)?;
            self.close_over_gating(&mut plan, teammate);
        }
        Ok(plan)
    }

    fn close_over_gating(&self, plan: &mut SkillActivationPlan, teammate: &Teammate) {
        let mut seen: BTreeSet<String> = plan
            .activated
            .iter()
            .map(|r| r.id.as_str().to_owned())
            .collect();
        let mut queue: Vec<String> = plan
            .activated
            .iter()
            .map(|r| r.id.as_str().to_owned())
            .collect();
        while let Some(id) = queue.pop() {
            for target in gating_targets(&self.catalog, &id) {
                if is_disabled(teammate, &target) || seen.contains(&target) {
                    continue;
                }
                let Some(entry) = stageable(&self.catalog, &target) else {
                    continue;
                };
                seen.insert(target.clone());
                plan.available.retain(|r| r.id.as_str() != target);
                plan.activated
                    .push(ResolvedSkillRef::new(entry, InvocationPolicy::Offered));
                queue.push(target);
            }
        }
    }

    pub fn catalog(&self) -> &SkillCatalog {
        &self.catalog
    }

    pub fn into_catalog(self) -> SkillCatalog {
        self.catalog
    }
}

pub fn missing_dependencies(
    plan: &SkillActivationPlan,
    catalog: &SkillCatalog,
) -> Vec<(String, String)> {
    plan.activated
        .iter()
        .flat_map(|r| {
            let id = r.id.as_str();
            gating_targets(catalog, id)
                .into_iter()
                .filter(|target| stageable(catalog, target).is_none())
                .map(move |target| (id.to_owned(), target))
        })
        .collect()
}

fn gating_targets(catalog: &SkillCatalog, id: &str) -> Vec<String> {
    let Ok(Some(found)) = crate::skill_graph::logic_of(catalog, id) else {
        return Vec::new();
    };
    found
        .logic
        .skill_links
        .into_iter()
        .filter(|e| {
            e.class == Some(LinkClass::Gating) && e.edge_type != SkillEdgeType::ConflictsWith
        })
        .map(|e| e.target)
        .collect()
}

fn stageable<'a>(catalog: &'a SkillCatalog, id: &str) -> Option<&'a CatalogEntry> {
    catalog.lookup(id).filter(|e| !e.is_plugin())
}

fn is_disabled(teammate: &Teammate, id: &str) -> bool {
    teammate
        .disabled_skills
        .iter()
        .any(|d| d == id || d.strip_prefix("horch:") == Some(id))
}

fn unknown_offered_note(who: &str, name: &str) -> String {
    format!(
        "NOTE: teammate '{who}': available skill '{name}' is not in this horch build, so \
         it is not offered. Rebuild and install horch (just install) to offer it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY_AGENT: SupportCheck = |_| Ok(());

    fn bundled() -> SkillResolution {
        SkillResolution::read(SkillCatalog::bundled().unwrap(), None, None, ANY_AGENT).unwrap()
    }

    #[test]
    fn skl_12_unknown_available_skill_is_dropped_with_a_note() {
        let t = Teammate {
            name: "offers".into(),
            available_skills: vec!["trace".into(), "not-in-this-build".into()],
            ..Teammate::default()
        };
        let plan = bundled().plan(&t).unwrap();
        assert_eq!(plan.activated_ids(), ["trace"]);
        assert!(plan
            .available
            .iter()
            .all(|r| r.id.as_str() != "not-in-this-build"));
        let note = unknown_offered_note(&t.name, "not-in-this-build");
        assert!(note.starts_with("NOTE: "), "{note}");
        assert!(note.contains("'not-in-this-build'"), "{note}");
        assert!(note.contains("Rebuild and install horch"), "{note}");
        assert_eq!(note.lines().count(), 1, "{note}");
    }

    fn named(skills: &[&str]) -> Teammate {
        Teammate {
            name: "gated".into(),
            skills: skills.iter().map(|s| (*s).to_owned()).collect(),
            ..Teammate::default()
        }
    }

    fn policies(plan: &SkillActivationPlan) -> Vec<(&str, InvocationPolicy)> {
        plan.activated
            .iter()
            .map(|r| (r.id.as_str(), r.policy))
            .collect()
    }

    fn logic(id: &str, links: &str) -> String {
        format!(
            "schema_version: 1\nskill: {id}\nsource_digest: \"sha256:0\"\nkind: procedure\n\
             category: general\nintent: \"probe\"\ntriggers: []\nskill_links:\n{links}"
        )
    }

    fn gating(target: &str) -> String {
        format!("  - {{type: depends_on, target: {target}, class: gating, reason: \"r\"}}\n")
    }

    fn operator_catalog(dir: &Path, skills: &[(&str, &str)]) -> SkillResolution {
        for (id, logic_text) in skills {
            let skill = dir.join(id);
            std::fs::create_dir_all(skill.join("graph")).unwrap();
            std::fs::write(
                skill.join("SKILL.md"),
                format!("---\nname: {id}\ndescription: Probe {id}.\n---\nbody\n"),
            )
            .unwrap();
            std::fs::write(skill.join("graph/logic.yaml"), logic_text).unwrap();
        }
        let holder = Teammate {
            name: "holder".into(),
            operator_skills: Some(crate::roster::OperatorSkills {
                dir: dir.display().to_string(),
                names: skills.iter().map(|(id, _)| (*id).to_owned()).collect(),
            }),
            ..Teammate::default()
        };
        let base = SkillCatalog::bundled().unwrap();
        SkillResolution::read(base, Some(&holder), None, ANY_AGENT).unwrap()
    }

    #[test]
    fn fu_a20_gating_edges_close_the_bundle_transitively_as_offered() {
        let plan = bundled().plan(&named(&["blender-baking"])).unwrap();
        let got = policies(&plan);
        assert!(
            got.contains(&("blender-baking", InvocationPolicy::Explicit)),
            "{got:?}"
        );
        assert!(
            got.contains(&("blender-ue-pipeline", InvocationPolicy::Offered)),
            "{got:?}"
        );
        assert!(
            got.contains(&("ue-project-context", InvocationPolicy::Offered)),
            "{got:?}"
        );
        assert!(
            !got.iter().any(|(id, _)| *id == "blender-modeling"),
            "{got:?}"
        );
        assert!(plan
            .available
            .iter()
            .all(|r| r.id.as_str() != "ue-project-context"));
    }

    #[test]
    fn fu_a20_a_gating_edge_with_a_when_condition_is_staged() {
        let plan = bundled().plan(&named(&["blender-clothing"])).unwrap();
        let got = policies(&plan);
        assert!(
            got.contains(&("blender-character-rigging", InvocationPolicy::Offered)),
            "{got:?}"
        );
    }

    #[test]
    fn fu_a20_disabled_skills_stop_the_closure() {
        let mut t = named(&["blender-baking"]);
        t.disabled_skills = vec!["horch:blender-ue-pipeline".into()];
        let plan = bundled().plan(&t).unwrap();
        assert_eq!(plan.activated_ids(), ["blender-baking"]);
    }

    #[test]
    fn fu_a20_an_empty_plan_stays_empty() {
        let plan = bundled().plan(&Teammate::default()).unwrap();
        assert!(plan.activated.is_empty(), "{:?}", plan.activated_ids());
    }

    #[test]
    fn fu_a20_a_gating_cycle_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let resolution = operator_catalog(
            tmp.path(),
            &[
                ("loop-a", &logic("loop-a", &gating("loop-b"))),
                (
                    "loop-b",
                    &logic(
                        "loop-b",
                        &format!("{}{}", gating("loop-a"), gating("asc-crash-triage")),
                    ),
                ),
            ],
        );
        let plan = resolution.plan(&named(&["loop-a"])).unwrap();
        assert_eq!(
            policies(&plan),
            [
                ("loop-a", InvocationPolicy::Explicit),
                ("loop-b", InvocationPolicy::Offered),
                ("asc-crash-triage", InvocationPolicy::Offered),
                ("asc-cli-usage", InvocationPolicy::Offered),
            ]
        );
    }

    #[test]
    fn fu_a20_informational_and_conflict_edges_do_not_stage() {
        let tmp = tempfile::tempdir().unwrap();
        let links =
            "  - {type: composes_with, target: tdd, class: informational, reason: \"r\"}\n  \
                     - {type: conflicts_with, target: debug, class: gating, reason: \"r\"}\n  \
                     - {type: depends_on, target: check, reason: \"r\"}\n";
        let resolution = operator_catalog(tmp.path(), &[("quiet", &logic("quiet", links))]);
        let plan = resolution.plan(&named(&["quiet"])).unwrap();
        assert_eq!(plan.activated_ids(), ["quiet"]);
    }

    #[test]
    fn fu_a21_an_unparseable_logic_graph_has_no_edges() {
        let tmp = tempfile::tempdir().unwrap();
        let resolution = operator_catalog(tmp.path(), &[("broken", "skill_links: [oops\n")]);
        let plan = resolution.plan(&named(&["broken"])).unwrap();
        assert_eq!(plan.activated_ids(), ["broken"]);
        assert!(missing_dependencies(&plan, resolution.catalog()).is_empty());
    }

    #[test]
    fn fu_a21_a_gating_target_outside_the_catalog_is_a_missing_dependency() {
        let tmp = tempfile::tempdir().unwrap();
        let links = format!("{}{}", gating("ghost-skill"), gating("plug:tool"));
        let resolution = operator_catalog(tmp.path(), &[("needy", &logic("needy", &links))]);
        let plan = resolution.plan(&named(&["needy"])).unwrap();
        assert_eq!(plan.activated_ids(), ["needy"]);
        assert_eq!(
            missing_dependencies(&plan, resolution.catalog()),
            [
                ("needy".to_owned(), "ghost-skill".to_owned()),
                ("needy".to_owned(), "plug:tool".to_owned()),
            ]
        );
    }

    #[test]
    fn skl_12_unknown_explicit_skill_still_refuses() {
        let t = Teammate {
            name: "expects".into(),
            skills: vec!["not-in-this-build".into()],
            available_skills: vec!["trace".into()],
            ..Teammate::default()
        };
        let err = format!("{:#}", bundled().plan(&t).unwrap_err());
        assert!(
            err.contains("unknown bundled skill 'not-in-this-build'"),
            "{err}"
        );
    }
}
