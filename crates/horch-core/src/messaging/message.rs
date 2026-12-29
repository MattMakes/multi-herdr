use std::path::{Path, PathBuf};

use crate::clock::civil::Utc;
use anyhow::Result;
#[cfg(unix)]
use anyhow::{bail, Context};

use crate::taskledger::evidence::{self, Evidence};

pub const MAX_INLINE: usize = 600;

const HEAD: usize = 240;

const EVIDENCE_MESSAGES: &str = "messages";

#[cfg(unix)]
const MAX_SPOOLED: u64 = 1024 * 1024;

pub fn ensure_tag(message: &str, role: &str) -> String {
    let tag = format!("[{role}]");
    let trimmed = message.trim_start();
    if trimmed.starts_with(&tag) {
        trimmed.to_string()
    } else {
        format!("{tag} {trimmed}")
    }
}

pub fn with_mail_id(line: &str, from: &str, short_id: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.starts_with(&format!("[{from} #")) {
        return trimmed.to_string();
    }
    let tagged = format!("[{from} #{short_id}]");
    match trimmed.strip_prefix(&format!("[{from}]")) {
        Some(rest) => format!("{tagged}{rest}"),
        None => format!("{tagged} {trimmed}"),
    }
}

pub(crate) fn strip_done_prefix<'a>(summary: &'a str, role: &str) -> &'a str {
    let mut s = summary.trim_start();
    if let Some(rest) = s.strip_prefix(&format!("[{role}]")) {
        s = rest.trim_start();
    }
    if s.get(..5).is_some_and(|k| k.eq_ignore_ascii_case("DONE:")) {
        s = s[5..].trim_start();
    }
    s
}

pub fn spool_dir(state_root: &Path, workspace: &str) -> PathBuf {
    state_root
        .join("messages")
        .join(super::file_safe(workspace))
}

pub fn spool(dir: &Path, workspace: &str, from: &str, to: &str, message: &str) -> Result<PathBuf> {
    crate::messaging::private::ensure_dir(dir)?;
    let path = dir.join(spool_name(from, to));
    let contents = spool_contents(workspace, from, to, message);
    crate::messaging::private::write(&path, contents.as_bytes())?;
    Ok(path)
}

pub fn spool_evidence(
    root: &Path,
    owner: &str,
    workspace: &str,
    from: &str,
    to: &str,
    message: &str,
) -> evidence::Result<Evidence> {
    let relative = Path::new(owner)
        .join(EVIDENCE_MESSAGES)
        .join(spool_name(from, to));
    let contents = spool_contents(workspace, from, to, message);
    evidence::write_evidence(root, &relative, contents.as_bytes())
}

fn spool_name(from: &str, to: &str) -> String {
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    let id = uuid::Uuid::new_v4().simple().to_string();
    format!(
        "{stamp}-{}-to-{}-{}.md",
        super::file_safe(from),
        super::file_safe(to),
        &id[..8]
    )
}

fn spool_contents(workspace: &str, from: &str, to: &str, message: &str) -> String {
    format!("<!-- horch workspace={workspace} from={from} to={to} -->\n{message}")
}

pub fn mail_spool_dir(state_root: &Path, workspace: &str) -> PathBuf {
    crate::messaging::mail::Mail::under(state_root, workspace)
        .dir()
        .join("messages")
}

pub fn spool_long(
    state_root: &Path,
    workspace: &str,
    from: &str,
    to: &str,
    message: &str,
) -> Result<PathBuf> {
    match spool(
        &spool_dir(state_root, workspace),
        workspace,
        from,
        to,
        message,
    ) {
        Err(error) if write_denied(&error) => spool(
            &mail_spool_dir(state_root, workspace),
            workspace,
            from,
            to,
            message,
        ),
        kept => kept,
    }
}

fn write_denied(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
    })
}

#[cfg(unix)]
pub fn read_spooled_in(
    state_root: &Path,
    workspace: &str,
    role: &str,
    name: &str,
) -> Result<String> {
    let evidence = crate::execution::store::session_files(state_root)
        .1
        .map(|ledger_db| evidence::evidence_root(&ledger_db));
    read_spooled(&spool_dir(state_root, workspace), workspace, role, name).or_else(|error| {
        [mail_spool_dir(state_root, workspace)]
            .into_iter()
            .chain(evidence.iter().flat_map(|root| evidence_spool_dirs(root)))
            .find_map(|dir| read_spooled(&dir, workspace, role, name).ok())
            .ok_or(error)
    })
}

