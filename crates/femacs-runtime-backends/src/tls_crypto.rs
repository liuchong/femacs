//! Pure-Rust cryptographic primitives backing GnuTLS digests, HMACs, CBC ciphers, and AEAD (`C09`).

#![forbid(unsafe_code)]

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, BlockEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes128Gcm, Aes256Gcm};
use chacha20poly1305::ChaCha20Poly1305;
use hmac::{Hmac, Mac};
use md5::Md5;
use sha1::{Digest as _, Sha1};
use sha2::{Sha224, Sha256, Sha384, Sha512};

// GnuTLS digest/mac numeric IDs (preserving Lisp `:digest-algorithm-id` / `:mac-algorithm-id`).
pub const GNUTLS_DIG_UNKNOWN: u32 = 0;
pub const GNUTLS_DIG_MD5: u32 = 2;
pub const GNUTLS_DIG_SHA1: u32 = 3;
pub const GNUTLS_DIG_SHA256: u32 = 6;
pub const GNUTLS_DIG_SHA384: u32 = 7;
pub const GNUTLS_DIG_SHA512: u32 = 8;
pub const GNUTLS_DIG_SHA224: u32 = 9;

pub const GNUTLS_MAC_UNKNOWN: u32 = 0;
pub const GNUTLS_MAC_MD5: u32 = 2;
pub const GNUTLS_MAC_SHA1: u32 = 3;
pub const GNUTLS_MAC_SHA256: u32 = 6;
pub const GNUTLS_MAC_SHA384: u32 = 7;
pub const GNUTLS_MAC_SHA512: u32 = 8;
pub const GNUTLS_MAC_SHA224: u32 = 9;
pub const GNUTLS_MAC_AEAD: u32 = 200;

// GnuTLS cipher numeric IDs.
pub const GNUTLS_CIPHER_UNKNOWN: u32 = 0;
pub const GNUTLS_CIPHER_NULL: u32 = 1;
pub const GNUTLS_CIPHER_AES_128_CBC: u32 = 4;
pub const GNUTLS_CIPHER_AES_256_CBC: u32 = 5;
pub const GNUTLS_CIPHER_AES_192_CBC: u32 = 12;
pub const GNUTLS_CIPHER_AES_128_CFB8: u32 = 29;
pub const GNUTLS_CIPHER_AES_192_CFB8: u32 = 30;
pub const GNUTLS_CIPHER_AES_256_CFB8: u32 = 31;
pub const GNUTLS_CIPHER_CHACHA20_POLY1305: u32 = 36;
pub const GNUTLS_CIPHER_AES_128_GCM: u32 = 93;
pub const GNUTLS_CIPHER_AES_256_GCM: u32 = 94;
pub const GNUTLS_CIPHER_AES_128_CTR: u32 = 101;
pub const GNUTLS_CIPHER_AES_192_CTR: u32 = 102;
pub const GNUTLS_CIPHER_AES_256_CTR: u32 = 103;

pub static DIGEST_LIST: [u32; 7] = [
    GNUTLS_DIG_MD5,
    GNUTLS_DIG_SHA1,
    GNUTLS_DIG_SHA224,
    GNUTLS_DIG_SHA256,
    GNUTLS_DIG_SHA384,
    GNUTLS_DIG_SHA512,
    0,
];

pub static MAC_LIST: [u32; 8] = [
    GNUTLS_MAC_MD5,
    GNUTLS_MAC_SHA1,
    GNUTLS_MAC_SHA224,
    GNUTLS_MAC_SHA256,
    GNUTLS_MAC_SHA384,
    GNUTLS_MAC_SHA512,
    GNUTLS_MAC_AEAD,
    0,
];

