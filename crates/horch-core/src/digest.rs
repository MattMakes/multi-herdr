use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest as _, Sha256};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Digest(pub [u8; 32]);

const PREFIX: &str = "sha256:";

impl Digest {
    pub fn short12(&self) -> String {
        self.hex()[..12].to_string()
    }

    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{PREFIX}{}", self.hex())
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Digest({self})")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDigestError(String);

impl fmt::Display for ParseDigestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "'{}' is not a digest (expected sha256:<64 lowercase hex>)",
            self.0
        )
    }
}

impl std::error::Error for ParseDigestError {}

impl FromStr for Digest {
    type Err = ParseDigestError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseDigestError(s.to_string());
        let hex = s.strip_prefix(PREFIX).ok_or_else(err)?;
        if hex.len() != 64 {
            return Err(err());
        }
        let mut out = [0u8; 32];
        for (i, pair) in hex.as_bytes().chunks(2).enumerate() {
            out[i] = (nibble(pair[0]).ok_or_else(err)? << 4) | nibble(pair[1]).ok_or_else(err)?;
        }
        Ok(Digest(out))
    }
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

impl Serialize for Digest {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Digest {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

pub fn sha256_bytes(bytes: &[u8]) -> Digest {
    Digest(Sha256::digest(bytes).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mea_01_digests_stable() {
        assert_eq!(
            sha256_bytes(b"").to_string(),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc").to_string(),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn digest_string_round_trips() {
        let d = sha256_bytes(b"abc");
        assert_eq!(d.short12(), "ba7816bf8f01");
        assert_eq!(d.to_string().parse::<Digest>().unwrap(), d);
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(json, format!("\"{d}\""));
        assert_eq!(serde_json::from_str::<Digest>(&json).unwrap(), d);
        for bad in [
            "",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
            "sha256:ba78",
            "sha256:zz7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ] {
            assert!(bad.parse::<Digest>().is_err(), "{bad}");
        }
    }

    #[test]
    fn digest_parse_error_names_the_whole_input() {
        let digits = "a".repeat(64);
        for bad in [
            digits.clone(),
            format!("sha256:{}", &digits[1..]),
            format!("sha256:g{}", &digits[1..]),
            format!("sha256:{}g", &digits[1..]),
        ] {
            assert_eq!(bad.parse::<Digest>(), Err(ParseDigestError(bad.clone())));
        }
        let err = "sha256:ba78".parse::<Digest>().unwrap_err();
        assert_eq!(
            err.to_string(),
            "'sha256:ba78' is not a digest (expected sha256:<64 lowercase hex>)"
        );
    }

    #[test]
    fn digest_parse_takes_the_edges_of_the_digit_ranges_and_no_more() {
        let with = |c: char, at: usize| {
            let mut digits = "a".repeat(64);
            digits.replace_range(at..=at, &c.to_string());
            format!("sha256:{digits}").parse::<Digest>()
        };
        for at in [0, 1, 32, 63] {
            for c in ['0', '9', 'a', 'f'] {
                assert!(with(c, at).is_ok(), "{c:?} at {at}");
            }
            for c in ['/', ':', '@', 'A', 'F', '`', 'g', 'G', ' ', '-', '+'] {
                assert!(with(c, at).is_err(), "{c:?} at {at}");
            }
        }
    }

    #[test]
    fn digest_parse_wants_64_bytes_after_the_exact_prefix() {
        let digits = "a".repeat(64);
        assert!(format!("sha256:{digits}").parse::<Digest>().is_ok());
        for n in [0, 1, 63, 65, 66, 128] {
            let text = format!("sha256:{}", "a".repeat(n));
            assert!(text.parse::<Digest>().is_err(), "{n} digits");
        }
        for text in [
            format!("sha256:{}", "é".repeat(32)),
            format!("sha256:{}éa", "a".repeat(61)),
        ] {
            assert!(text.parse::<Digest>().is_err(), "{text:?}");
        }
        for text in [
            format!("sha256:{digits}\n"),
            format!("sha256:{digits} "),
            format!(" sha256:{digits}"),
            format!("SHA256:{digits}"),
            format!("sha512:{digits}"),
            format!("sha256{digits}"),
        ] {
            assert!(text.parse::<Digest>().is_err(), "{text:?}");
        }
    }
}
