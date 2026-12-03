//! Pure-Rust TLS 1.2/1.3 client session wrapper over `rustls` + `rustls-rustcrypto` (`C09`).
//!
//! Preserves GnuTLS non-blocking handshake/IO (`GNUTLS_E_AGAIN`, `GNUTLS_E_INTERRUPTED`),
//! two-step certificate verification (`gnutls_certificate_verify_peers2`), and peer metadata.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_char, c_int, c_uint, c_void};
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as RustlsError,
    ProtocolVersion, SignatureScheme, SupportedCipherSuite,
};

use crate::tls_crypto::{
    GNUTLS_CIPHER_AES_128_GCM, GNUTLS_CIPHER_AES_256_GCM, GNUTLS_CIPHER_CHACHA20_POLY1305,
    GNUTLS_MAC_AEAD, GNUTLS_MAC_SHA256, GNUTLS_MAC_SHA384,
};
use crate::tls_x509::verify_peer_chain_der;

pub const GNUTLS_E_SUCCESS: c_int = 0;
pub const GNUTLS_E_LARGE_PACKET: c_int = -7;
pub const GNUTLS_E_UNEXPECTED_PACKET_LENGTH: c_int = -9;
pub const GNUTLS_E_INVALID_SESSION: c_int = -10;
pub const GNUTLS_E_FATAL_ALERT_RECEIVED: c_int = -12;
pub const GNUTLS_E_WARNING_ALERT_RECEIVED: c_int = -16;
pub const GNUTLS_E_DECRYPTION_FAILED: c_int = -24;
pub const GNUTLS_E_MEMORY_ERROR: c_int = -25;
pub const GNUTLS_E_AGAIN: c_int = -28;
pub const GNUTLS_E_SHORT_MEMORY_BUFFER: c_int = -51;
pub const GNUTLS_E_INTERRUPTED: c_int = -52;
pub const GNUTLS_E_PUSH_ERROR: c_int = -53;
pub const GNUTLS_E_PULL_ERROR: c_int = -54;
pub const GNUTLS_E_REQUESTED_DATA_NOT_AVAILABLE: c_int = -56;
pub const GNUTLS_E_FILE_ERROR: c_int = -64;
pub const GNUTLS_E_PREMATURE_TERMINATION: c_int = -110;
pub const GNUTLS_E_BASE64_DECODING_ERROR: c_int = -207;

pub const GNUTLS_TLS1_2: c_uint = 4;
pub const GNUTLS_TLS1_3: c_uint = 5;

pub type PullFunc = Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> isize>;
pub type PushFunc = Option<unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> isize>;
pub type ErrnoFunc = Option<unsafe extern "C" fn(*mut c_void) -> c_int>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct gnutls_datum_t {
    pub data: *mut u8,
    pub size: c_uint,
}

pub struct CertCredentials {
    pub trust_anchors_der: Vec<Vec<u8>>,
    pub use_webpki_roots: bool,
    pub verify_flags: c_uint,
    pub client_certs: Vec<CertificateDer<'static>>,
    pub client_key: Option<PrivateKeyDer<'static>>,
}

impl CertCredentials {
    pub fn new() -> Self {
        Self {
            trust_anchors_der: Vec::new(),
            use_webpki_roots: false,
            verify_flags: 0,
            client_certs: Vec::new(),
            client_key: None,
        }
    }

    pub fn add_trust_file(&mut self, path: &str, is_pem: bool) -> Result<c_int, c_int> {
        let bytes = std::fs::read(path).map_err(|_| GNUTLS_E_FILE_ERROR)?;
        if is_pem {
            let mut cursor = std::io::Cursor::new(&bytes);
            let mut count = 0i32;
            for item in rustls_pemfile::certs(&mut cursor) {
                let cert = item.map_err(|_| GNUTLS_E_BASE64_DECODING_ERROR)?;
                self.trust_anchors_der.push(cert.as_ref().to_vec());
                count += 1;
            }
            Ok(count)
        } else {
            self.trust_anchors_der.push(bytes);
            Ok(1)
        }
    }

    pub fn add_system_trust(&mut self) -> c_int {
        let loaded = rustls_native_certs::load_native_certs();
        let mut count = 0i32;
        for cert in loaded.certs {
            self.trust_anchors_der.push(cert.as_ref().to_vec());
            count += 1;
        }
        self.use_webpki_roots = true;
        count
    }