pub static CIPHER_LIST: [u32; 14] = [
    GNUTLS_CIPHER_NULL,
    GNUTLS_CIPHER_AES_128_CBC,
    GNUTLS_CIPHER_AES_192_CBC,
    GNUTLS_CIPHER_AES_256_CBC,
    GNUTLS_CIPHER_AES_128_CFB8,
    GNUTLS_CIPHER_AES_192_CFB8,
    GNUTLS_CIPHER_AES_256_CFB8,
    GNUTLS_CIPHER_AES_128_CTR,
    GNUTLS_CIPHER_AES_192_CTR,
    GNUTLS_CIPHER_AES_256_CTR,
    GNUTLS_CIPHER_AES_128_GCM,
    GNUTLS_CIPHER_AES_256_GCM,
    GNUTLS_CIPHER_CHACHA20_POLY1305,
    0,
];

pub fn digest_name_c(id: u32) -> Option<&'static core::ffi::CStr> {
    match id {
        GNUTLS_DIG_MD5 => Some(c"MD5"),
        GNUTLS_DIG_SHA1 => Some(c"SHA1"),
        GNUTLS_DIG_SHA224 => Some(c"SHA224"),
        GNUTLS_DIG_SHA256 => Some(c"SHA256"),
        GNUTLS_DIG_SHA384 => Some(c"SHA384"),
        GNUTLS_DIG_SHA512 => Some(c"SHA512"),
        _ => None,
    }
}

pub fn digest_len(id: u32) -> u32 {
    match id {
        GNUTLS_DIG_MD5 => 16,
        GNUTLS_DIG_SHA1 => 20,
        GNUTLS_DIG_SHA224 => 28,
        GNUTLS_DIG_SHA256 => 32,
        GNUTLS_DIG_SHA384 => 48,
        GNUTLS_DIG_SHA512 => 64,
        _ => 0,
    }
}

pub fn mac_name_c(id: u32) -> Option<&'static core::ffi::CStr> {
    match id {
        GNUTLS_MAC_AEAD => Some(c"AEAD"),
        _ => digest_name_c(id),
    }
}

pub fn mac_len(id: u32) -> u32 {
    digest_len(id)
}

pub fn mac_key_size(id: u32) -> usize {
    digest_len(id) as usize
}

pub fn cipher_name_c(id: u32) -> Option<&'static core::ffi::CStr> {
    match id {
        GNUTLS_CIPHER_NULL => Some(c"NULL"),
        GNUTLS_CIPHER_AES_128_CBC => Some(c"AES-128-CBC"),
        GNUTLS_CIPHER_AES_192_CBC => Some(c"AES-192-CBC"),
        GNUTLS_CIPHER_AES_256_CBC => Some(c"AES-256-CBC"),
        GNUTLS_CIPHER_AES_128_CFB8 => Some(c"AES-128-CFB8"),
        GNUTLS_CIPHER_AES_192_CFB8 => Some(c"AES-192-CFB8"),
        GNUTLS_CIPHER_AES_256_CFB8 => Some(c"AES-256-CFB8"),
        GNUTLS_CIPHER_AES_128_CTR => Some(c"AES-128-CTR"),
        GNUTLS_CIPHER_AES_192_CTR => Some(c"AES-192-CTR"),
        GNUTLS_CIPHER_AES_256_CTR => Some(c"AES-256-CTR"),
        GNUTLS_CIPHER_AES_128_GCM => Some(c"AES-128-GCM"),
        GNUTLS_CIPHER_AES_256_GCM => Some(c"AES-256-GCM"),
        GNUTLS_CIPHER_CHACHA20_POLY1305 => Some(c"CHACHA20-POLY1305"),
        _ => None,
    }
}

pub fn cipher_key_size(id: u32) -> usize {
    match id {
        GNUTLS_CIPHER_AES_128_CBC
        | GNUTLS_CIPHER_AES_128_CFB8
        | GNUTLS_CIPHER_AES_128_CTR
        | GNUTLS_CIPHER_AES_128_GCM => 16,
        GNUTLS_CIPHER_AES_192_CBC
        | GNUTLS_CIPHER_AES_192_CFB8
        | GNUTLS_CIPHER_AES_192_CTR => 24,
        GNUTLS_CIPHER_AES_256_CBC
        | GNUTLS_CIPHER_AES_256_CFB8
        | GNUTLS_CIPHER_AES_256_CTR
        | GNUTLS_CIPHER_AES_256_GCM
        | GNUTLS_CIPHER_CHACHA20_POLY1305 => 32,
        _ => 0,
    }
}

