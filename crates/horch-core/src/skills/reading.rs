use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use horch_marketplace::integrity::is_python_cache;

use super::catalog::{CatalogEntry, CatalogSource, SkillCatalog};

pub fn files(catalog: &SkillCatalog, id: &str) -> Result<Vec<String>> {
    let entry = lookup(catalog, id)?;
    let mut out: Vec<String> = match disk_dir(catalog, entry)? {
        None => entry.files.iter().map(|(p, _)| (*p).to_owned()).collect(),
        Some(dir) => {
            let mut found = Vec::new();
            walk(&dir, &dir, &mut found)?;
            found
        }
    };
    out.sort();
    Ok(out)
}

pub fn read(catalog: &SkillCatalog, id: &str, file: &str) -> Result<Vec<u8>> {
    let rel = Path::new(file);
    if file.is_empty()
        || rel
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        bail!(
            "'{file}' is not a path inside the skill directory: give a relative path without '..'"
        );
    }
    let wanted = rel
        .components()
        .filter(|c| *c != Component::CurDir)
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    let entry = lookup(catalog, id)?;
    match disk_dir(catalog, entry)? {
        None => entry
            .files
            .iter()
            .find(|(p, _)| *p == wanted)
            .map(|(_, b)| b.to_vec())
            .with_context(|| no_file(id, file)),
        Some(dir) => {
            if !files(catalog, id)?.contains(&wanted) {
                bail!(no_file(id, file));
            }
            std::fs::read(dir.join(&wanted))
                .with_context(|| format!("skill '{id}': cannot read '{file}'"))
        }
    }
}

fn no_file(id: &str, file: &str) -> String {
    format!("skill '{id}' has no file '{file}'; list its files with horch skills read {id} --files")
}

fn lookup<'a>(catalog: &'a SkillCatalog, id: &str) -> Result<&'a CatalogEntry> {
    catalog
        .lookup(id)
        .with_context(|| format!("no skill '{id}' in the catalog; list skills with horch skills"))
}

fn disk_dir(catalog: &SkillCatalog, entry: &CatalogEntry) -> Result<Option<PathBuf>> {
    Ok(match &entry.source {
        CatalogSource::Bundled => None,
        CatalogSource::Marketplace { .. } => Some(
            catalog
                .store_dir(entry)?
                .with_context(|| format!("skill '{}': no marketplace store", entry.id))?,
        ),
        CatalogSource::Operator { .. } => entry.operator_dir(),
        CatalogSource::Plugin { dir, .. } => Some(dir.clone()),
    })
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    for item in std::fs::read_dir(dir).with_context(|| format!("{}", dir.display()))? {
        let item = item?;
        let kind = item.file_type()?;
        let path = item.path();
        if is_python_cache(&path, kind.is_dir())? {
            continue;
        }
        if kind.is_dir() {
            walk(root, &path, out)?;
        } else if kind.is_file() {
            let rel = path.strip_prefix(root).expect("walk stays under root");
            out.push(
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
    Ok(())
}