#[cfg(unix)]
fn evidence_spool_dirs(root: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|owner| owner.path().join(EVIDENCE_MESSAGES))
        .collect()
}

#[cfg(unix)]
pub fn full_text(state_root: &Path, workspace: &str, role: &str, line: &str) -> Option<String> {
    let (_, rest) = line.rsplit_once(" chars in total. Read the full text in ")?;
    let path = Path::new(rest.strip_suffix(']')?);
    if path.parent()? != mail_spool_dir(state_root, workspace) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    read_spooled(
        &mail_spool_dir(state_root, workspace),
        workspace,
        role,
        name,
    )
    .ok()
}

#[cfg(not(unix))]
pub fn full_text(_state_root: &Path, _workspace: &str, _role: &str, _line: &str) -> Option<String> {
    None
}

#[cfg(unix)]
pub fn read_spooled(dir: &Path, workspace: &str, role: &str, name: &str) -> Result<String> {
    if !is_spool_name(name) {
        bail!("{name:?} is not the name of a message");
    }
    open_plain(&dir.join(name))
        .and_then(|contents| addressed_text(&contents, workspace, role))
        .with_context(|| format!("no message {name} for {role} in this workspace"))
}

#[cfg(unix)]
fn is_spool_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    name.strip_suffix(".md")
        .is_some_and(|stem| !stem.is_empty() && stem.chars().all(plain))
}

#[cfg(unix)]
fn open_plain(path: &Path) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;

    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut contents = String::new();
    file.take(MAX_SPOOLED).read_to_string(&mut contents).ok()?;
    Some(contents)
}

#[cfg(unix)]
fn addressed_text(contents: &str, workspace: &str, role: &str) -> Option<String> {
    let (header, text) = contents.split_once('\n')?;
    let from_here = header.starts_with(&format!("<!-- horch workspace={workspace} from="));
    let to_role = header.ends_with(&format!(" to={role} -->"));
    (from_here && to_role).then(|| text.to_string())
}

pub fn reference_line(message: &str, path: &Path) -> String {
    let flat: String = message
        .trim()
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let head = cut(&flat, HEAD);
    format!(
        "{head} ... [message truncated for delivery: {} chars in total. Read the full text in {}]",
        message.trim().chars().count(),
        path.display()
    )
}

