//! The RSA key that proves to adbd that MTPlayer may connect. Each instance has its own, in
//! its emulator home, where the emulator reads the public half and passes it to Android.

use std::fs;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use rsa::rand_core::OsRng;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pkcs1v15Sign, RsaPrivateKey};

use crate::{Error, Result};

const WORDS: usize = 64;
/// The DER header of a SHA-1 digest. adbd's token takes the digest's place.
const SHA1_PREFIX: [u8; 15] = [
    0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14,
];

/// A 2048-bit ADB key pair.
pub struct AdbKey(RsaPrivateKey);

impl AdbKey {
    /// Reads `adbkey` in `dir`, or creates it. `adbkey.pub` is always written to match.
    pub fn load_or_create(dir: &Path) -> Result<Self> {
        let path = dir.join("adbkey");
        let bad = |message: String| Error::Key {
            path: path.display().to_string(),
            message,
        };
        let key = if path.exists() {
            RsaPrivateKey::from_pkcs8_pem(&fs::read_to_string(&path)?)
                .map_err(|e| bad(e.to_string()))?
        } else {
            let key = RsaPrivateKey::new(&mut OsRng, WORDS * 32).map_err(|e| bad(e.to_string()))?;
            let pem = key
                .to_pkcs8_pem(LineEnding::LF)
                .map_err(|e| bad(e.to_string()))?;
            fs::create_dir_all(dir)?;
            fs::write(&path, pem.as_bytes())?;
            key
        };
        if key.n().bits() != WORDS * 32 {
            return Err(bad("not a 2048-bit key".into()));
        }
        let public = format!("{} mtplayer\n", STANDARD.encode(android_public_key(&key)));
        fs::write(dir.join("adbkey.pub"), public)?;
        Ok(Self(key))
    }

    pub(crate) fn sign(&self, token: &[u8]) -> Result<Vec<u8>> {
        let scheme = Pkcs1v15Sign {
            hash_len: Some(20),
            prefix: SHA1_PREFIX.into(),
        };
        self.0
            .sign(scheme, token)
            .map_err(|e| Error::Protocol(format!("can't sign the adb token: {e}")))
    }
}

/// Android's own layout: word count, -1/n mod 2^32, n, 2^4096 mod n, e, all little-endian.
fn android_public_key(key: &RsaPrivateKey) -> Vec<u8> {
    let n = key.n();
    let low = u32::from_le_bytes(n.to_bytes_le()[..4].try_into().unwrap());
    // Newton's method doubles the number of correct low bits each round.
    let inverse = (0..5).fold(1u32, |x, _| {
        x.wrapping_mul(2u32.wrapping_sub(low.wrapping_mul(x)))
    });
    let number = |value: &BigUint| {
        let mut bytes = value.to_bytes_le();
        bytes.resize(WORDS * 4, 0);
        bytes
    };
    let mut out = Vec::with_capacity(12 + WORDS * 8);
    out.extend((WORDS as u32).to_le_bytes());
    out.extend(inverse.wrapping_neg().to_le_bytes());
    out.extend(number(n));
    out.extend(number(&((BigUint::from(1u8) << (WORDS * 64)) % n)));
    out.extend(&key.e().to_bytes_le());
    out.resize(12 + WORDS * 8, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_created_once_and_its_public_half_has_androids_layout() {
        let dir = tempfile::tempdir().unwrap();
        let first = AdbKey::load_or_create(dir.path()).unwrap();
        let again = AdbKey::load_or_create(dir.path()).unwrap();
        assert_eq!(first.0, again.0);

        let line = fs::read_to_string(dir.path().join("adbkey.pub")).unwrap();
        let blob = STANDARD.decode(line.split(' ').next().unwrap()).unwrap();
        assert_eq!(blob.len(), 524);
        let word = |i: usize| u32::from_le_bytes(blob[i..i + 4].try_into().unwrap());
        assert_eq!(word(0), 64);
        assert_eq!(
            word(4).wrapping_mul(word(8)),
            u32::MAX,
            "n0inv * n must be -1"
        );
        assert_eq!(word(520), 65537);
        assert_eq!(BigUint::from_bytes_le(&blob[8..264]), *first.0.n());
    }

    #[test]
    fn a_damaged_key_is_an_error_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("adbkey"), "junk").unwrap();
        assert!(matches!(
            AdbKey::load_or_create(dir.path()),
            Err(Error::Key { .. })
        ));
        assert_eq!(
            fs::read_to_string(dir.path().join("adbkey")).unwrap(),
            "junk"
        );
    }
}
