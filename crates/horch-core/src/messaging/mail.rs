use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::messaging::{file_safe, private};
use crate::runtime::RuntimeContext;
use crate::taskledger::model::EventKind;

const ACK_RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const PUSHED: &str = "pushed";
const MISSED: &str = "missed";
const REDELIVERED: &str = "redelivered";
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static KEY: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn keyed<T>(key: &str, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            KEY.with(|k| *k.borrow_mut() = previous);
        }
    }
    let _restore = Restore(KEY.with(|k| k.replace(Some(key.to_string()))));
    f()
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct Id(String);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Enqueued {
    pub id: Id,
    pub already_published: bool,
}

impl Id {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn short(&self) -> String {
        let hash = self.0.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        format!("{hash:08x}")
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Message {
    pub id: Id,
    pub from: String,
    pub text: String,
    pub created_at: SystemTime,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub closes_on: Vec<String>,
    #[serde(skip)]
    pub first_push: bool,
    #[serde(skip)]
    pub redelivered: bool,
}

impl Message {
    pub fn line(&self) -> String {
        crate::messaging::message::with_mail_id(&self.text, &self.from, &self.id.short())
    }
}

#[derive(Clone, Debug)]
pub struct Mail {
    dir: PathBuf,
}

impl Mail {
    pub fn under(state_root: &Path, workspace: &str) -> Self {
        Self {
            dir: state_root.join("mail").join(file_safe(workspace)),
        }
    }

    pub fn to_role(state_root: &Path, workspace: &str, role: &str) -> Self {
        Self {
            dir: Self::under(state_root, workspace)
                .dir
                .join("roles")
                .join(file_safe(role)),
        }
    }

    pub fn for_role(state_root: &Path, workspace: &str, role: &str) -> Self {
        if role == "orchestrator" {
            Self::under(state_root, workspace)
        } else {
            Self::to_role(state_root, workspace, role)
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn ensure_dir(&self) -> Result<()> {
        private::ensure_dir(&self.dir)
    }

    pub fn courier_lock_path(&self) -> PathBuf {
        self.dir.join("courier.lock")
    }

    pub fn lock_courier(&self) -> Result<Option<File>> {
        let path = self.courier_lock_path();
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(error) => Err(error).with_context(|| format!("locking {}", path.display())),
        }
    }

    pub fn roles(&self) -> Result<Vec<(String, Mail)>> {
        let Some(entries) = read_dir_if_exists(&self.dir.join("roles"))? else {
            return Ok(Vec::new());
        };
        let mut roles = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            if let Some(role) = entry.file_name().to_str() {
                roles.push((role.to_string(), Mail { dir: entry.path() }));
            }
        }
        roles.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(roles)
    }

    pub fn ack_all(&self) -> Result<usize> {
        let pending = self.pending()?;
        for message in &pending {
            self.ack(&message.id)?;
        }
        Ok(pending.len())
    }

    pub fn enqueue(&self, from: &str, text: &str) -> Result<Id> {
        self.enqueue_with_questions(from, text, text)
    }

    pub fn enqueue_with_questions(&self, from: &str, text: &str, original: &str) -> Result<Id> {
        self.enqueue_once(from, text, original).map(|e| e.id)
    }

    pub fn enqueue_once(&self, from: &str, text: &str, original: &str) -> Result<Enqueued> {
        let key = KEY.with(|k| k.borrow_mut().take());
        self.enqueue_inner(key.as_deref(), from, text, original)
    }

    #[cfg(test)]
    pub(crate) fn enqueue_with_key(
        &self,
        key: &str,
        from: &str,
        text: &str,
        original: &str,
    ) -> Result<Enqueued> {
        self.enqueue_inner(Some(key), from, text, original)
    }

    fn enqueue_inner(
        &self,
        key: Option<&str>,
        from: &str,
        text: &str,
        original: &str,
    ) -> Result<Enqueued> {
        let (text, original) = if from == HORCH && !names_horch_command(original) {
            (horch_line(text), horch_line(original))
        } else {
            (text.to_string(), original.to_string())
        };
        let (text, original) = (text.as_str(), original.as_str());
        let pending = self.dir.join("pending");
        self.ensure_dir()?;
        private::ensure_dir(&pending)?;
        if let Err(error) = self.prune_acked().and_then(|()| self.prune_keys()) {
            eprintln!("horch: pruning acked mail: {error:#}");
        }

        let created_at = crate::clock::now().into();
        let id = match key {
            None => next_id(created_at),
            Some(key) => match self.claim_key(key, created_at)? {
                Claim::Published(id) => {
                    return Ok(Enqueued {
                        id,
                        already_published: true,
                    })
                }
                Claim::Publish(id) => id,
            },
        };
        let message = Message {
            id: id.clone(),
            from: from.to_string(),
            text: text.to_string(),
            created_at,
            closes_on: Vec::new(),
            first_push: false,
            redelivered: false,
        };
        let final_path = pending.join(format!("{}.json", id.0));
        let temp_path = pending.join(format!(".{}.json.tmp", id.0));
        write_temp(
            &temp_path,
            &serde_json::to_vec(&message).context("serializing mail")?,
        )?;
        let question_path = question_in(original, message)
            .map(|question| self.publish_question(&id, &question))
            .transpose()?;
        publish_pending(&temp_path, &final_path, question_path.as_deref())?;
        Ok(Enqueued {
            id,
            already_published: false,
        })
    }

    fn claim_key(&self, key: &str, created_at: SystemTime) -> Result<Claim> {
        let dir = self.dir.join("keys");
        private::ensure_dir(&dir)?;
        let name = key_file(key);
        let path = dir.join(&name);
        let named = read_key(&path).with_context(|| {
            format!(
                "horch cannot tell if it sent this message before. To send it again, remove the file {}",
                path.display()
            )
        })?;
        if let Some(id) = named {
            if self.kept(&id)?.is_some() {
                return Ok(Claim::Published(id));
            }
            let pending = self.dir.join("pending").join(format!(".{}.json.tmp", id.0));
            let question = self.dir.join("questions").join(format!(".{}.tmp", id.0));
            for temp in [pending, question] {
                if_exists(std::fs::remove_file(&temp))
                    .with_context(|| format!("removing {}", temp.display()))?;
            }
            return Ok(Claim::Publish(id));
        }
        let id = next_id(created_at);
        let temp = dir.join(format!(".{name}.tmp"));
        if_exists(std::fs::remove_file(&temp))
            .with_context(|| format!("removing {}", temp.display()))?;
        write_temp(&temp, id.0.as_bytes())?;
        std::fs::rename(&temp, &path)
            .with_context(|| format!("moving {} to {}", temp.display(), path.display()))?;
        Ok(Claim::Publish(id))
    }

    pub fn of_key(&self, key: &str) -> Result<Option<Kept>> {
        let path = self.dir.join("keys").join(key_file(key));
        let named = if_exists(std::fs::read_to_string(&path))
            .with_context(|| format!("reading {}", path.display()))?;
        match named.as_deref().and_then(id_in_key) {
            Some(id) => self.kept(&id),
            None => Ok(None),
        }
    }

    pub fn is_unread(&self, id: &Id) -> bool {
        self.holds("pending", id).unwrap_or(false)
    }

    fn holds(&self, dir: &str, id: &Id) -> Result<bool> {
        let path = self.dir.join(dir).join(format!("{}.json", id.0));
        path.try_exists()
            .with_context(|| format!("looking for {}", path.display()))
    }

    fn kept(&self, id: &Id) -> Result<Option<Kept>> {
        if self.holds("pending", id)? {
            return Ok(Some(Kept::Unread(id.clone())));
        }
        let is_read = self.holds("acked", id)?;
        Ok(is_read.then(|| Kept::Read(id.clone())))
    }

    pub fn put_question(&self, key: &str, text: &str, created_at: SystemTime) -> Result<bool> {
        if !valid_id(key) {
            bail!("'{key}' is no question id");
        }
        let id = Id(key.to_string());
        let message = Message {
            id: id.clone(),
            from: HORCH.to_string(),
            text: String::new(),
            created_at,
            closes_on: Vec::new(),
            first_push: false,
            redelivered: false,
        };
        let Some(question) = question_in(text, message) else {
            return Ok(false);
        };
        self.ensure_dir()?;
        self.publish_question(&id, &question)?;
        Ok(true)
    }

