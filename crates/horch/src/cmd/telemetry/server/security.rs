use std::io::Read;

use tiny_http::{Header, Request};

use super::{Reply, ServerInfo};

pub const BODY_LIMIT: usize = 64 * 1024;

pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
                       connect-src 'self'; img-src 'self' data:";

fn header<'a>(headers: &'a [Header], name: &'static str) -> Option<&'a str> {
    headers
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn local_authority(authority: &str, port: u16) -> bool {
    let Some((host, given)) = authority.rsplit_once(':') else {
        return false;
    };
    given == port.to_string()
        && (host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost"))
}

pub fn host_ok(headers: &[Header], port: u16) -> bool {
    header(headers, "Host").is_some_and(|host| local_authority(host, port))
}

pub fn origin_ok(headers: &[Header], port: u16) -> bool {
    header(headers, "Origin")
        .and_then(|origin| origin.strip_prefix("http://"))
        .is_some_and(|authority| local_authority(authority, port))
}

pub fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn token_ok(headers: &[Header], token: &str) -> bool {
    header(headers, "X-Horch-Token")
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
    if request.body_length().is_some_and(|n| n > BODY_LIMIT) {
        return Err(too_large());
    }
    let mut body = Vec::new();
    request
        .as_reader()
        .take(BODY_LIMIT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| Reply::error(400, "the request body could not be read"))?;
    if body.len() > BODY_LIMIT {
        return Err(too_large());
    }
    Ok(body)
}

fn too_large() -> Reply {
    Reply::error(413, "the request body is larger than 64 KiB")
}

pub fn headers(content_type: &'static str, page: bool) -> Vec<Header> {
    let mut out = vec![
        ("Content-Type", content_type),
        ("X-Content-Type-Options", "nosniff"),
        ("Cache-Control", "no-store"),
    ];
    if page {
        out.push(("Content-Security-Policy", CSP));
    }
    out.into_iter()
        .filter_map(|(field, value)| Header::from_bytes(field, value).ok())
        .collect()
}
