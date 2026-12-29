use std::path::{Component, Path, PathBuf};

use super::host::Refusal;
use super::typescript::strip_types;
use super::Specification;

const EMBEDDED: &[(&str, &str)] = &[
    ("ui-prop-tester", include_str!("../js/core.js")),
    ("ui-prop-tester/internal", include_str!("js/internal.js")),
    ("ui-prop-tester/fake", include_str!("js/fake.js")),
    ("ui-prop-tester/terminal", include_str!("../js/terminal.js")),
    (
        "ui-prop-tester/terminal/defaults",
        include_str!("../js/terminal_defaults.js"),
    ),
    ("ui-prop-tester/browser", include_str!("../js/browser.js")),
    (
        "ui-prop-tester/browser/defaults",
        include_str!("../js/browser_defaults.js"),
    ),
];

pub struct Loader {
    entry: Option<(PathBuf, String)>,
}

impl Loader {
    pub fn new(specification: Option<&Specification>) -> Self {
        Self {
            entry: specification.map(|spec| (normalize(&spec.path), spec.source.clone())),
        }
    }

    pub fn entry_name(&self) -> Option<String> {
        self.entry
            .as_ref()
            .map(|(path, _)| path.display().to_string())
    }

    pub fn resolve(&self, specifier: &str, referrer: &str) -> Result<String, Refusal> {
        if is_embedded(specifier) {
            return Ok(specifier.to_string());
        }
        let relative = specifier.starts_with("./") || specifier.starts_with("../");
        let target = if relative {
            Path::new(referrer)
                .parent()
                .filter(|folder| folder.is_absolute())
                .ok_or_else(|| {
                    Refusal::type_error(format!(
                        "cannot import {specifier}: relative imports work only from the specification file"
                    ))
                })?
                .join(specifier)
        } else if Path::new(specifier).is_absolute() {
            PathBuf::from(specifier)
        } else {
            return Err(Refusal::type_error(format!(
                "cannot import {specifier}: a specification can import ui-prop-tester modules and relative files only"
            )));
        };
        Ok(normalize(&target).display().to_string())
    }

    pub fn source(&self, name: &str) -> Result<String, Refusal> {
        if is_embedded(name) {
            return embedded(name).map(str::to_string);
        }
        let path = Path::new(name);
        let source = match &self.entry {
            Some((_, source)) if self.entry_name().as_deref() == Some(name) => source.clone(),
            _ => std::fs::read_to_string(path)
                .map_err(|error| Refusal::type_error(format!("cannot read {name}: {error}")))?,
        };
        let is_typescript = matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("ts" | "mts" | "cts")
        );
        if !is_typescript {
            return Ok(source);
        }
        strip_types(&source).map_err(|message| {
            Refusal::syntax_error(format!("cannot strip the types from {name}: {message}"))
        })
    }
}

fn is_embedded(name: &str) -> bool {
    name == "ui-prop-tester" || name.starts_with("ui-prop-tester/")
}

fn embedded(specifier: &str) -> Result<&'static str, Refusal> {
    EMBEDDED
        .iter()
        .find(|(name, _)| *name == specifier)
        .map(|(_, source)| *source)
        .ok_or_else(|| {
            let names: Vec<&str> = EMBEDDED.iter().map(|(name, _)| *name).collect();
            Refusal::type_error(format!(
                "there is no module named {specifier}; the ui-prop-tester modules are {}",
                names.join(", ")
            ))
        })
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}