    pub fn drop_question(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            bail!("'{id}' is no question id");
        }
        let path = self.dir.join("questions").join(format!("{id}.json"));
        if_exists(std::fs::remove_file(&path))
            .with_context(|| format!("removing {}", path.display()))?;
        Ok(())
    }

    fn publish_question(&self, id: &Id, question: &Message) -> Result<PathBuf> {
        let dir = self.dir.join("questions");
        private::ensure_dir(&dir)?;
        let path = dir.join(format!("{}.json", id.0));
        let temporary = dir.join(format!(".{}.tmp", id.0));
        write_temp(&temporary, &serde_json::to_vec(question)?)?;
        std::fs::rename(&temporary, &path)?;
        Ok(path)
    }

    pub fn open_questions(&self) -> Result<Vec<Message>> {
        let dir = self.dir.join("questions");
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let now: SystemTime = crate::clock::now().into();
        let mut out = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let file = match File::open(&path) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            let message: Message = serde_json::from_reader(file)?;
            if now
                .duration_since(message.created_at)
                .is_ok_and(|age| age > ACK_RETENTION)
            {
                match std::fs::remove_file(path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
                continue;
            }
            let answered = self.answered_at(&message.from);
            if answered.is_none_or(|at| at < message.created_at) {
                out.push(message);
            }
        }
        out.sort_by_key(|m| m.created_at);
        Ok(out)
    }

    fn answer_path(&self, role: &str) -> PathBuf {
        self.dir
            .join("answers")
            .join(format!("{}.json", file_safe(role)))
    }

    pub fn find_question(&self, key: &str) -> Result<Option<Message>> {
        let key = key.trim().trim_start_matches('#');
        Ok(self
            .open_questions()?
            .into_iter()
            .find(|q| q.id.short() == key || q.id.0 == key))
    }

    pub fn close_question(&self, key: &str) -> Result<Option<Message>> {
        let Some(question) = self.find_question(key)? else {
            return Ok(None);
        };
        self.drop_question(&question.id.0)?;
        Ok(Some(question))
    }

    fn answered_at(&self, role: &str) -> Option<SystemTime> {
        let earlier: Option<SystemTime> = std::fs::read(self.answer_path(role))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let newest = answer_markers(&self.answers_dir(role))
            .into_iter()
            .map(|(at, _)| at)
            .max();
        earlier.max(newest)
    }

    fn answers_dir(&self, role: &str) -> PathBuf {
        self.dir.join("answers").join(file_safe(role))
    }

    pub fn set_login_required(&self, required: bool) -> Result<bool> {
        self.ensure_dir()?;
        let path = self.dir.join("login-required");
        if required {
            return match private::create_new(&path) {
                Ok(_) => Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
                Err(e) => Err(e.into()),
            };
        }
        match std::fs::remove_file(path) {
            Ok(()) => Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub fn login_required(&self) -> bool {
        self.dir.join("login-required").exists()
    }

    pub fn pending(&self) -> Result<Vec<Message>> {
        private::check(&self.dir)?;
        let mut messages = read_pending(&self.pending_paths()?)?;
        self.note_deliveries(&mut messages);
        Ok(messages)
    }

    pub fn readable_pending(&self) -> Result<(Vec<Message>, Vec<UnreadMail>)> {
        private::check(&self.dir)?;
        let mut messages = Vec::new();
        let mut unread = Vec::new();
        for path in self.pending_paths()? {
            match read_message(&path) {
                Ok(message) => messages.extend(message),
                Err(cause) => unread.push(self.set_aside_if_damaged(path, cause)),
            }
        }
        self.note_deliveries(&mut messages);
        Ok((messages, unread))
    }

    fn set_aside_if_damaged(&self, path: PathBuf, cause: anyhow::Error) -> UnreadMail {
        let is_damaged = !cause.chain().any(|e| e.is::<std::io::Error>());
        let kept = path
            .file_name()
            .filter(|_| is_damaged)
            .map(|name| self.dir.join("damaged").join(name));
        let was_moved = kept.as_ref().is_some_and(|kept| {
            private::ensure_dir(&self.dir.join("damaged")).is_ok()
                && std::fs::rename(&path, kept).is_ok()
        });
        UnreadMail {
            path: kept.filter(|_| was_moved).unwrap_or(path),
            cause,
        }
    }

    fn note_deliveries(&self, messages: &mut [Message]) {
        for message in messages {
            message.first_push = self.marker(PUSHED, &message.id).exists();
            message.redelivered = self.marker(REDELIVERED, &message.id).exists();
        }
    }

    pub fn mark_pushed(&self, id: &Id) -> Result<()> {
        self.mark(PUSHED, id)
    }

    pub fn mark_missed(&self, id: &Id) -> Result<()> {
        self.mark(MISSED, id)
    }

    pub fn mark_redelivered(&self, id: &Id) -> Result<()> {
        self.mark(REDELIVERED, id)
    }

    fn missed(&self) -> Result<Vec<Id>> {
        let paths = self.pending_paths()?;
        let ids = paths
            .iter()
            .filter_map(|path| id_in_key(path.file_stem()?.to_str()?));
        Ok(ids.filter(|id| self.marker(MISSED, id).exists()).collect())
    }

    fn mark(&self, kind: &str, id: &Id) -> Result<()> {
        if !valid_id(&id.0) {
            bail!("invalid mail id");
        }
        let marker = self.marker(kind, id);
        private::ensure_dir(marker.parent().expect("the marker has a dir"))?;
        std::fs::write(&marker, b"").with_context(|| format!("writing {}", marker.display()))
    }

    fn marker(&self, kind: &str, id: &Id) -> PathBuf {
        self.dir.join(kind).join(&id.0)
    }

    fn pending_paths(&self) -> Result<Vec<PathBuf>> {
        let Some(entries) = read_dir_if_exists(&self.dir.join("pending"))? else {
            return Ok(Vec::new());
        };
        let mut paths = entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        paths.retain(|path| path.extension().is_some_and(|ext| ext == "json"));
        paths.sort();
        Ok(paths)
    }

    pub fn ack(&self, id: &Id) -> Result<()> {
        if !valid_id(&id.0) {
            bail!("invalid mail id");
        }
        let pending = self.dir.join("pending").join(format!("{}.json", id.0));
        let acked_dir = self.dir.join("acked");
        private::ensure_dir(&acked_dir)?;
        let acked = acked_dir.join(format!("{}.json", id.0));
        for kind in [PUSHED, MISSED, REDELIVERED] {
            let _ = std::fs::remove_file(self.marker(kind, id));
        }
        match std::fs::rename(&pending, &acked) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error)
                .with_context(|| format!("moving {} to {}", pending.display(), acked.display())),
        }
    }

    fn prune_acked(&self) -> Result<()> {
        let Some(entries) = read_dir_if_exists(&self.dir.join("acked"))? else {
            return Ok(());
        };
        self.prune_paths(entries.map(|entry| entry.map(|entry| entry.path())))
    }

    fn prune_keys(&self) -> Result<()> {
        let Some(entries) = read_dir_if_exists(&self.dir.join("keys"))? else {
            return Ok(());
        };
        let paths = entries.map(|entry| entry.map(|entry| entry.path()));
        self.prune_paths(paths.filter(|path| match path {
            Ok(path) => self.is_spent_key(path),
            Err(_) => true,
        }))
    }

    fn is_spent_key(&self, path: &Path) -> bool {
        let is_unfinished = path
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
        if is_unfinished {
            return true;
        }
        let is_pending = read_key(path).and_then(|id| match id {
            Some(id) => self.holds("pending", &id),
            None => Ok(false),
        });
        match is_pending {
            Ok(is_pending) => !is_pending,
            Err(e) => {
                let warning = format!(
                    "horch: kept the mail key {}: {e:#}. It stops a second copy of 1 message. \
                     If you do not expect that message again, remove the file",
                    path.display()
                );
                crate::fsx::warn_once_per_file(path, &warning);
                false
            }
        }
    }

