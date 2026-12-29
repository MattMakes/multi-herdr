use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

use super::net::{fetch, FETCH_TIMEOUT};

const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

pub fn download(url: &str) -> Result<Vec<u8>> {
    let bytes = fetch(url, &[], FETCH_TIMEOUT, MAX_DOWNLOAD_BYTES).context("download failed")?;
    if bytes.is_empty() {
        bail!("download from {url} was empty");
    }
    Ok(bytes)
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

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::net::fixture::{assert_user_agent, serve_once};
    use super::*;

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
    fn download_sends_the_crate_user_agent() {
        let (url, server) = serve_once(b"ok");
        assert_eq!(download(&url).unwrap(), b"ok");
        assert_user_agent(&server.join().unwrap());
    }

    #[test]
    fn download_refuses_an_empty_answer() {
        let (url, _server) = serve_once(b"");
        let err = download(&url).unwrap_err().to_string();
        assert_eq!(err, format!("download from {url} was empty"));
    }
}