pub fn cipher_block_size(id: u32) -> u32 {
    match id {
        GNUTLS_CIPHER_NULL => 1,
        GNUTLS_CIPHER_AES_128_CBC | GNUTLS_CIPHER_AES_192_CBC | GNUTLS_CIPHER_AES_256_CBC => 16,
        GNUTLS_CIPHER_AES_128_CFB8
        | GNUTLS_CIPHER_AES_192_CFB8
        | GNUTLS_CIPHER_AES_256_CFB8
        | GNUTLS_CIPHER_AES_128_CTR
        | GNUTLS_CIPHER_AES_192_CTR
        | GNUTLS_CIPHER_AES_256_CTR
        | GNUTLS_CIPHER_AES_128_GCM
        | GNUTLS_CIPHER_AES_256_GCM
        | GNUTLS_CIPHER_CHACHA20_POLY1305 => 1,
        _ => 0,
    }
}

pub fn cipher_iv_size(id: u32) -> u32 {
    match id {
        GNUTLS_CIPHER_AES_128_CBC
        | GNUTLS_CIPHER_AES_192_CBC
        | GNUTLS_CIPHER_AES_256_CBC
        | GNUTLS_CIPHER_AES_128_CFB8
        | GNUTLS_CIPHER_AES_192_CFB8
        | GNUTLS_CIPHER_AES_256_CFB8
        | GNUTLS_CIPHER_AES_128_CTR
        | GNUTLS_CIPHER_AES_192_CTR
        | GNUTLS_CIPHER_AES_256_CTR => 16,
        GNUTLS_CIPHER_AES_128_GCM | GNUTLS_CIPHER_AES_256_GCM | GNUTLS_CIPHER_CHACHA20_POLY1305 => {
            12
        }
        _ => 0,
    }
}

pub fn cipher_tag_size(id: u32) -> u32 {
    match id {
        GNUTLS_CIPHER_AES_128_GCM | GNUTLS_CIPHER_AES_256_GCM | GNUTLS_CIPHER_CHACHA20_POLY1305 => {
            16
        }
        _ => 0,
    }
}

pub enum HashState {
    Md5(Md5),
    Sha1(Sha1),
    Sha224(Sha224),
    Sha256(Sha256),
    Sha384(Sha384),
    Sha512(Sha512),
}