    fn prune_paths(&self, paths: impl IntoIterator<Item = std::io::Result<PathBuf>>) -> Result<()> {
        let now = SystemTime::now();
        for path in paths {
            match path {
                Ok(path) => remove_if_expired(&path, now)?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error).context("reading an acked mail entry"),
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct UnreadMail {
    pub path: PathBuf,
    pub cause: anyhow::Error,
}

enum Claim {
    Published(Id),
    Publish(Id),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Kept {
    Unread(Id),
    Read(Id),
}

impl Kept {
    pub fn id(&self) -> &Id {
        match self {
            Kept::Unread(id) | Kept::Read(id) => id,
        }
    }
}

fn question_in(original: &str, message: Message) -> Option<Message> {
    let text = question_lines(original, &message.from);
    if text.is_empty() {
        return None;
    }
    let mut closes_on = Vec::new();
    if message.from == HORCH {
        closes_on = closing_actions(&text);
        if closes_on.is_empty() {
            return None;
        }
    }
    Some(Message {
        text,
        closes_on,
        ..message
    })
}

fn key_file(key: &str) -> String {
    Sha256::digest(key.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn read_key(path: &Path) -> Result<Option<Id>> {
    let named = if_exists(std::fs::read_to_string(path))
        .with_context(|| format!("reading {}", path.display()))?;
    named
        .map(|text| id_in_key(&text).with_context(|| format!("no mail id in {}", path.display())))
        .transpose()
}

fn id_in_key(text: &str) -> Option<Id> {
    let id = text.trim();
    (!id.is_empty() && valid_id(id)).then(|| Id(id.to_string()))
}

fn valid_id(id: &str) -> bool {
    id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn if_exists<T>(result: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_dir_if_exists(dir: &Path) -> Result<Option<std::fs::ReadDir>> {
    if_exists(std::fs::read_dir(dir)).with_context(|| format!("reading {}", dir.display()))
}

fn remove_if_expired(path: &Path, now: SystemTime) -> Result<()> {
    let metadata = if_exists(path.metadata().and_then(|metadata| metadata.modified()))
        .with_context(|| format!("reading metadata for {}", path.display()))?;
    let expired = metadata.is_some_and(|modified| {
        now.duration_since(modified)
            .is_ok_and(|age| age > ACK_RETENTION)
    });
    if expired {
        if_exists(std::fs::remove_file(path))
            .with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(())
}

fn publish_pending(temp: &Path, published: &Path, question: Option<&Path>) -> Result<()> {
    std::fs::rename(temp, published)
        .with_context(|| format!("moving {} to {}", temp.display(), published.display()))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(temp);
            question.map(std::fs::remove_file);
        })
}

fn write_temp(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file =
        private::create_new(path).with_context(|| format!("creating {}", path.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .with_context(|| format!("writing {}", path.display()))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(path);
        })
}

fn question_lines(original: &str, from: &str) -> String {
    let prefix = format!("[{from}]");
    original
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            let line = line.strip_prefix(&prefix).unwrap_or(line).trim_start();
            QUESTION_WORDS.iter().any(|k| tagged(line, k).is_some())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const QUESTION_WORDS: [&str; 2] = ["QUESTION", "BLOCKED"];

pub fn event_kind(from: &str, text: &str) -> EventKind {
    let asked = question_lines(text, from);
    if from == HORCH && closing_actions(&asked).is_empty() {
        return EventKind::Note;
    }
    let tag = format!("[{from}]");
    let first = asked.lines().next().unwrap_or_default().trim_start();
    let first = first.strip_prefix(&tag).unwrap_or(first).trim_start();
    match QUESTION_WORDS.map(|word| tagged(first, word).is_some()) {
        [true, _] => EventKind::Question,
        [_, true] => EventKind::Blocked,
        _ => EventKind::Note,
    }
}

fn tagged<'a>(words: &'a str, keyword: &str) -> Option<(Option<&'a str>, &'a str)> {
    let rest = words.strip_prefix(keyword)?;
    if let Some(after) = rest.strip_prefix(':') {
        return Some((None, after));
    }
    let (task, after) = rest
        .strip_prefix(char::is_whitespace)?
        .trim_start()
        .split_once(':')?;
    let digits = task.strip_prefix("T-")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some((Some(task), after))
}

const HORCH: &str = "horch";

fn closing_actions(text: &str) -> Vec<String> {
    ledger_actions(text)
        .into_iter()
        .filter(|a| {
            a.split_once(' ')
                .and_then(|(verb, _)| crate::taskledger::workers::closing_event(verb))
                .is_some()
        })
        .collect()
}

fn names_horch_command(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.windows(2).any(|w| {
        w[0].trim_start_matches(|c: char| !c.is_ascii_alphanumeric()) == "horch"
            && w[1].starts_with(|c: char| c.is_ascii_lowercase())
            && w[1]
                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'-')
    })
}

pub fn horch_line(text: &str) -> String {
    if names_horch_command(text) {
        return text.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let body = line.trim_start();
        let lead = &line[..line.len() - body.len()];
        let (tag, rest) = match body
            .strip_prefix("[horch")
            .and_then(|r| r.find(']').map(|i| i + 7))
        {
            Some(end) => body.split_at(end),
            None => ("", body),
        };
        let gap = &rest[..rest.len() - rest.trim_start().len()];
        let words = rest.trim_start();
        let note = QUESTION_WORDS
            .iter()
            .find_map(|k| tagged(words, k))
            .map(|(task, after)| match task {
                None => format!("{lead}{tag}{gap}NOTE:{after}"),
                Some(task) => format!("{lead}{tag}{gap}NOTE: {task}{after}"),
            });
        out.push(note.unwrap_or_else(|| line.to_string()));
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

pub fn ledger_actions(text: &str) -> Vec<String> {
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-'))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for w in words.windows(4) {
        let task = w[3].strip_prefix("T-").unwrap_or("");
        let named = w[0] == "horch"
            && w[1] == "ledger"
            && !w[2].is_empty()
            && !task.is_empty()
            && task.bytes().all(|b| b.is_ascii_digit());
        let action = format!("{} {}", w[2], w[3]);
        if named && !out.contains(&action) {
            out.push(action);
        }
    }
    out
}

fn read_pending(paths: &[PathBuf]) -> Result<Vec<Message>> {
    paths
        .iter()
        .filter_map(|path| read_message(path).transpose())
        .collect()
}

fn read_message(path: &Path) -> Result<Option<Message>> {
    let Some(json) =
        if_exists(std::fs::read(path)).with_context(|| format!("reading {}", path.display()))?
    else {
        return Ok(None);
    };
    let message: Message =
        serde_json::from_slice(&json).with_context(|| format!("parsing {}", path.display()))?;
    let file_id = path.file_stem().and_then(|stem| stem.to_str());
    if file_id != Some(message.id.0.as_str()) {
        bail!("mail id does not match {}", path.display());
    }
    Ok(Some(message))
}

fn answer_markers(dir: &Path) -> Vec<(SystemTime, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?;
            if !name.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let nanos: u128 = name.parse().ok()?;
            let at = SystemTime::UNIX_EPOCH.checked_add(Duration::new(
                (nanos / 1_000_000_000) as u64,
                (nanos % 1_000_000_000) as u32,
            ))?;
            Some((at, path))
        })
        .collect()
}

const MISSED_POLL: Duration = Duration::from_secs(5);

pub struct MissedMailWatch {
    end: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

pub fn watch_missed(ctx: &RuntimeContext, workspace: &str) -> MissedMailWatch {
    let (end, ended) = mpsc::channel();
    let mut watched = MissedMail {
        ctx: ctx.clone(),
        workspace: workspace.to_string(),
        handed_over: HashSet::new(),
    };
    let thread = std::thread::spawn(move || {
        while ended.recv_timeout(MISSED_POLL) == Err(RecvTimeoutError::Timeout) {
            if !watched.has_courier() {
                watched.hand_over();
            }
        }
        watched.hand_over();
    });
    MissedMailWatch {
        end: Some(end),
        thread: Some(thread),
    }
}

impl Drop for MissedMailWatch {
    fn drop(&mut self) {
        drop(self.end.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct MissedMail {
    ctx: RuntimeContext,
    workspace: String,
    handed_over: HashSet<Id>,
}

impl MissedMail {
    fn has_courier(&self) -> bool {
        has_courier(&Mail::under(&self.ctx.paths.state_root, &self.workspace))
    }

    fn hand_over(&mut self) {
        if let Err(error) = self.try_hand_over() {
            eprintln!("horch worker: mail that was not delivered waits: {error:#}");
        }
    }

    fn try_hand_over(&mut self) -> Result<()> {
        let mut missed = self.missed()?;
        missed.retain(|id| !self.handed_over.contains(id));
        if !missed.is_empty() {
            spawn_courier(&self.ctx, &self.workspace)?;
            self.handed_over.extend(missed);
        }
        Ok(())
    }

    fn missed(&self) -> Result<Vec<Id>> {
        let mail = Mail::under(&self.ctx.paths.state_root, &self.workspace);
        let mut missed = mail.missed()?;
        for (_, of_role) in mail.roles()? {
            missed.extend(of_role.missed()?);
        }
        Ok(missed)
    }
}

pub fn start_courier(ctx: &RuntimeContext, workspace: &str) -> Result<()> {
    if has_courier(&Mail::under(&ctx.paths.state_root, workspace)) {
        return Ok(());
    }
    spawn_courier(ctx, workspace)
}

fn has_courier(mail: &Mail) -> bool {
    matches!(mail.lock_courier(), Ok(None))
}

fn spawn_courier(ctx: &RuntimeContext, workspace: &str) -> Result<()> {
    let Some(exe) = ctx.bins.current_exe.clone() else {
        bail!("the mail courier cannot start: the horch binary path is unknown");
    };
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(["mail", "courier", "--workspace", workspace])
        .env("HORCH_STATE_DIR", &ctx.paths.state_root)
        .envs(ctx.bins.overrides.env_pairs())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(ledger) = &ctx.paths.ledger_override {
        cmd.env("HORCH_LEDGER_DB", ledger);
    }
    crate::runtime::process::spawn_unattended(&mut cmd)
        .with_context(|| format!("starting the mail courier {}", exe.display()))?;
    Ok(())
}

const REDELIVERY_GAPS: [u64; 6] = [30, 60, 120, 240, 300, 300];
pub const REDELIVERY_LIMIT: usize = REDELIVERY_GAPS.len();

pub fn redelivery_offset(attempt: usize) -> Option<Duration> {
    if attempt == 0 {
        return None;
    }
    let early: u64 = REDELIVERY_GAPS.iter().take(attempt).sum();
    let late = u64::try_from(attempt.saturating_sub(REDELIVERY_GAPS.len()))
        .ok()?
        .checked_mul(300)?;
    Some(Duration::from_secs(early.checked_add(late)?))
}

pub const DIGEST_FIRST: Duration = Duration::from_secs(5 * 60);
pub const DIGEST_GAP: Duration = Duration::from_secs(15 * 60);

pub fn is_note(text: &str) -> bool {
    text.strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
        .is_some_and(|(_, body)| body.starts_with("NOTE:"))
}

fn keyword(text: &str) -> Option<&str> {
    let (_, body) = text.strip_prefix('[')?.split_once("] ")?;
    let (word, _) = body.split_once(':')?;
    (!word.is_empty() && word.bytes().all(|b| b.is_ascii_uppercase())).then_some(word)
}

pub fn digest_line(messages: &[Message]) -> String {
    let senders: Vec<String> = messages
        .iter()
        .map(|m| match keyword(&m.text) {
            Some(word) => format!("{} {word}", m.from),
            None => m.from.clone(),
        })
        .collect();
    let noun = if messages.len() == 1 {
        "message"
    } else {
        "messages"
    };
    format!(
        "[horch] NOTE: {} unread {noun} ({}). Run horch inbox.",
        messages.len(),
        senders.join(", ")
    )
}

const LOGIN_NOTICES: [&str; 3] = [
    "Please run /login",
    "Session expired. Please run /login",
    "Your session has expired. Please run /login",
];
const MESSAGE_MARKS: [char; 3] = ['\u{23fa}', '\u{25cf}', '\u{23bf}'];

pub fn needs_login(screen: &str) -> bool {
    let newest_message = screen
        .lines()
        .rev()
        .find_map(|line| line.trim_start().strip_prefix(MESSAGE_MARKS));
    match newest_message {
        Some(first_line) => is_login_notice(first_line),
        None => screen.lines().any(is_login_notice),
    }
}

fn is_login_notice(line: &str) -> bool {
    line.split(" \u{b7} ").any(|part| {
        LOGIN_NOTICES
            .iter()
            .any(|notice| part.trim_start().starts_with(notice))
    })
}

pub fn redelivery_due(created_at: SystemTime, attempt: usize) -> Option<SystemTime> {
    created_at.checked_add(redelivery_offset(attempt)?)
}

fn next_id(created_at: SystemTime) -> Id {
    let counter = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    mail_id(created_at, SystemTime::now(), std::process::id(), counter)
}

fn mail_id(created_at: SystemTime, enqueued_at: SystemTime, pid: u32, counter: u64) -> Id {
    let since = |at: SystemTime| {
        at.duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
    };
    let millis = since(created_at).as_millis();
    let nanos = since(enqueued_at).as_nanos();
    Id(format!("{millis:013}-{nanos:020}-{pid}-{counter}"))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs::File;
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn enqueue_lists_oldest_first_and_ack_moves_the_message() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");

        let first = mail.enqueue("sonnet-1", "first").unwrap();
        let second = mail.enqueue("opus-1", "second").unwrap();

        let pending = mail.pending().unwrap();
        assert_eq!(
            pending
                .iter()
                .map(|message| message.text.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(pending[0].id, first);
        assert_eq!(pending[1].id, second);

        mail.ack(&first).unwrap();
        assert_eq!(mail.pending().unwrap().len(), 1);
        assert!(mail
            .dir
            .join("acked")
            .join(format!("{}.json", first.0))
            .is_file());
    }

    #[test]
    fn a_message_acked_between_the_listing_and_the_read_is_skipped() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let first = mail.enqueue("sonnet-1", "first").unwrap();
        let second = mail.enqueue("opus-1", "second").unwrap();

        let listed = mail.pending_paths().unwrap();
        mail.ack(&first).unwrap();
        let pending = read_pending(&listed).unwrap();

        assert_eq!(pending.iter().map(|m| &m.id).collect::<Vec<_>>(), [&second]);
    }

    #[test]
    fn concurrent_enqueue_produces_unique_ids() {
        let root = tempfile::tempdir().unwrap();
        let mail = Arc::new(Mail::under(root.path(), "w1"));
        let threads: Vec<_> = (0..2)
            .map(|thread| {
                let mail = Arc::clone(&mail);
                std::thread::spawn(move || {
                    (0..50)
                        .map(|message| mail.enqueue("worker", &format!("{thread}-{message}")))
                        .collect::<Result<Vec<_>>>()
                })
            })
            .collect();

        let ids: Vec<_> = threads
            .into_iter()
            .flat_map(|thread| thread.join().unwrap().unwrap())
            .collect();
        assert_eq!(ids.len(), 100);
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 100);
        assert_eq!(mail.pending().unwrap().len(), 100);
    }

    #[test]
    fn ack_of_a_missing_message_succeeds() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");

        mail.ack(&Id("missing".to_string())).unwrap();
    }

    #[test]
    fn enqueue_prunes_acked_files_older_than_seven_days() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let acked = mail.dir.join("acked");
        std::fs::create_dir_all(&acked).unwrap();
        let old = acked.join("old.json");
        let recent = acked.join("recent.json");
        File::create(&old).unwrap();
        File::create(&recent).unwrap();
        File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60))
            .unwrap();

        mail.enqueue("worker", "message").unwrap();

        assert!(!old.exists());
        assert!(recent.exists());
    }

    fn plant_old_acked(mail: &Mail, count: usize) {
        let acked = mail.dir.join("acked");
        std::fs::create_dir_all(&acked).unwrap();
        let old = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
        for n in 0..count {
            let file = File::create(acked.join(format!("old-{n}.json"))).unwrap();
            file.set_modified(old).unwrap();
        }
    }

    #[test]
    fn concurrent_enqueues_that_prune_the_same_acked_files_lose_no_message() {
        for round in 0..20 {
            let root = tempfile::tempdir().unwrap();
            let mail = Arc::new(Mail::under(root.path(), "w1"));
            plant_old_acked(&mail, 200);
            let barrier = Arc::new(std::sync::Barrier::new(2));
            let threads: Vec<_> = (0..2)
                .map(|thread| {
                    let mail = Arc::clone(&mail);
                    let barrier = Arc::clone(&barrier);
                    std::thread::spawn(move || {
                        barrier.wait();
                        mail.enqueue("worker", &format!("{round}-{thread}"))
                    })
                })
                .collect();
            for thread in threads {
                thread.join().unwrap().unwrap();
            }
            assert_eq!(mail.pending().unwrap().len(), 2, "round {round}");
            assert_eq!(
                std::fs::read_dir(mail.dir.join("acked")).unwrap().count(),
                0
            );
        }
    }

    #[test]
    fn an_acked_file_removed_before_its_metadata_is_read_is_skipped() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        plant_old_acked(&mail, 1);
        let gone = mail.dir.join("acked").join("gone.json");

        mail.prune_paths(vec![Ok(gone), Ok(mail.dir.join("acked/old-0.json"))])
            .unwrap();

        assert!(!mail.dir.join("acked/old-0.json").exists());
        mail.enqueue("worker", "message").unwrap();
        assert_eq!(mail.pending().unwrap().len(), 1);
    }

    #[test]
    fn an_unreadable_acked_dir_does_not_block_enqueue() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        std::fs::create_dir_all(&mail.dir).unwrap();
        std::fs::write(mail.dir.join("acked"), b"").unwrap();

        mail.enqueue("worker", "message").unwrap();

        let pending = mail.pending().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].text, "message");
    }

