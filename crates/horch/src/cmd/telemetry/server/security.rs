use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use horch_core::digest::sha256_bytes;
use serde::Deserialize;
use serde_json::json;

use super::http::{BodyError, Headers, Request};
use super::Reply;

pub const BODY_LIMIT: usize = 64 * 1024;

pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
                       connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'";

pub const UNLOCK_PATH: &str = "/api/unlock";

const NONCE_LENGTH: usize = 32;

fn random_hex() -> String {
    horch_core::mint_uuid().replace('-', "")
}

fn signed(nonce: &str, token: &str) -> String {
    let digest = sha256_bytes(format!("horch page key:{nonce}:{token}").as_bytes());
    format!("{nonce}{}", digest.hex())
}

pub fn link(url: &str, token: &str) -> String {
    format!("{url}#key={}", signed(&random_hex(), token))
}

#[derive(Deserialize)]
struct Unlock {
    key: String,
}

pub struct PageLock {
    token: String,
    spent: Mutex<HashSet<String>>,
}

impl PageLock {
    pub fn new() -> PageLock {
        PageLock {
            token: random_hex(),
            spent: Mutex::default(),
        }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn unlock(&self, body: &[u8]) -> Reply {
        match serde_json::from_slice::<Unlock>(body) {
            Ok(given) if self.spend(&given.key) => {
                Reply::json(200, &json!({ "token": self.token }))
            }
            Ok(_) => Reply::error(403, "the key is wrong or was used before"),
            Err(_) => Reply::error(400, "the request needs a key"),
        }
    }

    fn spend(&self, key: &str) -> bool {
        let Some(nonce) = key.get(..NONCE_LENGTH) else {
            return false;
        };
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        same_bytes(key.as_bytes(), signed(nonce, &self.token).as_bytes())
            && spent.insert(nonce.to_string())
    }
}

fn local_authority(authority: &str, port: u16) -> bool {
    let Some((host, given)) = authority.rsplit_once(':') else {
        return false;
    };
    given == port.to_string()
        && (host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost"))
}

fn only<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    let mut found = headers
        .iter()
        .filter(|(field, _)| field.eq_ignore_ascii_case(name));
    let (_, value) = found.next()?;
    found.next().is_none().then_some(value.as_str())
}

pub fn host_ok(headers: &Headers, port: u16) -> bool {
    only(headers, "Host").is_some_and(|host| local_authority(host, port))
}

pub fn origin_ok(headers: &Headers, port: u16) -> bool {
    only(headers, "Origin")
        .and_then(|origin| origin.strip_prefix("http://"))
        .is_some_and(|authority| local_authority(authority, port))
}

pub fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn token_ok(headers: &Headers, token: &str) -> bool {
    only(headers, "X-Horch-Token")
        .is_some_and(|given| same_bytes(given.as_bytes(), token.as_bytes()))
}

pub fn read_post(
    request: &mut Request,
    path: &str,
    port: u16,
    lock: &PageLock,
    limit: usize,
) -> Result<Vec<u8>, Reply> {
    let headers = request.headers();
    let may_write = path == UNLOCK_PATH || token_ok(headers, lock.token());
    if !host_ok(headers, port) || !origin_ok(headers, port) || !may_write {
        return Err(Reply::error(403, "forbidden"));
    }
    request.body(limit).map_err(|e| match e {
        BodyError::TooLarge => {
            let limit = limit / 1024;
            Reply::error(413, &format!("the request body is larger than {limit} KiB"))
        }
        BodyError::Unreadable => Reply::error(400, "the request body could not be read"),
    })
}

pub fn headers(content_type: &'static str, page: bool) -> Vec<(&'static str, &'static str)> {
    let mut out = vec![
        ("Content-Type", content_type),
        ("X-Content-Type-Options", "nosniff"),
        ("Cache-Control", "no-store"),
    ];
    if page {
        out.push(("Content-Security-Policy", CSP));
    }
    out
}
