use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};

use crate::proto::WfbError;

pub struct WfbCipher {
    cipher: ChaCha20Poly1305,
}

impl WfbCipher {
    pub fn new(key: &[u8; 32]) -> Self {
        let key = chacha20poly1305::Key::from_slice(key);
        Self {
            cipher: ChaCha20Poly1305::new(key),
        }
    }

    fn build_nonce(stream_id: u32, seq: u32) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[..4].copy_from_slice(&stream_id.to_be_bytes());
        nonce[4..8].copy_from_slice(&seq.to_be_bytes());
        nonce
    }

    pub fn encrypt(&self, plaintext: &[u8], stream_id: u32, seq: u32) -> Result<Vec<u8>, WfbError> {
        let nonce_bytes = Self::build_nonce(stream_id, seq);
        let nonce = Nonce::from_slice(&nonce_bytes);
        self.cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| WfbError::InvalidArgument(format!("encrypt failed: {e}")))
    }

    pub fn decrypt(
        &self,
        ciphertext: &[u8],
        stream_id: u32,
        seq: u32,
    ) -> Result<Vec<u8>, WfbError> {
        let nonce_bytes = Self::build_nonce(stream_id, seq);
        let nonce = Nonce::from_slice(&nonce_bytes);
        self.cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| WfbError::InvalidArgument(format!("decrypt failed: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let key = [0x42u8; 32];
        let cipher = WfbCipher::new(&key);
        let plaintext = b"hello mesh world";
        let encrypted = cipher.encrypt(plaintext, 1, 42).unwrap();
        assert_ne!(encrypted, plaintext);
        let decrypted = cipher.decrypt(&encrypted, 1, 42).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn different_seq_produces_different_ciphertext() {
        let key = [0x42u8; 32];
        let cipher = WfbCipher::new(&key);
        let plaintext = b"same payload";
        let a = cipher.encrypt(plaintext, 1, 100).unwrap();
        let b = cipher.encrypt(plaintext, 1, 200).unwrap();
        assert_ne!(a, b, "different seq should produce different ciphertext");
    }

    #[test]
    fn decrypt_wrong_seq_fails() {
        let key = [0x42u8; 32];
        let cipher = WfbCipher::new(&key);
        let encrypted = cipher.encrypt(b"test", 1, 42).unwrap();
        assert!(cipher.decrypt(&encrypted, 1, 99).is_err());
    }

    #[test]
    fn decrypt_wrong_key_fails() {
        let key_a = [0x42u8; 32];
        let key_b = [0x99u8; 32];
        let cipher_a = WfbCipher::new(&key_a);
        let cipher_b = WfbCipher::new(&key_b);
        let encrypted = cipher_a.encrypt(b"test", 1, 42).unwrap();
        assert!(cipher_b.decrypt(&encrypted, 1, 42).is_err());
    }

    #[test]
    fn different_stream_id_produces_different_ciphertext() {
        let key = [0x42u8; 32];
        let cipher = WfbCipher::new(&key);
        let plaintext = b"test";
        let a = cipher.encrypt(plaintext, 1, 42).unwrap();
        let b = cipher.encrypt(plaintext, 2, 42).unwrap();
        assert_ne!(a, b);
    }
}