impl HashState {
    pub fn new(alg: u32) -> Option<Self> {
        match alg {
            GNUTLS_DIG_MD5 => Some(Self::Md5(Md5::new())),
            GNUTLS_DIG_SHA1 => Some(Self::Sha1(Sha1::new())),
            GNUTLS_DIG_SHA224 => Some(Self::Sha224(Sha224::new())),
            GNUTLS_DIG_SHA256 => Some(Self::Sha256(Sha256::new())),
            GNUTLS_DIG_SHA384 => Some(Self::Sha384(Sha384::new())),
            GNUTLS_DIG_SHA512 => Some(Self::Sha512(Sha512::new())),
            _ => None,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        match self {
            Self::Md5(h) => h.update(data),
            Self::Sha1(h) => h.update(data),
            Self::Sha224(h) => h.update(data),
            Self::Sha256(h) => h.update(data),
            Self::Sha384(h) => h.update(data),
            Self::Sha512(h) => h.update(data),
        }
    }

    pub fn output_reset(&mut self) -> Vec<u8> {
        match self {
            Self::Md5(h) => h.finalize_reset().to_vec(),
            Self::Sha1(h) => h.finalize_reset().to_vec(),
            Self::Sha224(h) => h.finalize_reset().to_vec(),
            Self::Sha256(h) => h.finalize_reset().to_vec(),
            Self::Sha384(h) => h.finalize_reset().to_vec(),
            Self::Sha512(h) => h.finalize_reset().to_vec(),
        }
    }
}

pub enum HmacState {
    Md5(Hmac<Md5>),
    Sha1(Hmac<Sha1>),
    Sha224(Hmac<Sha224>),
    Sha256(Hmac<Sha256>),
    Sha384(Hmac<Sha384>),
    Sha512(Hmac<Sha512>),
}

impl HmacState {
    pub fn new(alg: u32, key: &[u8]) -> Option<Self> {
        match alg {
            GNUTLS_MAC_MD5 => <Hmac<Md5> as Mac>::new_from_slice(key).ok().map(Self::Md5),
            GNUTLS_MAC_SHA1 => <Hmac<Sha1> as Mac>::new_from_slice(key).ok().map(Self::Sha1),
            GNUTLS_MAC_SHA224 => <Hmac<Sha224> as Mac>::new_from_slice(key).ok().map(Self::Sha224),
            GNUTLS_MAC_SHA256 => <Hmac<Sha256> as Mac>::new_from_slice(key).ok().map(Self::Sha256),
            GNUTLS_MAC_SHA384 => <Hmac<Sha384> as Mac>::new_from_slice(key).ok().map(Self::Sha384),
            GNUTLS_MAC_SHA512 => <Hmac<Sha512> as Mac>::new_from_slice(key).ok().map(Self::Sha512),
            _ => None,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        match self {
            Self::Md5(h) => h.update(data),
            Self::Sha1(h) => h.update(data),
            Self::Sha224(h) => h.update(data),
            Self::Sha256(h) => h.update(data),
            Self::Sha384(h) => h.update(data),
            Self::Sha512(h) => h.update(data),
        }
    }

    pub fn output_reset(&mut self) -> Vec<u8> {
        match self {
            Self::Md5(h) => h.finalize_reset().into_bytes().to_vec(),
            Self::Sha1(h) => h.finalize_reset().into_bytes().to_vec(),
            Self::Sha224(h) => h.finalize_reset().into_bytes().to_vec(),
            Self::Sha256(h) => h.finalize_reset().into_bytes().to_vec(),
            Self::Sha384(h) => h.finalize_reset().into_bytes().to_vec(),
            Self::Sha512(h) => h.finalize_reset().into_bytes().to_vec(),
        }
    }
}

enum CbcKey {
    Aes128(Aes128),
    Aes192(Aes192),
    Aes256(Aes256),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CipherMode {
    Cbc,
    Cfb8,
    Ctr,
}

pub struct CipherHandle {
    key: CbcKey,
    mode: CipherMode,
    iv: [u8; 16],
    keystream: [u8; 16],
    ks_pos: usize,
}

impl CipherHandle {
    pub fn new(alg: u32, key_bytes: &[u8], iv_bytes: &[u8]) -> Result<Self, &'static str> {
        let (key, mode) = match alg {
            GNUTLS_CIPHER_AES_128_CBC => (
                CbcKey::Aes128(Aes128::new_from_slice(key_bytes).map_err(|_| "bad AES-128 key")?),
                CipherMode::Cbc,
            ),
            GNUTLS_CIPHER_AES_192_CBC => (
                CbcKey::Aes192(Aes192::new_from_slice(key_bytes).map_err(|_| "bad AES-192 key")?),
                CipherMode::Cbc,
            ),
            GNUTLS_CIPHER_AES_256_CBC => (
                CbcKey::Aes256(Aes256::new_from_slice(key_bytes).map_err(|_| "bad AES-256 key")?),
                CipherMode::Cbc,
            ),
            GNUTLS_CIPHER_AES_128_CFB8 => (
                CbcKey::Aes128(Aes128::new_from_slice(key_bytes).map_err(|_| "bad AES-128 key")?),
                CipherMode::Cfb8,
            ),
            GNUTLS_CIPHER_AES_192_CFB8 => (
                CbcKey::Aes192(Aes192::new_from_slice(key_bytes).map_err(|_| "bad AES-192 key")?),
                CipherMode::Cfb8,
            ),
            GNUTLS_CIPHER_AES_256_CFB8 => (
                CbcKey::Aes256(Aes256::new_from_slice(key_bytes).map_err(|_| "bad AES-256 key")?),
                CipherMode::Cfb8,
            ),
            GNUTLS_CIPHER_AES_128_CTR => (
                CbcKey::Aes128(Aes128::new_from_slice(key_bytes).map_err(|_| "bad AES-128 key")?),
                CipherMode::Ctr,
            ),
            GNUTLS_CIPHER_AES_192_CTR => (
                CbcKey::Aes192(Aes192::new_from_slice(key_bytes).map_err(|_| "bad AES-192 key")?),
                CipherMode::Ctr,
            ),
            GNUTLS_CIPHER_AES_256_CTR => (
                CbcKey::Aes256(Aes256::new_from_slice(key_bytes).map_err(|_| "bad AES-256 key")?),
                CipherMode::Ctr,
            ),
            _ => return Err("unsupported symmetric cipher"),
        };
        let mut iv = [0u8; 16];
        let copy_n = iv_bytes.len().min(16);
        iv[..copy_n].copy_from_slice(&iv_bytes[..copy_n]);
        Ok(Self {
            key,
            mode,
            iv,
            keystream: [0u8; 16],
            ks_pos: 16,
        })
    }

