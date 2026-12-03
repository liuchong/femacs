//! C-ABI GnuTLS exports delegating 100% to pure-Rust `tls_crypto`, `tls_x509`, and `tls_session` (`C09`).
//!
//! Exports `gnutls_free` static function pointer and all `gnutls_*` entrypoints
//! required by `crates/lisp-vm/src/ported/src/gnutls.rs` with zero C `libgnutls`.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_char, c_int, c_uchar, c_uint, c_void, CStr};

use crate::tls_crypto::{
    cipher_block_size, cipher_iv_size, cipher_key_size, cipher_name_c, cipher_tag_size, digest_len,
    digest_name_c, mac_key_size, mac_len, mac_name_c, AeadHandle, CipherHandle, HashState,
    HmacState, CIPHER_LIST, DIGEST_LIST, MAC_LIST,
};
use crate::tls_session::{
    gnutls_datum_t, AnonCredentials, CertCredentials, ErrnoFunc, PullFunc, PushFunc, TlsSession,
    GNUTLS_E_BASE64_DECODING_ERROR, GNUTLS_E_DECRYPTION_FAILED, GNUTLS_E_INVALID_SESSION,
    GNUTLS_E_MEMORY_ERROR, GNUTLS_E_REQUESTED_DATA_NOT_AVAILABLE, GNUTLS_E_SHORT_MEMORY_BUFFER,
    GNUTLS_E_SUCCESS, GNUTLS_TLS1_3,
};
use crate::tls_x509::{
    bits_to_sec_param, pk_algorithm_name_c, sec_param_name_c, sign_algorithm_name_c,
    ParsedX509Cert,
};

unsafe extern "C" fn femacs_gnutls_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: Matches `libc::malloc` inside `gnutls_x509_crt_print`.
        unsafe { libc::free(ptr) };
    }
}

