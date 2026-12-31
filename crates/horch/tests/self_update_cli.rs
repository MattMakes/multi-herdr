#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};

use sha2::{Digest, Sha256};

fn archive_name() -> String {
    format!("multi-herdr-v99.0.0-{}.tar.gz", env!("HORCH_TARGET"))
}

fn tar_gz(script: &str, names: &[&str]) -> Vec<u8> {
    let source = tempfile::tempdir().unwrap();
    for name in names {
        std::fs::write(source.path().join(name), script).unwrap();
    }
    let packed = Command::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-czf")
        .arg("-")
        .arg("-C")
        .arg(source.path())
        .args(names)
        .output()
        .unwrap();
    assert!(packed.status.success(), "{packed:?}");
    packed.stdout
}

const ALL_BINARIES: [&str; 2] = ["horch", "herdr-install"];

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn serve(archive: Vec<u8>, sums_hex: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let name = archive_name();
    let assets: Vec<String> = [name.as_str(), "SHA256SUMS"]
        .iter()
        .map(|n| format!(r#"{{"name":"{n}","browser_download_url":"{base}/dl/{n}"}}"#))
        .collect();
    let release = format!(
        r#"{{"tag_name":"v99.0.0","html_url":"{base}/release","assets":[{}]}}"#,
        assets.join(",")
    );
    let sums = format!("{sums_hex}  {name}\n");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let path = request.split_whitespace().nth(1).unwrap_or("");
            let (status, body): (&str, Vec<u8>) = match path {
                "/releases/latest" => ("200 OK", release.clone().into_bytes()),
                "/dl/SHA256SUMS" => ("200 OK", sums.clone().into_bytes()),
                p if p == format!("/dl/{name}") => ("200 OK", archive.clone()),
                _ => ("404 Not Found", b"{}".to_vec()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    base
}

fn self_update(root: &Path, api: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_horch"))
        .arg("self-update")
        .current_dir(root)
        .env_clear()
        .env("TMPDIR", std::env::temp_dir())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root.join("home"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("HORCH_STATE_DIR", root.join("state"))
        .env("HORCH_RELEASE_API", api)
        .env("HORCH_SELF_UPDATE_DIR", root.join("bin"))
        .output()
        .unwrap()
}

fn setup(names: &[&str]) -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    for dir in ["home", "data", "state", "bin"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let marker = root.join("marker");
    let script = format!("#!/bin/sh\necho \"$@\" > '{}'\n", marker.display());
    (tmp, root, tar_gz(&script, names))
}

#[test]
fn self_update_verifies_and_runs_the_new_horch_install() {
    let (_tmp, root, archive) = setup(&ALL_BINARIES);
    let sums = hex(&archive);
    let api = serve(archive, sums);
    std::fs::write(root.join("state/self-check.json"), "{}").unwrap();

    let out = self_update(&root, &api);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    let marker = std::fs::read_to_string(root.join("marker")).unwrap();
    assert_eq!(
        marker.trim_end(),
        format!("install --dir {}", root.join("bin").display())
    );
    assert!(stdout.contains("-> v99.0.0"), "{stdout}");
    assert!(!root.join("state/self-check.json").exists());
}

#[test]
fn self_update_ignores_the_curlrc_of_the_user() {
    let (_tmp, root, archive) = setup(&ALL_BINARIES);
    let sums = hex(&archive);
    let api = serve(archive, sums);
    let diverted = root.join("diverted");
    let curlrc = format!("output = \"{}\"\n", diverted.display());
    std::fs::write(root.join("home/.curlrc"), curlrc).unwrap();

    let out = self_update(&root, &api);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(root.join("marker").is_file(), "the new horch install ran");
    assert!(!diverted.exists(), "curl read the .curlrc");
}

#[test]
fn self_update_runs_the_install_of_a_release_that_carries_the_analyser_archive() {
    let (_tmp, root, archive) = setup(&["horch", "herdr-install", "complexity-sweep.tar.gz"]);
    let sums = hex(&archive);
    let api = serve(archive, sums);

    let out = self_update(&root, &api);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(root.join("marker").is_file(), "the new horch install ran");
}

#[test]
fn self_update_refuses_a_wrong_digest_and_installs_nothing() {
    let (_tmp, root, archive) = setup(&ALL_BINARIES);
    let api = serve(archive, "0".repeat(64));

    let out = self_update(&root, &api);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("checksum mismatch"), "{stderr}");
    assert!(!root.join("marker").exists());
}

#[test]
fn self_update_refuses_an_archive_that_lacks_a_binary_and_installs_nothing() {
    let (_tmp, root, archive) = setup(&["horch"]);
    let sums = hex(&archive);
    let api = serve(archive, sums);

    let out = self_update(&root, &api);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("herdr-install"), "{stderr}");
    assert!(stderr.contains("v99.0.0"), "{stderr}");
    assert!(!root.join("marker").exists());
}

fn horch_in_pty(root: &Path, api: &str, args: &[&str]) -> Output {
    let horch = env!("CARGO_BIN_EXE_horch");
    let mut cmd = Command::new("/usr/bin/script");
    if cfg!(target_os = "macos") {
        cmd.args(["-q", "/dev/null", horch]).args(args);
    } else {
        let line = std::iter::once(horch)
            .chain(args.iter().copied())
            .map(|a| format!("'{a}'"))
            .collect::<Vec<_>>()
            .join(" ");
        cmd.args(["-qec", &line, "/dev/null"]);
    }
    cmd.current_dir(root)
        .env_clear()
        .env("TMPDIR", std::env::temp_dir())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root.join("home"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("HORCH_STATE_DIR", root.join("state"))
        .env("HORCH_RELEASE_API", api)
        .env("HORCH_SELF_UPDATE_DIR", root.join("bin"))
        .env("HORCH_LEDGER_DB", root.join("ledger.sqlite3"))
        .output()
        .unwrap()
}

fn logging_release(root: &Path) -> Vec<u8> {
    let marker = root.join("marker");
    let script = format!(
        "#!/bin/sh\necho \"$* updated=$HORCH_SELF_UPDATED\" >> '{}'\n\
         if [ \"$1\" = install ]; then cp \"$0\" \"$3/horch\"; chmod +x \"$3/horch\"; fi\n",
        marker.display()
    );
    tar_gz(&script, &ALL_BINARIES)
}

#[test]
fn fleet_installs_a_newer_release_and_restarts_on_it() {
    let (_tmp, root, _) = setup(&ALL_BINARIES);
    let archive = logging_release(&root);
    let sums = hex(&archive);
    let api = serve(archive, sums);

    let out = horch_in_pty(&root, &api, &["fleet", "opus"]);
    let all = String::from_utf8_lossy(&out.stdout);
    let marker = std::fs::read_to_string(root.join("marker")).unwrap_or_default();
    assert_eq!(
        marker.lines().collect::<Vec<_>>(),
        [
            format!("install --dir {} updated=", root.join("bin").display()),
            "fleet opus updated=1".to_string(),
        ],
        "{all}"
    );
    assert!(all.contains("-> v99.0.0; restarting"), "{all}");
}

#[test]
fn fleet_continues_on_this_version_when_the_update_fails() {
    let (_tmp, root, _) = setup(&ALL_BINARIES);
    let archive = logging_release(&root);
    let api = serve(archive, "0".repeat(64));

    let out = horch_in_pty(&root, &api, &["fleet", "opus"]);
    let all = String::from_utf8_lossy(&out.stdout);
    assert!(!root.join("marker").exists(), "{all}");
    assert!(all.contains("the update failed"), "{all}");
    assert!(all.contains("checksum mismatch"), "{all}");
}

fn release_whose_install_is_refused(root: &Path) -> Vec<u8> {
    let marker = root.join("marker");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\necho 'this build does not replace the installed horch now' >&2\nexit 3\n",
        marker.display()
    );
    tar_gz(&script, &ALL_BINARIES)
}

#[test]
fn fleet_goes_on_without_a_restart_when_the_new_horch_refuses_to_replace_this_one() {
    let (_tmp, root, _) = setup(&ALL_BINARIES);
    let archive = release_whose_install_is_refused(&root);
    let sums = hex(&archive);
    let api = serve(archive, sums);

    let out = horch_in_pty(&root, &api, &["fleet", "opus"]);
    let all = String::from_utf8_lossy(&out.stdout);
    let marker = std::fs::read_to_string(root.join("marker")).unwrap_or_default();
    assert_eq!(
        marker,
        format!("install --dir {}\n", root.join("bin").display()),
        "{all}"
    );
    assert!(
        all.contains("does not replace the installed horch now"),
        "{all}"
    );
    assert!(
        all.contains("v99.0.0 is not in use yet; continuing on v"),
        "{all}"
    );
    assert!(!all.contains("restarting"), "{all}");
    assert!(!all.contains("the update failed"), "{all}");
}

#[test]
fn self_update_exits_3_and_reports_no_update_when_the_new_horch_refuses_to_replace_this_one() {
    let (_tmp, root, _) = setup(&ALL_BINARIES);
    let archive = release_whose_install_is_refused(&root);
    let sums = hex(&archive);
    let api = serve(archive, sums);

    let out = self_update(&root, &api);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stdout}\n{stderr}");
    assert!(
        stderr.contains("does not replace the installed horch now"),
        "{stderr}"
    );
    assert!(!stdout.contains("updated horch"), "{stdout}");
}
