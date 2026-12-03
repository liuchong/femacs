//! Pure-Rust X.509 certificate inspection, PEM/DER import-export, and WebPKI verification (`C09`).

#![forbid(unsafe_code)]

use core::ffi::CStr;
use std::time::{SystemTime, UNIX_EPOCH};

use rustls_pki_types::{CertificateDer, ServerName, TrustAnchor, UnixTime};
use webpki::{anchor_from_trusted_cert, EndEntityCert, Error as WebPkiError, KeyUsage as WebPkiKeyUsage};
use sha1::{Digest as _, Sha1};
use sha2::Sha256;
use x509_parser::prelude::*;

pub const GNUTLS_PK_RSA: u32 = 1;
pub const GNUTLS_PK_ECDSA: u32 = 4;
pub const GNUTLS_PK_EDDSA_ED25519: u32 = 6;

pub const GNUTLS_SEC_LOW: u32 = 1;
pub const GNUTLS_SEC_LEGACY: u32 = 2;
pub const GNUTLS_SEC_MEDIUM: u32 = 3;
pub const GNUTLS_SEC_HIGH: u32 = 4;
pub const GNUTLS_SEC_ULTRA: u32 = 5;

pub const GNUTLS_SIGN_RSA_SHA256: u32 = 17;
pub const GNUTLS_SIGN_RSA_SHA384: u32 = 18;
pub const GNUTLS_SIGN_RSA_SHA512: u32 = 19;
pub const GNUTLS_SIGN_ECDSA_SHA256: u32 = 32;
pub const GNUTLS_SIGN_ECDSA_SHA384: u32 = 33;
pub const GNUTLS_SIGN_ED25519: u32 = 51;

pub const GNUTLS_CERT_INVALID: u32 = 1 << 1;
pub const GNUTLS_CERT_SIGNER_NOT_FOUND: u32 = 1 << 6;
pub const GNUTLS_CERT_SIGNER_NOT_CA: u32 = 1 << 7;
pub const GNUTLS_CERT_INSECURE_ALGORITHM: u32 = 1 << 8;
pub const GNUTLS_CERT_NOT_ACTIVATED: u32 = 1 << 9;
pub const GNUTLS_CERT_EXPIRED: u32 = 1 << 10;
pub const GNUTLS_CERT_SIGNATURE_FAILURE: u32 = 1 << 11;
pub const GNUTLS_CERT_PURPOSE_MISMATCH: u32 = 1 << 18;

#[derive(Debug, Clone)]
pub struct ParsedX509Cert {
    pub der: Vec<u8>,
}

impl ParsedX509Cert {
    pub fn from_der(der: &[u8]) -> Result<Self, ()> {
        if der.is_empty() {
            return Err(());
        }
        X509Certificate::from_der(der).map_err(|_| ())?;
        Ok(Self { der: der.to_vec() })
    }