    pub fn set_iv(&mut self, iv_bytes: &[u8]) {
        self.iv = [0u8; 16];
        let copy_n = iv_bytes.len().min(16);
        self.iv[..copy_n].copy_from_slice(&iv_bytes[..copy_n]);
        self.ks_pos = 16;
    }

    fn encrypt_aes_block(&self, block: &mut [u8; 16]) {
        let ga = GenericArray::from_mut_slice(block);
        match &self.key {
            CbcKey::Aes128(c) => c.encrypt_block(ga),
            CbcKey::Aes192(c) => c.encrypt_block(ga),
            CbcKey::Aes256(c) => c.encrypt_block(ga),
        }
    }

    fn decrypt_aes_block(&self, block: &mut [u8; 16]) {
        let ga = GenericArray::from_mut_slice(block);
        match &self.key {
            CbcKey::Aes128(c) => c.decrypt_block(ga),
            CbcKey::Aes192(c) => c.decrypt_block(ga),
            CbcKey::Aes256(c) => c.decrypt_block(ga),
        }
    }

    fn increment_counter(iv: &mut [u8; 16]) {
        for b in iv.iter_mut().rev() {
            let (next, overflow) = b.overflowing_add(1);
            *b = next;
            if !overflow {
                break;
            }
        }
    }

    fn apply_ctr(&mut self, input: &[u8], output: &mut [u8]) {
        for (src, dst) in input.iter().zip(output.iter_mut()) {
            if self.ks_pos >= 16 {
                let mut blk = self.iv;
                self.encrypt_aes_block(&mut blk);
                self.keystream = blk;
                self.ks_pos = 0;
                Self::increment_counter(&mut self.iv);
            }
            *dst = *src ^ self.keystream[self.ks_pos];
            self.ks_pos += 1;
        }
    }

