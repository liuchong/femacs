#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]
//! Lisp FFI bridge for the `No-GIL` multi-core worker pool (`C18`).
//!
//! Snapshots `RopeText` / bytecode inputs cleanly under the VM thread lock, delegates CPU work
//! off-thread to `worker_pool::global_worker_pool()`, and verifies `(buffer_ptr, revision)`
//! freshness before returning or applying results on the main Lisp thread.

use std::path::PathBuf;

use crate::alloc::Fcons;
use crate::common::*;
use crate::worker_pool::{WorkerOutcome, global_worker_pool};

#[inline]
fn current_owner_id() -> u64 {
    #[cfg(feature = "isolate_vm")]
    {
        crate::sys::isolate::current_isolate_owner_id()
    }
    #[cfg(not(feature = "isolate_vm"))]
    {
        0
    }
}

unsafe fn resolve_buf(buf_arg: Lisp_Object) -> *mut buffer {
    // SAFETY: Runs on active Lisp thread.
    unsafe {
        if NILP(buf_arg) {
            current_buffer!()
        } else {
            CHECK_BUFFER(buf_arg);
            XBUFFER(buf_arg)
        }
    }
}

unsafe fn is_buffer_live_at_revision(buf_ptr: usize, rev: u64) -> bool {
    // SAFETY: Walks `Vbuffer_alist` under active Lisp thread lock before dereferencing `buf_ptr`.
    unsafe {
        let mut tail = *Vbuffer_alist.as_mut_ptr();
        while CONSP(tail) {
            let entry = XCAR(tail);
            if CONSP(entry) {
                let b = XBUFFER(XCDR(entry));
                if (b as usize) == buf_ptr && BUFFER_LIVE_P(b) {
                    return crate::rope::buffer_revision(b) == rev;
                }
            }
            tail = XCDR(tail);
        }
        false
    }
}

DEFUN!(
    "femacs-worker-status",
    Ffemacs_worker_status,
    Sfemacs_worker_status,
    0,
    0,
    0,
    doc: "Return No-GIL multi-core background worker pool statistics.",
    (),
    {
        let st = global_worker_pool().snapshot();
        let mut items = [
            intern_c_string(c":workers".as_ptr()),
            make_int(st.workers as intmax_t),
            intern_c_string(c":queued".as_ptr()),
            make_int(st.queued as intmax_t),
            intern_c_string(c":pending".as_ptr()),
            make_int(st.completed_pending as intmax_t),
            intern_c_string(c":submitted".as_ptr()),
            make_int(st.submitted as intmax_t),
            intern_c_string(c":completed".as_ptr()),
            make_int(st.completed as intmax_t),
            intern_c_string(c":dropped-stale".as_ptr()),
            make_int(st.dropped_stale as intmax_t),
            intern_c_string(c":parallel-searches".as_ptr()),
            make_int(st.parallel_searches as intmax_t),
            intern_c_string(c":parallel-highlights".as_ptr()),
            make_int(st.parallel_highlights as intmax_t),
            intern_c_string(c":aot-compiled".as_ptr()),
            make_int(st.aot_compiled as intmax_t),
        ];
        crate::common::Flist(items.len() as ptrdiff_t, items.as_mut_ptr())
    }
);

DEFUN!(
    "femacs-worker-submit-search",
    Ffemacs_worker_submit_search,
    Sfemacs_worker_submit_search,
    1,
    3,
    0,
    doc: "Submit non-blocking off-thread SIMD search for PATTERN in BUFFER snapshot.\nOptional MAX-HITS limits matches (default 1024). Returns integer job id.",
    (pattern: Lisp_Object, buffer_arg: Lisp_Object, max_hits: Lisp_Object),
    {
        CHECK_STRING(pattern);
        let b = resolve_buf(buffer_arg);
        let lim = if NILP(max_hits) {
            1024
        } else {
            CHECK_FIXNAT(max_hits);
            XFIXNAT(max_hits) as usize
        };
        let bytes = core::slice::from_raw_parts(
            SDATA(pattern) as *const u8,
            SBYTES(pattern) as usize,
        )
        .to_vec();
        let (rev, rope) = crate::rope::snapshot_buffer_rope(b);
        let job_id = global_worker_pool().submit_search_for_owner(
            current_owner_id(),
            b as usize,
            rev,
            rope,
            bytes,
            lim,
        );
        make_int(job_id as intmax_t)
    }
);

