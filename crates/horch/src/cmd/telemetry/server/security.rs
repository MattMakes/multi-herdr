use super::http::{BodyError, Headers, Request};
use super::{Reply, ServerInfo};

pub const BODY_LIMIT: usize = 64 * 1024;

pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
                       connect-src 'self'; img-src 'self' data:";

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

pub fn read_post(request: &mut Request, info: &ServerInfo) -> Result<Vec<u8>, Reply> {
    let headers = request.headers();
    if !host_ok(headers, info.port)
        || !origin_ok(headers, info.port)
        || !token_ok(headers, &info.token)
    {
        return Err(Reply::error(403, "forbidden"));
    }
    request.body(BODY_LIMIT).map_err(|e| match e {
        BodyError::TooLarge => Reply::error(413, "the request body is larger than 64 KiB"),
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
