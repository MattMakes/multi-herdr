use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use horch_marketplace::integrity::is_python_cache;

use super::activation::{ResolvedSkillRef, SkillActivationPlan};
use super::catalog::{CatalogEntry, CatalogSource, SkillCatalog};

#[derive(Debug)]
pub struct MaterializedSkills {
    pub root: PathBuf,
}

impl MaterializedSkills {
    pub fn materialize(
        plan: &SkillActivationPlan,
        catalog: &SkillCatalog,
        state_root: &Path,
        execution_id: &str,
    ) -> Result<Option<Self>> {
        if plan.activated.is_empty() {
            return Ok(None);
        }
        check_execution_id(execution_id)?;
        let parent = state_root.join("skill-bundles");
        std::fs::create_dir_all(&parent)?;
        let root = parent.canonicalize()?.join(execution_id);
        std::fs::create_dir(&root)
            .with_context(|| format!("creating skill bundle {}", root.display()))?;
        let out = Self { root };
        let skills_dir = out.skills_dir();
        for skill in &plan.activated {
            materialize_skill(catalog, skill, &skills_dir)?;
        }
        Ok(Some(out))
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }
}

fn check_execution_id(id: &str) -> Result<()> {
    if matches!(id, "" | "." | "..") || id.contains(['/', '\\', '\0']) {
        bail!("execution id '{id}' cannot name a skill bundle directory");
    }
    Ok(())
}

fn materialize_skill(
    catalog: &SkillCatalog,
    skill: &ResolvedSkillRef,
    skills_dir: &Path,
) -> Result<()> {
    let entry = catalog
        .get(&skill.id)
        .with_context(|| format!("skill '{}' is not in the catalog", skill.id))?;
    if entry.version != skill.version {
        bail!(
            "skill '{}': the plan has {} but the catalog has {}",
            skill.id,
            skill.version,
            entry.version
        );
    }
    if entry.is_plugin() {
        return Ok(());
    }
    let target = skills_dir.join(skill.id.as_str());
    match source_dir(catalog, entry)? {
        Some(from) => copy_verified(entry, &from, &target),
        None => write_embedded(entry, &target),
    }
}

fn source_dir(catalog: &SkillCatalog, entry: &CatalogEntry) -> Result<Option<PathBuf>> {
    match &entry.source {
        CatalogSource::Marketplace { .. } => catalog
            .store_dir(entry)?
            .with_context(|| {
                format!(
                    "skill '{}' {} comes from the marketplace store, and this catalog has none",
                    entry.id, entry.version
                )
            })
            .map(Some),
        CatalogSource::Operator { .. } => Ok(entry.operator_dir()),
        CatalogSource::Bundled | CatalogSource::Plugin { .. } => Ok(None),
    }
}

fn copy_verified(entry: &CatalogEntry, from: &Path, target: &Path) -> Result<()> {
    let operator = entry.is_operator();
    if !from.is_dir() {
        let msg = if operator {
            format!(
                "skill '{}' {}: {} is missing; run `horch teammates --check`",
                entry.id,
                entry.version,
                from.display()
            )
        } else {
            format!(
                "skill '{}' {} is locked but {} is missing; run `horch marketplace refresh`",
                entry.id,
                entry.version,
                from.display()
            )
        };
        bail!("{msg}");
    }
    horch_marketplace::fsx::refuse_copy_into_itself(from, target, "HORCH_STATE_DIR")
        .map_err(|e| anyhow!("skill '{}': {e}", entry.id))?;
    copy_tree(from, target)?;
    let actual = horch_marketplace::integrity::tree_digest(target)
        .map_err(|e| anyhow!("skill '{}': {e}", entry.id))?;
    if actual != entry.digest.to_string() {
        let msg = if operator {
            format!(
                "skill '{}' {}: the copy holds {actual}, the plan pins {}; \
                 the operator directory changed during the launch",
                entry.id, entry.version, entry.digest
            )
        } else {
            format!(
                "skill '{}' {}: the store holds {actual}, the lock pins {}; run `horch skills doctor`",
                entry.id, entry.version, entry.digest
            )
        };
        bail!("{msg}");
    }
    Ok(())
}

pub(super) fn write_embedded(entry: &CatalogEntry, target: &Path) -> Result<()> {
    for (rel, bytes) in &entry.files {
        let target = target.join(rel);
        std::fs::create_dir_all(target.parent().expect("skill path has parent"))?;
        std::fs::write(&target, bytes)?;
        #[cfg(unix)]
        if entry.executable.contains(rel) {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for item in std::fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        copy_item(item?, to)?;
    }
    Ok(())
}

fn copy_item(item: std::fs::DirEntry, to: &Path) -> Result<()> {
    let kind = item.file_type()?;
    let target = to.join(item.file_name());
    if is_python_cache(&item.path(), kind.is_dir())? {
        Ok(())
    } else if kind.is_dir() {
        copy_tree(&item.path(), &target)
    } else if kind.is_file() {
        std::fs::copy(item.path(), &target)
            .map(drop)
            .with_context(|| format!("copying {}", item.path().display()))
    } else {
        bail!("{} is not a regular file", item.path().display());
    }
}

impl Drop for MaterializedSkills {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::{OperatorSkills, Teammate};
    use crate::skills::SkillResolution;

    #[test]
    fn a_state_folder_inside_an_operator_skill_is_refused_and_nothing_is_copied() {
        let tmp = tempfile::tempdir().unwrap();
        let skill = tmp.path().join("mine");
        std::fs::create_dir(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: mine\ndescription: Probe skill.\n---\nBody.\n",
        )
        .unwrap();
        let teammate = Teammate {
            name: "probe".into(),
            operator_skills: Some(OperatorSkills {
                dir: tmp.path().display().to_string(),
                names: vec!["mine".into()],
            }),
            ..Teammate::default()
        };
        let bundled = SkillCatalog::bundled().unwrap();
        let resolution = SkillResolution::read(bundled, Some(&teammate), None, |_| Ok(())).unwrap();
        let plan = resolution.plan(&teammate).unwrap();
        let state = skill.join("state");

        let err = MaterializedSkills::materialize(&plan, &resolution.into_catalog(), &state, "run")
            .unwrap_err()
            .to_string();

        assert!(err.starts_with("skill 'mine': "), "{err}");
        assert!(err.contains("HORCH_STATE_DIR"), "{err}");
        assert!(!state.join("skill-bundles/run").exists());
    }
}
