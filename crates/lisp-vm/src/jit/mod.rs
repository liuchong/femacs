//! Pure-Rust Cranelift Tier 1 JIT + Tier 2 AOT execution engine (`C16`).
//!
//! Retires `libgccjit` completely while preserving 100% Emacs bytecode, `specpdl`,
//! `NonLocalExit`, and GC safepoint invariants.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

#[cfg(feature = "cranelift_jit")]
pub mod compiler;
#[cfg(feature = "cranelift_jit")]
pub mod mem;
#[cfg(feature = "cranelift_jit")]
pub mod runtime;

use core::ffi::{c_char, c_void};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::common::*;

#[cfg(not(feature = "cranelift_jit"))]
pub static FUNCTION_DEF_EPOCH: AtomicU64 = AtomicU64::new(1);

#[cfg(not(feature = "cranelift_jit"))]
#[inline(always)]
pub fn bump_function_def_epoch() {
    FUNCTION_DEF_EPOCH.fetch_add(1, Ordering::Release);
}

#[cfg(not(feature = "cranelift_jit"))]
#[inline(always)]
pub fn current_function_def_epoch() -> u64 {
    FUNCTION_DEF_EPOCH.load(Ordering::Acquire)
}

#[cfg(feature = "cranelift_jit")]
pub use runtime::{JitEntryFn, bump_function_def_epoch, current_function_def_epoch};

static JIT_ENABLED: AtomicBool = AtomicBool::new(true);
static JIT_THRESHOLD_OVERRIDE: AtomicU64 = AtomicU64::new(0);
static JIT_HITS: AtomicU64 = AtomicU64::new(0);
static JIT_COMPILES: AtomicU64 = AtomicU64::new(0);
static JIT_BAILOUTS: AtomicU64 = AtomicU64::new(0);
static JIT_AOT_UNITS: AtomicU64 = AtomicU64::new(0);
static JIT_AOT_BYTES: AtomicU64 = AtomicU64::new(0);
static JIT_COMPILE_NS: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn is_jit_enabled() -> bool {
    #[cfg(not(feature = "cranelift_jit"))]
    {
        false
    }
    #[cfg(feature = "cranelift_jit")]
    {
        static ENV_INIT: OnceLock<bool> = OnceLock::new();
        let env_ok = *ENV_INIT.get_or_init(|| match std::env::var("FEMACS_JIT") {
            Ok(val) if val == "0" || val.eq_ignore_ascii_case("false") => false,
            _ => true,
        });
        env_ok && JIT_ENABLED.load(Ordering::Relaxed)
    }
}

#[inline]
fn hot_threshold() -> u64 {
    let ovr = JIT_THRESHOLD_OVERRIDE.load(Ordering::Relaxed);
    if ovr > 0 {
        return ovr;
    }
    static ENV_THRESH: OnceLock<u64> = OnceLock::new();
    *ENV_THRESH.get_or_init(|| {
        std::env::var("FEMACS_JIT_THRESHOLD")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(16)
    })
}

#[cfg(feature = "cranelift_jit")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct JitCacheKey {
    bytestr_ptr: usize,
    vector_ptr: usize,
    args_template: isize,
    code_hash: u64,
}

#[cfg(feature = "cranelift_jit")]
#[derive(Default)]
struct JitCache {
    counts: HashMap<JitCacheKey, u64>,
    compiled: HashMap<JitCacheKey, (Arc<mem::JitCodeRegion>, usize)>,
    rejected: HashSet<JitCacheKey>,
}

#[cfg(feature = "cranelift_jit")]
static JIT_CACHE: OnceLock<Mutex<JitCache>> = OnceLock::new();

#[cfg(feature = "cranelift_jit")]
#[inline]
fn jit_cache() -> &'static Mutex<JitCache> {
    JIT_CACHE.get_or_init(|| Mutex::new(JitCache::default()))
}