    pub fn encrypt_blocks(&mut self, plaintext: &[u8], ciphertext: &mut [u8]) -> Result<(), ()> {
        if plaintext.len() != ciphertext.len() {
            return Err(());
        }
        match self.mode {
            CipherMode::Cbc => {
                if plaintext.len() % 16 != 0 {
                    return Err(());
                }
                for (p_blk, c_blk) in plaintext.chunks_exact(16).zip(ciphertext.chunks_exact_mut(16))
                {
                    let mut block = [0u8; 16];
                    for i in 0..16 {
                        block[i] = p_blk[i] ^ self.iv[i];
                    }
                    self.encrypt_aes_block(&mut block);
                    c_blk.copy_from_slice(&block);
                    self.iv = block;
                }
            }
            CipherMode::Cfb8 => {
                for (&p, c) in plaintext.iter().zip(ciphertext.iter_mut()) {
                    let mut blk = self.iv;
                    self.encrypt_aes_block(&mut blk);
                    let out = p ^ blk[0];
                    *c = out;
                    self.iv.rotate_left(1);
                    self.iv[15] = out;
                }
            }
            CipherMode::Ctr => self.apply_ctr(plaintext, ciphertext),
        }
        Ok(())
    }

    pub fn decrypt_blocks(&mut self, ciphertext: &[u8], plaintext: &mut [u8]) -> Result<(), ()> {
        if ciphertext.len() != plaintext.len() {
            return Err(());
        }
        match self.mode {
            CipherMode::Cbc => {
                if ciphertext.len() % 16 != 0 {
                    return Err(());
                }
                for (c_blk, p_blk) in ciphertext.chunks_exact(16).zip(plaintext.chunks_exact_mut(16))
                {
                    let mut prev = [0u8; 16];
                    prev.copy_from_slice(c_blk);
                    let mut block = prev;
                    self.decrypt_aes_block(&mut block);
                    for i in 0..16 {
                        p_blk[i] = block[i] ^ self.iv[i];
                    }
                    self.iv = prev;
                }
            }
            CipherMode::Cfb8 => {
                for (&c, p) in ciphertext.iter().zip(plaintext.iter_mut()) {
                    let mut blk = self.iv;
                    self.encrypt_aes_block(&mut blk);
                    *p = c ^ blk[0];
                    self.iv.rotate_left(1);
                    self.iv[15] = c;
                }
            }
            CipherMode::Ctr => self.apply_ctr(ciphertext, plaintext),
        }
        Ok(())
    }
}

pub enum AeadHandle {
    Aes128Gcm(Aes128Gcm),
    Aes256Gcm(Aes256Gcm),
    ChaCha20Poly1305(ChaCha20Poly1305),
}

impl AeadHandle {
    pub fn new(alg: u32, key_bytes: &[u8]) -> Result<Self, &'static str> {
        match alg {
            GNUTLS_CIPHER_AES_128_GCM => Aes128Gcm::new_from_slice(key_bytes)
                .map(Self::Aes128Gcm)
                .map_err(|_| "bad AES-128-GCM key"),
            GNUTLS_CIPHER_AES_256_GCM => Aes256Gcm::new_from_slice(key_bytes)
                .map(Self::Aes256Gcm)
                .map_err(|_| "bad AES-256-GCM key"),
            GNUTLS_CIPHER_CHACHA20_POLY1305 => ChaCha20Poly1305::new_from_slice(key_bytes)
                .map(Self::ChaCha20Poly1305)
                .map_err(|_| "bad ChaCha20-Poly1305 key"),
            _ => Err("unsupported AEAD cipher"),
        }
    }

    pub fn encrypt(&self, nonce: &[u8], auth: &[u8], msg: &[u8]) -> Result<Vec<u8>, ()> {
        if nonce.len() != 12 {
            return Err(());
        }
        let payload = Payload { msg, aad: auth };
        match self {
            Self::Aes128Gcm(c) => c
                .encrypt(GenericArray::from_slice(nonce), payload)
                .map_err(|_| ()),
            Self::Aes256Gcm(c) => c
                .encrypt(GenericArray::from_slice(nonce), payload)
                .map_err(|_| ()),
            Self::ChaCha20Poly1305(c) => c
                .encrypt(GenericArray::from_slice(nonce), payload)
                .map_err(|_| ()),
        }
    }

