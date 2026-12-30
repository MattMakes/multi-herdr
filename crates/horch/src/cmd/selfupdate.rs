use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use horch_core::clock;
use horch_core::clock::civil::{DateTime, TimeDelta, Utc};
use horch_core::runtime::RuntimeContext;
use serde::{Deserialize, Serialize};

#[path = "../../../herdr-install/src/archive.rs"]
pub(super) mod archive;

#[path = "../../../herdr-install/src/download.rs"]
mod download;

#[path = "../../../herdr-install/src/net.rs"]
pub(super) mod net;

use download::{download, verify_digest};
use net::{fetch, fetch_text, HttpStatus, FETCH_TIMEOUT};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

pub const TARGET: &str = env!("HORCH_TARGET");

const API_BASE: &str = "https://api.github.com/repos/MattMakes/multi-herdr";

const BOOT_TIMEOUT: Duration = Duration::from_secs(2);

const MAX_RELEASE_BYTES: u64 = 10 * 1024 * 1024;

const CACHE_TTL_HOURS: i64 = 24;

const SUMS_NAME: &str = "SHA256SUMS";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub html_url: String,
    pub assets: Vec<(String, String)>,
}

impl Release {
    fn asset_url(&self, name: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, url)| url.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cache {
    pub checked_at: String,
    pub latest_tag: String,
    pub html_url: String,
}

pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.').map(|part| {
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u64>().ok())
            .flatten()
    });
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

pub fn is_newer(latest_tag: &str, current: &str) -> bool {
    match (parse_version(latest_tag), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

pub fn parse_release(json: &str) -> Result<Release> {
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
    }
    #[derive(Deserialize)]
    struct Raw {
        tag_name: String,
        html_url: String,
        #[serde(default)]
        assets: Vec<Asset>,
    }
    let raw: Raw = serde_json::from_str(json).context("the release lookup is not a release")?;
    Ok(Release {
        tag: raw.tag_name,
        html_url: raw.html_url,
        assets: raw
            .assets
            .into_iter()
            .map(|a| (a.name, a.browser_download_url))
            .collect(),
    })
}

pub fn archive_name(version_tag: &str, target: &str) -> String {
    let version = version_tag.strip_prefix('v').unwrap_or(version_tag);
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("multi-herdr-v{version}-{target}.{ext}")
}

pub fn parse_sums(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hex = words.next()?;
        let file = words.next()?.trim_start_matches('*');
        let valid = hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit());
        (valid && file == name && words.next().is_none()).then(|| hex.to_ascii_lowercase())
    })
}

pub fn is_fresh(now: DateTime<Utc>, checked_at: &str) -> bool {
    let Some(at) = clock::parse(checked_at) else {
        return false;
    };
    let age = now - at;
    age >= TimeDelta::zero() && age < TimeDelta::hours(CACHE_TTL_HOURS)
}

fn is_cargo_build(exe: &Path) -> bool {
    let name_of = |dir: Option<&Path>| dir.and_then(Path::file_name).map(|n| n == "target");
    let profile = exe.parent();
    let in_profile_dir = profile
        .and_then(Path::file_name)
        .is_some_and(|n| n == "debug" || n == "release");
    in_profile_dir
        && (name_of(profile.and_then(Path::parent)) == Some(true)
            || name_of(profile.and_then(Path::parent).and_then(Path::parent)) == Some(true))
}

pub fn install_dir(current_exe: Option<&Path>, default_dir: &Path) -> Result<PathBuf> {
    let Some(exe) = current_exe else {
        return Ok(default_dir.to_path_buf());
    };
    let exe = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
    if is_cargo_build(&exe) {
        bail!(
            "{} is a source build; run `git pull` and `just install` to update it",
            exe.display()
        );
    }
    exe.parent()
        .map(Path::to_path_buf)
        .with_context(|| format!("{} has no parent directory", exe.display()))
}

fn missing_binaries(dir: &Path) -> Vec<String> {
    horch::RELEASE_BINARIES
        .iter()
        .map(|bin| super::install::exe_name(bin))
        .filter(|file| !dir.join(file).is_file())
        .collect()
}

fn notice_text(tag: &str, html_url: &str) -> String {
    format!(
        "horch: NOTE: multi-herdr {tag} is out (you have v{CURRENT}): {html_url}\n\
         horch: NOTE: run `horch self-update` to install it."
    )
}

fn cache_path(state_root: &Path) -> PathBuf {
    state_root.join("self-check.json")
}