#[inline]
fn hash_bytes(bytes: &[u8], template: isize) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325 ^ (template as u64);
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Fast-path lookup & auto-Tier-1 dispatch for fixed-arity lexical bytecode closures.
///
/// Returns `Some(result)` if executed via Cranelift JIT (or `None` to stay on bytecode VM).
#[inline(always)]
pub unsafe fn try_execute_closure(
    fun: Lisp_Object,
    args_template: ptrdiff_t,
    nargs: ptrdiff_t,
    args: *mut Lisp_Object,
    sym_hint: Option<Lisp_Object>,
) -> Option<Lisp_Object> {
    if !is_jit_enabled() {
        return None;
    }
    #[cfg(not(feature = "cranelift_jit"))]
    {
        let _ = (fun, args_template, nargs, args, sym_hint);
        None
    }
    #[cfg(feature = "cranelift_jit")]
    {
        // Only Tier-1 compile fixed-arity closures without &rest/&optional mismatch complexity
        // so argument setup is exact and fast.
        let min_args = args_template & 0x7f;
        let has_rest = (args_template & 0x80) != 0;
        let max_args = (args_template >> 8) & 0x7f;
        if has_rest || min_args != max_args || nargs != max_args {
            return None;
        }
        // SAFETY: Caller supplies a valid lexical closure `CLOSUREP(fun)` on active Lisp thread.
        unsafe {
            let bytestr = AREF(fun, CLOSURE_CODE as isize);
            let vector = AREF(fun, CLOSURE_CONSTANTS as isize);
            let max_stack = XFIXNAT(AREF(fun, CLOSURE_STACK_DEPTH as isize)) as usize;
            let code_len = SCHARS(bytestr) as usize;
            let code_ptr = SDATA(bytestr) as *const u8;
            let code_slice = core::slice::from_raw_parts(code_ptr, code_len);
            let key = JitCacheKey {
                bytestr_ptr: bytestr as usize,
                vector_ptr: vector as usize,
                args_template,
                code_hash: hash_bytes(code_slice, args_template),
            };

            let compiled_entry = {
                let mut cache = jit_cache().lock().expect("jit cache lock");
                if let Some((region, _len)) = cache.compiled.get(&key) {
                    Some(region.as_ptr())
                } else if cache.rejected.contains(&key) {
                    return None;
                } else {
                    let count = cache.counts.entry(key).or_insert(0);
                    *count += 1;
                    if *count < hot_threshold() {
                        return None;
                    }
                    drop(cache);
                    compile_and_cache(key, code_slice, vector, max_args as usize, max_stack, sym_hint)
                }
            };

            let entry_ptr = compiled_entry?;
            JIT_HITS.fetch_add(1, Ordering::Relaxed);
            let entry: JitEntryFn = core::mem::transmute(entry_ptr);
            Some(runtime::invoke_jit_entry(
                entry,
                fun,
                args_template,
                nargs,
                args,
                sym_hint,
            ))
        }
    }
}

#[cfg(feature = "cranelift_jit")]
unsafe fn compile_and_cache(
    key: JitCacheKey,
    code_slice: &[u8],
    vector: Lisp_Object,
    nargs: usize,
    max_stack: usize,
    sym_hint: Option<Lisp_Object>,
) -> Option<*const u8> {
    let t0 = std::time::Instant::now();
    // SAFETY: `vector` is a live `Lisp_Vector` on the active Lisp thread.
    let (const_len, constants_raw): (usize, Vec<u64>) = unsafe {
        let len = ASIZE(vector) as usize;
        let ptr = fam_base(core::ptr::addr_of_mut!((*XVECTOR(vector)).contents)) as *const u64;
        (len, core::slice::from_raw_parts(ptr, len).to_vec())
    };
    let res = compiler::compile_bytecode(
        code_slice,
        const_len,
        &constants_raw,
        nargs,
        max_stack,
        sym_hint.map(|s| s as u64),
    );
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    JIT_COMPILE_NS.fetch_add(elapsed_ns, Ordering::Relaxed);

    let artifact = match res {
        Ok(art) => art,
        Err(_err) => {
            JIT_BAILOUTS.fetch_add(1, Ordering::Relaxed);
            let mut cache = jit_cache().lock().expect("jit cache lock");
            cache.rejected.insert(key);
            return None;
        }
    };

    let region = match mem::allocate_executable(&artifact.code) {
        Ok(reg) => Arc::new(reg),
        Err(_err) => {
            JIT_BAILOUTS.fetch_add(1, Ordering::Relaxed);
            let mut cache = jit_cache().lock().expect("jit cache lock");
            cache.rejected.insert(key);
            return None;
        }
    };

    let ptr = region.as_ptr();
    let len = region.code_len();
    JIT_COMPILES.fetch_add(1, Ordering::Relaxed);
    let mut cache = jit_cache().lock().expect("jit cache lock");
    cache.compiled.insert(key, (region, len));
    Some(ptr)
}