fn cut(s: &str, max: usize) -> &str {
    let Some((end, _)) = s.char_indices().nth(max) else {
        return s;
    };
    let head = &s[..end];
    match head.rfind(' ') {
        Some(space) if space > max / 2 => head[..space].trim_end(),
        _ => head,
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn spool_dir_is_0700_and_file_0600() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let root = tempfile::tempdir().unwrap();
        let dir = spool_dir(root.path(), "w1");
        let path = spool(&dir, "w1", "opus-1", "orchestrator", "long report").unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&path), 0o600);
    }

    use super::*;

    #[cfg(unix)]
    #[test]
    fn only_the_addressed_role_reads_a_message_from_the_evidence_folder() {
        let root = tempfile::tempdir().unwrap();
        let kept = spool_evidence(root.path(), "t1", "w1", "dev-1", "auditor-1", "full text");
        let name = kept.unwrap().path;
        let name = name.file_name().unwrap().to_str().unwrap();
        let dirs = evidence_spool_dirs(root.path());
        assert_eq!(dirs.len(), 1);
        let read = |role| read_spooled(&dirs[0], "w1", role, name);
        assert_eq!(read("auditor-1").unwrap(), "full text");
        assert!(read("auditor-2").is_err());
    }

    #[test]
    fn ensure_tag_adds_a_missing_tag_and_keeps_a_present_one() {
        assert_eq!(ensure_tag("NOTE: x", "sonnet-1"), "[sonnet-1] NOTE: x");
        assert_eq!(
            ensure_tag("  [sonnet-1] NOTE: x", "sonnet-1"),
            "[sonnet-1] NOTE: x"
        );
        assert_eq!(
            ensure_tag("[opus-1] hi", "sonnet-1"),
            "[sonnet-1] [opus-1] hi"
        );
    }

    #[test]
    fn strip_done_prefix_removes_what_done_adds() {
        assert_eq!(
            strip_done_prefix("[opus-3] DONE: The report.", "opus-3"),
            "The report."
        );
        assert_eq!(
            strip_done_prefix("DONE: The report.", "opus-3"),
            "The report."
        );
        assert_eq!(
            strip_done_prefix("done:The report.", "opus-3"),
            "The report."
        );
        assert_eq!(
            strip_done_prefix("[opus-3] The report.", "opus-3"),
            "The report."
        );
        assert_eq!(strip_done_prefix("The report.", "opus-3"), "The report.");
        assert_eq!(
            strip_done_prefix("[opus-2] DONE: x", "opus-3"),
            "[opus-2] DONE: x"
        );
        assert_eq!(strip_done_prefix("DONE", "opus-3"), "DONE");
        assert_eq!(strip_done_prefix("ééé", "opus-3"), "ééé");
    }

    #[test]
    fn reference_line_keeps_the_tag_first_and_names_the_file() {
        let long = format!(
            "[sonnet-1] DONE: {}",
            "Brandon and nova were other authors. ".repeat(40)
        );
        let dir = tempfile::tempdir().unwrap();
        let path = spool(dir.path(), "w1", "sonnet-1", "orchestrator", &long).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().ends_with(&long));
        let line = reference_line(&long, &path);
        assert!(line.starts_with("[sonnet-1] DONE: Brandon"));
        assert!(line.ends_with(&format!("Read the full text in {}]", path.display())));
        assert!(line.contains(&format!("{} chars in total", long.trim().chars().count())));
        assert!(line.len() < MAX_INLINE);
        assert!(!line.contains('\n'));
    }

    #[test]
    fn r1_spool_dir_is_per_workspace() {
        let root = Path::new("/state");
        assert_eq!(spool_dir(root, "w16"), root.join("messages").join("w16"));
        assert_ne!(spool_dir(root, "w14"), spool_dir(root, "w16"));
        assert_eq!(
            spool_dir(root, "../w16"),
            root.join("messages").join("___w16")
        );
    }

    #[test]
    fn r1_spool_file_names_its_workspace_on_the_first_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = spool(dir.path(), "w16", "opus-1", "orchestrator", "[opus-1] hi").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "<!-- horch workspace=w16 from=opus-1 to=orchestrator -->\n[opus-1] hi"
        );
    }

    #[cfg(unix)]
    struct Spool {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
    }

    #[cfg(unix)]
    impl Spool {
        fn new() -> Spool {
            let tmp = tempfile::tempdir().unwrap();
            let dir = spool_dir(tmp.path(), "w1");
            crate::messaging::private::ensure_dir(&dir).unwrap();
            Spool { _tmp: tmp, dir }
        }

        fn add(&self, to: &str, text: &str) -> String {
            let path = spool(&self.dir, "w1", "skill-importer-1", to, text).unwrap();
            path.file_name().unwrap().to_str().unwrap().to_string()
        }

        fn raw(&self, name: &str, contents: &str) {
            std::fs::write(self.dir.join(name), contents).unwrap();
        }

        fn read(&self, name: &str) -> Result<String> {
            read_spooled(&self.dir, "w1", "intake-auditor-1", name)
        }

        fn refusal(&self, name: &str) -> String {
            match self.read(name) {
                Ok(text) => panic!("{name:?} was read: {text}"),
                Err(e) => format!("{e:#}"),
            }
        }

        fn assert_no_message(&self, name: &str) {
            let text = self.refusal(name);
            assert!(text.contains("no message"), "{name:?}: {text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_role_reads_the_text_of_its_own_spooled_message() {
        let s = Spool::new();
        let name = s.add("intake-auditor-1", "line 1\n\nline 3");
        assert_eq!(s.read(&name).unwrap(), "line 1\n\nline 3");
    }

    #[cfg(unix)]
    #[test]
    fn a_role_cannot_read_the_message_of_another_role() {
        let s = Spool::new();
        for other in ["intake-writer-1", "intake-auditor-10", "orchestrator"] {
            let name = s.add(other, "secret");
            s.assert_no_message(&name);
            let renamed = name.replace(other, "intake-auditor-1");
            std::fs::rename(s.dir.join(&name), s.dir.join(&renamed)).unwrap();
            s.assert_no_message(&renamed);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_role_cannot_give_a_path() {
        let s = Spool::new();
        let name = s.add("intake-auditor-1", "mine");
        let outside = s.dir.join("../out.md");
        std::fs::copy(s.dir.join(&name), &outside).unwrap();
        for bad in [
            "",
            ".",
            "..",
            "../out.md",
            "./out.md",
            "a/../../out.md",
            "..\\out.md",
            "out",
            ".md",
            "a b.md",
            "a\0.md",
        ] {
            let text = s.refusal(bad);
            assert!(
                text.contains("not the name of a message"),
                "{bad:?}: {text}"
            );
        }
        let absolute = outside.canonicalize().unwrap();
        assert!(s
            .refusal(absolute.to_str().unwrap())
            .contains("not the name of a message"));
        s.assert_no_message("20261130T000000Z-a-to-intake-auditor-1-00000000.md");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_a_folder_and_a_pipe_are_not_messages() {
        let s = Spool::new();
        let name = s.add("intake-auditor-1", "mine");
        std::os::unix::fs::symlink(s.dir.join(&name), s.dir.join("link.md")).unwrap();
        std::fs::create_dir(s.dir.join("folder.md")).unwrap();
        let pipe = std::process::Command::new("mkfifo")
            .arg(s.dir.join("pipe.md"))
            .status();
        assert!(pipe.unwrap().success());
        for bad in ["link.md", "folder.md", "pipe.md"] {
            s.assert_no_message(bad);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_without_the_header_of_this_workspace_and_role_is_not_a_message() {
        let s = Spool::new();
        s.raw("none.md", "text");
        s.raw(
            "ws.md",
            "<!-- horch workspace=w2 from=a to=intake-auditor-1 -->\nx",
        );
        s.raw(
            "second-line.md",
            "x\n<!-- horch workspace=w1 from=a to=intake-auditor-1 -->\nx",
        );
        for bad in ["none.md", "ws.md", "second-line.md"] {
            s.assert_no_message(bad);
        }
    }

    #[test]
    fn cut_respects_char_boundaries() {
        let s = "é".repeat(300);
        assert_eq!(cut(&s, HEAD).chars().count(), HEAD);
        assert_eq!(cut("short", HEAD), "short");
    }

    #[test]
    fn trf_03_a_tagged_line_carries_the_mail_id_in_its_tag() {
        assert_eq!(
            with_mail_id("[sonnet-1] NOTE: x", "sonnet-1", "0a1b2c3d"),
            "[sonnet-1 #0a1b2c3d] NOTE: x"
        );
        assert_eq!(
            with_mail_id("  [horch] DONE: y\nmore", "horch", "0a1b2c3d"),
            "[horch #0a1b2c3d] DONE: y\nmore"
        );
    }

    #[test]
    fn trf_03_an_untagged_line_gets_a_tag_with_the_mail_id() {
        assert_eq!(
            with_mail_id("the reviews are in", "horch", "0a1b2c3d"),
            "[horch #0a1b2c3d] the reviews are in"
        );
        assert_eq!(
            with_mail_id("[opus-1] hi", "sonnet-1", "0a1b2c3d"),
            "[sonnet-1 #0a1b2c3d] [opus-1] hi"
        );
    }

    #[cfg(unix)]
    struct LockedSpool {
        tmp: tempfile::TempDir,
        spool: PathBuf,
    }

    #[cfg(unix)]
    impl LockedSpool {
        fn new() -> LockedSpool {
            use std::os::unix::fs::PermissionsExt;
            let tmp = tempfile::tempdir().unwrap();
            let spool = tmp.path().join("messages");
            std::fs::create_dir(&spool).unwrap();
            std::fs::set_permissions(&spool, std::fs::Permissions::from_mode(0o500)).unwrap();
            LockedSpool { tmp, spool }
        }

        fn root(&self) -> &Path {
            self.tmp.path()
        }

        fn send(&self, to: &str, text: &str) -> PathBuf {
            spool_long(self.root(), "w1", "opus-1", to, text).unwrap()
        }
    }

    #[cfg(unix)]
    impl Drop for LockedSpool {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.spool, std::fs::Permissions::from_mode(0o700));
        }
    }

    #[test]
    fn a_writable_spool_keeps_the_long_message() {
        let tmp = tempfile::tempdir().unwrap();
        let path = spool_long(tmp.path(), "w1", "opus-1", "orchestrator", "long").unwrap();
        assert_eq!(path.parent(), Some(spool_dir(tmp.path(), "w1").as_path()));
    }

    #[cfg(unix)]
    #[test]
    fn a_spool_that_denies_the_write_moves_the_long_message_to_the_mail_folder() {
        let s = LockedSpool::new();
        let path = s.send("orchestrator", "[opus-1] the whole text");
        assert_eq!(
            path.parent(),
            Some(mail_spool_dir(s.root(), "w1").as_path())
        );
        assert!(path.starts_with(s.root().join("mail").join("w1")));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .ends_with("\n[opus-1] the whole text"));
    }

    #[test]
    fn a_spool_error_that_is_not_a_denied_write_is_not_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("messages"), "a file").unwrap();
        assert!(spool_long(tmp.path(), "w1", "opus-1", "orchestrator", "long").is_err());
        assert!(!mail_spool_dir(tmp.path(), "w1").exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_role_reads_a_message_from_the_spool_or_the_mail_folder() {
        let s = LockedSpool::new();
        let moved = s.send("intake-auditor-1", "from mail");
        let name = moved.file_name().unwrap().to_str().unwrap();
        assert_eq!(
            read_spooled_in(s.root(), "w1", "intake-auditor-1", name).unwrap(),
            "from mail"
        );
        assert!(read_spooled_in(s.root(), "w1", "intake-writer-1", name).is_err());
        let tmp = tempfile::tempdir().unwrap();
        let kept = spool_long(tmp.path(), "w1", "opus-1", "intake-auditor-1", "kept").unwrap();
        let name = kept.file_name().unwrap().to_str().unwrap();
        assert_eq!(
            read_spooled_in(tmp.path(), "w1", "intake-auditor-1", name).unwrap(),
            "kept"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_reference_to_a_message_in_the_mail_folder_expands_to_the_whole_text() {
        let s = LockedSpool::new();
        let long = format!("[opus-1] DONE: {}", "word ".repeat(200));
        let path = s.send("orchestrator", &long);
        let line = reference_line(&long, &path);
        assert_eq!(
            full_text(s.root(), "w1", "orchestrator", &line).as_deref(),
            Some(long.as_str())
        );
        assert_eq!(full_text(s.root(), "w1", "sonnet-1", &line), None);
        assert_eq!(full_text(s.root(), "w2", "orchestrator", &line), None);
        assert_eq!(
            full_text(s.root(), "w1", "orchestrator", "[opus-1] hi"),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_reference_to_the_spool_or_to_another_path_does_not_expand() {
        let tmp = tempfile::tempdir().unwrap();
        let long = format!("[opus-1] DONE: {}", "word ".repeat(200));
        let kept = spool_long(tmp.path(), "w1", "opus-1", "orchestrator", &long).unwrap();
        let line = reference_line(&long, &kept);
        assert_eq!(full_text(tmp.path(), "w1", "orchestrator", &line), None);
        let outside = tmp.path().join("out.md");
        std::fs::copy(&kept, &outside).unwrap();
        let line = reference_line(&long, &outside);
        assert_eq!(full_text(tmp.path(), "w1", "orchestrator", &line), None);
        let mail = mail_spool_dir(tmp.path(), "w1");
        let up = mail.join("..").join("..").join("..").join("out.md");
        let line = reference_line(&long, &up);
        assert_eq!(full_text(tmp.path(), "w1", "orchestrator", &line), None);
    }

    #[test]
    fn trf_03_a_line_that_carries_a_mail_id_keeps_it() {
        let line = "[sonnet-1 #0a1b2c3d] NOTE: x";
        assert_eq!(with_mail_id(line, "sonnet-1", "ffffffff"), line);
    }
}