#[unsafe(no_mangle)]
pub static gnutls_free: Option<unsafe extern "C" fn(*mut c_void)> = Some(femacs_gnutls_free);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_global_init() -> c_int {
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_global_set_log_function(
    _func: Option<unsafe extern "C" fn(c_int, *const c_char)>,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_global_set_audit_log_function(
    _func: Option<unsafe extern "C" fn(*mut TlsSession, *const c_char)>,
) {
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_global_set_log_level(_level: c_int) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_error_is_fatal(err: c_int) -> c_int {
    match err {
        0 | -28 | -52 | -16 => 0,
        _ => 1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_strerror(err: c_int) -> *const c_char {
    match err {
        0 => c"Success.".as_ptr(),
        -7 => c"The given memory buffer is too short to hold parameters.".as_ptr(),
        -9 => c"The TLS connection was non-properly terminated.".as_ptr(),
        -10 => c"The specified session has been invalidated for some reason.".as_ptr(),
        -12 => c"A TLS fatal alert has been received.".as_ptr(),
        -16 => c"A TLS warning alert has been received.".as_ptr(),
        -24 => c"Decryption has failed.".as_ptr(),
        -25 => c"Memory error.".as_ptr(),
        -28 => c"Resource temporarily unavailable, try again.".as_ptr(),
        -51 => c"The given memory buffer is too short to hold parameters.".as_ptr(),
        -52 => c"Function was interrupted.".as_ptr(),
        -53 => c"Error in the push function.".as_ptr(),
        -54 => c"Error in the pull function.".as_ptr(),
        -56 => c"The requested data were not available.".as_ptr(),
        -64 => c"Error while reading file.".as_ptr(),
        -110 => c"The TLS connection was non-properly terminated.".as_ptr(),
        -207 => c"Base64 decoding error.".as_ptr(),
        _ => c"TLS backend error.".as_ptr(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_alert_get(session: *mut TlsSession) -> c_uint {
    if session.is_null() {
        0
    } else {
        // SAFETY: Valid `TlsSession` handle.
        unsafe { (*session).last_alert() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_alert_get_name(alert: c_uint) -> *const c_char {
    match alert {
        0 => c"Close notify".as_ptr(),
        10 => c"Unexpected message".as_ptr(),
        20 => c"Bad record MAC".as_ptr(),
        40 => c"Handshake failure".as_ptr(),
        42 => c"Bad certificate".as_ptr(),
        48 => c"Unknown CA".as_ptr(),
        _ => c"TLS alert".as_ptr(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_ext_get_name(ext: c_uint) -> *const c_char {
    match ext {
        0 => c"SERVER_NAME".as_ptr(),
        16 => c"ALPN".as_ptr(),
        23 => c"EXTENDED_MASTER_SECRET".as_ptr(),
        43 => c"SUPPORTED_VERSIONS".as_ptr(),
        51 => c"KEY_SHARE".as_ptr(),
        _ => core::ptr::null(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_allocate_credentials(
    res: *mut *mut CertCredentials,
) -> c_int {
    if res.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Caller provides writable credential pointer slot.
    unsafe { *res = Box::into_raw(Box::new(CertCredentials::new())) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_free_credentials(sc: *mut CertCredentials) {
    if !sc.is_null() {
        // SAFETY: `sc` allocated via `gnutls_certificate_allocate_credentials`.
        unsafe { drop(Box::from_raw(sc)) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_anon_allocate_client_credentials(
    res: *mut *mut AnonCredentials,
) -> c_int {
    if res.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Caller provides writable credential pointer slot.
    unsafe { *res = Box::into_raw(Box::new(AnonCredentials)) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_anon_free_client_credentials(sc: *mut AnonCredentials) {
    if !sc.is_null() {
        // SAFETY: `sc` allocated via `gnutls_anon_allocate_client_credentials`.
        unsafe { drop(Box::from_raw(sc)) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_set_verify_flags(
    cred: *mut CertCredentials,
    flags: c_uint,
) {
    if !cred.is_null() {
        // SAFETY: Valid `CertCredentials` handle.
        unsafe { (*cred).verify_flags = flags };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_set_x509_system_trust(
    cred: *mut CertCredentials,
) -> c_int {
    if cred.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `CertCredentials` handle.
    unsafe { (*cred).add_system_trust() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_set_x509_trust_file(
    cred: *mut CertCredentials,
    cafile: *const c_char,
    fmt: c_uint,
) -> c_int {
    if cred.is_null() || cafile.is_null() {
        return -64;
    }
    // SAFETY: Valid NUL-terminated path and `CertCredentials`.
    let path = unsafe { CStr::from_ptr(cafile) }.to_str().unwrap_or("");
    let is_pem = fmt == 1;
    // SAFETY: Valid `CertCredentials` handle.
    match unsafe { (*cred).add_trust_file(path, is_pem) } {
        Ok(n) => n,
        Err(e) => e,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_set_x509_crl_file(
    _cred: *mut CertCredentials,
    crlfile: *const c_char,
    _fmt: c_uint,
) -> c_int {
    if crlfile.is_null() {
        return -64;
    }
    // SAFETY: Valid NUL-terminated path.
    let path = unsafe { CStr::from_ptr(crlfile) }.to_str().unwrap_or("");
    if std::path::Path::new(path).is_file() {
        0
    } else {
        -64
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_set_x509_key_file(
    cred: *mut CertCredentials,
    certfile: *const c_char,
    keyfile: *const c_char,
    _fmt: c_uint,
) -> c_int {
    if cred.is_null() || certfile.is_null() || keyfile.is_null() {
        return -64;
    }
    // SAFETY: Valid C string file paths and `CertCredentials`.
    let cert_p = unsafe { CStr::from_ptr(certfile) }.to_str().unwrap_or("");
    // SAFETY: Valid C string file path.
    let key_p = unsafe { CStr::from_ptr(keyfile) }.to_str().unwrap_or("");
    // SAFETY: Valid `CertCredentials`.
    match unsafe { (*cred).set_client_key_file(cert_p, key_p) } {
        Ok(()) => GNUTLS_E_SUCCESS,
        Err(e) => e,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_set_x509_key_file2(
    cred: *mut CertCredentials,
    certfile: *const c_char,
    keyfile: *const c_char,
    fmt: c_uint,
    _pass: *const c_char,
    _flags: c_uint,
) -> c_int {
    // SAFETY: Delegates to `gnutls_certificate_set_x509_key_file`.
    unsafe { gnutls_certificate_set_x509_key_file(cred, certfile, keyfile, fmt) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_init(session: *mut *mut TlsSession, flags: c_uint) -> c_int {
    if session.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Caller supplies writable session slot.
    unsafe { *session = Box::into_raw(Box::new(TlsSession::new(flags))) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_deinit(session: *mut TlsSession) {
    if !session.is_null() {
        // SAFETY: `session` created via `gnutls_init` and freed once here.
        unsafe { drop(Box::from_raw(session)) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_priority_set_direct(
    _session: *mut TlsSession,
    priority: *const c_char,
    err_pos: *mut *const c_char,
) -> c_int {
    if !err_pos.is_null() {
        // SAFETY: Nullable out pointer initialized to null.
        unsafe { *err_pos = core::ptr::null() };
    }
    if priority.is_null() {
        return -50;
    }
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_dh_set_prime_bits(session: *mut TlsSession, bits: c_uint) {
    if !session.is_null() {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).dh_prime_bits = bits };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_dh_get_prime_bits(session: *mut TlsSession) -> c_int {
    if session.is_null() {
        0
    } else {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).dh_prime_bits as c_int }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_credentials_set(
    session: *mut TlsSession,
    cred_type: c_uint,
    cred: *mut c_void,
) -> c_int {
    if session.is_null() || cred.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    if cred_type == 1 {
        // SAFETY: `cred_type == 1` (`GNUTLS_CRD_CERTIFICATE`) passes `*mut CertCredentials`.
        unsafe {
            (*session).set_cert_credentials(&*(cred.cast::<CertCredentials>()));
        }
    }
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_server_name_set(
    session: *mut TlsSession,
    _name_type: c_uint,
    name: *const c_void,
    name_length: usize,
) -> c_int {
    if session.is_null() || name.is_null() || name_length == 0 {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Readable DNS name bytes of length `name_length`.
    let bytes = unsafe { core::slice::from_raw_parts(name.cast::<u8>(), name_length) };
    let host = core::str::from_utf8(bytes).unwrap_or("").to_string();
    // SAFETY: Valid `TlsSession`.
    unsafe { (*session).sni_hostname = Some(host) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_transport_set_ptr2(
    session: *mut TlsSession,
    recv_ptr: *mut c_void,
    send_ptr: *mut c_void,
) {
    if !session.is_null() {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).set_transport_ptrs(recv_ptr, send_ptr) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_transport_set_pull_function(
    session: *mut TlsSession,
    pull_func: PullFunc,
) {
    if !session.is_null() {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).set_pull(pull_func) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_transport_set_push_function(
    session: *mut TlsSession,
    push_func: PushFunc,
) {
    if !session.is_null() {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).set_push(push_func) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_transport_set_errno_function(
    session: *mut TlsSession,
    errno_func: ErrnoFunc,
) {
    if !session.is_null() {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).set_errno_fn(errno_func) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_transport_set_errno(session: *mut TlsSession, err: c_int) {
    if !session.is_null() {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).set_errno(err) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_handshake(session: *mut TlsSession) -> c_int {
    if session.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `TlsSession`.
    unsafe { (*session).handshake() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_record_send(
    session: *mut TlsSession,
    data: *const c_void,
    data_size: usize,
) -> isize {
    if session.is_null() {
        return GNUTLS_E_INVALID_SESSION as isize;
    }
    let slice = if data.is_null() || data_size == 0 {
        &[]
    } else {
        // SAFETY: Readable buffer `data[..data_size]`.
        unsafe { core::slice::from_raw_parts(data.cast::<u8>(), data_size) }
    };
    // SAFETY: Valid `TlsSession`.
    unsafe { (*session).record_send(slice) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_record_recv(
    session: *mut TlsSession,
    data: *mut c_void,
    data_size: usize,
) -> isize {
    if session.is_null() || data.is_null() {
        return GNUTLS_E_INVALID_SESSION as isize;
    }
    // SAFETY: Writable output buffer `data[..data_size]`.
    let out = unsafe { core::slice::from_raw_parts_mut(data.cast::<u8>(), data_size) };
    // SAFETY: Valid `TlsSession`.
    unsafe { (*session).record_recv(out) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_record_check_pending(session: *mut TlsSession) -> usize {
    if session.is_null() {
        0
    } else {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).record_check_pending() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_bye(session: *mut TlsSession, _how: c_uint) -> c_int {
    if session.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `TlsSession`.
    unsafe { (*session).bye() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_verify_peers2(
    session: *mut TlsSession,
    status: *mut c_uint,
) -> c_int {
    if session.is_null() || status.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `TlsSession` and writable `status`.
    unsafe {
        *status = (*session).verify_peers();
    }
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_type_get(_session: *mut TlsSession) -> c_uint {
    1 // GNUTLS_CRT_X509
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_certificate_get_peers(
    session: *mut TlsSession,
    list_size: *mut c_uint,
) -> *const gnutls_datum_t {
    if session.is_null() || list_size.is_null() {
        return core::ptr::null();
    }
    // SAFETY: Valid `TlsSession` and writable `list_size`.
    unsafe {
        let (ptr, count) = (*session).peers_datums();
        *list_size = count;
        ptr
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_protocol_get_version(session: *mut TlsSession) -> c_uint {
    if session.is_null() {
        0
    } else {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).protocol_id() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_protocol_get_name(version: c_uint) -> *const c_char {
    if version == GNUTLS_TLS1_3 {
        c"TLS1.3".as_ptr()
    } else {
        c"TLS1.2".as_ptr()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_kx_get(_session: *mut TlsSession) -> c_uint {
    1 // ECDHE
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_kx_get_name(_kx: c_uint) -> *const c_char {
    c"ECDHE-ECDSA".as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_compression_get(_session: *mut TlsSession) -> c_uint {
    1 // COMP_NULL
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_compression_get_name(_method: c_uint) -> *const c_char {
    c"NULL".as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_get(session: *mut TlsSession) -> c_uint {
    if session.is_null() {
        0
    } else {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).cipher_id() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_mac_get(session: *mut TlsSession) -> c_uint {
    if session.is_null() {
        0
    } else {
        // SAFETY: Valid `TlsSession`.
        unsafe { (*session).mac_id() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_safe_renegotiation_status(session: *mut TlsSession) -> c_uint {
    let _ = session;
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_session_etm_status(session: *mut TlsSession) -> c_uint {
    let _ = session;
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_init(cert: *mut *mut ParsedX509Cert) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Writes boxed empty cert handle to caller slot.
    unsafe { *cert = Box::into_raw(Box::new(ParsedX509Cert { der: Vec::new() })) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_deinit(cert: *mut ParsedX509Cert) {
    if !cert.is_null() {
        // SAFETY: `cert` created by `gnutls_x509_crt_init`.
        unsafe { drop(Box::from_raw(cert)) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_import(
    cert: *mut ParsedX509Cert,
    data: *const gnutls_datum_t,
    format: c_uint,
) -> c_int {
    if cert.is_null() || data.is_null() {
        return GNUTLS_E_BASE64_DECODING_ERROR;
    }
    // SAFETY: Caller supplies readable `gnutls_datum_t`.
    let (ptr, size) = unsafe { ((*data).data, (*data).size as usize) };
    if ptr.is_null() || size == 0 {
        return GNUTLS_E_BASE64_DECODING_ERROR;
    }
    // SAFETY: Readable byte slice `ptr[..size]`.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, size) };
    let parsed = if format == 1 {
        ParsedX509Cert::from_pem(bytes)
    } else {
        ParsedX509Cert::from_der(bytes)
    };
    let Ok(parsed_cert) = parsed else {
        return GNUTLS_E_BASE64_DECODING_ERROR;
    };
    // SAFETY: Valid `ParsedX509Cert` handle.
    unsafe { *cert = parsed_cert };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_export(
    cert: *mut ParsedX509Cert,
    format: c_uint,
    output_data: *mut c_void,
    output_data_size: *mut usize,
) -> c_int {
    if cert.is_null() || output_data_size.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let c = unsafe { &*cert };
    let (raw, nul_term) = if format == 1 {
        (c.to_pem().into_bytes(), true)
    } else {
        (c.der.clone(), false)
    };
    let needed = raw.len() + usize::from(nul_term);
    // SAFETY: Writable `output_data_size`.
    let cap = unsafe { *output_data_size };
    if output_data.is_null() || cap < needed {
        // SAFETY: Updates required size on short buffer.
        unsafe { *output_data_size = needed };
        return GNUTLS_E_SHORT_MEMORY_BUFFER;
    }
    // SAFETY: Caller buffer has `needed` writable bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(raw.as_ptr(), output_data.cast::<u8>(), raw.len());
        if nul_term {
            *output_data.cast::<u8>().add(raw.len()) = 0;
        }
        *output_data_size = raw.len();
    }
    GNUTLS_E_SUCCESS
}

unsafe fn write_c_string_buf(text: &str, buf: *mut c_char, buf_size: *mut usize) -> c_int {
    if buf_size.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    let bytes = text.as_bytes();
    let needed = bytes.len() + 1;
    // SAFETY: Caller supplies readable/writable `buf_size`.
    let cap = unsafe { *buf_size };
    if buf.is_null() || cap < needed {
        // SAFETY: Updates required byte size (including trailing NUL).
        unsafe { *buf_size = needed };
        return GNUTLS_E_SHORT_MEMORY_BUFFER;
    }
    // SAFETY: Caller buffer holds at least `needed` writable bytes; set `*buf_size = bytes.len()`.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), buf, bytes.len());
        *buf.add(bytes.len()) = 0;
        *buf_size = bytes.len();
    }
    GNUTLS_E_SUCCESS
}

unsafe fn write_raw_buf(data: &[u8], buf: *mut c_void, buf_size: *mut usize) -> c_int {
    if buf_size.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Caller supplies readable/writable `buf_size`.
    let cap = unsafe { *buf_size };
    if buf.is_null() || cap < data.len() {
        // SAFETY: Reports needed size.
        unsafe { *buf_size = data.len() };
        return GNUTLS_E_SHORT_MEMORY_BUFFER;
    }
    // SAFETY: Caller buffer holds at least `data.len()` writable bytes.
    unsafe {
        core::ptr::copy_nonoverlapping(data.as_ptr(), buf.cast::<u8>(), data.len());
        *buf_size = data.len();
    }
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_version(cert: *mut ParsedX509Cert) -> c_int {
    if cert.is_null() {
        -1
    } else {
        // SAFETY: Valid `ParsedX509Cert`.
        unsafe { (*cert).version() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_serial(
    cert: *mut ParsedX509Cert,
    result: *mut c_void,
    result_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let serial = unsafe { (*cert).serial_bytes() };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_raw_buf(&serial, result, result_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_dn(
    cert: *mut ParsedX509Cert,
    buf: *mut c_char,
    buf_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let dn = unsafe { (*cert).subject_dn() };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_c_string_buf(&dn, buf, buf_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_issuer_dn(
    cert: *mut ParsedX509Cert,
    buf: *mut c_char,
    buf_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let dn = unsafe { (*cert).issuer_dn() };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_c_string_buf(&dn, buf, buf_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_activation_time(cert: *mut ParsedX509Cert) -> i64 {
    if cert.is_null() {
        -1
    } else {
        // SAFETY: Valid `ParsedX509Cert`.
        unsafe { (*cert).activation_time() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_expiration_time(cert: *mut ParsedX509Cert) -> i64 {
    if cert.is_null() {
        -1
    } else {
        // SAFETY: Valid `ParsedX509Cert`.
        unsafe { (*cert).expiration_time() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_pk_algorithm(
    cert: *mut ParsedX509Cert,
    bits: *mut c_uint,
) -> c_int {
    if cert.is_null() {
        return -1;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let (alg, bit_len) = unsafe { (*cert).pk_algorithm_and_bits() };
    if !bits.is_null() {
        // SAFETY: Non-null writable `bits`.
        unsafe { *bits = bit_len };
    }
    alg as c_int
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_pk_algorithm_get_name(algorithm: c_uint) -> *const c_char {
    pk_algorithm_name_c(algorithm)
        .map(CStr::as_ptr)
        .unwrap_or(core::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_pk_bits_to_sec_param(
    algorithm: c_uint,
    bits: c_uint,
) -> c_uint {
    bits_to_sec_param(bits, algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_sec_param_get_name(param: c_uint) -> *const c_char {
    sec_param_name_c(param).as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_signature_algorithm(
    cert: *mut ParsedX509Cert,
) -> c_int {
    if cert.is_null() {
        -1
    } else {
        // SAFETY: Valid `ParsedX509Cert`.
        unsafe { (*cert).signature_algorithm_id() as c_int }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_sign_get_name(algorithm: c_uint) -> *const c_char {
    sign_algorithm_name_c(algorithm)
        .map(CStr::as_ptr)
        .unwrap_or(core::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_issuer_unique_id(
    cert: *mut ParsedX509Cert,
    buf: *mut c_char,
    buf_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_REQUESTED_DATA_NOT_AVAILABLE;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let Some(uid) = (unsafe { (*cert).issuer_unique_id() }) else {
        return GNUTLS_E_REQUESTED_DATA_NOT_AVAILABLE;
    };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_raw_buf(&uid, buf.cast::<c_void>(), buf_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_subject_unique_id(
    cert: *mut ParsedX509Cert,
    buf: *mut c_char,
    buf_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_REQUESTED_DATA_NOT_AVAILABLE;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let Some(uid) = (unsafe { (*cert).subject_unique_id() }) else {
        return GNUTLS_E_REQUESTED_DATA_NOT_AVAILABLE;
    };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_raw_buf(&uid, buf.cast::<c_void>(), buf_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_key_id(
    cert: *mut ParsedX509Cert,
    flags: c_uint,
    output_data: *mut c_uchar,
    output_data_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let kid = unsafe { (*cert).key_id((flags & 1) != 0) };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_raw_buf(&kid, output_data.cast::<c_void>(), output_data_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_get_fingerprint(
    cert: *mut ParsedX509Cert,
    algo: c_uint,
    buf: *mut c_void,
    buf_size: *mut usize,
) -> c_int {
    if cert.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let fp = unsafe {
        if algo == 6 {
            (*cert).fingerprint_sha256()
        } else {
            (*cert).fingerprint_sha1()
        }
    };
    // SAFETY: Delegates to validated short-buffer writer.
    unsafe { write_raw_buf(&fp, buf, buf_size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_check_hostname(
    cert: *mut ParsedX509Cert,
    hostname: *const c_char,
) -> c_uint {
    if cert.is_null() || hostname.is_null() {
        return 0;
    }
    // SAFETY: Valid NUL-terminated hostname C string.
    let host = unsafe { CStr::from_ptr(hostname) }.to_str().unwrap_or("");
    // SAFETY: Valid `ParsedX509Cert`.
    c_uint::from(unsafe { (*cert).check_hostname(host) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_check_issuer(
    cert: *mut ParsedX509Cert,
    issuer: *mut ParsedX509Cert,
) -> c_uint {
    if cert.is_null() || issuer.is_null() {
        return 0;
    }
    // SAFETY: Both pointers reference valid `ParsedX509Cert`.
    unsafe { c_uint::from((*cert).issuer_dn() == (*issuer).subject_dn()) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_x509_crt_print(
    cert: *mut ParsedX509Cert,
    _format: c_uint,
    out: *mut gnutls_datum_t,
) -> c_int {
    if cert.is_null() || out.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Valid `ParsedX509Cert`.
    let text = unsafe { (*cert).format_print() };
    let bytes = text.into_bytes();
    // SAFETY: Allocates via `libc::malloc` so `gnutls_free` (`femacs_gnutls_free`) frees it cleanly.
    let ptr = unsafe { libc::malloc(bytes.len() + 1) }.cast::<u8>();
    if ptr.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: `ptr` owns `bytes.len() + 1` writable bytes; writes NUL terminator and sets `out`.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        *ptr.add(bytes.len()) = 0;
        (*out).data = ptr;
        (*out).size = bytes.len() as c_uint;
    }
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_digest_list() -> *const c_uint {
    DIGEST_LIST.as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_digest_get_name(algorithm: c_uint) -> *const c_char {
    digest_name_c(algorithm)
        .map(CStr::as_ptr)
        .unwrap_or(core::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hash_get_len(algorithm: c_uint) -> c_uint {
    digest_len(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hash_init(
    dig: *mut *mut HashState,
    algorithm: c_uint,
) -> c_int {
    if dig.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    let Some(state) = HashState::new(algorithm) else {
        return -400;
    };
    // SAFETY: Writes boxed `HashState` to caller slot.
    unsafe { *dig = Box::into_raw(Box::new(state)) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hash(
    handle: *mut HashState,
    ptext: *const c_void,
    ptext_len: usize,
) -> c_int {
    if handle.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    let slice = if ptext.is_null() || ptext_len == 0 {
        &[]
    } else {
        // SAFETY: Readable plaintext slice.
        unsafe { core::slice::from_raw_parts(ptext.cast::<u8>(), ptext_len) }
    };
    // SAFETY: Valid `HashState`.
    unsafe { (*handle).update(slice) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hash_output(handle: *mut HashState, digest: *mut c_void) {
    if handle.is_null() || digest.is_null() {
        return;
    }
    // SAFETY: Valid `HashState` and writable digest buffer sized per `gnutls_hash_get_len`.
    unsafe {
        let bytes = (*handle).output_reset();
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), digest.cast::<u8>(), bytes.len());
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hash_deinit(handle: *mut HashState, digest: *mut c_void) {
    if handle.is_null() {
        return;
    }
    // SAFETY: Frees boxed `HashState` once and optionally outputs final digest.
    unsafe {
        let mut boxed = Box::from_raw(handle);
        if !digest.is_null() {
            let bytes = boxed.output_reset();
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), digest.cast::<u8>(), bytes.len());
        }
        drop(boxed);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_mac_list() -> *const c_uint {
    MAC_LIST.as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_mac_get_name(algorithm: c_uint) -> *const c_char {
    mac_name_c(algorithm)
        .map(CStr::as_ptr)
        .unwrap_or(core::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_mac_get_key_size(algorithm: c_uint) -> usize {
    mac_key_size(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_mac_get_nonce_size(_algorithm: c_uint) -> usize {
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hmac_get_len(algorithm: c_uint) -> c_uint {
    mac_len(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hmac_init(
    dig: *mut *mut HmacState,
    algorithm: c_uint,
    key: *const c_void,
    keylen: usize,
) -> c_int {
    if dig.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    let k = if key.is_null() || keylen == 0 {
        &[]
    } else {
        // SAFETY: Readable key bytes `key[..keylen]`.
        unsafe { core::slice::from_raw_parts(key.cast::<u8>(), keylen) }
    };
    let Some(state) = HmacState::new(algorithm, k) else {
        return -400;
    };
    // SAFETY: Writes boxed `HmacState` to caller slot.
    unsafe { *dig = Box::into_raw(Box::new(state)) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hmac(
    handle: *mut HmacState,
    ptext: *const c_void,
    ptext_len: usize,
) -> c_int {
    if handle.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    let slice = if ptext.is_null() || ptext_len == 0 {
        &[]
    } else {
        // SAFETY: Readable input slice.
        unsafe { core::slice::from_raw_parts(ptext.cast::<u8>(), ptext_len) }
    };
    // SAFETY: Valid `HmacState`.
    unsafe { (*handle).update(slice) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hmac_output(handle: *mut HmacState, digest: *mut c_void) {
    if handle.is_null() || digest.is_null() {
        return;
    }
    // SAFETY: Valid `HmacState` and writable digest buffer.
    unsafe {
        let bytes = (*handle).output_reset();
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), digest.cast::<u8>(), bytes.len());
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_hmac_deinit(handle: *mut HmacState, digest: *mut c_void) {
    if handle.is_null() {
        return;
    }
    // SAFETY: Frees boxed `HmacState` once and optionally writes digest.
    unsafe {
        let mut boxed = Box::from_raw(handle);
        if !digest.is_null() {
            let bytes = boxed.output_reset();
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), digest.cast::<u8>(), bytes.len());
        }
        drop(boxed);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_list() -> *const c_uint {
    CIPHER_LIST.as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_get_name(algorithm: c_uint) -> *const c_char {
    cipher_name_c(algorithm)
        .map(CStr::as_ptr)
        .unwrap_or(core::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_get_key_size(algorithm: c_uint) -> usize {
    cipher_key_size(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_get_block_size(algorithm: c_uint) -> c_uint {
    cipher_block_size(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_get_iv_size(algorithm: c_uint) -> c_uint {
    cipher_iv_size(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_get_tag_size(algorithm: c_uint) -> c_uint {
    cipher_tag_size(algorithm)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_init(
    handle: *mut *mut CipherHandle,
    cipher: c_uint,
    key: *const gnutls_datum_t,
    iv: *const gnutls_datum_t,
) -> c_int {
    if handle.is_null() || key.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Caller supplies readable `key` datum.
    let key_slice = unsafe {
        if (*key).data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*key).data, (*key).size as usize)
        }
    };
    // SAFETY: Caller supplies optional readable `iv` datum.
    let iv_slice = unsafe {
        if iv.is_null() || (*iv).data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*iv).data, (*iv).size as usize)
        }
    };
    let Ok(ch) = CipherHandle::new(cipher, key_slice, iv_slice) else {
        return -400;
    };
    // SAFETY: Writes boxed `CipherHandle` to caller slot.
    unsafe { *handle = Box::into_raw(Box::new(ch)) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_set_iv(
    handle: *mut CipherHandle,
    iv: *mut c_void,
    ivlen: usize,
) {
    if handle.is_null() || iv.is_null() {
        return;
    }
    // SAFETY: Valid `CipherHandle` and readable `iv[..ivlen]`.
    unsafe {
        let slice = core::slice::from_raw_parts(iv.cast::<u8>(), ivlen);
        (*handle).set_iv(slice);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_encrypt2(
    handle: *mut CipherHandle,
    ptext: *const c_void,
    ptext_len: usize,
    ctext: *mut c_void,
    ctext_len: usize,
) -> c_int {
    if handle.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    if ptext_len == 0 && ctext_len == 0 {
        return GNUTLS_E_SUCCESS;
    }
    if ptext.is_null() || ctext.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Valid `CipherHandle` and non-aliasing input/output buffers.
    unsafe {
        let src = core::slice::from_raw_parts(ptext.cast::<u8>(), ptext_len);
        let dst = core::slice::from_raw_parts_mut(ctext.cast::<u8>(), ctext_len);
        if (*handle).encrypt_blocks(src, dst).is_ok() {
            GNUTLS_E_SUCCESS
        } else {
            -400
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_decrypt2(
    handle: *mut CipherHandle,
    ctext: *const c_void,
    ctext_len: usize,
    ptext: *mut c_void,
    ptext_len: usize,
) -> c_int {
    if handle.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    if ctext_len == 0 && ptext_len == 0 {
        return GNUTLS_E_SUCCESS;
    }
    if ctext.is_null() || ptext.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Valid `CipherHandle` and non-aliasing input/output buffers.
    unsafe {
        let src = core::slice::from_raw_parts(ctext.cast::<u8>(), ctext_len);
        let dst = core::slice::from_raw_parts_mut(ptext.cast::<u8>(), ptext_len);
        if (*handle).decrypt_blocks(src, dst).is_ok() {
            GNUTLS_E_SUCCESS
        } else {
            GNUTLS_E_DECRYPTION_FAILED
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_cipher_deinit(handle: *mut CipherHandle) {
    if !handle.is_null() {
        // SAFETY: `handle` allocated via `gnutls_cipher_init` and freed once.
        unsafe { drop(Box::from_raw(handle)) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_aead_cipher_init(
    handle: *mut *mut AeadHandle,
    cipher: c_uint,
    key: *const gnutls_datum_t,
) -> c_int {
    if handle.is_null() || key.is_null() {
        return GNUTLS_E_MEMORY_ERROR;
    }
    // SAFETY: Caller provides readable key datum.
    let k = unsafe {
        if (*key).data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*key).data, (*key).size as usize)
        }
    };
    let Ok(aead) = AeadHandle::new(cipher, k) else {
        return -400;
    };
    // SAFETY: Writes boxed `AeadHandle` to caller slot.
    unsafe { *handle = Box::into_raw(Box::new(aead)) };
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_aead_cipher_deinit(handle: *mut AeadHandle) {
    if !handle.is_null() {
        // SAFETY: `handle` allocated via `gnutls_aead_cipher_init` and freed once.
        unsafe { drop(Box::from_raw(handle)) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_aead_cipher_encrypt(
    handle: *mut AeadHandle,
    nonce: *const c_void,
    nonce_len: usize,
    auth: *const c_void,
    auth_len: usize,
    _tag_size: usize,
    ptext: *const c_void,
    ptext_len: usize,
    ctext: *mut c_void,
    ctext_len: *mut usize,
) -> c_int {
    if handle.is_null() || nonce.is_null() || ctext_len.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Caller provides valid slices matching lengths.
    unsafe {
        let n = core::slice::from_raw_parts(nonce.cast::<u8>(), nonce_len);
        let a = if auth.is_null() || auth_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(auth.cast::<u8>(), auth_len)
        };
        let p = if ptext.is_null() || ptext_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(ptext.cast::<u8>(), ptext_len)
        };
        let Ok(out) = (*handle).encrypt(n, a, p) else {
            return -400;
        };
        if ctext.is_null() || *ctext_len < out.len() {
            *ctext_len = out.len();
            return GNUTLS_E_SHORT_MEMORY_BUFFER;
        }
        core::ptr::copy_nonoverlapping(out.as_ptr(), ctext.cast::<u8>(), out.len());
        *ctext_len = out.len();
    }
    GNUTLS_E_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gnutls_aead_cipher_decrypt(
    handle: *mut AeadHandle,
    nonce: *const c_void,
    nonce_len: usize,
    auth: *const c_void,
    auth_len: usize,
    _tag_size: usize,
    ctext: *const c_void,
    ctext_len: usize,
    ptext: *mut c_void,
    ptext_len: *mut usize,
) -> c_int {
    if handle.is_null() || nonce.is_null() || ptext_len.is_null() {
        return GNUTLS_E_INVALID_SESSION;
    }
    // SAFETY: Caller provides valid slices matching lengths.
    unsafe {
        let n = core::slice::from_raw_parts(nonce.cast::<u8>(), nonce_len);
        let a = if auth.is_null() || auth_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(auth.cast::<u8>(), auth_len)
        };
        let c = if ctext.is_null() || ctext_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(ctext.cast::<u8>(), ctext_len)
        };
        let Ok(out) = (*handle).decrypt(n, a, c) else {
            return GNUTLS_E_DECRYPTION_FAILED;
        };
        if !out.is_empty() && (ptext.is_null() || *ptext_len < out.len()) {
            *ptext_len = out.len();
            return GNUTLS_E_SHORT_MEMORY_BUFFER;
        }
        if !out.is_empty() {
            core::ptr::copy_nonoverlapping(out.as_ptr(), ptext.cast::<u8>(), out.len());
        }
        *ptext_len = out.len();
    }
    GNUTLS_E_SUCCESS
}

pub fn anchor() {
    let _ = (
        &gnutls_free as *const _ as *const (),
        gnutls_global_init as *const (),
        gnutls_certificate_allocate_credentials as *const (),
        gnutls_init as *const (),
        gnutls_handshake as *const (),
        gnutls_record_send as *const (),
        gnutls_record_recv as *const (),
        gnutls_certificate_verify_peers2 as *const (),
        gnutls_x509_crt_init as *const (),
        gnutls_x509_crt_import as *const (),
        gnutls_x509_crt_check_hostname as *const (),
        gnutls_digest_list as *const (),
        gnutls_mac_list as *const (),
        gnutls_cipher_list as *const (),
        gnutls_aead_cipher_encrypt as *const (),
        gnutls_aead_cipher_decrypt as *const (),
    );
}