/// Compile bytecode function `fun` eagerly for Lisp `(femacs-jit-compile FUN)`.
pub unsafe fn force_compile_closure(fun: Lisp_Object, sym_hint: Option<Lisp_Object>) -> Result<usize, String> {
    #[cfg(not(feature = "cranelift_jit"))]
    {
        let _ = (fun, sym_hint);
        Err("cranelift_jit feature disabled".into())
    }
    #[cfg(feature = "cranelift_jit")]
    {
        if !CLOSUREP(fun) {
            return Err("expected compiled closure object".into());
        }
        // SAFETY: Caller verified `CLOSUREP(fun)` on active Lisp thread.
        unsafe {
            let tmpl = AREF(fun, CLOSURE_ARGLIST as isize);
            if !FIXNUMP(tmpl) {
                return Err("closure uses dynamic binding / interpreted form".into());
            }
            let args_template = XFIXNUM(tmpl);
            let min_args = args_template & 0x7f;
            let has_rest = (args_template & 0x80) != 0;
            let max_args = (args_template >> 8) & 0x7f;
            if has_rest || min_args != max_args {
                return Err("variable-arity closures stay on bytecode VM".into());
            }
            let bytestr = AREF(fun, CLOSURE_CODE as isize);
            let vector = AREF(fun, CLOSURE_CONSTANTS as isize);
            let max_stack = XFIXNAT(AREF(fun, CLOSURE_STACK_DEPTH as isize)) as usize;
            let code_len = SCHARS(bytestr) as usize;
            let code_slice = core::slice::from_raw_parts(SDATA(bytestr) as *const u8, code_len);
            let key = JitCacheKey {
                bytestr_ptr: bytestr as usize,
                vector_ptr: vector as usize,
                args_template,
                code_hash: hash_bytes(code_slice, args_template),
            };
            {
                let cache = jit_cache().lock().expect("jit cache lock");
                if let Some((_reg, len)) = cache.compiled.get(&key) {
                    return Ok(*len);
                }
            }
            let const_len = ASIZE(vector) as usize;
            let ptr =
                fam_base(core::ptr::addr_of_mut!((*XVECTOR(vector)).contents)) as *const u64;
            let constants_raw = core::slice::from_raw_parts(ptr, const_len);
            let t0 = std::time::Instant::now();
            let artifact = compiler::compile_bytecode(
                code_slice,
                const_len,
                constants_raw,
                max_args as usize,
                max_stack,
                sym_hint.map(|s| s as u64),
            )?;
            let code_size = artifact.code.len();
            let region = Arc::new(mem::allocate_executable(&artifact.code)?);
            JIT_COMPILE_NS.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
            JIT_COMPILES.fetch_add(1, Ordering::Relaxed);
            let mut cache = jit_cache().lock().expect("jit cache lock");
            cache.compiled.insert(key, (region, code_size));
            Ok(code_size)
        }
    }
}

/// Emit relocatable `.o` AOT object bytes for bytecode closure `fun` (`Tier 2 AOT`).
pub unsafe fn compile_closure_aot_bytes(
    sym_name: &str,
    fun: Lisp_Object,
    sym_hint: Option<Lisp_Object>,
) -> Result<Vec<u8>, String> {
    #[cfg(not(feature = "cranelift_jit"))]
    {
        let _ = (sym_name, fun, sym_hint);
        Err("cranelift_jit feature disabled".into())
    }
    #[cfg(feature = "cranelift_jit")]
    {
        if !CLOSUREP(fun) {
            return Err("expected compiled closure".into());
        }
        // SAFETY: Caller supplies live lexical closure on active Lisp thread.
        unsafe {
            let tmpl = AREF(fun, CLOSURE_ARGLIST as isize);
            if !FIXNUMP(tmpl) {
                return Err("closure is not fixed bytecode".into());
            }
            let args_template = XFIXNUM(tmpl);
            let min_args = args_template & 0x7f;
            let has_rest = (args_template & 0x80) != 0;
            let max_args = (args_template >> 8) & 0x7f;
            if has_rest || min_args != max_args {
                return Err("variable-arity closure not supported for AOT".into());
            }
            let bytestr = AREF(fun, CLOSURE_CODE as isize);
            let vector = AREF(fun, CLOSURE_CONSTANTS as isize);
            let max_stack = XFIXNAT(AREF(fun, CLOSURE_STACK_DEPTH as isize)) as usize;
            let code_len = SCHARS(bytestr) as usize;
            let code_slice = core::slice::from_raw_parts(SDATA(bytestr) as *const u8, code_len);
            let const_len = ASIZE(vector) as usize;
            let ptr =
                fam_base(core::ptr::addr_of_mut!((*XVECTOR(vector)).contents)) as *const u64;
            let constants_raw = core::slice::from_raw_parts(ptr, const_len);
            let bytes = compiler::compile_bytecode_to_object(
                sym_name,
                code_slice,
                const_len,
                constants_raw,
                max_args as usize,
                max_stack,
                sym_hint.map(|s| s as u64),
            )?;
            JIT_AOT_UNITS.fetch_add(1, Ordering::Relaxed);
            JIT_AOT_BYTES.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            Ok(bytes)
        }
    }
}