    #[test]
    fn role_mail_is_separate_from_orchestrator_mail_and_listed_by_role() {
        let root = tempfile::tempdir().unwrap();
        let orchestrator = Mail::under(root.path(), "w1");
        let worker = Mail::to_role(root.path(), "w1", "opus-1");
        orchestrator.enqueue("opus-1", "report").unwrap();
        worker.enqueue("horch", "reviews in").unwrap();
        worker.enqueue("horch", "reviews in again").unwrap();

        assert_eq!(orchestrator.pending().unwrap().len(), 1);
        let roles = orchestrator.roles().unwrap();
        assert_eq!(roles.len(), 1);
        assert_eq!(roles[0].0, "opus-1");
        assert_eq!(roles[0].1.pending().unwrap().len(), 2);

        assert_eq!(worker.ack_all().unwrap(), 2);
        assert!(worker.pending().unwrap().is_empty());
        assert_eq!(orchestrator.pending().unwrap().len(), 1);
    }

    #[test]
    fn a_courier_starts_only_when_no_other_courier_holds_the_workspace() {
        use crate::runtime::{MapEnv, RuntimeContext};
        let root = tempfile::tempdir().unwrap();
        let env = MapEnv {
            exe: Some("/nonexistent/horch".into()),
            ..MapEnv::new("/").with("HORCH_STATE_DIR", root.path().to_str().unwrap())
        };
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("worker", "DONE: the first line").unwrap();

        let running = mail.lock_courier().unwrap().unwrap();
        start_courier(&ctx, "w1").unwrap();

        running.unlock().unwrap();
        assert!(start_courier(&ctx, "w1").is_err());
    }