DEFUN!(
    "femacs-worker-submit-highlight",
    Ffemacs_worker_submit_highlight,
    Sfemacs_worker_submit_highlight,
    0,
    3,
    0,
    doc: "Submit non-blocking off-thread lexical/syntax span calculation for BUFFER.",
    (buffer_arg: Lisp_Object, beg_arg: Lisp_Object, end_arg: Lisp_Object),
    {
        let b = resolve_buf(buffer_arg);
        let (rev, rope) = crate::rope::snapshot_buffer_rope(b);
        let total = rope.byte_len();
        let start_b = if NILP(beg_arg) {
            0
        } else {
            CHECK_FIXNAT(beg_arg);
            (XFIXNAT(beg_arg) - BEG_BYTE as isize).max(0) as usize
        };
        let end_b = if NILP(end_arg) {
            total
        } else {
            CHECK_FIXNAT(end_arg);
            ((XFIXNAT(end_arg) - BEG_BYTE as isize).max(0) as usize).min(total)
        };
        let job_id = global_worker_pool().submit_highlight_for_owner(
            current_owner_id(),
            b as usize,
            rev,
            rope,
            start_b,
            end_b,
        );
        make_int(job_id as intmax_t)
    }
);

DEFUN!(
    "femacs-worker-submit-aot",
    Ffemacs_worker_submit_aot,
    Sfemacs_worker_submit_aot,
    2,
    2,
    0,
    doc: "Compile bytecode FUNCTION asynchronously into native object file OUT-PATH on worker pool.",
    (fun_arg: Lisp_Object, out_path: Lisp_Object),
    {
        CHECK_STRING(out_path);
        let out_str = core::str::from_utf8(core::slice::from_raw_parts(
            SDATA(out_path) as *const u8,
            SBYTES(out_path) as usize,
        ))
        .unwrap_or("");
        let (fun, sym_hint, sym_name) = if SYMBOLP(fun_arg) {
            let f = (*XBARE_SYMBOL(fun_arg)).u.s.function;
            let name_obj = SYMBOL_NAME(fun_arg);
            let name = core::str::from_utf8(core::slice::from_raw_parts(
                SDATA(name_obj) as *const u8,
                SBYTES(name_obj) as usize,
            ))
            .unwrap_or("anon")
            .to_string();
            (f, Some(fun_arg as u64), name)
        } else {
            (fun_arg, None, "lambda".to_string())
        };
        let (code, const_len, constants, nargs, max_stack) =
            match crate::jit::extract_aot_inputs(fun) {
                Ok(v) => v,
                Err(msg) => {
                    let cmsg = std::ffi::CString::new(msg).unwrap_or_default();
                    error(c"Cannot submit AOT job: %s".as_ptr(), cmsg.as_ptr());
                }
            };
        let job_id = global_worker_pool().submit_aot_for_owner(
            current_owner_id(),
            sym_name,
            PathBuf::from(out_str),
            code,
            const_len,
            constants,
            nargs,
            max_stack,
            sym_hint,
        );
        make_int(job_id as intmax_t)
    }
);