    pub fn decrypt(&self, nonce: &[u8], auth: &[u8], ctext: &[u8]) -> Result<Vec<u8>, ()> {
        if nonce.len() != 12 {
            return Err(());
        }
        let payload = Payload { msg: ctext, aad: auth };
        match self {
            Self::Aes128Gcm(c) => c
                .decrypt(GenericArray::from_slice(nonce), payload)
                .map_err(|_| ()),
            Self::Aes256Gcm(c) => c
                .decrypt(GenericArray::from_slice(nonce), payload)
                .map_err(|_| ()),
            Self::ChaCha20Poly1305(c) => c
                .decrypt(GenericArray::from_slice(nonce), payload)
                .map_err(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_and_rfc4231_hmac_vectors() {
        let mut h = HashState::new(GNUTLS_DIG_SHA256).unwrap();
        h.update(b"abc");
        let got = h.output_reset();
        let hex: String = got.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut md5 = HashState::new(GNUTLS_DIG_MD5).unwrap();
        md5.update(b"abc");
        let md5_hex: String = md5.output_reset().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(md5_hex, "900150983cd24fb0d6963f7d28e17f72");

        // RFC 4231 Test Case 1 (HMAC-SHA256).
        let key = [0x0bu8; 20];
        let mut mac = HmacState::new(GNUTLS_MAC_SHA256, &key).unwrap();
        mac.update(b"Hi There");
        let tag_hex: String = mac.output_reset().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            tag_hex,
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn symmetric_cbc_cfb8_ctr_and_aead_roundtrips() {
        assert!(CIPHER_LIST.iter().filter(|&&id| id > 1).count() >= 11);

        let pt_block = b"0123456789abcdefFEmacsBlockTest!";
        let iv = [7u8; 16];
        for &(id, klen) in &[
            (GNUTLS_CIPHER_AES_128_CBC, 16usize),
            (GNUTLS_CIPHER_AES_192_CBC, 24),
            (GNUTLS_CIPHER_AES_256_CBC, 32),
            (GNUTLS_CIPHER_AES_128_CFB8, 16),
            (GNUTLS_CIPHER_AES_192_CFB8, 24),
            (GNUTLS_CIPHER_AES_256_CFB8, 32),
            (GNUTLS_CIPHER_AES_128_CTR, 16),
            (GNUTLS_CIPHER_AES_192_CTR, 24),
            (GNUTLS_CIPHER_AES_256_CTR, 32),
        ] {
            let key = vec![0x42u8; klen];
            let mut enc = CipherHandle::new(id, &key, &iv).unwrap();
            let mut ct = vec![0u8; pt_block.len()];
            enc.encrypt_blocks(pt_block, &mut ct).unwrap();
            assert_ne!(&ct[..], pt_block);

            let mut dec = CipherHandle::new(id, &key, &iv).unwrap();
            let mut out = vec![0u8; pt_block.len()];
            dec.decrypt_blocks(&ct, &mut out).unwrap();
            assert_eq!(&out[..], pt_block);

            // Reset IV reuse test
            dec.set_iv(&iv);
            let mut out2 = vec![0u8; pt_block.len()];
            dec.decrypt_blocks(&ct, &mut out2).unwrap();
            assert_eq!(&out2[..], pt_block);
        }

        for &(id, klen) in &[
            (GNUTLS_CIPHER_AES_128_GCM, 16usize),
            (GNUTLS_CIPHER_AES_256_GCM, 32),
            (GNUTLS_CIPHER_CHACHA20_POLY1305, 32),
        ] {
            let key = vec![0x11u8; klen];
            let nonce = [0x22u8; 12];
            let aad = b"aad-header";
            let msg = b"pure-rust-aead-message";
            let aead = AeadHandle::new(id, &key).unwrap();
            let mut ctext = aead.encrypt(&nonce, aad, msg).unwrap();
            let plain = aead.decrypt(&nonce, aad, &ctext).unwrap();
            assert_eq!(plain, msg);
            ctext[0] ^= 0x01;
            assert!(aead.decrypt(&nonce, aad, &ctext).is_err());
        }
    }
}
