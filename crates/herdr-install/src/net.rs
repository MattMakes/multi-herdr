use std::time::Duration;

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

pub const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

pub const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

pub fn fetch_text(url: &str) -> Result<String> {
    agent(DOWNLOAD_TIMEOUT)
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .with_context(|| format!("cannot reach {url}"))?
        .body_mut()
        .read_to_string()
        .with_context(|| format!("reading {url}"))
}

pub fn download(url: &str) -> Result<Vec<u8>> {
    let bytes = agent(DOWNLOAD_TIMEOUT)
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .with_context(|| format!("download failed from {url}"))?
        .body_mut()
        .with_config()
        .limit(MAX_DOWNLOAD_BYTES)
        .read_to_vec()
        .with_context(|| format!("reading the download from {url}"))?;
    if bytes.is_empty() {
        bail!("download from {url} was empty");
    }
    Ok(bytes)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn verify_digest(bytes: &[u8], expected: &str) -> Result<()> {
    let actual = sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(expected.trim()) {
        bail!(
            "checksum mismatch: the expected digest is {expected}, the download hashes to {actual}. \
             Nothing is installed."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread::JoinHandle;

    #[test]
    fn sha256_matches_a_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn verify_digest_accepts_either_case_and_stray_whitespace() {
        let bytes = b"abc";
        let digest = sha256_hex(bytes);
        assert!(verify_digest(bytes, &digest).is_ok());
        assert!(verify_digest(bytes, &digest.to_uppercase()).is_ok());
        assert!(verify_digest(bytes, &format!("  {digest}\n")).is_ok());
    }

    #[test]
    fn verify_digest_rejects_a_mismatch() {
        let err = verify_digest(b"abc", &sha256_hex(b"abd"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("checksum mismatch"), "{err}");
        assert!(err.contains("Nothing is installed"), "{err}");
    }

    #[test]
    fn agent_has_a_global_timeout() {
        let timeout = Duration::from_secs(7);
        assert_eq!(agent(timeout).config().timeouts().global, Some(timeout));
    }

    #[test]
    fn download_sends_the_crate_user_agent() {
        let (url, server) = serve_once(b"ok");
        assert_eq!(download(&url).unwrap(), b"ok");
        assert_user_agent(&server.join().unwrap());
    }

    #[test]
    fn fetch_text_sends_the_crate_user_agent() {
        let (url, server) = serve_once(b"ok");
        assert_eq!(fetch_text(&url).unwrap(), "ok");
        assert_user_agent(&server.join().unwrap());
    }

    fn serve_once(body: &'static [u8]) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_head(&mut stream);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            request
        });
        (url, server)
    }

    fn read_head(stream: &mut TcpStream) -> String {
        let mut request = Vec::new();
        let mut chunk = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0, "the client closed before the request head ended");
            request.extend_from_slice(&chunk[..n]);
        }
        String::from_utf8(request).unwrap().to_ascii_lowercase()
    }

    fn assert_user_agent(request: &str) {
        let expected = format!("user-agent: {}", USER_AGENT.to_ascii_lowercase());
        assert!(request.contains(&expected), "{request}");
    }
}
