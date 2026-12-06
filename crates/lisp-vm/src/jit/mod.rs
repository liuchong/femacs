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

use core::ffi::c_void;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::common::*;

#[cfg(feature = "cranelift_jit")]
pub use runtime::JitEntryFn;

/// Monotonic slot in [`IsolateJitState`] entry table for bytecode call-site inline caching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BytecodeCallIcEntry {
    pub pc: usize,
    pub sym: usize,
    pub epoch: u64,
    pub target: usize,
    pub template: isize,
    pub kind: u8,
}

impl BytecodeCallIcEntry {
    pub(crate) const EMPTY: Self = Self {
        pc: 0,
        sym: 0,
        epoch: 0,
        target: 0,
        template: 0,
        kind: 0,
    };
}

#[inline]
fn env_jit_enabled() -> bool {
    #[cfg(not(feature = "cranelift_jit"))]
    {
        false
    }
    #[cfg(feature = "cranelift_jit")]
    {
        static ENV_INIT: OnceLock<bool> = OnceLock::new();
        *ENV_INIT.get_or_init(|| match std::env::var("FEMACS_JIT") {
            Ok(val) if val == "0" || val.eq_ignore_ascii_case("false") => false,
            _ => true,
        })
    }
}

#[inline]
fn env_hot_threshold() -> u64 {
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

/// Per-isolate JIT state: isolated epoch, inline caches, dispatch tables, counters, and W^X slab.
pub(crate) struct IsolateJitState {
    pub(crate) function_def_epoch: u64,
    pub(crate) enabled: bool,
    pub(crate) threshold_override: u64,
    pub(crate) hits: u64,
    pub(crate) compiles: u64,
    pub(crate) bailouts: u64,
    pub(crate) compile_ns: u64,
    pub(crate) aot_units: u64,
    pub(crate) aot_bytes: u64,
    pub(crate) aot_compile_ns: u64,
    pub(crate) bytecode_ics: Box<[BytecodeCallIcEntry; 1024]>,
    #[cfg(feature = "cranelift_jit")]
    pub(crate) slab: mem::JitCodeSlab,
    #[cfg(feature = "cranelift_jit")]
    counts: HashMap<JitCacheKey, u64>,
    #[cfg(feature = "cranelift_jit")]
    compiled: HashMap<JitCacheKey, (*const u8, usize)>,
    #[cfg(feature = "cranelift_jit")]
    rejected: HashSet<JitCacheKey>,
}

// SAFETY: All `JitCodeSlab` executable pointers and caches belong exclusively to this isolate;
// an `IsolateContext` is entered on at most one OS thread at a time via `IsolateScopeGuard`.
unsafe impl Send for IsolateJitState {}

impl Default for IsolateJitState {
    fn default() -> Self {
        Self::new()
    }
}

impl IsolateJitState {
    pub(crate) fn new() -> Self {
        Self {
            function_def_epoch: 1,
            enabled: env_jit_enabled(),
            threshold_override: 0,
            hits: 0,
            compiles: 0,
            bailouts: 0,
            compile_ns: 0,
            aot_units: 0,
            aot_bytes: 0,
            aot_compile_ns: 0,
            bytecode_ics: Box::new([BytecodeCallIcEntry::EMPTY; 1024]),
            #[cfg(feature = "cranelift_jit")]
            slab: mem::JitCodeSlab::new(),
            #[cfg(feature = "cranelift_jit")]
            counts: HashMap::new(),
            #[cfg(feature = "cranelift_jit")]
            compiled: HashMap::new(),
            #[cfg(feature = "cranelift_jit")]
            rejected: HashSet::new(),
        }
    }

    /// Idempotently tear down compiled caches, ICs, and mapped executable W^X slabs.
    pub(crate) fn teardown(&mut self) {
        self.bytecode_ics.fill(BytecodeCallIcEntry::EMPTY);
        self.function_def_epoch = self.function_def_epoch.saturating_add(1);
        #[cfg(feature = "cranelift_jit")]
        {
            self.counts.clear();
            self.compiled.clear();
            self.rejected.clear();
            self.slab.clear();
        }
    }
}

impl Drop for IsolateJitState {
    fn drop(&mut self) {
        self.teardown();
    }
}

#[cfg(feature = "isolate_vm")]
#[inline(always)]
pub(crate) unsafe fn current_jit_ptr() -> *mut IsolateJitState {
    // SAFETY: Fast path reads active `IsolateContext.jit`; falls back to TLS box when unit tests
    // invoke helpers without an active `IsolateScopeGuard`.
    if let Some(ptr) = unsafe { crate::sys::isolate::current_isolate_jit_ptr() } {
        return ptr;
    }
    std::thread_local! {
        static FALLBACK_JIT: core::cell::UnsafeCell<Option<Box<IsolateJitState>>> =
            const { core::cell::UnsafeCell::new(None) };
    }
    FALLBACK_JIT.with(|cell| unsafe {
        let opt = &mut *cell.get();
        let boxed = opt.get_or_insert_with(|| Box::new(IsolateJitState::new()));
        &raw mut **boxed
    })
}

#[cfg(not(feature = "isolate_vm"))]
#[inline(always)]
pub(crate) unsafe fn current_jit_ptr() -> *mut IsolateJitState {
    struct VmJitCell(core::cell::UnsafeCell<IsolateJitState>);
    // SAFETY: Non-`isolate_vm` editor builds share one heap/JIT state across Lisp threads under
    // the VM global lock.
    unsafe impl Sync for VmJitCell {}
    static GLOBAL_JIT: OnceLock<VmJitCell> = OnceLock::new();
    GLOBAL_JIT
        .get_or_init(|| VmJitCell(core::cell::UnsafeCell::new(IsolateJitState::new())))
        .0
        .get()
}

/// Idempotently tear down the active isolate's JIT code slabs and inline caches.
pub(crate) unsafe fn teardown_current_isolate_jit() {
    // SAFETY: Caller is tearing down the current isolate before pdump unmapping.
    unsafe {
        (*current_jit_ptr()).teardown();
    }
}

/// Bump the active isolate's monotonic function definition epoch (`O(1)` IC invalidation).
#[inline(always)]
pub fn bump_function_def_epoch() {
    // SAFETY: Mutates only the active isolate's (or VM's) epoch counter.
    unsafe {
        let ep = &raw mut (*current_jit_ptr()).function_def_epoch;
        *ep = (*ep).wrapping_add(1);
    }
}

/// Read the active isolate's current function definition epoch.
#[inline(always)]
pub fn current_function_def_epoch() -> u64 {
    // SAFETY: Reads the active isolate's (or VM's) epoch counter without cross-isolate locking.
    unsafe { (*current_jit_ptr()).function_def_epoch }
}

/// Return a stable pointer to the active isolate's `function_def_epoch` field.
#[inline(always)]
pub(crate) fn function_def_epoch_ptr() -> *const u64 {
    // SAFETY: `IsolateJitState` lives on heap in `Box` (or static `OnceLock`), giving a stable field pointer.
    unsafe { &raw const (*current_jit_ptr()).function_def_epoch }
}

/// Look up an entry in the active isolate's bytecode call-site inline cache.
#[inline(always)]
pub(crate) fn bytecode_call_ic_lookup(
    pc: usize,
    sym: usize,
    epoch: u64,
) -> Option<BytecodeCallIcEntry> {
    let idx = (pc >> 2) & 1023;
    // SAFETY: Short-scoped indexed read from the active isolate's IC table.
    let entry = unsafe { (*current_jit_ptr()).bytecode_ics[idx] };
    if entry.kind != 0 && entry.epoch == epoch && entry.pc == pc && entry.sym == sym {
        Some(entry)
    } else {
        None
    }
}

/// Store a resolved target into the active isolate's bytecode call-site inline cache.
#[inline(always)]
pub(crate) fn bytecode_call_ic_store(
    pc: usize,
    sym: usize,
    epoch: u64,
    kind: u8,
    target: usize,
    template: isize,
) {
    let idx = (pc >> 2) & 1023;
    // SAFETY: Short-scoped indexed write into the active isolate's IC table (`idx < 1024`).
    unsafe {
        (*current_jit_ptr()).bytecode_ics[idx] = BytecodeCallIcEntry {
            pc,
            sym,
            epoch,
            target,
            template,
            kind,
        };
    }
}

#[inline]
pub fn is_jit_enabled() -> bool {
    #[cfg(not(feature = "cranelift_jit"))]
    {
        false
    }
    #[cfg(feature = "cranelift_jit")]
    {
        // SAFETY: Short-scoped read of the active isolate's JIT enable flag.
        env_jit_enabled() && unsafe { (*current_jit_ptr()).enabled }
    }
}

#[inline]
fn hot_threshold() -> u64 {
    // SAFETY: Short-scoped read of the active isolate's threshold override.
    let ovr = unsafe { (*current_jit_ptr()).threshold_override };
    if ovr > 0 {
        return ovr;
    }
    env_hot_threshold()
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
        // Every mutable borrow of `IsolateJitState` ends before compiling or invoking machine code.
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

            enum LookupAction {
                Hit(*const u8),
                NeedCompile,
                Skip,
            }

            let thresh = hot_threshold();
            let action = {
                let jit = &mut *current_jit_ptr();
                if let Some(&(ptr, _len)) = jit.compiled.get(&key) {
                    jit.hits += 1;
                    LookupAction::Hit(ptr)
                } else if jit.rejected.contains(&key) {
                    LookupAction::Skip
                } else {
                    let count = jit.counts.entry(key).or_insert(0);
                    *count += 1;
                    if *count < thresh {
                        LookupAction::Skip
                    } else {
                        LookupAction::NeedCompile
                    }
                }
            };

            let entry_ptr = match action {
                LookupAction::Hit(ptr) => ptr,
                LookupAction::Skip => return None,
                LookupAction::NeedCompile => {
                    let ptr = compile_and_cache(
                        key,
                        code_slice,
                        vector,
                        max_args as usize,
                        max_stack,
                        sym_hint,
                    )?;
                    (*current_jit_ptr()).hits += 1;
                    ptr
                }
            };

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
    // SAFETY: `vector` is a live `Lisp_Vector` on the active Lisp thread; no `IsolateJitState`
    // borrow is active while compiling.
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

    let jit = unsafe { &mut *current_jit_ptr() };
    jit.compile_ns = jit.compile_ns.saturating_add(elapsed_ns);

    let artifact = match res {
        Ok(art) => art,
        Err(_err) => {
            jit.bailouts += 1;
            jit.rejected.insert(key);
            return None;
        }
    };

    let code_len = artifact.code.len();
    let ptr = match jit.slab.allocate(&artifact.code) {
        Ok(p) => p,
        Err(_err) => {
            jit.bailouts += 1;
            jit.rejected.insert(key);
            return None;
        }
    };

    jit.compiles += 1;
    jit.compiled.insert(key, (ptr, code_len));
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
                let jit = &*current_jit_ptr();
                if let Some(&(_ptr, len)) = jit.compiled.get(&key) {
                    return Ok(len);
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
            let elapsed_ns = t0.elapsed().as_nanos() as u64;
            let code_size = artifact.code.len();
            let jit = &mut *current_jit_ptr();
            jit.compile_ns = jit.compile_ns.saturating_add(elapsed_ns);
            let exec_ptr = jit.slab.allocate(&artifact.code)?;
            jit.compiles += 1;
            jit.compiled.insert(key, (exec_ptr, code_size));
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
            let t0 = std::time::Instant::now();
            let bytes = compiler::compile_bytecode_to_object(
                sym_name,
                code_slice,
                const_len,
                constants_raw,
                max_args as usize,
                max_stack,
                sym_hint.map(|s| s as u64),
            )?;
            record_aot_stats(bytes.len(), t0.elapsed().as_nanos() as u64);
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
    // SAFETY: Caller invokes on the owning isolate/VM thread (sync AOT or worker-poll drain).
    unsafe {
        let jit = &mut *current_jit_ptr();
        jit.aot_units = jit.aot_units.saturating_add(1);
        jit.aot_bytes = jit.aot_bytes.saturating_add(bytes_len as u64);
        jit.aot_compile_ns = jit.aot_compile_ns.saturating_add(compile_ns);
    }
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
        let (cached, compiles, hits, bailouts, compile_ns, aot_units, aot_bytes, enabled, thresh) = {
            // SAFETY: Short-scoped snapshot copy before calling Lisp object allocators.
            let jit = unsafe { &*current_jit_ptr() };
            #[cfg(feature = "cranelift_jit")]
            let cached = jit.compiled.len() as intmax_t;
            #[cfg(not(feature = "cranelift_jit"))]
            let cached = 0 as intmax_t;
            let enabled = is_jit_enabled();
            let thresh = hot_threshold();
            (
                cached,
                jit.compiles,
                jit.hits,
                jit.bailouts,
                jit.compile_ns.saturating_add(jit.aot_compile_ns),
                jit.aot_units,
                jit.aot_bytes,
                enabled,
                thresh,
            )
        };
        let mut items = [
            intern_c_string(c":backend".as_ptr()),
            build_utf8_str("cranelift-0.128"),
            intern_c_string(c":enabled".as_ptr()),
            if enabled { Qt() } else { Qnil() },
            intern_c_string(c":threshold".as_ptr()),
            make_int(thresh as intmax_t),
            intern_c_string(c":cached".as_ptr()),
            make_int(cached),
            intern_c_string(c":compiles".as_ptr()),
            make_int(compiles as intmax_t),
            intern_c_string(c":hits".as_ptr()),
            make_int(hits as intmax_t),
            intern_c_string(c":bailouts".as_ptr()),
            make_int(bailouts as intmax_t),
            intern_c_string(c":aot-units".as_ptr()),
            make_int(aot_units as intmax_t),
            intern_c_string(c":aot-bytes".as_ptr()),
            make_int(aot_bytes as intmax_t),
            intern_c_string(c":compile-us".as_ptr()),
            make_int((compile_ns / 1000) as intmax_t),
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
        // SAFETY: Short-scoped mutation of active isolate's JIT enable flag.
        let prev = unsafe {
            let jit = &mut *current_jit_ptr();
            let prev = jit.enabled;
            jit.enabled = !NILP(enabled);
            prev
        };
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
        // SAFETY: Resets active isolate's JIT profiling counters and bailout table while keeping
        // live compiled slabs intact until teardown.
        unsafe {
            let jit = &mut *current_jit_ptr();
            #[cfg(feature = "cranelift_jit")]
            {
                jit.counts.clear();
                jit.rejected.clear();
            }
            jit.hits = 0;
            jit.bailouts = 0;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "isolate_vm")]
    #[test]
    fn dual_isolate_same_thread_epoch_and_ic_isolation() {
        let mut ctx_a = crate::sys::isolate::IsolateContext::new();
        let mut ctx_b = crate::sys::isolate::IsolateContext::new();

        {
            // SAFETY: `ctx_a` is uniquely owned and pinned for the guard's lifetime.
            let _guard_a =
                unsafe { crate::sys::isolate::IsolateScopeGuard::enter(&raw mut *ctx_a) };
            assert_eq!(current_function_def_epoch(), 1);
            bump_function_def_epoch();
            assert_eq!(current_function_def_epoch(), 2);
            bytecode_call_ic_store(0x100, 0x200, 2, 1, 0x300, 1);
            assert_eq!(
                bytecode_call_ic_lookup(0x100, 0x200, 2).map(|e| e.target),
                Some(0x300)
            );
            record_aot_stats(512, 12_000);
            // SAFETY: Short-scoped snapshot verifying AOT telemetry isolation inside `ctx_a`.
            unsafe {
                let jit_a = &*current_jit_ptr();
                assert_eq!(
                    (jit_a.aot_units, jit_a.aot_bytes, jit_a.aot_compile_ns),
                    (1, 512, 12_000)
                );
            }
        }

        {
            // SAFETY: `ctx_b` is uniquely owned and pinned for the guard's lifetime.
            let _guard_b =
                unsafe { crate::sys::isolate::IsolateScopeGuard::enter(&raw mut *ctx_b) };
            // SAFETY: Short-scoped snapshot verifying `ctx_b` sees zero AOT stats from `ctx_a`.
            unsafe {
                let jit_b = &*current_jit_ptr();
                assert_eq!(
                    (jit_b.aot_units, jit_b.aot_bytes, jit_b.aot_compile_ns),
                    (0, 0, 0)
                );
            }
            assert_eq!(current_function_def_epoch(), 1);
            assert!(bytecode_call_ic_lookup(0x100, 0x200, 1).is_none());
            bump_function_def_epoch();
            bump_function_def_epoch();
            assert_eq!(current_function_def_epoch(), 3);
            bytecode_call_ic_store(0x100, 0x200, 3, 1, 0x400, 2);
            assert_eq!(
                bytecode_call_ic_lookup(0x100, 0x200, 3).map(|e| e.target),
                Some(0x400)
            );
        }

        {
            // SAFETY: Re-entering `ctx_a` on the same thread preserves its epoch and IC state.
            let _guard_a =
                unsafe { crate::sys::isolate::IsolateScopeGuard::enter(&raw mut *ctx_a) };
            assert_eq!(current_function_def_epoch(), 2);
            assert_eq!(
                bytecode_call_ic_lookup(0x100, 0x200, 2).map(|e| (e.target, e.template)),
                Some((0x300, 1))
            );
            // SAFETY: Single-owner teardown is safe and must remain idempotent across repeat calls.
            unsafe {
                teardown_current_isolate_jit();
                teardown_current_isolate_jit();
            }
            assert!(bytecode_call_ic_lookup(0x100, 0x200, 2).is_none());
        }
    }
}