DEFUN!(
    "femacs-worker-poll",
    Ffemacs_worker_poll,
    Sfemacs_worker_poll,
    0,
    1,
    0,
    doc: "Poll completed background jobs, automatically discarding results whose buffer revision became stale.",
    (job_arg: Lisp_Object),
    {
        let target = if NILP(job_arg) {
            None
        } else {
            CHECK_FIXNAT(job_arg);
            Some(XFIXNAT(job_arg) as u64)
        };
        let outcomes = global_worker_pool().poll_filtered_for_owner(
            current_owner_id(),
            target,
            |buf_id, rev| is_buffer_live_at_revision(buf_id, rev),
        );
        let mut out_list = Qnil();
        for item in outcomes.into_iter().rev() {
            let entry = match item {
                WorkerOutcome::Search {
                    job_id,
                    revision,
                    matches,
                    elapsed_us,
                    worker_id,
                    ..
                } => {
                    let mut mlist = Qnil();
                    for off in matches.into_iter().rev() {
                        mlist = Fcons(make_int((off as isize + BEG_BYTE as isize) as intmax_t), mlist);
                    }
                    let mut fields = [
                        intern_c_string(c":job".as_ptr()),
                        make_int(job_id as intmax_t),
                        intern_c_string(c":kind".as_ptr()),
                        intern_c_string(c"search".as_ptr()),
                        intern_c_string(c":revision".as_ptr()),
                        make_int(revision as intmax_t),
                        intern_c_string(c":worker".as_ptr()),
                        make_int(worker_id as intmax_t),
                        intern_c_string(c":elapsed-us".as_ptr()),
                        make_int(elapsed_us as intmax_t),
                        intern_c_string(c":matches".as_ptr()),
                        mlist,
                    ];
                    crate::common::Flist(fields.len() as ptrdiff_t, fields.as_mut_ptr())
                }
                WorkerOutcome::Highlight {
                    job_id,
                    revision,
                    spans,
                    elapsed_us,
                    worker_id,
                    ..
                } => {
                    let mut slist = Qnil();
                    for sp in spans.into_iter().rev() {
                        let triple = crate::alloc::list3(
                            make_int((sp.start_byte as isize + BEG_BYTE as isize) as intmax_t),
                            make_int((sp.end_byte as isize + BEG_BYTE as isize) as intmax_t),
                            intern_c_string(match sp.kind {
                                "comment" => c"font-lock-comment-face".as_ptr(),
                                "string" => c"font-lock-string-face".as_ptr(),
                                "constant" => c"font-lock-constant-face".as_ptr(),
                                _ => c"font-lock-keyword-face".as_ptr(),
                            }),
                        );
                        slist = Fcons(triple, slist);
                    }
                    let mut fields = [
                        intern_c_string(c":job".as_ptr()),
                        make_int(job_id as intmax_t),
                        intern_c_string(c":kind".as_ptr()),
                        intern_c_string(c"highlight".as_ptr()),
                        intern_c_string(c":revision".as_ptr()),
                        make_int(revision as intmax_t),
                        intern_c_string(c":worker".as_ptr()),
                        make_int(worker_id as intmax_t),
                        intern_c_string(c":elapsed-us".as_ptr()),
                        make_int(elapsed_us as intmax_t),
                        intern_c_string(c":spans".as_ptr()),
                        slist,
                    ];
                    crate::common::Flist(fields.len() as ptrdiff_t, fields.as_mut_ptr())
                }
                WorkerOutcome::AotCompiled {
                    owner_id: _,
                    job_id,
                    sym_name,
                    out_path,
                    bytes_written,
                    compile_ns,
                    elapsed_us,
                    worker_id,
                    error,
                } => {
                    if error.is_none() {
                        crate::jit::record_aot_stats(bytes_written, compile_ns);
                    }
                    let err_obj = match error {
                        Some(msg) => build_utf8_str(&msg),
                        None => Qnil(),
                    };
                    let mut fields = [
                        intern_c_string(c":job".as_ptr()),
                        make_int(job_id as intmax_t),
                        intern_c_string(c":kind".as_ptr()),
                        intern_c_string(c"aot".as_ptr()),
                        intern_c_string(c":symbol".as_ptr()),
                        build_utf8_str(&sym_name),
                        intern_c_string(c":path".as_ptr()),
                        build_utf8_str(&out_path.to_string_lossy()),
                        intern_c_string(c":bytes".as_ptr()),
                        make_int(bytes_written as intmax_t),
                        intern_c_string(c":worker".as_ptr()),
                        make_int(worker_id as intmax_t),
                        intern_c_string(c":elapsed-us".as_ptr()),
                        make_int(elapsed_us as intmax_t),
                        intern_c_string(c":error".as_ptr()),
                        err_obj,
                    ];
                    crate::common::Flist(fields.len() as ptrdiff_t, fields.as_mut_ptr())
                }
            };
            out_list = Fcons(entry, out_list);
        }
        out_list
    }
);

DEFUN!(
    "femacs-worker-apply-highlight",
    Ffemacs_worker_apply_highlight,
    Sfemacs_worker_apply_highlight,
    2,
    3,
    0,
    doc: "Apply highlight SPANS returned for SNAPSHOT-REVISION if BUFFER is still at that revision.",
    (spans: Lisp_Object, rev_arg: Lisp_Object, buffer_arg: Lisp_Object),
    {
        CHECK_FIXNAT(rev_arg);
        let b = resolve_buf(buffer_arg);
        let expected_rev = XFIXNAT(rev_arg) as u64;
        if crate::rope::buffer_revision(b) != expected_rev {
            global_worker_pool().note_stale_dropped(1);
            return Qnil();
        }
        let mut applied: isize = 0;
        let mut buf_obj: Lisp_Object = core::ptr::null_mut();
        XSETBUFFER!(buf_obj, b);
        let mut tail = spans;
        let face_sym = intern_c_string(c"face".as_ptr());
        while CONSP(tail) {
            let item = XCAR(tail);
            if CONSP(item) && CONSP(XCDR(item)) && CONSP(XCDR(XCDR(item))) {
                let beg_b = XFIXNAT(XCAR(item));
                let end_b = XFIXNAT(XCAR(XCDR(item)));
                let face = XCAR(XCDR(XCDR(item)));
                let beg_c = crate::marker::buf_bytepos_to_charpos(b as *mut core::ffi::c_void, beg_b);
                let end_c = crate::marker::buf_bytepos_to_charpos(b as *mut core::ffi::c_void, end_b);
                if beg_c < end_c {
                    crate::textprop::Fput_text_property(
                        make_int(beg_c as intmax_t),
                        make_int(end_c as intmax_t),
                        face_sym,
                        face,
                        buf_obj,
                    );
                    applied += 1;
                }
            }
            tail = XCDR(tail);
        }
        make_int(applied as intmax_t)
    }
);

/// Register `No-GIL` worker pool primitives cleanly during VM init.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn syms_of_worker_pool() {
    defsubr_global(&Sfemacs_worker_status);
    defsubr_global(&Sfemacs_worker_submit_search);
    defsubr_global(&Sfemacs_worker_submit_highlight);
    defsubr_global(&Sfemacs_worker_submit_aot);
    defsubr_global(&Sfemacs_worker_poll);
    defsubr_global(&Sfemacs_worker_apply_highlight);
}
