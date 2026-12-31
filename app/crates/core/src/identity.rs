//! Optional: recognise the owner's pair for certain, with its two keys.
//!
//! AirPods change their radio address every few minutes. With the pair's identity key, an
//! address can be checked against it; with the encryption key, the last 16 bytes of the
//! broadcast give 1% battery steps. Windows cannot fetch the keys. They can be read once on a
//! Mac or Linux computer the pair has been paired with, and they never change.
//! Without them the app falls back to the rules in [`crate::tracker`].

use aes::Aes128;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key([u8; 16]);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(hidden)")
    }
}

impl Key {
    /// Accepts 32 hex digits, with or without `-`, `:` or spaces between them.
    pub fn from_text(text: &str) -> Option<Self> {
        let hex: Vec<u8> = text
            .chars()
            .filter(|c| !matches!(c, '-' | ':' | ' '))
            .map(|c| c.to_digit(16).map(|d| d as u8))
            .collect::<Option<_>>()?;
        if hex.len() != 32 {
            return None;
        }
        let mut out = [0u8; 16];
        for (o, pair) in out.iter_mut().zip(hex.chunks_exact(2)) {
            *o = pair[0] << 4 | pair[1];
        }
        Some(Key(out))
    }

    fn reversed(self) -> Self {
        let mut k = self.0;
        k.reverse();
        Key(k)
    }
}

/// Is this address one that the holder of `key` generated? Tools print the key in either
/// byte order, so both are tried. A chance match is about 1 in 8 million.
pub fn owns_address(key: Key, address: u64) -> bool {
    let resolvable = (address >> 46) & 0b11 == 0b01;
    resolvable && [key, key.reversed()].iter().any(|k| address_hash(k, address) == (address & 0xFF_FFFF) as u32)
}

fn address_hash(key: &Key, address: u64) -> u32 {
    let prand = ((address >> 24) & 0xFF_FFFF) as u32;
    let mut block = [0u8; 16];
    block[12..].copy_from_slice(&prand.to_be_bytes());
    let mut block = block.into();
    Aes128::new(&key.0.into()).encrypt_block(&mut block);
    u32::from_be_bytes([0, block[13], block[14], block[15]])
}

pub fn decrypt(key: Key, block: [u8; 16]) -> [u8; 16] {
    let mut block = block.into();
    Aes128::new(&key.0.into()).decrypt_block(&mut block);
    block.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sample data from the Bluetooth Core Specification (random address hash function `ah`).
    #[test]
    fn matches_the_bluetooth_specification_sample() {
        let key = Key::from_text("ec0234a3-57c8ad05-341010a6-0a397d9b").unwrap();
        let address = 0x7081_940d_fbaa;
        assert!(owns_address(key, address));
        assert!(owns_address(key.reversed(), address));
        assert!(!owns_address(key, address ^ 1));
        assert!(!owns_address(key, 0xC081_940D_FBAA));
    }

    #[test]
    fn key_text() {
        assert!(Key::from_text("too short").is_none());
        assert!(Key::from_text("zz0234a357c8ad05341010a60a397d9b").is_none());
        assert_eq!(format!("{:?}", Key::from_text(&"00".repeat(16)).unwrap()), "Key(hidden)");
    }
}