    fn missed_mail_with_horch_at(root: &Path, exe: &str) -> MissedMail {
        use crate::runtime::MapEnv;
        let env = MapEnv {
            exe: Some(exe.into()),
            ..MapEnv::new("/").with("HORCH_STATE_DIR", root.to_str().unwrap())
        };
        MissedMail {
            ctx: RuntimeContext::from_env(&env).unwrap(),
            workspace: "w1".into(),
            handed_over: HashSet::new(),
        }
    }

    #[test]
    fn only_unread_mail_whose_push_failed_gets_a_courier() {
        let root = tempfile::tempdir().unwrap();
        let mut watched = missed_mail_with_horch_at(root.path(), "/nonexistent/horch");
        for role in ["orchestrator", "sonnet-1"] {
            let mail = Mail::for_role(root.path(), "w1", role);
            let id = mail.enqueue(HORCH, "the push still runs").unwrap();
            watched.try_hand_over().unwrap();
            mail.mark_missed(&id).unwrap();
            assert!(watched.try_hand_over().is_err(), "{role}");
            mail.ack(&id).unwrap();
            watched.try_hand_over().unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn mail_whose_push_failed_gets_1_courier_and_the_next_one_gets_another() {
        let root = tempfile::tempdir().unwrap();
        let mut watched = missed_mail_with_horch_at(root.path(), "/usr/bin/true");
        let mail = Mail::under(root.path(), "w1");
        let missed = |text| mail.mark_missed(&mail.enqueue("sonnet-1", text).unwrap());
        missed("QUESTION: first").unwrap();
        watched.try_hand_over().unwrap();
        watched.ctx.bins.current_exe = Some("/nonexistent/horch".into());
        watched.try_hand_over().unwrap();
        missed("QUESTION: second").unwrap();
        assert!(watched.try_hand_over().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_courier_uses_the_ledger_and_the_binaries_of_its_context() {
        use crate::runtime::{MapEnv, RuntimeContext};
        let root = tempfile::tempdir().unwrap();
        let path = |name: &str| root.path().join(name).to_string_lossy().into_owned();
        let exe = root.path().join("horch");
        crate::test_support::write_warmed(
            &exe,
            "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n\
             printf '%s\\n' \"$HORCH_LEDGER_DB\" \"$HORCH_HERDR_BIN\" > \"$HORCH_STATE_DIR/seen.part\"\n\
             mv \"$HORCH_STATE_DIR/seen.part\" \"$HORCH_STATE_DIR/seen\"\n",
            &["warm"],
        );
        let ctx = RuntimeContext::from_env(&MapEnv {
            exe: Some(path("horch").into()),
            ..MapEnv::new("/")
                .with("HORCH_STATE_DIR", &path(""))
                .with("HORCH_LEDGER_DB", &path("scratch.sqlite3"))
                .with("HORCH_HERDR_BIN", &path("herdr"))
        })
        .unwrap();

        start_courier(&ctx, "w1").unwrap();

        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        let seen = loop {
            if let Ok(seen) = std::fs::read_to_string(root.path().join("seen")) {
                break seen;
            }
            assert!(std::time::Instant::now() < deadline, "no courier started");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            seen.lines().collect::<Vec<_>>(),
            [path("scratch.sqlite3"), path("herdr")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn mail_dirs_are_0700_files_0600_and_an_open_dir_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let id = mail.enqueue("worker", "QUESTION: which?").unwrap();
        assert_eq!(mode(&mail.dir), 0o700);
        assert_eq!(mode(&mail.dir.join("pending")), 0o700);
        let file = mail.dir.join("pending").join(format!("{}.json", id.0));
        assert_eq!(mode(&file), 0o600);
        let question = mail.dir.join("questions").join(format!("{}.json", id.0));
        assert_eq!(mode(&question), 0o600);

        std::fs::set_permissions(&mail.dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        let err = format!("{:#}", mail.pending().unwrap_err());
        assert!(err.contains(&mail.dir.display().to_string()), "{err}");
        assert!(mail.enqueue("worker", "more").is_err());
    }

    fn question(mail: &Mail, from: &str, text: &str) -> Id {
        let id = mail.enqueue(from, text).unwrap();
        mail.ack(&id).unwrap();
        id
    }

    fn open_ids(mail: &Mail) -> Vec<Id> {
        mail.open_questions()
            .unwrap()
            .into_iter()
            .map(|q| q.id)
            .collect()
    }

    #[test]
    fn trf_25_close_question_closes_only_the_named_question() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let first = question(&mail, "worker", "QUESTION: which?");
        let second = question(&mail, "worker", "QUESTION: where?");
        let other = question(&mail, "other", "BLOCKED: no key");

        let closed = mail
            .close_question(&format!("#{}", second.short()))
            .unwrap()
            .expect("the question is open");
        assert_eq!(closed.id, second);
        assert_eq!(open_ids(&mail), vec![first.clone(), other.clone()]);

        assert!(mail.close_question(&second.short()).unwrap().is_none());
        assert!(mail.close_question("00000000").unwrap().is_none());
        assert_eq!(mail.close_question(&first.0).unwrap().unwrap().id, first);
        assert_eq!(open_ids(&mail), vec![other]);
    }

    #[test]
    fn trf_25_new_mail_of_a_role_leaves_its_question_open() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let id = question(&mail, "worker", "QUESTION: which?");
        mail.enqueue("worker", "NOTE: still here").unwrap();
        assert_eq!(open_ids(&mail), vec![id]);
    }

    #[test]
    fn a_message_has_the_event_kind_of_its_first_question_line() {
        for (from, text, kind) in [
            ("opus-1", "NOTE: done", EventKind::Note),
            ("opus-1", "[opus-1] QUESTION: a?", EventKind::Question),
            ("opus-1", "NOTE: x\nBLOCKED T-3: no key", EventKind::Blocked),
            ("opus-1", "Your QUESTION: is old", EventKind::Note),
            ("horch", "QUESTION: is it late?", EventKind::Note),
            (
                "horch",
                "[horch] QUESTION: run horch ledger requeue T-1?",
                EventKind::Question,
            ),
        ] {
            assert_eq!(event_kind(from, text), kind, "{from}: {text}");
        }
    }

    #[test]
    fn trf_26_a_horch_question_records_the_actions_that_close_it() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let text = "[horch] QUESTION: T-7 is held: 3 attempts failed. Ask the operator: \
                    requeue it (horch ledger requeue T-7 \"<reason>\"), or cancel it \
                    (horch ledger cancel T-7 \"<reason>\").";
        mail.enqueue("horch", text).unwrap();
        mail.enqueue("worker", "QUESTION: run horch ledger cancel T-7?")
            .unwrap();
        let open = mail.open_questions().unwrap();
        assert_eq!(open[0].closes_on, vec!["requeue T-7", "cancel T-7"]);
        assert!(open[1].closes_on.is_empty());
    }

    #[test]
    fn trf_26_a_horch_question_without_a_closing_action_is_a_note() {
        assert_eq!(
            horch_line("[horch] BLOCKED: Compaction of a failed. Log: x."),
            "[horch] NOTE: Compaction of a failed. Log: x."
        );
        assert_eq!(
            horch_line("[horch #0a1b2c3d] QUESTION: which one? Log: /a/horch/x."),
            "[horch #0a1b2c3d] NOTE: which one? Log: /a/horch/x."
        );
        let compact = "[horch] BLOCKED: Compaction of a failed. Run horch compact a --request.";
        assert_eq!(horch_line(compact), compact);
        assert_eq!(horch_line("QUESTION: why?\n"), "NOTE: why?\n");
        let kept = "[horch] QUESTION: T-2 is held. horch ledger requeue T-2 \"<reason>\"";
        assert_eq!(horch_line(kept), kept);
        assert_eq!(horch_line("[horch] NOTE: x"), "[horch] NOTE: x");

        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("horch", "[horch] BLOCKED: boom").unwrap();
        assert!(mail.open_questions().unwrap().is_empty());
        assert_eq!(mail.pending().unwrap()[0].text, "[horch] NOTE: boom");
        mail.enqueue("horch", compact).unwrap();
        assert!(mail.open_questions().unwrap().is_empty());
        mail.enqueue("worker", "[worker] BLOCKED: no key").unwrap();
        assert_eq!(mail.open_questions().unwrap().len(), 1);
    }

    #[test]
    fn trf_26_ledger_actions_reads_each_named_action_once() {
        assert_eq!(
            ledger_actions("(horch ledger requeue T-12 \"x\"), horch ledger requeue T-12."),
            vec!["requeue T-12"]
        );
        assert!(ledger_actions("horch ledger status").is_empty());
        assert!(ledger_actions("horch ledger cancel T-x now").is_empty());
        assert!(ledger_actions("horch spawn opus").is_empty());
    }

    #[test]
    fn an_answer_of_an_earlier_release_still_counts() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        private::ensure_dir(&mail.dir.join("answers")).unwrap();
        std::fs::write(
            mail.dir.join("answers/worker.json"),
            serde_json::to_vec(&at).unwrap(),
        )
        .unwrap();
        assert_eq!(mail.answered_at("worker"), Some(at));
        let marker = at + Duration::from_secs(60);
        let nanos = marker
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        private::ensure_dir(&mail.answers_dir("worker")).unwrap();
        std::fs::write(mail.answers_dir("worker").join(format!("{nanos:039}")), "").unwrap();
        assert_eq!(mail.answered_at("worker"), Some(marker));
    }

    #[test]
    fn ids_of_one_millisecond_sort_by_enqueue_time_not_by_pid() {
        let created = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        let first = mail_id(created, created + Duration::from_micros(10), 9999, 0);
        let second = mail_id(created, created + Duration::from_micros(20), 10000, 0);
        assert!(first.0 < second.0, "{first:?} {second:?}");
        let earlier = mail_id(created, created + Duration::from_secs(5), 1, 0);
        let later = mail_id(created + Duration::from_millis(1), created, 1, 0);
        assert!(earlier.0 < later.0, "created_at comes first");
    }

    #[test]
    fn redelivery_schedule_caps_at_five_minutes_and_continues() {
        let created_at = SystemTime::UNIX_EPOCH;
        let expected = [30, 90, 210, 450, 750, 1050];

        for (attempt, seconds) in (1..=6).zip(expected) {
            assert_eq!(
                redelivery_due(created_at, attempt),
                Some(created_at + Duration::from_secs(seconds))
            );
        }
        assert_eq!(redelivery_due(created_at, 0), None);
        assert_eq!(
            redelivery_due(created_at, 7),
            Some(created_at + Duration::from_secs(1350))
        );
        assert_eq!(
            redelivery_due(created_at, 30),
            Some(created_at + Duration::from_secs(8250))
        );
    }

    #[test]
    fn g62_login_matcher_has_a_saved_current_screen() {
        assert!(needs_login(include_str!("fixtures/claude-login.txt")));
        assert!(!needs_login("Ready to work"));
    }

    #[test]
    fn a_login_error_that_is_the_newest_message_needs_a_login() {
        for screen in [
            "\u{276f} [sonnet-1] DONE: all\n  \u{23bf}  Not logged in \u{b7} Please run /login\n\n\u{276f} \n",
            "\u{23fa} All tests pass.\n\n\u{23fa} Please run /login \u{b7} API Error: 401 {}\n\u{276f} \n",
            "\u{25cf} Read(a.rs)\n\u{25cf} API Error: 401 {} \u{b7} Please run /login\n\u{276f} /login\n",
            "\u{23fa} Session expired. Please run /login to sign in again.\n",
        ] {
            assert!(needs_login(screen), "{screen}");
        }
    }

    #[test]
    fn a_login_error_above_a_newer_message_needs_no_login() {
        for screen in [
            "  \u{23bf}  Not logged in \u{b7} Please run /login\n\n\u{276f} /login\n  \u{23bf}  Login successful\n\n\u{276f} \n",
            "\u{23fa} Please run /login \u{b7} API Error: 401 {}\n\n\u{276f} go on\n\n\u{23fa} All 3 tasks run.\n\u{276f} \n",
        ] {
            assert!(!needs_login(screen), "{screen}");
        }
    }

    #[test]
    fn a_message_that_quotes_the_login_text_needs_no_login() {
        for screen in [
            "\u{23fa} The worker asks: the text `Please run /login` stops the courier.\n\u{276f} \n",
            "\u{23fa} The screen of the pane shows:\n\n  Please run /login\n\n\u{276f} \n",
            "\u{23fa} Bash(horch peek sonnet-1)\n  \u{23bf}  Working\n     Please run /login\n",
            "[sonnet-1] NOTE: Please run /login is old text",
        ] {
            assert!(!needs_login(screen), "{screen}");
        }
    }

    #[test]
    fn g70_concurrent_expired_question_pruners_are_idempotent() {
        use std::sync::Barrier;
        let dir = tempfile::tempdir().unwrap();
        let mail = Arc::new(Mail::under(dir.path(), "w1"));
        for _ in 0..64 {
            mail.enqueue("worker-1", "QUESTION: old").unwrap();
        }
        for entry in std::fs::read_dir(mail.dir().join("questions")).unwrap() {
            let path = entry.unwrap().path();
            let mut message: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            message["created_at"] = serde_json::json!({"secs_since_epoch":0,"nanos_since_epoch":0});
            std::fs::write(path, serde_json::to_vec(&message).unwrap()).unwrap();
        }
        let barrier = Arc::new(Barrier::new(16));
        let readers: Vec<_> = (0..16)
            .map(|_| {
                let mail = mail.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    mail.open_questions()
                })
            })
            .collect();
        for reader in readers {
            assert!(reader.join().unwrap().unwrap().is_empty());
        }
        assert!(mail.open_questions().unwrap().is_empty());
    }

    #[test]
    fn enqueue_keeps_only_question_and_blocked_lines_of_the_original() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let original =
            "progress note\n[worker] QUESTION: which?\n  BLOCKED: no key\nQUESTIONS: no\ndone";
        let id = mail
            .enqueue_with_questions("worker", "short", original)
            .unwrap();

        let open = mail.open_questions().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id, id);
        assert_eq!(open[0].text, "[worker] QUESTION: which?\n  BLOCKED: no key");
        assert_eq!(mail.pending().unwrap()[0].text, "short");
    }

