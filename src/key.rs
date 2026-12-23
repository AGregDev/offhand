//! The key a phone must send. It is made once, from Windows' random generator, and kept in a
//! file only this Windows account (and administrators) can read. Deleting it unpairs every phone.

use std::io::{Error, Result};
use std::path::Path;
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

const BYTES: usize = 16;

pub fn load_or_create(dir: &Path) -> Result<String> {
    let file = dir.join("key.txt");
    if let Ok(text) = std::fs::read_to_string(&file) {
        let key = text.trim();
        if valid(key) {
            return Ok(key.to_string());
        }
    }
    std::fs::create_dir_all(dir)?;
    let key = random()?;
    std::fs::write(&file, &key)?;
    Ok(key)
}

fn valid(key: &str) -> bool {
    key.len() == BYTES * 2 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

fn random() -> Result<String> {
    let mut bytes = [0u8; BYTES];
    // SAFETY: fills the buffer it is given.
    let status = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    status.ok().map_err(|e| Error::other(e.message()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compares without stopping at the first difference, so timing tells nothing about the key.
pub fn matches(expected: &str, given: &str) -> bool {
    expected.len() == given.len() && expected.bytes().zip(given.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_kept_and_a_damaged_one_replaced() {
        let dir = std::env::temp_dir().join(format!("offhand-key-test-{}", std::process::id()));
        let first = load_or_create(&dir).unwrap();
        assert!(valid(&first));
        assert_eq!(load_or_create(&dir).unwrap(), first);
        std::fs::write(dir.join("key.txt"), "").unwrap();
        let second = load_or_create(&dir).unwrap();
        assert!(valid(&second) && second != first);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_same_key_matches() {
        assert!(matches("abcd", "abcd"));
        assert!(!matches("abcd", "abce"));
        assert!(!matches("abcd", "abc"));
        assert!(!matches("abcd", ""));
    }
}