/// Extract raw bytecode + constants snapshot from `fun` so background AOT worker threads (`C18`)
/// can emit `.o` object files without touching any Lisp pointers off-thread.
pub unsafe fn extract_aot_inputs(
    fun: Lisp_Object,
) -> Result<(Vec<u8>, usize, Vec<u64>, usize, usize), String> {
    // SAFETY: Caller reads immutable pinned `CLOSURE_CODE` and constant vector on VM thread.
    unsafe {
        if !CLOSUREP(fun) {
            return Err("expected compiled closure".into());
        }
        let tmpl = AREF(fun, CLOSURE_ARGLIST as isize);
        if !FIXNUMP(tmpl) {
            return Err("closure is not bytecode-compiled".into());
        }
        let args_template = XFIXNUM(tmpl);
        let min_args = args_template & 0x7f;
        let has_rest = (args_template & 0x80) != 0;
        let max_args = (args_template >> 8) & 0x7f;
        if has_rest || min_args != max_args {
            return Err("variable-arity closure not supported for AOT".into());
        }
        let bytestr = AREF(fun, CLOSURE_CODE as isize);
        let vector = AREF(fun, CLOSURE_CONSTANTS as isize);
        let max_stack = XFIXNAT(AREF(fun, CLOSURE_STACK_DEPTH as isize)) as usize;
        let code_len = SCHARS(bytestr) as usize;
        let code = core::slice::from_raw_parts(SDATA(bytestr) as *const u8, code_len).to_vec();
        let const_len = ASIZE(vector) as usize;
        let ptr = fam_base(core::ptr::addr_of_mut!((*XVECTOR(vector)).contents)) as *const u64;
        let constants = core::slice::from_raw_parts(ptr, const_len).to_vec();
        Ok((code, const_len, constants, max_args as usize, max_stack))
    }
}

pub fn record_aot_stats(bytes_len: usize, compile_ns: u64) {
    JIT_AOT_UNITS.fetch_add(1, Ordering::Relaxed);
    JIT_AOT_BYTES.fetch_add(bytes_len as u64, Ordering::Relaxed);
    JIT_COMPILE_NS.fetch_add(compile_ns, Ordering::Relaxed);
}

unsafe fn resolve_fn_arg(arg: Lisp_Object) -> (Lisp_Object, Option<Lisp_Object>, String) {
    // SAFETY: Runs on active Lisp thread.
    unsafe {
        if SYMBOLP(arg) {
            let f = (*XBARE_SYMBOL(arg)).u.s.function;
            let name_obj = SYMBOL_NAME(arg);
            let name = core::str::from_utf8(core::slice::from_raw_parts(
                SDATA(name_obj) as *const u8,
                SBYTES(name_obj) as usize,
            ))
            .unwrap_or("anon")
            .to_string();
            (f, Some(arg), name)
        } else {
            (arg, None, "lambda".to_string())
        }
    }
}

DEFUN!(
    "femacs-jit-status",
    Ffemacs_jit_status,
    Sfemacs_jit_status,
    0,
    0,
    0,
    doc: "Return pure-Rust Cranelift JIT and Tier-2 AOT runtime statistics.",
    (),
    {
        let cached = {
            #[cfg(feature = "cranelift_jit")]
            {
                jit_cache().lock().expect("jit cache lock").compiled.len() as intmax_t
            }
            #[cfg(not(feature = "cranelift_jit"))]
            {
                0
            }
        };
        let mut items = [
            intern_c_string(c":backend".as_ptr()),
            build_utf8_str("cranelift-0.128"),
            intern_c_string(c":enabled".as_ptr()),
            if is_jit_enabled() { Qt() } else { Qnil() },
            intern_c_string(c":threshold".as_ptr()),
            make_int(hot_threshold() as intmax_t),
            intern_c_string(c":cached".as_ptr()),
            make_int(cached),
            intern_c_string(c":compiles".as_ptr()),
            make_int(JIT_COMPILES.load(Ordering::Relaxed) as intmax_t),
            intern_c_string(c":hits".as_ptr()),
            make_int(JIT_HITS.load(Ordering::Relaxed) as intmax_t),
            intern_c_string(c":bailouts".as_ptr()),
            make_int(JIT_BAILOUTS.load(Ordering::Relaxed) as intmax_t),
            intern_c_string(c":aot-units".as_ptr()),
            make_int(JIT_AOT_UNITS.load(Ordering::Relaxed) as intmax_t),
            intern_c_string(c":aot-bytes".as_ptr()),
            make_int(JIT_AOT_BYTES.load(Ordering::Relaxed) as intmax_t),
            intern_c_string(c":compile-us".as_ptr()),
            make_int((JIT_COMPILE_NS.load(Ordering::Relaxed) / 1000) as intmax_t),
        ];
        crate::common::Flist(items.len() as ptrdiff_t, items.as_mut_ptr())
    }
);

