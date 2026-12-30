use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::graph::Origin;
use super::schema::LOGIC_FILE;
use super::search::WordListSource;
use crate::digest::Digest;
use crate::roster::repository::BUILTIN_TEAMMATES;
use crate::roster::{OperatorSkills, Roster, Teammate};
use crate::skills::catalog::{CatalogEntry, CatalogSource};
use crate::skills::{reading, SkillCatalog};
use crate::workflows::catalog::WorkflowCatalog;

pub enum SkillsFrom<'a> {
    Catalog(&'a SkillCatalog),
    Dir(&'a Path),
}

pub enum TeammatesFrom<'a> {
    Roster(&'a Roster),
    Dir(&'a Path),
}

#[derive(Debug, Clone)]
pub struct SkillSource {
    pub id: String,
    pub origin: Origin,
    pub description: String,
    pub logic_path: PathBuf,
    pub logic_text: Option<String>,
    pub files: Vec<String>,
    pub headings: BTreeMap<String, Vec<String>>,
    pub content_digest: Digest,
}

#[derive(Debug, Clone)]
pub struct TeammateSource {
    pub name: String,
    pub origin: Origin,
    pub path: PathBuf,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Inputs {
    pub catalog: SkillCatalog,
    pub skills: Vec<SkillSource>,
    pub teammates: Vec<TeammateSource>,
    pub workflows: WorkflowCatalog,
    pub word_lists: WordListSource,
    pub catalog_corpus: bool,
}

impl Inputs {
    pub fn load(skills: SkillsFrom, teammates: TeammatesFrom) -> Result<Inputs> {
        let catalog_corpus = matches!(skills, SkillsFrom::Catalog(_));
        let mut catalog = match skills {
            SkillsFrom::Catalog(catalog) => catalog.clone(),
            SkillsFrom::Dir(dir) => dir_catalog(dir)?,
        };
        if let TeammatesFrom::Roster(roster) = &teammates {
            catalog = catalog.with_roster_host_skills(roster);
        }
        let skills = catalog
            .entries()
            .map(|entry| skill_source(&catalog, entry).unwrap_or_else(|_| unreadable_source(entry)))
            .collect();
        let teammates = match teammates {
            TeammatesFrom::Roster(roster) => roster_teammates(roster)?,
            TeammatesFrom::Dir(dir) => dir_map(dir, BTreeMap::new())?.into_values().collect(),
        };
        Ok(Inputs {
            catalog,
            skills,
            teammates,
            workflows: WorkflowCatalog::bundled(),
            word_lists: WordListSource::bundled(),
            catalog_corpus,
        })
    }
}

fn dir_catalog(dir: &Path) -> Result<SkillCatalog> {
    let mut names = Vec::new();
    for item in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = item?.path();
        if path.join("SKILL.md").is_file() {
            names.push(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    if names.is_empty() {
        return Ok(SkillCatalog::default());
    }
    names.sort();
    let holder = Teammate {
        name: "skills-dir".into(),
        operator_skills: Some(OperatorSkills {
            dir: dir.display().to_string(),
            names,
        }),
        ..Teammate::default()
    };
    SkillCatalog::default()
        .with_host_skills(&holder, None)
        .with_context(|| format!("loading skills from {}", dir.display()))
}

fn skill_dir(catalog: &SkillCatalog, entry: &CatalogEntry) -> Result<PathBuf> {
    let id = entry.id.as_str();
    Ok(match &entry.source {
        CatalogSource::Bundled => Path::new("skills").join(id),
        CatalogSource::Operator { dir } => dir.join(id),
        CatalogSource::Plugin { dir, .. } => dir.clone(),
        CatalogSource::Marketplace { .. } => catalog
            .store_dir(entry)?
            .unwrap_or_else(|| Path::new("skills").join(id)),
    })
}

fn origin_of(entry: &CatalogEntry) -> Origin {
    match entry.source {
        CatalogSource::Bundled => Origin::Builtin,
        CatalogSource::Operator { .. }
        | CatalogSource::Plugin { .. }
        | CatalogSource::Marketplace { .. } => Origin::User,
    }
}

fn unreadable_source(entry: &CatalogEntry) -> SkillSource {
    let id = entry.id.as_str();
    SkillSource {
        id: id.to_owned(),
        origin: origin_of(entry),
        description: entry.description.clone(),
        logic_path: Path::new("skills").join(id).join(LOGIC_FILE),
        logic_text: None,
        files: Vec::new(),
        headings: BTreeMap::new(),
        content_digest: entry.content_digest,
    }
}

fn skill_source(catalog: &SkillCatalog, entry: &CatalogEntry) -> Result<SkillSource> {
    let id = entry.id.as_str();
    let files = reading::files(catalog, id)?;
    let logic_text = if files.iter().any(|f| f == LOGIC_FILE) {
        let bytes = reading::read(catalog, id, LOGIC_FILE)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    } else {
        None
    };
    let mut headings = BTreeMap::new();
    for file in files.iter().filter(|f| f.ends_with(".md")) {
        if let Ok(bytes) = reading::read(catalog, id, file) {
            headings.insert(
                file.clone(),
                markdown_headings(&String::from_utf8_lossy(&bytes)),
            );
        }
    }
    Ok(SkillSource {
        id: id.to_owned(),
        origin: origin_of(entry),
        description: entry.description.clone(),
        logic_path: skill_dir(catalog, entry)?.join(LOGIC_FILE),
        logic_text,
        files,
        headings,
        content_digest: entry.content_digest,
    })
}

fn markdown_headings(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix('#')?;
            let rest = rest.trim_start_matches('#');
            (rest.is_empty() || rest.starts_with(' ')).then(|| rest.trim().to_owned())
        })
        .collect()
}

fn roster_teammates(roster: &Roster) -> Result<Vec<TeammateSource>> {
    let mut found: BTreeMap<String, TeammateSource> = BUILTIN_TEAMMATES
        .iter()
        .map(|(name, text)| {
            let source = TeammateSource {
                name: (*name).to_owned(),
                origin: Origin::Builtin,
                path: Path::new("teammates").join(format!("{name}.md")),
                text: (*text).to_owned(),
            };
            ((*name).to_owned(), source)
        })
        .collect();
    for dir in &roster.sources {
        found = dir_map(dir, found)?;
    }
    Ok(found.into_values().collect())
}

fn dir_map(
    dir: &Path,
    mut found: BTreeMap<String, TeammateSource>,
) -> Result<BTreeMap<String, TeammateSource>> {
    for (name, path) in crate::roster::parser::md_files(dir)? {
        if name.starts_with('_') {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        let source = TeammateSource {
            name: name.clone(),
            origin: Origin::User,
            path,
            text,
        };
        found.insert(name, source);
    }
    Ok(found)
}