    #[test]
    fn fu_a24_a_task_tagged_question_or_blocked_line_is_an_open_question() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let asked = question(&mail, "worker", "[worker] QUESTION T-11: which file?");
        let blocked = question(&mail, "worker", "[worker] BLOCKED T-11: no key");
        assert_eq!(open_ids(&mail), vec![asked.clone(), blocked]);
        assert_eq!(
            mail.close_question(&asked.short()).unwrap().unwrap().id,
            asked
        );
    }

    #[test]
    fn fu_a24_an_invalid_task_token_is_not_a_question() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        for text in [
            "[worker] QUESTION T-: x",
            "[worker] QUESTION T-1a: x",
            "[worker] QUESTION X-11: x",
            "[worker] QUESTIONT-11: x",
            "[worker] BLOCKED T-11 now: x",
            "[worker] QUESTION T-11 x",
        ] {
            mail.enqueue("worker", text).unwrap();
        }
        assert!(mail.open_questions().unwrap().is_empty());
    }

    #[test]
    fn fu_a24_horch_line_turns_a_task_tagged_horch_question_into_a_note() {
        assert_eq!(
            horch_line("[horch] QUESTION T-11: which one?"),
            "[horch] NOTE: T-11 which one?"
        );
        assert_eq!(
            horch_line("[horch] BLOCKED T-11: boom"),
            "[horch] NOTE: T-11 boom"
        );
        let kept = "[horch] BLOCKED T-1x: boom";
        assert_eq!(horch_line(kept), kept);
    }

    #[test]
    fn enqueue_without_question_lines_writes_no_question_file() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("worker", "plain status").unwrap();

        assert!(mail.open_questions().unwrap().is_empty());
        assert!(!mail.dir.join("questions").exists());
    }

    #[test]
    fn pending_refuses_a_file_whose_name_is_not_its_id() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let id = mail.enqueue("worker", "hello").unwrap();
        let dir = mail.dir.join("pending");
        std::fs::rename(dir.join(format!("{}.json", id.0)), dir.join("other.json")).unwrap();

        let err = format!("{:#}", mail.pending().unwrap_err());
        assert!(err.contains("mail id does not match"), "{err}");
        assert!(err.contains("other.json"), "{err}");
    }

    #[test]
    fn pending_names_a_file_that_is_not_json() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("worker", "hello").unwrap();
        std::fs::write(mail.dir.join("pending").join("bad.json"), "{").unwrap();

        let err = format!("{:#}", mail.pending().unwrap_err());
        assert!(err.contains("parsing"), "{err}");
        assert!(err.contains("bad.json"), "{err}");
    }

    #[test]
    fn readable_pending_moves_only_a_damaged_file() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let good = mail.enqueue("worker", "hello").unwrap();
        let pending = mail.dir.join("pending");
        std::fs::write(pending.join("bad.json"), "{").unwrap();
        std::fs::create_dir(pending.join("folder.json")).unwrap();

        let (messages, unread) = mail.readable_pending().unwrap();
        assert_eq!(messages.iter().map(|m| &m.id).collect::<Vec<_>>(), [&good]);
        let paths: Vec<&Path> = unread.iter().map(|u| u.path.as_path()).collect();
        let kept = mail.dir.join("damaged").join("bad.json");
        assert_eq!(paths, [kept.as_path(), &pending.join("folder.json")]);
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{");
        assert!(!pending.join("bad.json").exists());
        assert!(pending.join("folder.json").exists());
    }

    #[test]
    fn pending_and_roles_of_a_missing_dir_are_empty() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.ensure_dir().unwrap();
        assert!(mail.pending().unwrap().is_empty());
        assert!(mail.roles().unwrap().is_empty());
    }

    #[test]
    fn pending_ignores_files_without_a_json_extension() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("worker", "hello").unwrap();
        std::fs::write(mail.dir.join("pending").join("note.txt"), "x").unwrap();
        assert_eq!(mail.pending().unwrap().len(), 1);
    }

    #[test]
    fn a_failed_publish_removes_the_temp_file_and_the_question() {
        let root = tempfile::tempdir().unwrap();
        let temp = root.path().join(".a.json.tmp");
        let question = root.path().join("q.json");
        std::fs::write(&temp, "{}").unwrap();
        std::fs::write(&question, "{}").unwrap();
        let blocked = root.path().join("a.json");
        std::fs::create_dir_all(blocked.join("child")).unwrap();

        let err = publish_pending(&temp, &blocked, Some(&question)).unwrap_err();
        assert!(format!("{err:#}").contains("moving"), "{err:#}");
        assert!(!temp.exists());
        assert!(!question.exists());
    }

    #[test]
    fn ack_refuses_an_id_that_could_name_another_path() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("worker", "hello").unwrap();

        for bad in ["../x", "a/b", "a.b", "a b"] {
            let err = mail.ack(&Id(bad.into())).unwrap_err();
            assert_eq!(err.to_string(), "invalid mail id", "{bad:?}");
        }
        assert_eq!(mail.pending().unwrap().len(), 1, "nothing was moved");
    }

    #[test]
    fn trf_03_a_mail_id_shortens_to_8_hex_characters() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let first = mail.enqueue("worker", "one").unwrap();
        let second = mail.enqueue("worker", "two").unwrap();

        let short = first.short();
        assert_eq!(short.len(), 8, "{short}");
        assert!(short.chars().all(|c| c.is_ascii_hexdigit()), "{short}");
        assert_ne!(short, second.short());
        assert_eq!(mail.pending().unwrap()[0].id.short(), short);
        assert_eq!(Id(first.0.clone()).short(), short);
    }

    fn pending_files(mail: &Mail) -> usize {
        std::fs::read_dir(mail.dir.join("pending"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|x| x == "json")
            })
            .count()
    }

    #[test]
    fn trf_21_a_keyed_enqueue_reuses_its_first_mail() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let text = "[horch] NOTE: x";
        let first = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        let again = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        assert_eq!(again, first);
        assert_eq!(pending_files(&mail), 1);
        let other = mail
            .enqueue_with_key("row-2", "horch", text, text)
            .unwrap()
            .id;
        assert_ne!(other, first);
        assert_eq!(pending_files(&mail), 2);

        mail.ack(&first).unwrap();
        let acked = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        assert_eq!(acked, first, "an acknowledged mail is reused");
        assert_eq!(pending_files(&mail), 1, "and not queued again");
    }

    #[test]
    fn rb_f07_the_mail_of_a_key_is_unread_then_read() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        assert_eq!(mail.of_key("row-1").unwrap(), None, "no mailbox");
        let sent = mail
            .enqueue_with_key("row-1", "horch", "[horch] NOTE: x", "NOTE: x")
            .unwrap();
        mail.enqueue("horch", "[horch] NOTE: no key").unwrap();
        let id = sent.id.clone();
        assert_eq!(
            mail.of_key("row-1").unwrap(),
            Some(Kept::Unread(id.clone()))
        );
        assert_eq!(mail.of_key("row-2").unwrap(), None);
        mail.ack(&id).unwrap();
        assert_eq!(mail.of_key("row-1").unwrap(), Some(Kept::Read(id.clone())));
        let acked = mail.dir.join("acked").join(format!("{}.json", id.0));
        std::fs::remove_file(acked).unwrap();
        assert_eq!(mail.of_key("row-1").unwrap(), None, "named, not published");
        std::fs::write(mail.dir.join("keys").join(key_file("row-3")), "../../x").unwrap();
        assert_eq!(mail.of_key("row-3").unwrap(), None, "a path is no id");
    }

    #[test]
    fn rb_f08_a_question_is_put_once_per_key_with_its_own_closing_action() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let at = SystemTime::now();
        let ask = "[horch] QUESTION: T-4 waits: Ship it? Run horch ledger requeue T-4 yes.";
        assert!(mail.put_question("row-1", ask, at).unwrap());
        assert!(mail.put_question("row-1", ask, at).unwrap());
        let open = mail.open_questions().unwrap();
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!((open[0].text.as_str(), open[0].from.as_str()), (ask, HORCH));
        assert_eq!(open[0].closes_on, ["requeue T-4"]);
        for text in ["[horch] NOTE: T-1 is done.", "[horch] QUESTION: why?"] {
            assert!(!mail.put_question("row-2", text, at).unwrap(), "{text}");
        }
        assert!(mail.put_question("../x", ask, at).is_err());
        assert!(mail.drop_question("../x").is_err());
        mail.drop_question("row-2").unwrap();
        mail.drop_question("row-1").unwrap();
        assert!(mail.open_questions().unwrap().is_empty());
    }

    fn plant_old_key(mail: &Mail, name: &str, bytes: &[u8]) -> PathBuf {
        let keys = mail.dir.join("keys");
        std::fs::create_dir_all(&keys).unwrap();
        let path = keys.join(name);
        std::fs::write(&path, bytes).unwrap();
        make_old(&path);
        path
    }

    fn make_old(path: &Path) {
        let old = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(old).unwrap();
    }

    #[test]
    fn an_old_key_goes_only_when_its_mail_is_known_to_be_no_longer_pending() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let sent = mail
            .enqueue_with_key("row-1", "horch", "[horch] NOTE: x", "NOTE: x")
            .unwrap();
        let waiting = mail.dir.join("keys").join(key_file("row-1"));
        make_old(&waiting);
        let spent = plant_old_key(&mail, "spent", b"20260101-1");
        let unfinished = plant_old_key(&mail, ".spent.tmp", b"");
        let damaged = [
            plant_old_key(&mail, "empty", b""),
            plant_old_key(&mail, "path", b"../../x"),
            plant_old_key(&mail, "binary", &[0xff, 0xfe]),
        ];

        mail.enqueue("worker", "message").unwrap();

        assert!(waiting.exists(), "{} is pending", sent.id.0);
        assert!(!spent.exists());
        assert!(!unfinished.exists());
        for path in damaged {
            assert!(path.exists(), "{}", path.display());
        }
    }

    #[cfg(unix)]
    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_key_that_cannot_be_read_stays_and_stops_the_second_mail() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let text = "[horch] NOTE: x";
        let first = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        let key = mail.dir.join("keys").join(key_file("row-1"));
        make_old(&key);
        set_mode(&key, 0o000);

        mail.enqueue("worker", "message").unwrap();

        set_mode(&key, 0o600);
        let again = mail.enqueue_with_key("row-1", "horch", text, text).unwrap();
        assert_eq!((again.id, again.already_published), (first, true));
    }

    #[cfg(unix)]
    #[test]
    fn a_keyed_enqueue_that_cannot_look_for_its_first_mail_sends_no_second() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let text = "[horch] NOTE: x";
        let first = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        mail.ack(&first).unwrap();
        let acked = mail.dir.join("acked");
        set_mode(&acked, 0o000);

        let refused = mail.enqueue_with_key("row-1", "horch", text, text);
        let looked_up = mail.of_key("row-1");

        set_mode(&acked, 0o700);
        assert!(refused.is_err());
        assert!(looked_up.is_err());
        assert_eq!(pending_files(&mail), 0);
        assert_eq!(mail.of_key("row-1").unwrap(), Some(Kept::Read(first)));
    }

    #[test]
    fn a_damaged_key_names_its_file_and_the_way_out() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let key = plant_old_key(&mail, &key_file("row-1"), b"../../x");
        let error = mail
            .enqueue_with_key("row-1", "horch", "NOTE: x", "NOTE: x")
            .unwrap_err();
        let said = format!("{error:#}");
        assert!(said.contains(&key.display().to_string()), "{said}");
        assert!(said.contains("remove the file"), "{said}");
    }

    #[test]
    fn trf_21_a_keyed_replay_after_a_crash_publishes_the_named_id() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let text = "[horch] QUESTION: T-7 is held. Run horch ledger requeue T-7.";
        let first = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        let pending = mail.dir.join("pending");
        std::fs::rename(
            pending.join(format!("{}.json", first.0)),
            pending.join(format!(".{}.json.tmp", first.0)),
        )
        .unwrap();
        std::fs::write(
            mail.dir.join("questions").join(format!(".{}.tmp", first.0)),
            b"x",
        )
        .unwrap();

        let again = mail
            .enqueue_with_key("row-1", "horch", text, text)
            .unwrap()
            .id;
        assert_eq!(again, first);
        assert_eq!(pending_files(&mail), 1);
        assert_eq!(mail.pending().unwrap()[0].id.short(), first.short());
        assert_eq!(mail.open_questions().unwrap().len(), 1, "1 question file");
    }

    #[test]
    fn trf_21_keyed_scopes_the_key_to_1_enqueue() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let first = keyed("row-1", || mail.enqueue("horch", "[horch] NOTE: x")).unwrap();
        let (again, plain) = keyed("row-1", || {
            (
                mail.enqueue("horch", "[horch] NOTE: x"),
                mail.enqueue("horch", "y"),
            )
        });
        assert_eq!(again.unwrap(), first);
        assert_ne!(plain.unwrap(), first);
        assert_ne!(mail.enqueue("horch", "[horch] NOTE: x").unwrap(), first);
        assert_eq!(pending_files(&mail), 3);
    }

    #[test]
    fn trf_03_a_mail_line_carries_its_mail_id() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        let id = mail.enqueue("sonnet-1", "[sonnet-1] NOTE: x").unwrap();

        let message = &mail.pending().unwrap()[0];
        assert_eq!(
            message.line(),
            format!("[sonnet-1 #{}] NOTE: x", id.short())
        );
        assert_eq!(
            message.text, "[sonnet-1] NOTE: x",
            "the stored text is unchanged"
        );
    }

    #[test]
    fn mark_pushed_records_a_first_push_and_ack_removes_it() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("horch", "[horch] NOTE: Tasks can start: T-35")
            .unwrap();
        let told = mail
            .enqueue_with_questions("sonnet-1", "[sonnet-1] DONE: x", "DONE: x")
            .unwrap();
        let pushed = |mail: &Mail| -> Vec<bool> {
            mail.pending()
                .unwrap()
                .iter()
                .map(|m| m.first_push)
                .collect()
        };
        assert_eq!(pushed(&mail), [false, false], "enqueue records no push");
        mail.mark_pushed(&told).unwrap();
        assert_eq!(pushed(&mail), [false, true]);
        mail.ack(&told).unwrap();
        assert!(!mail.dir().join("pushed").join(&told.0).exists());
        assert!(mail.mark_pushed(&Id("../x".into())).is_err());
    }

    #[test]
    fn a_note_line_is_tagged_note() {
        assert!(is_note("[sonnet-1] NOTE: tests pass"));
        assert!(is_note("[horch] NOTE: All tasks are done."));
        assert!(!is_note("[sonnet-1] DONE: NOTE: tests pass"));
        assert!(!is_note("[sonnet-1] QUESTION: which file?"));
        assert!(!is_note("NOTE: untagged"));
    }

    #[test]
    fn a_digest_counts_the_mail_and_names_each_sender_and_keyword() {
        let root = tempfile::tempdir().unwrap();
        let mail = Mail::under(root.path(), "w1");
        mail.enqueue("opus-1", "[opus-1] DONE: the full report text")
            .unwrap();
        mail.enqueue("qa-3", "[qa-3] QUESTION: which file?")
            .unwrap();
        mail.enqueue("horch", "plain notice").unwrap();
        let line = digest_line(&mail.pending().unwrap());
        assert_eq!(
            line,
            "[horch] NOTE: 3 unread messages (opus-1 DONE, qa-3 QUESTION, horch). Run horch inbox."
        );
        assert!(!line.contains("full report text"));
        let one = digest_line(&mail.pending().unwrap()[..1]);
        assert_eq!(
            one,
            "[horch] NOTE: 1 unread message (opus-1 DONE). Run horch inbox."
        );
    }
}
