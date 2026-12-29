pub(crate) fn bytes() -> [u8; 16] {
    let mut bytes = [0; 16];
    fill(&mut bytes);
    bytes
}

#[cfg(unix)]
fn fill(bytes: &mut [u8; 16]) {
    // SAFETY: `bytes` is live to fill, and 16 bytes are under the limit of 256.
    let status = unsafe { libc::getentropy(bytes.as_mut_ptr().cast(), bytes.len()) };
    assert_eq!(
        status,
        0,
        "the operating system gave no random bytes: {}",
        std::io::Error::last_os_error()
    );
}

#[cfg(windows)]
fn fill(bytes: &mut [u8; 16]) {
    use windows_sys::Win32::Security::Cryptography::ProcessPrng;

    // SAFETY: `bytes` is live to fill for its whole length.
    let filled = unsafe { ProcessPrng(bytes.as_mut_ptr(), bytes.len()) };
    assert_ne!(filled, 0, "the operating system gave no random bytes");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_position_varies_between_calls() {
        let first = bytes();
        let mut varied = [false; 16];
        for _ in 0..64 {
            for (seen, (a, b)) in varied.iter_mut().zip(first.iter().zip(bytes())) {
                *seen |= *a != b;
            }
        }
        assert_eq!(varied, [true; 16]);
    }
}