fn boot_notice(
    state_root: &Path,
    now: DateTime<Utc>,
    current: &str,
    fetch: impl FnOnce() -> Result<Option<Release>>,
) -> Option<String> {
    let path = cache_path(state_root);
    let cached = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Cache>(&text).ok())
        .filter(|cache| is_fresh(now, &cache.checked_at));
    let cache = match cached {
        Some(cache) => cache,
        None => {
            let release = fetch().ok()??;
            let cache = Cache {
                checked_at: clock::stamp(now),
                latest_tag: release.tag,
                html_url: release.html_url,
            };
            if let Ok(text) = serde_json::to_string(&cache) {
                let _ = std::fs::create_dir_all(state_root);
                let _ = std::fs::write(&path, text);
            }
            cache
        }
    };
    is_newer(&cache.latest_tag, current).then(|| notice_text(&cache.latest_tag, &cache.html_url))
}

pub fn stale_warning(ctx: &RuntimeContext) {
    if let Some(line) = stale_warning_text(ctx) {
        eprintln!("{line}");
    }
}

pub fn doctor_warning(ctx: &RuntimeContext) {
    if let Some(line) = doctor_warning_text(ctx, std::io::stderr().is_terminal(), || {
        fetch_latest(ctx, BOOT_TIMEOUT)
    }) {
        eprintln!("{line}");
    }
}

fn doctor_warning_text(
    ctx: &RuntimeContext,
    terminal: bool,
    fetch: impl FnOnce() -> Result<Option<Release>>,
) -> Option<String> {
    if terminal && !ctx.settings.no_update && !ctx.settings.no_self_check {
        let _ = boot_notice(&ctx.paths.state_root, clock::now(), CURRENT, fetch);
    }
    stale_warning_text(ctx)
}

fn stale_warning_text(ctx: &RuntimeContext) -> Option<String> {
    if ctx.settings.no_self_check {
        return None;
    }
    let mut reasons = Vec::new();
    if let Some(cache) = std::fs::read_to_string(cache_path(&ctx.paths.state_root))
        .ok()
        .and_then(|s| serde_json::from_str::<Cache>(&s).ok())
        .filter(|c| is_newer(&c.latest_tag, CURRENT))
    {
        reasons.push(format!(
            "running v{CURRENT}; cached latest {}",
            cache.latest_tag
        ));
    }
    if let (Some(running), Some(installed)) = (&ctx.bins.current_exe, &ctx.bins.installed_horch) {
        let same_path = running
            .canonicalize()
            .ok()
            .zip(installed.canonicalize().ok())
            .is_some_and(|(a, b)| a == b);
        if !same_path
            && std::fs::read(running)
                .ok()
                .zip(std::fs::read(installed).ok())
                .is_some_and(|(a, b)| a != b)
        {
            reasons.push(format!(
                "running {} differs from installed {}",
                running.display(),
                installed.display()
            ));
        }
    }
    (!reasons.is_empty()).then(|| format!("horch: WARNING: stale horch: {}", reasons.join("; ")))
}

const UPDATED_ENV: &str = "HORCH_SELF_UPDATED";

pub fn update_before_fleet(ctx: &RuntimeContext, no_update: bool) {
    if skip_boot_update(ctx, no_update) {
        return;
    }
    let fetch = || fetch_latest(ctx, BOOT_TIMEOUT);
    if let Some(notice) = boot_notice(&ctx.paths.state_root, clock::now(), CURRENT, fetch) {
        install_and_restart(ctx, &notice);
    }
}

fn skip_boot_update(ctx: &RuntimeContext, no_update: bool) -> bool {
    no_update
        || ctx.settings.no_update
        || ctx.settings.no_self_check
        || ctx.settings.self_updated
        || !std::io::stderr().is_terminal()
}

fn install_and_restart(ctx: &RuntimeContext, notice: &str) {
    let Ok(dir) = target_dir(ctx) else {
        eprintln!("{notice}");
        return;
    };
    eprintln!(
        "horch: a newer multi-herdr is out; installing it before the fleet starts \
         (--no-update skips this)..."
    );
    let installed = fetch_latest(ctx, FETCH_TIMEOUT)
        .and_then(|release| release.context("the release went away"))
        .and_then(|release| install_release(ctx, &release, &dir).map(|placed| (release, placed)));
    match installed {
        Ok((release, Placed::InUse)) => {
            eprintln!("horch: updated v{CURRENT} -> {}; restarting", release.tag);
            let error = restart(&dir.join(super::install::exe_name("horch")));
            eprintln!(
                "horch: NOTE: cannot start the new horch ({error}); continuing on v{CURRENT}"
            );
        }
        Ok((release, Placed::Kept)) => {
            eprintln!(
                "horch: NOTE: {} is not in use yet; continuing on v{CURRENT}",
                release.tag
            );
        }
        Err(error) => {
            eprintln!("horch: NOTE: the update failed ({error:#}); continuing on v{CURRENT}");
        }
    }
}

