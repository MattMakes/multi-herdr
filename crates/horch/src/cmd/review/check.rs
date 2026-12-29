use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::Args;
use horch_core::review::walk;
use horch_core::runtime::RuntimeContext;

#[derive(Args)]
pub struct CheckArgs {
    /// The spec or the ticket map whose walkthrough sidecar to check.
    file: PathBuf,
}

pub fn check(ctx: &RuntimeContext, args: &CheckArgs) -> Result<ExitCode> {
    let file = ctx.paths.current_dir()?.join(&args.file);
    match verdict(&file)? {
        Ok(line) => {
            println!("{line}");
            Ok(ExitCode::SUCCESS)
        }
        Err(report) => {
            eprintln!("{report}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn verdict(file: &Path) -> Result<std::result::Result<String, String>> {
    let doc =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let Some(sidecar) = walk::find_sidecar(file) else {
        let [yaml, json] = walk::sidecar_paths(file);
        return Ok(Err(format!(
            "{} has no walkthrough: write {} or {}",
            file.display(),
            yaml.display(),
            json.display()
        )));
    };
    Ok(match walk::load_checked(&sidecar, &doc) {
        Ok(walkthrough) => Ok(format!(
            "{}: valid, {} step(s)",
            sidecar.display(),
            walkthrough.steps.len()
        )),
        Err(error) => Err(error.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Retry\n\n## Problem\n\nFU-A01 text.\n";

    const VALID: &str = "schema_version: 1\ntitle: Retry\nsteps:\n  - id: problem\n    title: Problem\n    spec_refs: [Problem, FU-A01]\n";

    fn spec_with(sidecar: Option<(&str, &str)>) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("retry.md");
        std::fs::write(&file, DOC).unwrap();
        if let Some((name, text)) = sidecar {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        (dir, file)
    }

    #[test]
    fn a_valid_sidecar_passes_and_names_the_step_count() {
        let (_dir, file) = spec_with(Some(("retry.walk.yaml", VALID)));
        let line = verdict(&file).unwrap().unwrap();
        assert!(
            line.ends_with("retry.walk.yaml: valid, 1 step(s)"),
            "{line}"
        );
    }

    #[test]
    fn a_json_sidecar_is_checked_the_same_way() {
        let walk: serde_json::Value = horch_marketplace::yaml::from_str(VALID).unwrap();
        let (_dir, file) = spec_with(Some(("retry.walk.json", &walk.to_string())));
        assert!(verdict(&file).unwrap().is_ok());
    }

    #[test]
    fn every_problem_of_an_invalid_sidecar_is_listed() {
        let text = format!("{VALID}  - id: problem\n    title: Again\n    spec_refs: [FU-Z09]\n");
        let (_dir, file) = spec_with(Some(("retry.walk.yaml", &text)));
        let report = verdict(&file).unwrap().unwrap_err();
        assert!(report.contains("2 problem(s)"), "{report}");
        assert!(
            report.contains("step id 'problem' is used more than once"),
            "{report}"
        );
        assert!(
            report.contains("'FU-Z09', which is not in the document"),
            "{report}"
        );
    }

    #[test]
    fn a_schema_error_fails_with_the_parser_message() {
        let (_dir, file) = spec_with(Some((
            "retry.walk.yaml",
            "schema_version: 1\ntitle: x\nsteps: []\nextra: 1\n",
        )));
        let report = verdict(&file).unwrap().unwrap_err();
        assert!(report.contains("extra"), "{report}");
    }

    #[test]
    fn a_missing_sidecar_fails_and_names_both_paths() {
        let (_dir, file) = spec_with(None);
        let report = verdict(&file).unwrap().unwrap_err();
        assert!(report.contains("retry.walk.yaml"), "{report}");
        assert!(report.contains("retry.walk.json"), "{report}");
    }

    #[test]
    fn a_missing_document_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = verdict(&dir.path().join("none.md")).unwrap_err();
        assert!(format!("{error:#}").contains("reading"), "{error:#}");
    }
}