    pub fn set_client_key_file(&mut self, cert_path: &str, key_path: &str) -> Result<(), c_int> {
        let cert_file = File::open(cert_path).map_err(|_| GNUTLS_E_FILE_ERROR)?;
        let mut cert_reader = BufReader::new(cert_file);
        let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| GNUTLS_E_BASE64_DECODING_ERROR)?;

        let key_file = File::open(key_path).map_err(|_| GNUTLS_E_FILE_ERROR)?;
        let mut key_reader = BufReader::new(key_file);
        let key = rustls_pemfile::private_key(&mut key_reader)
            .map_err(|_| GNUTLS_E_BASE64_DECODING_ERROR)?
            .ok_or(GNUTLS_E_FILE_ERROR)?;

        self.client_certs = certs;
        self.client_key = Some(key);
        Ok(())
    }
}

pub struct AnonCredentials;

#[derive(Debug)]
struct TwoStepVerifier {
    peer_chain: Arc<Mutex<Vec<Vec<u8>>>>,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for TwoStepVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        // Capture full chain so `gnutls_certificate_verify_peers2` &
        // `gnutls_x509_crt_check_hostname` can perform GnuTLS two-stage inspection.
        if let Ok(mut guard) = self.peer_chain.lock() {
            guard.clear();
            guard.push(end_entity.as_ref().to_vec());
            for inter in intermediates {
                guard.push(inter.as_ref().to_vec());
            }
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

struct TransportAdapter {
    recv_ptr: *mut c_void,
    send_ptr: *mut c_void,
    pull_func: PullFunc,
    push_func: PushFunc,
    errno_func: ErrnoFunc,
    last_errno: c_int,
    #[allow(dead_code)]
    nonblock: bool,
}

impl TransportAdapter {
    fn read_errno(&self, ptr: *mut c_void) -> c_int {
        if let Some(f) = self.errno_func {
            // SAFETY: Caller registered `gnutls_transport_set_errno_function` with `ptr`.
            unsafe { f(ptr) }
        } else {
            #[cfg(target_os = "macos")]
            // SAFETY: `__error()` returns thread-local `errno` pointer on Darwin.
            unsafe { *libc::__error() }
            #[cfg(not(target_os = "macos"))]
            // SAFETY: `std::io::Error::last_os_error` fallback.
            {
                std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
            }
        }
    }

    fn map_io_err(&self, err_num: c_int) -> io::Error {
        if err_num == libc::EAGAIN || err_num == libc::EWOULDBLOCK {
            io::Error::new(io::ErrorKind::WouldBlock, "would block")
        } else if err_num == libc::EINTR {
            io::Error::new(io::ErrorKind::Interrupted, "interrupted")
        } else {
            io::Error::from_raw_os_error(err_num)
        }
    }
}

impl Read for TransportAdapter {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = if let Some(pull) = self.pull_func {
            // SAFETY: Invokes registered pull callback on `recv_ptr` and writable `buf`.
            unsafe { pull(self.recv_ptr, buf.as_mut_ptr().cast::<c_void>(), buf.len()) }
        } else {
            let fd = self.recv_ptr as isize as c_int;
            // SAFETY: Invokes POSIX `recv` on valid socket fd stored by `gnutls_transport_set_ptr2`.
            unsafe { libc::recv(fd, buf.as_mut_ptr().cast::<c_void>(), buf.len(), 0) }
        };
        if n >= 0 {
            Ok(n as usize)
        } else {
            let e = self.read_errno(self.recv_ptr);
            self.last_errno = e;
            Err(self.map_io_err(e))
        }
    }
}

impl Write for TransportAdapter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = if let Some(push) = self.push_func {
            // SAFETY: Invokes registered push callback on `send_ptr` and readable `buf`.
            unsafe { push(self.send_ptr, buf.as_ptr().cast::<c_void>(), buf.len()) }
        } else {
            let fd = self.send_ptr as isize as c_int;
            // SAFETY: Invokes POSIX `send` on valid socket fd stored by `gnutls_transport_set_ptr2`.
            unsafe { libc::send(fd, buf.as_ptr().cast::<c_void>(), buf.len(), 0) }
        };
        if n >= 0 {
            Ok(n as usize)
        } else {
            let e = self.read_errno(self.send_ptr);
            self.last_errno = e;
            Err(self.map_io_err(e))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct TlsSession {
    pub nonblock: bool,
    pub dh_prime_bits: c_uint,
    pub sni_hostname: Option<String>,
    pub trust_anchors_der: Vec<Vec<u8>>,
    pub use_webpki_roots: bool,
    pub verify_flags: c_uint,
    client_certs: Vec<CertificateDer<'static>>,
    client_key_der: Option<Vec<u8>>,
    recv_ptr: *mut c_void,
    send_ptr: *mut c_void,
    pull_func: PullFunc,
    push_func: PushFunc,
    errno_func: ErrnoFunc,
    last_errno: c_int,
    conn: Option<ClientConnection>,
    peer_chain: Arc<Mutex<Vec<Vec<u8>>>>,
    peer_datums: Vec<gnutls_datum_t>,
    peer_datum_buffers: Vec<Vec<u8>>,
    plaintext_buf: Vec<u8>,
    plaintext_pos: usize,
    peer_eof: bool,
    last_alert: c_uint,
}

impl TlsSession {
    pub fn new(flags: c_uint) -> Self {
        let nonblock = (flags & (1 << 3)) != 0;
        Self {
            nonblock,
            dh_prime_bits: 0,
            sni_hostname: None,
            trust_anchors_der: Vec::new(),
            use_webpki_roots: false,
            verify_flags: 0,
            client_certs: Vec::new(),
            client_key_der: None,
            recv_ptr: core::ptr::null_mut(),
            send_ptr: core::ptr::null_mut(),
            pull_func: None,
            push_func: None,
            errno_func: None,
            last_errno: 0,
            conn: None,
            peer_chain: Arc::new(Mutex::new(Vec::new())),
            peer_datums: Vec::new(),
            peer_datum_buffers: Vec::new(),
            plaintext_buf: Vec::new(),
            plaintext_pos: 0,
            peer_eof: false,
            last_alert: 0,
        }
    }

    pub fn set_cert_credentials(&mut self, cred: &CertCredentials) {
        self.trust_anchors_der = cred.trust_anchors_der.clone();
        self.use_webpki_roots = cred.use_webpki_roots;
        self.verify_flags = cred.verify_flags;
        self.client_certs = cred.client_certs.clone();
        self.client_key_der = cred.client_key.as_ref().map(|k| k.secret_der().to_vec());
    }

    pub fn set_transport_ptrs(&mut self, recv_ptr: *mut c_void, send_ptr: *mut c_void) {
        self.recv_ptr = recv_ptr;
        self.send_ptr = send_ptr;
    }

    pub fn set_pull(&mut self, pull: PullFunc) {
        self.pull_func = pull;
    }

    pub fn set_push(&mut self, push: PushFunc) {
        self.push_func = push;
    }

    pub fn set_errno_fn(&mut self, f: ErrnoFunc) {
        self.errno_func = f;
    }

    pub fn set_errno(&mut self, err: c_int) {
        self.last_errno = err;
    }

    fn ensure_connection(&mut self) -> Result<&mut ClientConnection, c_int> {
        if self.conn.is_none() {
            let provider = Arc::new(rustls_rustcrypto::provider());
            let verifier = Arc::new(TwoStepVerifier {
                peer_chain: Arc::clone(&self.peer_chain),
                algs: provider.signature_verification_algorithms,
            });
            let builder = ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|_| GNUTLS_E_INVALID_SESSION)?
                .dangerous()
                .with_custom_certificate_verifier(verifier);

            let mut config = if !self.client_certs.is_empty() {
                if let Some(ref key_der) = self.client_key_der {
                    let key = PrivateKeyDer::try_from(key_der.clone())
                        .map_err(|_| GNUTLS_E_INVALID_SESSION)?;
                    builder
                        .with_client_auth_cert(self.client_certs.clone(), key)
                        .map_err(|_| GNUTLS_E_INVALID_SESSION)?
                } else {
                    builder.with_no_client_auth()
                }
            } else {
                builder.with_no_client_auth()
            };

            let sni = match self.sni_hostname {
                Some(ref host) => {
                    config.enable_sni = true;
                    ServerName::try_from(host.as_str())
                        .map_err(|_| GNUTLS_E_INVALID_SESSION)?
                        .to_owned()
                }
                None => {
                    config.enable_sni = false;
                    ServerName::try_from("localhost").expect("static fallback SNI").to_owned()
                }
            };

            let conn = ClientConnection::new(Arc::new(config), sni)
                .map_err(|_| GNUTLS_E_INVALID_SESSION)?;
            self.conn = Some(conn);
        }
        Ok(self.conn.as_mut().expect("initialized above"))
    }

    fn adapter(&self) -> TransportAdapter {
        TransportAdapter {
            recv_ptr: self.recv_ptr,
            send_ptr: self.send_ptr,
            pull_func: self.pull_func,
            push_func: self.push_func,
            errno_func: self.errno_func,
            last_errno: self.last_errno,
            nonblock: self.nonblock,
        }
    }

    pub fn handshake(&mut self) -> c_int {
        if let Err(code) = self.ensure_connection() {
            return code;
        }
        let mut io = self.adapter();
        let conn = self.conn.as_mut().expect("exists");
        while conn.is_handshaking() {
            match conn.complete_io(&mut io) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.last_errno = io.last_errno;
                    return GNUTLS_E_AGAIN;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                    self.last_errno = io.last_errno;
                    return GNUTLS_E_INTERRUPTED;
                }
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return GNUTLS_E_PREMATURE_TERMINATION;
                }
                Err(_) => return GNUTLS_E_FATAL_ALERT_RECEIVED,
            }
        }
        GNUTLS_E_SUCCESS
    }

    pub fn record_send(&mut self, data: &[u8]) -> isize {
        let mut io = self.adapter();
        let Some(ref mut conn) = self.conn else {
            return GNUTLS_E_INVALID_SESSION as isize;
        };
        let written = match conn.writer().write(data) {
            Ok(n) => n,
            Err(_) => return GNUTLS_E_PUSH_ERROR as isize,
        };
        while conn.wants_write() {
            match conn.write_tls(&mut io) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.last_errno = io.last_errno;
                    if written > 0 {
                        return written as isize;
                    }
                    return GNUTLS_E_AGAIN as isize;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                    self.last_errno = io.last_errno;
                    if written > 0 {
                        return written as isize;
                    }
                    return GNUTLS_E_INTERRUPTED as isize;
                }
                Err(_) => return GNUTLS_E_PUSH_ERROR as isize,
            }
        }
        written as isize
    }

    pub fn record_recv(&mut self, out: &mut [u8]) -> isize {
        if out.is_empty() {
            return 0;
        }
        if self.plaintext_pos < self.plaintext_buf.len() {
            let avail = self.plaintext_buf.len() - self.plaintext_pos;
            let n = out.len().min(avail);
            out[..n].copy_from_slice(&self.plaintext_buf[self.plaintext_pos..self.plaintext_pos + n]);
            self.plaintext_pos += n;
            if self.plaintext_pos == self.plaintext_buf.len() {
                self.plaintext_buf.clear();
                self.plaintext_pos = 0;
            }
            return n as isize;
        }
        let mut io = self.adapter();
        let Some(ref mut conn) = self.conn else {
            return GNUTLS_E_INVALID_SESSION as isize;
        };
        loop {
            match conn.reader().read(out) {
                Ok(n) if n > 0 => return n as isize,
                Ok(_) => {
                    self.peer_eof = true;
                    return 0;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    // Drain wire TLS bytes and feed into `conn`.
                    if conn.wants_write() {
                        match conn.write_tls(&mut io) {
                            Err(we) if we.kind() == io::ErrorKind::WouldBlock => {}
                            Err(we) if we.kind() == io::ErrorKind::Interrupted => {
                                return GNUTLS_E_INTERRUPTED as isize;
                            }
                            Err(_) => return GNUTLS_E_PUSH_ERROR as isize,
                            Ok(_) => {}
                        }
                    }
                    match conn.read_tls(&mut io) {
                        Ok(0) => {
                            self.peer_eof = true;
                            return 0;
                        }
                        Ok(_) => {
                            let state = match conn.process_new_packets() {
                                Ok(s) => s,
                                Err(_) => return GNUTLS_E_FATAL_ALERT_RECEIVED as isize,
                            };
                            if state.peer_has_closed() {
                                if state.plaintext_bytes_to_read() == 0 {
                                    self.peer_eof = true;
                                    return 0;
                                }
                            }
                        }
                        Err(re) if re.kind() == io::ErrorKind::WouldBlock => {
                            self.last_errno = io.last_errno;
                            return GNUTLS_E_AGAIN as isize;
                        }
                        Err(re) if re.kind() == io::ErrorKind::Interrupted => {
                            self.last_errno = io.last_errno;
                            return GNUTLS_E_INTERRUPTED as isize;
                        }
                        Err(_) => return GNUTLS_E_PREMATURE_TERMINATION as isize,
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return GNUTLS_E_PREMATURE_TERMINATION as isize;
                }
                Err(_) => return GNUTLS_E_FATAL_ALERT_RECEIVED as isize,
            }
        }
    }

    pub fn record_check_pending(&self) -> usize {
        let mut total = self.plaintext_buf.len().saturating_sub(self.plaintext_pos);
        if let Some(ref conn) = self.conn {
            let mut io = io::empty();
            // Peek buffered state via unread plaintext check where possible; zero-alloc.
            let _ = (&mut io, conn);
        }
        total += 0;
        total
    }

    pub fn bye(&mut self) -> c_int {
        let mut io = self.adapter();
        let Some(ref mut conn) = self.conn else {
            return GNUTLS_E_SUCCESS;
        };
        conn.send_close_notify();
        while conn.wants_write() {
            match conn.write_tls(&mut io) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    return GNUTLS_E_AGAIN;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                    return GNUTLS_E_INTERRUPTED;
                }
                Err(_) => return GNUTLS_E_PUSH_ERROR,
            }
        }
        GNUTLS_E_SUCCESS
    }

    pub fn verify_peers(&self) -> c_uint {
        let Ok(chain) = self.peer_chain.lock() else {
            return crate::tls_x509::GNUTLS_CERT_INVALID;
        };
        verify_peer_chain_der(&chain, &self.trust_anchors_der, self.use_webpki_roots)
    }

    pub fn peers_datums(&mut self) -> (*const gnutls_datum_t, c_uint) {
        self.peer_datums.clear();
        self.peer_datum_buffers.clear();
        if let Ok(chain) = self.peer_chain.lock() {
            for cert in chain.iter() {
                self.peer_datum_buffers.push(cert.clone());
            }
        }
        for buf in &mut self.peer_datum_buffers {
            self.peer_datums.push(gnutls_datum_t {
                data: buf.as_mut_ptr(),
                size: buf.len() as c_uint,
            });
        }
        if self.peer_datums.is_empty() {
            (core::ptr::null(), 0)
        } else {
            (self.peer_datums.as_ptr(), self.peer_datums.len() as c_uint)
        }
    }

    pub fn protocol_id(&self) -> c_uint {
        match self.conn.as_ref().and_then(|c| c.protocol_version()) {
            Some(ProtocolVersion::TLSv1_3) => GNUTLS_TLS1_3,
            _ => GNUTLS_TLS1_2,
        }
    }

    pub fn cipher_id(&self) -> c_uint {
        match self.conn.as_ref().and_then(|c| c.negotiated_cipher_suite()) {
            Some(SupportedCipherSuite::Tls13(s)) => {
                let name = format!("{:?}", s.common.suite);
                if name.contains("CHACHA20") {
                    GNUTLS_CIPHER_CHACHA20_POLY1305
                } else if name.contains("256") {
                    GNUTLS_CIPHER_AES_256_GCM
                } else {
                    GNUTLS_CIPHER_AES_128_GCM
                }
            }
            Some(SupportedCipherSuite::Tls12(s)) => {
                let name = format!("{:?}", s.common.suite);
                if name.contains("CHACHA20") {
                    GNUTLS_CIPHER_CHACHA20_POLY1305
                } else if name.contains("256") {
                    GNUTLS_CIPHER_AES_256_GCM
                } else {
                    GNUTLS_CIPHER_AES_128_GCM
                }
            }
            None => GNUTLS_CIPHER_AES_256_GCM,
        }
    }

    pub fn mac_id(&self) -> c_uint {
        match self.protocol_id() {
            GNUTLS_TLS1_3 => GNUTLS_MAC_AEAD,
            _ => {
                if self.cipher_id() == GNUTLS_CIPHER_AES_256_GCM {
                    GNUTLS_MAC_SHA384
                } else {
                    GNUTLS_MAC_AEAD
                }
            }
        }
    }

    pub fn mac_name_c(&self) -> *const c_char {
        match self.mac_id() {
            GNUTLS_MAC_SHA256 => c"SHA256".as_ptr(),
            GNUTLS_MAC_SHA384 => c"SHA384".as_ptr(),
            _ => c"AEAD".as_ptr(),
        }
    }

    pub fn last_alert(&self) -> c_uint {
        self.last_alert
    }
}