DEFUN!(
    "femacs-jit-set-enabled",
    Ffemacs_jit_set_enabled,
    Sfemacs_jit_set_enabled,
    1,
    1,
    0,
    doc: "Enable or disable Cranelift Tier-1 JIT execution and return previous state.",
    (enabled: Lisp_Object),
    {
        let prev = JIT_ENABLED.swap(!NILP(enabled), Ordering::SeqCst);
        if prev { Qt() } else { Qnil() }
    }
);

DEFUN!(
    "femacs-jit-compile",
    Ffemacs_jit_compile,
    Sfemacs_jit_compile,
    1,
    1,
    0,
    doc: "Eagerly JIT-compile byte-compiled FUNCTION via Cranelift and return emitted code bytes.",
    (fun_arg: Lisp_Object),
    {
        let (fun, sym_hint, _name) = resolve_fn_arg(fun_arg);
        match force_compile_closure(fun, sym_hint) {
            Ok(bytes) => make_int(bytes as intmax_t),
            Err(msg) => {
                let cmsg = std::ffi::CString::new(msg).unwrap_or_else(|_| {
                    std::ffi::CString::new("Cranelift JIT compile failed").unwrap()
                });
                error(c"%s".as_ptr(), cmsg.as_ptr());
            }
        }
    }
);

DEFUN!(
    "femacs-jit-compile-aot",
    Ffemacs_jit_compile_aot,
    Sfemacs_jit_compile_aot,
    2,
    2,
    0,
    doc: "Compile byte-compiled FUNCTION into relocatable native object OUT-PATH via Cranelift Tier-2 AOT.",
    (fun_arg: Lisp_Object, out_path: Lisp_Object),
    {
        CHECK_STRING(out_path);
        let path_slice = core::slice::from_raw_parts(
            SDATA(out_path) as *const u8,
            SBYTES(out_path) as usize,
        );
        let path_str = core::str::from_utf8(path_slice).unwrap_or("");
        let (fun, sym_hint, name) = resolve_fn_arg(fun_arg);
        match compile_closure_aot_bytes(&name, fun, sym_hint) {
            Ok(bytes) => {
                if let Err(err) = std::fs::write(path_str, &bytes) {
                    let cmsg = std::ffi::CString::new(err.to_string()).unwrap_or_default();
                    error(c"AOT write failed: %s".as_ptr(), cmsg.as_ptr());
                }
                make_int(bytes.len() as intmax_t)
            }
            Err(msg) => {
                let cmsg = std::ffi::CString::new(msg).unwrap_or_default();
                error(c"AOT compile failed: %s".as_ptr(), cmsg.as_ptr());
            }
        }
    }
);

DEFUN!(
    "femacs-jit-clear-cache",
    Ffemacs_jit_clear_cache,
    Sfemacs_jit_clear_cache,
    0,
    0,
    0,
    doc: "Reset Cranelift JIT compile counters and bailout table.",
    (),
    {
        #[cfg(feature = "cranelift_jit")]
        {
            let mut cache = jit_cache().lock().expect("jit cache lock");
            cache.counts.clear();
            cache.rejected.clear();
        }
        JIT_HITS.store(0, Ordering::Relaxed);
        JIT_BAILOUTS.store(0, Ordering::Relaxed);
        Qnil()
    }
);

/// Register Cranelift JIT/AOT Lisp subrs.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn syms_of_jit() {
    defsubr_global(&Sfemacs_jit_status);
    defsubr_global(&Sfemacs_jit_set_enabled);
    defsubr_global(&Sfemacs_jit_compile);
    defsubr_global(&Sfemacs_jit_compile_aot);
    defsubr_global(&Sfemacs_jit_clear_cache);
}
