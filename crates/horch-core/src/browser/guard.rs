use std::collections::BTreeMap;
use std::path::Path;

use super::BrowserPaths;

const FAMILIES: [(&str, &str); 8] = [
    ("ui-prop-tester-profile-", "ui-prop-tester"),
    ("ui-prop-test-external-", "ui-prop-tester"),
    ("video-qa-text-audit-chrome-", "video-qa-text-audit-chrome"),
    ("video-render-chrome-", "video-render-chrome"),
    ("materials-chrome-", "materials-chrome"),
    ("cap-chrome-", "cap-chrome"),
    ("ms-playwright/mcp-", "playwright-mcp"),
    ("chrome-devtools-mcp/chrome-profile", "chrome-devtools-mcp"),
];

const USER_DATA_DIR: &str = "--user-data-dir=";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Census {
    pub count: usize,
    pub families: BTreeMap<String, usize>,
}

pub fn census(lines: &[String], browser_dir: &Path) -> Census {
    let mut found = Census::default();
    for family in lines.iter().filter_map(|l| family(l, browser_dir)) {
        found.count += 1;
        *found.families.entry(family.to_string()).or_default() += 1;
    }
    found
}

fn family(line: &str, browser_dir: &Path) -> Option<&'static str> {
    let command = without_ppid(line);
    let (program, _) = command.split_once(" --")?;
    if command.contains(" --type=") || !program.to_lowercase().contains("chrom") {
        return None;
    }
    let (_, rest) = command.split_once(USER_DATA_DIR)?;
    let dir = rest.split(" --").next()?.trim();
    if BrowserPaths::is_shared_profile(browser_dir, Path::new(dir)) {
        return None;
    }
    FAMILIES
        .iter()
        .find(|(pattern, _)| dir.contains(pattern))
        .map(|(_, family)| *family)
}

fn without_ppid(line: &str) -> &str {
    let line = line.trim_start();
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    line[digits..].trim_start()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guard {
    disarmed: bool,
}

impl Guard {
    pub fn observe(&mut self, found: &Census, limit: usize) -> Option<String> {
        if found.count <= limit {
            self.disarmed = false;
            return None;
        }
        if std::mem::replace(&mut self.disarmed, true) {
            return None;
        }
        Some(note(found, limit))
    }
}

fn note(found: &Census, limit: usize) -> String {
    let breakdown: Vec<String> = found
        .families
        .iter()
        .map(|(family, n)| format!("{family} {n}"))
        .collect();
    format!(
        "[horch] NOTE: {} fleet Chrome main processes run, over the limit of {limit} ({}). Run horch browser status to see them. The guard stops no process.",
        found.count,
        breakdown.join(", ")
    )
}

#[cfg(unix)]
pub fn ps_lines(columns: &str) -> std::io::Result<Vec<String>> {
    let out = std::process::Command::new("ps")
        .args(["axww", "-o", columns])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()?;
    if !out.status.success() {
        return Err(std::io::Error::other(format!(
            "ps exited with {}",
            out.status
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().map(str::to_string).collect())
}

#[cfg(not(unix))]
pub fn ps_lines(_columns: &str) -> std::io::Result<Vec<String>> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn census_counts_external_ui_prop_tester_profiles() {
        let lines = ["123 /opt/Chrome --headless --user-data-dir=/tmp/ui-prop-test-external-abc"]
            .map(str::to_owned);
        let found = census(&lines, Path::new("/tmp/shared"));

        assert_eq!(found.count, 1);
        assert_eq!(found.families.get("ui-prop-tester"), Some(&1));
    }
}