    pub fn from_pem(pem_bytes: &[u8]) -> Result<Self, ()> {
        let mut cursor = std::io::Cursor::new(pem_bytes);
        let certs: Vec<_> = rustls_pemfile::certs(&mut cursor)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| ())?;
        let first = certs.first().ok_or(())?;
        Self::from_der(first.as_ref())
    }

    pub fn to_pem(&self) -> String {
        let b64 = base64_encode(&self.der);
        let mut out = String::from("-----BEGIN CERTIFICATE-----\n");
        for chunk in b64.as_bytes().chunks(64) {
            out.push_str(core::str::from_utf8(chunk).unwrap_or(""));
            out.push('\n');
        }
        out.push_str("-----END CERTIFICATE-----\n");
        out
    }

    fn parsed(&self) -> Result<X509Certificate<'_>, ()> {
        X509Certificate::from_der(&self.der)
            .map(|(_, c)| c)
            .map_err(|_| ())
    }

    pub fn version(&self) -> i32 {
        self.parsed()
            .map(|c| (c.version().0 + 1) as i32)
            .unwrap_or(-1)
    }

    pub fn serial_bytes(&self) -> Vec<u8> {
        self.parsed()
            .map(|c| c.raw_serial().to_vec())
            .unwrap_or_default()
    }

    pub fn subject_dn(&self) -> String {
        self.parsed()
            .map(|c| format_x509_name(c.subject()))
            .unwrap_or_default()
    }

    pub fn issuer_dn(&self) -> String {
        self.parsed()
            .map(|c| format_x509_name(c.issuer()))
            .unwrap_or_default()
    }

    pub fn activation_time(&self) -> i64 {
        self.parsed()
            .map(|c| c.validity().not_before.timestamp())
            .unwrap_or(-1)
    }

    pub fn expiration_time(&self) -> i64 {
        self.parsed()
            .map(|c| c.validity().not_after.timestamp())
            .unwrap_or(-1)
    }

    pub fn fingerprint_sha1(&self) -> Vec<u8> {
        Sha1::digest(&self.der).to_vec()
    }

    pub fn fingerprint_sha256(&self) -> Vec<u8> {
        Sha256::digest(&self.der).to_vec()
    }

    pub fn key_id(&self, sha256: bool) -> Vec<u8> {
        let Ok(c) = self.parsed() else {
            return Vec::new();
        };
        let key_bytes = c.public_key().subject_public_key.as_ref();
        if sha256 {
            Sha256::digest(key_bytes).to_vec()
        } else {
            Sha1::digest(key_bytes).to_vec()
        }
    }

    pub fn pk_algorithm_and_bits(&self) -> (u32, u32) {
        let Ok(c) = self.parsed() else {
            return (0, 0);
        };
        let spki = c.public_key();
        let oid = spki.algorithm.algorithm.to_id_string();
        match oid.as_str() {
            "1.2.840.113549.1.1.1" => {
                // RSA public key bit length inferred from key modulus byte count.
                let bytes = spki.subject_public_key.data.len();
                let bits = match bytes {
                    0..=150 => 1024,
                    151..=280 => 2048,
                    281..=410 => 3072,
                    _ => 4096,
                };
                (GNUTLS_PK_RSA, bits)
            }
            "1.2.840.10045.2.1" => {
                let raw_len = spki.subject_public_key.data.len();
                let bits = if raw_len >= 95 { 384 } else { 256 };
                (GNUTLS_PK_ECDSA, bits)
            }
            "1.3.101.112" => (GNUTLS_PK_EDDSA_ED25519, 256),
            _ => (GNUTLS_PK_RSA, 2048),
        }
    }

    pub fn signature_algorithm_id(&self) -> u32 {
        let Ok(c) = self.parsed() else {
            return 0;
        };
        let oid = c.signature_algorithm.algorithm.to_id_string();
        match oid.as_str() {
            "1.2.840.113549.1.1.11" => GNUTLS_SIGN_RSA_SHA256,
            "1.2.840.113549.1.1.12" => GNUTLS_SIGN_RSA_SHA384,
            "1.2.840.113549.1.1.13" => GNUTLS_SIGN_RSA_SHA512,
            "1.2.840.10045.4.3.2" => GNUTLS_SIGN_ECDSA_SHA256,
            "1.2.840.10045.4.3.3" => GNUTLS_SIGN_ECDSA_SHA384,
            "1.3.101.112" => GNUTLS_SIGN_ED25519,
            _ => GNUTLS_SIGN_RSA_SHA256,
        }
    }

    pub fn issuer_unique_id(&self) -> Option<Vec<u8>> {
        self.parsed()
            .ok()
            .and_then(|c| c.tbs_certificate.issuer_uid.as_ref().map(|u| u.0.data.to_vec()))
    }

    pub fn subject_unique_id(&self) -> Option<Vec<u8>> {
        self.parsed()
            .ok()
            .and_then(|c| c.tbs_certificate.subject_uid.as_ref().map(|u| u.0.data.to_vec()))
    }

    pub fn check_hostname(&self, hostname: &str) -> bool {
        if hostname.is_empty() {
            return false;
        }
        let cert_der = CertificateDer::from(self.der.as_slice());
        let Ok(ee) = EndEntityCert::try_from(&cert_der) else {
            return false;
        };
        if let Ok(sname) = ServerName::try_from(hostname) {
            if ee.verify_is_valid_for_subject_name(&sname).is_ok() {
                return true;
            }
        }
        // RFC 6125 CN fallback strictly when the certificate carries no SubjectAltName extension.
        if let Ok(parsed) = self.parsed() {
            let has_san = parsed.subject_alternative_name().ok().flatten().is_some();
            if !has_san {
                for cn in parsed.subject().iter_common_name() {
                    if let Ok(cn_str) = cn.as_str() {
                        if wildcard_match(cn_str, hostname) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn format_print(&self) -> String {
        let (pk_id, bits) = self.pk_algorithm_and_bits();
        let pk_name = pk_algorithm_name_c(pk_id)
            .and_then(|c| c.to_str().ok())
            .unwrap_or("Unknown");
        let sig_name = sign_algorithm_name_c(self.signature_algorithm_id())
            .and_then(|c| c.to_str().ok())
            .unwrap_or("Unknown");
        let fp256 = hex_colons(&self.fingerprint_sha256());
        let fp1 = hex_colons(&self.fingerprint_sha1());
        let serial = hex_colons(&self.serial_bytes());
        format!(
            "X.509 Certificate Information:\n\
             \tVersion: {}\n\
             \tSerial Number (hex): {}\n\
             \tIssuer: {}\n\
             \tValidity:\n\
             \t\tNot Before: {}\n\
             \t\tNot After: {}\n\
             \tSubject: {}\n\
             \tSubject Public Key Algorithm: {} ({} bits)\n\
             \tSignature Algorithm: {}\n\
             \tSHA1 Fingerprint: {}\n\
             \tSHA256 Fingerprint: {}\n",
            self.version(),
            serial,
            self.issuer_dn(),
            self.activation_time(),
            self.expiration_time(),
            self.subject_dn(),
            pk_name,
            bits,
            sig_name,
            fp1,
            fp256,
        )
    }
}

pub fn pk_algorithm_name_c(alg: u32) -> Option<&'static CStr> {
    match alg {
        GNUTLS_PK_RSA => Some(c"RSA"),
        GNUTLS_PK_ECDSA => Some(c"EC/ECDSA"),
        GNUTLS_PK_EDDSA_ED25519 => Some(c"Ed25519"),
        _ => None,
    }
}

pub fn bits_to_sec_param(bits: u32, pk: u32) -> u32 {
    if pk == GNUTLS_PK_ECDSA || pk == GNUTLS_PK_EDDSA_ED25519 {
        if bits >= 512 {
            GNUTLS_SEC_ULTRA
        } else if bits >= 256 {
            GNUTLS_SEC_HIGH
        } else {
            GNUTLS_SEC_MEDIUM
        }
    } else if bits >= 15360 {
        GNUTLS_SEC_ULTRA
    } else if bits >= 3072 {
        GNUTLS_SEC_HIGH
    } else if bits >= 2048 {
        GNUTLS_SEC_MEDIUM
    } else if bits >= 1024 {
        GNUTLS_SEC_LEGACY
    } else {
        GNUTLS_SEC_LOW
    }
}

pub fn sec_param_name_c(param: u32) -> &'static CStr {
    match param {
        GNUTLS_SEC_LOW => c"LOW",
        GNUTLS_SEC_LEGACY => c"LEGACY",
        GNUTLS_SEC_MEDIUM => c"MEDIUM",
        GNUTLS_SEC_HIGH => c"HIGH",
        GNUTLS_SEC_ULTRA => c"ULTRA",
        _ => c"UNKNOWN",
    }
}

pub fn sign_algorithm_name_c(alg: u32) -> Option<&'static CStr> {
    match alg {
        GNUTLS_SIGN_RSA_SHA256 => Some(c"RSA-SHA256"),
        GNUTLS_SIGN_RSA_SHA384 => Some(c"RSA-SHA384"),
        GNUTLS_SIGN_RSA_SHA512 => Some(c"RSA-SHA512"),
        GNUTLS_SIGN_ECDSA_SHA256 => Some(c"ECDSA-SHA256"),
        GNUTLS_SIGN_ECDSA_SHA384 => Some(c"ECDSA-SHA384"),
        GNUTLS_SIGN_ED25519 => Some(c"ED25519"),
        _ => None,
    }
}

/// Verify peer certificate chain against trust anchors using pure-Rust `rustls-webpki`.
pub fn verify_peer_chain_der(
    chain_der: &[Vec<u8>],
    trust_anchors_der: &[Vec<u8>],
    include_webpki_roots: bool,
) -> u32 {
    let Some(leaf_der) = chain_der.first() else {
        return GNUTLS_CERT_INVALID | GNUTLS_CERT_SIGNER_NOT_FOUND;
    };
    let leaf_cert = CertificateDer::from(leaf_der.as_slice());
    let Ok(ee) = EndEntityCert::try_from(&leaf_cert) else {
        return GNUTLS_CERT_INVALID;
    };
    let intermediates: Vec<CertificateDer<'_>> = chain_der[1..]
        .iter()
        .map(|d| CertificateDer::from(d.as_slice()))
        .collect();
    let mut anchors: Vec<TrustAnchor<'_>> = trust_anchors_der
        .iter()
        .filter_map(|d| {
            let cd = CertificateDer::from(d.as_slice());
            anchor_from_trusted_cert(&cd).ok().map(|ta| ta.to_owned())
        })
        .collect();
    if include_webpki_roots {
        anchors.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    }

    if anchors.is_empty() {
        return GNUTLS_CERT_INVALID | GNUTLS_CERT_SIGNER_NOT_FOUND;
    }

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now = UnixTime::since_unix_epoch(now_secs);
    let algs = rustls_rustcrypto::provider()
        .signature_verification_algorithms
        .all;

    match ee.verify_for_usage(
        algs,
        &anchors,
        &intermediates,
        now,
        WebPkiKeyUsage::server_auth(),
        None,
        None,
    ) {
        Ok(_) => 0,
        Err(err) => match err {
            WebPkiError::UnknownIssuer => GNUTLS_CERT_INVALID | GNUTLS_CERT_SIGNER_NOT_FOUND,
            WebPkiError::CertExpired { .. } => GNUTLS_CERT_INVALID | GNUTLS_CERT_EXPIRED,
            WebPkiError::CertNotValidYet { .. } => GNUTLS_CERT_INVALID | GNUTLS_CERT_NOT_ACTIVATED,
            WebPkiError::InvalidSignatureForPublicKey => {
                GNUTLS_CERT_INVALID | GNUTLS_CERT_SIGNATURE_FAILURE
            }
            WebPkiError::CaUsedAsEndEntity | WebPkiError::EndEntityUsedAsCa => {
                GNUTLS_CERT_INVALID | GNUTLS_CERT_SIGNER_NOT_CA
            }
            #[allow(deprecated)]
            WebPkiError::InvalidCertValidity | WebPkiError::RequiredEkuNotFound => {
                GNUTLS_CERT_INVALID | GNUTLS_CERT_PURPOSE_MISMATCH
            }
            #[allow(deprecated)]
            WebPkiError::UnsupportedSignatureAlgorithm
            | WebPkiError::UnsupportedSignatureAlgorithmForPublicKey => {
                GNUTLS_CERT_INVALID | GNUTLS_CERT_INSECURE_ALGORITHM
            }
            _ => GNUTLS_CERT_INVALID | GNUTLS_CERT_SIGNER_NOT_FOUND,
        },
    }
}

fn oid_short_label(oid_str: &str) -> Option<&'static str> {
    match oid_str {
        "2.5.4.3" => Some("CN"),
        "2.5.4.6" => Some("C"),
        "2.5.4.7" => Some("L"),
        "2.5.4.8" => Some("ST"),
        "2.5.4.10" => Some("O"),
        "2.5.4.11" => Some("OU"),
        "1.2.840.113549.1.9.1" => Some("EMAIL"),
        _ => None,
    }
}