pub fn run_kept_copy(ctx: &RuntimeContext) {
    if let Some(copy) = super::versions::kept_copy(ctx) {
        let error = restart(&copy);
        eprintln!(
            "horch: NOTE: cannot start the kept copy {} ({error}); the fleet runs from {}",
            copy.display(),
            ctx.bins
                .current_exe
                .as_deref()
                .unwrap_or(Path::new("horch"))
                .display()
        );
    }
}

fn restart(exe: &Path) -> std::io::Error {
    use std::io::Write;
    let mut cmd = Command::new(exe);
    cmd.args(std::env::args_os().skip(1)).env(UPDATED_ENV, "1");
    let _ = std::io::stdout().flush();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.exec()
    }
    #[cfg(not(unix))]
    {
        match cmd.status() {
            Ok(status) => std::process::exit(status.code().unwrap_or(1)),
            Err(error) => error,
        }
    }
}

fn target_dir(ctx: &RuntimeContext) -> Result<PathBuf> {
    let default = super::install::default_dir(ctx);
    let exe = ctx.bins.current_exe.as_deref();
    let of_kept = |exe: &Path| {
        super::versions::holds(ctx, exe)
            .then(|| super::versions::bin_dir(ctx, exe).unwrap_or_else(|| default.clone()))
    };
    match (&ctx.settings.self_update_dir, exe.and_then(of_kept)) {
        (Some(dir), _) => Ok(dir.clone()),
        (None, Some(dir)) => Ok(dir),
        (None, None) => install_dir(exe, &default),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Placed {
    InUse,
    Kept,
}

pub fn self_update(ctx: &RuntimeContext, check: bool) -> Result<ExitCode> {
    let Some(release) = fetch_latest(ctx, FETCH_TIMEOUT)? else {
        println!("horch: no multi-herdr release is published yet (you have v{CURRENT})");
        return Ok(ExitCode::SUCCESS);
    };
    if !is_newer(&release.tag, CURRENT) {
        println!("horch is up to date (v{CURRENT})");
    } else if check {
        println!(
            "multi-herdr {} is out (you have v{CURRENT}): {}",
            release.tag, release.html_url
        );
    } else if install_release(ctx, &release, &target_dir(ctx)?)? == Placed::Kept {
        return Ok(ExitCode::from(horch::exit::REFUSED));
    } else {
        println!("updated horch v{CURRENT} -> {}", release.tag);
    }
    Ok(ExitCode::SUCCESS)
}

fn install_release(ctx: &RuntimeContext, release: &Release, dir: &Path) -> Result<Placed> {
    let name = archive_name(&release.tag, TARGET);
    let archive = verified_archive(release, &name)?;
    let tmp = tempfile::tempdir().context("cannot make a temp dir")?;
    extract(&archive, tmp.path())?;
    let absent = missing_binaries(tmp.path());
    if !absent.is_empty() {
        bail!(
            "{name} of release {} lacks {}; nothing is installed",
            release.tag,
            absent.join(", ")
        );
    }
    let new_horch = tmp
        .path()
        .join(format!("horch{}", std::env::consts::EXE_SUFFIX));
    let status = Command::new(&new_horch)
        .arg("install")
        .arg("--dir")
        .arg(dir)
        .status()
        .with_context(|| format!("cannot run {}", new_horch.display()))?;
    if status.code() == Some(i32::from(horch::exit::REFUSED)) {
        return Ok(Placed::Kept);
    }
    if !status.success() {
        bail!(
            "the new horch install exited with {}",
            status.code().unwrap_or(1)
        );
    }
    let _ = std::fs::remove_file(cache_path(&ctx.paths.state_root));
    Ok(Placed::InUse)
}

fn verified_archive(release: &Release, name: &str) -> Result<Vec<u8>> {
    let missing = |what: &str| {
        anyhow::anyhow!(
            "release {} has no {what} for target {TARGET}: {}",
            release.tag,
            release.html_url
        )
    };
    let archive_url = release
        .asset_url(name)
        .ok_or_else(|| missing(&format!("archive {name}")))?;
    let sums_url = release
        .asset_url(SUMS_NAME)
        .ok_or_else(|| missing(SUMS_NAME))?;
    let expected = expected_digest(release, name, sums_url)?;
    let archive = download(archive_url)?;
    verify_digest(&archive, &expected)?;
    Ok(archive)
}

fn expected_digest(release: &Release, name: &str, sums_url: &str) -> Result<String> {
    let sums = fetch_text(sums_url)?;
    parse_sums(&sums, name)
        .with_context(|| format!("SHA256SUMS of {} has no line for {name}", release.tag))
}

fn fetch_latest(ctx: &RuntimeContext, timeout: Duration) -> Result<Option<Release>> {
    let api = ctx.settings.release_api.as_deref().unwrap_or(API_BASE);
    let url = format!("{api}/releases/latest");
    let accept = ["Accept: application/vnd.github+json"];
    match fetch(&url, &accept, timeout, MAX_RELEASE_BYTES) {
        Ok(body) => parse_release(&String::from_utf8_lossy(&body)).map(Some),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_not_found(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<HttpStatus>()
        .is_some_and(|answer| answer.status == 404)
}

fn flat_name(name: &str) -> Result<&str> {
    if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
        bail!("the release archive holds an unexpected entry {name:?}");
    }
    Ok(name)
}

fn extract(release: &[u8], dir: &Path) -> Result<()> {
    for entry in archive::read(release).context("reading the archive")? {
        let name = flat_name(&entry.name)?;
        let Some(contents) = entry.contents else {
            bail!("the release archive entry {name:?} is not a file");
        };
        write_executable(&dir.join(name), &contents)?;
    }
    Ok(())
}

fn write_executable(dest: &Path, contents: &[u8]) -> Result<()> {
    std::fs::write(dest, contents).with_context(|| format!("cannot write {}", dest.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn g49_doctor_refreshes_expired_cache_and_coalesces_one_warning() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = horch_core::runtime::RuntimeContext::from_env(
            &horch_core::runtime::MapEnv::new(dir.path())
                .with("HORCH_STATE_DIR", &dir.path().to_string_lossy()),
        )
        .unwrap();
        let old = Cache {
            checked_at: "2020-01-01T00:00:00Z".into(),
            latest_tag: "v98.0.0".into(),
            html_url: "https://example.invalid/old".into(),
        };
        std::fs::write(cache_path(dir.path()), serde_json::to_vec(&old).unwrap()).unwrap();
        let line = doctor_warning_text(&ctx, true, || {
            Ok(Some(Release {
                tag: "v99.0.0".into(),
                html_url: "https://example.invalid/new".into(),
                assets: vec![],
            }))
        })
        .unwrap();
        assert_eq!(line.lines().count(), 1);
        assert!(line.contains("v99.0.0"));
        let fresh: Cache =
            serde_json::from_slice(&std::fs::read(cache_path(dir.path())).unwrap()).unwrap();
        assert!(is_fresh(clock::now(), &fresh.checked_at));
        assert_eq!(fresh.latest_tag, "v99.0.0");
        assert!(
            doctor_warning_text(&ctx, true, || panic!("fresh 24h cache must not fetch")).is_some()
        );
        let mut disabled = ctx.clone();
        disabled.settings.no_update = true;
        assert!(
            doctor_warning_text(&disabled, true, || panic!("no-update must not fetch")).is_some()
        );
        assert!(
            doctor_warning_text(&ctx, false, || panic!("piped doctor stays offline")).is_some()
        );
        disabled.settings.no_self_check = true;
        assert!(doctor_warning_text(&disabled, true, || panic!("pin must not fetch")).is_none());
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn target_is_baked_in_by_build_rs() {
        assert_eq!(TARGET, "aarch64-apple-darwin");
    }

    #[test]
    fn parse_version_takes_x_y_z_with_an_optional_v() {
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("1.10.3"), Some((1, 10, 3)));
        for bad in [
            "",
            "v",
            "0.2",
            "0.2.0.1",
            "v0.2.0-rc1",
            "0.2.x",
            "+1.0.0",
            "1..0",
            "vv1.0.0",
        ] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn is_newer_compares_numerically() {
        assert!(is_newer("v0.3.0", "0.2.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.0", "0.2.0"));
        assert!(!is_newer("v0.3.0-rc1", "0.2.0"));
        assert!(!is_newer("nightly", "0.2.0"));
    }

    #[test]
    fn parse_release_reads_the_tag_url_and_assets() {
        let json = r#"{"tag_name":"v0.2.0","html_url":"https://x/r","name":"ignored",
            "assets":[{"name":"SHA256SUMS","browser_download_url":"https://x/s","size":1}]}"#;
        let release = parse_release(json).unwrap();
        assert_eq!(
            release,
            Release {
                tag: "v0.2.0".into(),
                html_url: "https://x/r".into(),
                assets: vec![("SHA256SUMS".into(), "https://x/s".into())],
            }
        );
        assert_eq!(release.asset_url("SHA256SUMS"), Some("https://x/s"));
        assert!(parse_release(r#"{"message":"Not Found"}"#).is_err());
    }

    #[test]
    fn archive_name_follows_the_release_contract() {
        assert_eq!(
            archive_name("v0.2.0", "aarch64-apple-darwin"),
            "multi-herdr-v0.2.0-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            archive_name("0.2.0", "x86_64-pc-windows-msvc"),
            "multi-herdr-v0.2.0-x86_64-pc-windows-msvc.zip"
        );
    }

    #[test]
    fn parse_sums_finds_the_line_of_1_archive() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let text = format!("{a}  multi-herdr-v0.2.0-x.tar.gz\n{b} *multi-herdr-v0.2.0-y.zip\n");
        assert_eq!(parse_sums(&text, "multi-herdr-v0.2.0-x.tar.gz"), Some(a));
        assert_eq!(
            parse_sums(&text, "multi-herdr-v0.2.0-y.zip"),
            Some("b".repeat(64))
        );
        assert_eq!(parse_sums(&text, "multi-herdr-v0.2.0-z.tar.gz"), None);
        assert_eq!(parse_sums("abc  short.tar.gz", "short.tar.gz"), None);
    }

    #[test]
    fn is_fresh_is_24_hours() {
        let now = clock::parse("2026-10-20T12:00:00Z").unwrap();
        assert!(is_fresh(now, "2026-10-20T12:00:00Z"));
        assert!(is_fresh(now, "2026-10-19T12:00:01Z"));
        assert!(!is_fresh(now, "2026-10-19T12:00:00Z"));
        assert!(!is_fresh(now, "2026-10-21T12:00:00Z"), "a future stamp");
        assert!(!is_fresh(now, "yesterday"));
    }

    #[test]
    fn install_dir_is_the_exe_parent_and_refuses_a_cargo_build() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let fallback = Path::new("/fallback");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/horch"), "").unwrap();
        assert_eq!(
            install_dir(Some(&root.join("bin/horch")), fallback).unwrap(),
            root.join("bin")
        );
        assert_eq!(install_dir(None, fallback).unwrap(), fallback);

        std::fs::create_dir_all(root.join("target/debug")).unwrap();
        std::fs::write(root.join("target/debug/horch"), "").unwrap();
        let err = install_dir(Some(&root.join("target/debug/horch")), fallback)
            .unwrap_err()
            .to_string();
        assert!(err.contains("source build"), "{err}");
        assert!(err.contains("git pull"), "{err}");
        assert!(err.contains("just install"), "{err}");
    }

    #[test]
    fn target_dir_of_a_kept_copy_is_the_folder_it_was_installed_to() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let env = horch_core::runtime::MapEnv::new("/")
            .with("HOME", &root.join("home").to_string_lossy())
            .with("XDG_DATA_HOME", &root.join("data").to_string_lossy());
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        let kept = super::super::versions::root(&ctx).join("0.0.1-0");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("horch"), "").unwrap();
        ctx.bins.current_exe = Some(kept.join("horch"));
        assert_eq!(
            target_dir(&ctx).unwrap(),
            super::super::install::default_dir(&ctx),
            "a kept copy with no recorded folder updates the default folder"
        );

        super::super::versions::record_bin_dir(&kept, &root.join("bin")).unwrap();

        assert_eq!(target_dir(&ctx).unwrap(), root.join("bin"));
    }

    #[test]
    fn install_dir_refuses_only_a_cargo_target_layout() {
        let fallback = Path::new("/fallback");
        assert_eq!(
            install_dir(Some(Path::new("/opt/target/bin/horch")), fallback).unwrap(),
            Path::new("/opt/target/bin")
        );
        for exe in [
            "/x/target/release/horch",
            "/x/target/debug/horch",
            "/x/target/aarch64-apple-darwin/release/horch",
        ] {
            let err = install_dir(Some(Path::new(exe)), fallback)
                .unwrap_err()
                .to_string();
            assert!(err.contains("source build"), "{exe}: {err}");
        }
        assert!(install_dir(Some(Path::new("/x/release/horch")), fallback).is_ok());
        assert!(install_dir(Some(Path::new("/x/target/a/b/release/horch")), fallback).is_ok());
    }

    #[test]
    fn trf_47_missing_binaries_names_each_absent_file() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = super::super::install::exe_name;
        assert_eq!(
            missing_binaries(tmp.path()),
            vec![exe("horch"), exe("herdr-install")]
        );
        std::fs::write(tmp.path().join(exe("horch")), "").unwrap();
        assert_eq!(missing_binaries(tmp.path()), vec![exe("herdr-install")]);
        std::fs::write(tmp.path().join(exe("herdr-install")), "").unwrap();
        assert!(missing_binaries(tmp.path()).is_empty());
    }

    #[test]
    fn flat_name_refuses_paths() {
        assert!(flat_name("horch").is_ok());
        for bad in ["", "a/b", "a\\b", "..", "../horch", "/horch"] {
            assert!(flat_name(bad).is_err(), "{bad}");
        }
    }

    fn release(tag: &str) -> Release {
        Release {
            tag: tag.into(),
            html_url: format!("https://x/{tag}"),
            assets: vec![],
        }
    }

    fn write_cache(state: &Path, checked_at: &str, tag: &str) {
        let cache = Cache {
            checked_at: checked_at.into(),
            latest_tag: tag.into(),
            html_url: format!("https://x/{tag}"),
        };
        std::fs::write(cache_path(state), serde_json::to_string(&cache).unwrap()).unwrap();
    }

    #[test]
    fn boot_notice_uses_a_fresh_cache_without_a_fetch() {
        let tmp = tempfile::tempdir().unwrap();
        let now = clock::parse("2026-10-20T12:00:00Z").unwrap();
        write_cache(tmp.path(), "2026-10-20T08:00:00Z", "v0.3.0");
        let fetched = Cell::new(0);
        let text = boot_notice(tmp.path(), now, "0.2.0", || {
            fetched.set(fetched.get() + 1);
            Ok(Some(release("v9.0.0")))
        });
        assert_eq!(fetched.get(), 0);
        let text = text.unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("horch: NOTE: multi-herdr v0.3.0 is out (you have v"));
        assert!(lines[0].ends_with("): https://x/v0.3.0"));
        assert_eq!(
            lines[1],
            "horch: NOTE: run `horch self-update` to install it."
        );
    }

    #[test]
    fn boot_notice_fetches_once_on_a_stale_cache_and_caches_the_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let now = clock::parse("2026-10-20T12:00:00Z").unwrap();
        std::fs::create_dir_all(&state).unwrap();
        write_cache(&state, "2026-10-18T12:00:00Z", "v0.2.0");
        let fetched = Cell::new(0);
        let text = boot_notice(&state, now, "0.2.0", || {
            fetched.set(fetched.get() + 1);
            Ok(Some(release("v0.3.0")))
        });
        assert_eq!(fetched.get(), 1);
        assert!(text.unwrap().contains("v0.3.0 is out"));
        let cache: Cache =
            serde_json::from_str(&std::fs::read_to_string(cache_path(&state)).unwrap()).unwrap();
        assert_eq!(cache.checked_at, "2026-10-20T12:00:00Z");
        assert_eq!(cache.latest_tag, "v0.3.0");
    }

    #[test]
    fn boot_notice_is_silent_on_an_error_no_release_or_an_equal_version() {
        let tmp = tempfile::tempdir().unwrap();
        let now = clock::parse("2026-10-20T12:00:00Z").unwrap();
        let failing = || -> Result<Option<Release>> { bail!("offline") };
        assert_eq!(boot_notice(tmp.path(), now, "0.2.0", failing), None);
        assert!(!cache_path(tmp.path()).exists());
        assert_eq!(boot_notice(tmp.path(), now, "0.2.0", || Ok(None)), None);
        assert_eq!(
            boot_notice(tmp.path(), now, "0.2.0", || Ok(Some(release("v0.2.0")))),
            None
        );
        write_cache(tmp.path(), "2026-10-20T11:00:00Z", "v0.2.0");
        assert_eq!(
            boot_notice(tmp.path(), now, "0.3.0", || Ok(Some(release("v0.2.0")))),
            None
        );
    }
}