fn format_x509_name(name: &X509Name<'_>) -> String {
    let mut parts = Vec::new();
    for rdn in name.iter() {
        let mut rdn_parts = Vec::new();
        for attr in rdn.iter() {
            let oid_str = attr.attr_type().to_id_string();
            let label = oid_short_label(&oid_str)
                .map(str::to_string)
                .unwrap_or(oid_str);
            let val = attr
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|_| hex_colons(attr.attr_value().data));
            rdn_parts.push(format!("{label}={val}"));
        }
        parts.push(rdn_parts.join("+"));
    }
    parts.reverse();
    parts.join(",")
}

fn wildcard_match(pattern: &str, host: &str) -> bool {
    let p = pattern.to_ascii_lowercase();
    let h = host.to_ascii_lowercase();
    if p == h {
        return true;
    }
    if let Some(rest) = p.strip_prefix("*.") {
        if let Some(dot) = h.find('.') {
            return &h[dot + 1..] == rest && !rest.is_empty();
        }
    }
    false
}

fn hex_colons(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_and_cert_error_contracts() {
        assert!(wildcard_match("*.example.com", "api.example.com"));
        assert!(!wildcard_match("*.example.com", "a.b.example.com"));
        assert!(!wildcard_match("*.example.com", "example.com"));
        assert!(wildcard_match("LOCALHOST", "localhost"));

        assert!(ParsedX509Cert::from_der(b"not-a-cert").is_err());
        assert!(ParsedX509Cert::from_pem(b"not-pem").is_err());
        let bad_verify = verify_peer_chain_der(&[b"corrupt".to_vec()], &[], false);
        assert_ne!(bad_verify & GNUTLS_CERT_INVALID, 0);
    }
}
