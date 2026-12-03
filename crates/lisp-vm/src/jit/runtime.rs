//! Runtime execution context, GC-rooted `bc_frame` bridge, and non-local exit trampoline for
//! Cranelift-compiled Lisp functions (`C16`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_int, c_uchar, c_void};
use core::mem::offset_of;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::alloc::{Fcons, list1, list2, list3, list4};
use crate::bytecode::bc_frame;
use crate::common::*;
use crate::nonlocal::{
    HostUnwindOutcome, catch_vm_nonlocal_or_host_exit, check_and_propagate_comp_native_exit,
    set_comp_native_exit, set_comp_native_host_exit,
};

/// Monotonic epoch incremented whenever any symbol function binding or advice changes,
/// invalidating bytecode inline caches and direct JIT self-call checks in `O(1)`.
pub static FUNCTION_DEF_EPOCH: AtomicU64 = AtomicU64::new(1);

#[inline(always)]
pub fn bump_function_def_epoch() {
    FUNCTION_DEF_EPOCH.fetch_add(1, Ordering::Release);
}

#[inline(always)]
pub fn current_function_def_epoch() -> u64 {
    FUNCTION_DEF_EPOCH.load(Ordering::Acquire)
}

/// Entry signature of every Cranelift-compiled Tier 1 / Tier 2 function:
/// `(ctx: *mut JitCallCtx, args_ptr: *const u64, nargs: i64) -> u64`.
pub type JitEntryFn = unsafe extern "C" fn(*mut JitCallCtx, *const u64, i64) -> u64;

/// Per-invocation runtime context passed to Cranelift-compiled code.
#[repr(C)]
pub struct JitCallCtx {
    pub fun: u64,
    pub vectorp: *const u64,
    pub helpers: *const JitHelperTable,
    pub sp_slots: *mut u64,
    pub bc_ptr: *mut c_void,
    pub max_stack: usize,
    pub quit_counter: u32,
    pub unwind_pending: u32,
    pub qt_val: u64,
    pub depth_left: u32,
    pub _pad: u32,
    pub self_entry: usize,
    pub self_sym: u64,
    pub expected_epoch: u64,
    pub epoch_ptr: *const AtomicU64,
}

pub const CTX_OFF_FUN: i32 = offset_of!(JitCallCtx, fun) as i32;
pub const CTX_OFF_VECTORP: i32 = offset_of!(JitCallCtx, vectorp) as i32;
pub const CTX_OFF_HELPERS: i32 = offset_of!(JitCallCtx, helpers) as i32;
pub const CTX_OFF_SP_SLOTS: i32 = offset_of!(JitCallCtx, sp_slots) as i32;
pub const CTX_OFF_QUIT_COUNTER: i32 = offset_of!(JitCallCtx, quit_counter) as i32;
pub const CTX_OFF_UNWIND_PENDING: i32 = offset_of!(JitCallCtx, unwind_pending) as i32;
pub const CTX_OFF_QT_VAL: i32 = offset_of!(JitCallCtx, qt_val) as i32;
pub const CTX_OFF_DEPTH_LEFT: i32 = offset_of!(JitCallCtx, depth_left) as i32;
pub const CTX_OFF_SELF_ENTRY: i32 = offset_of!(JitCallCtx, self_entry) as i32;
pub const CTX_OFF_SELF_SYM: i32 = offset_of!(JitCallCtx, self_sym) as i32;
pub const CTX_OFF_EXPECTED_EPOCH: i32 = offset_of!(JitCallCtx, expected_epoch) as i32;
pub const CTX_OFF_EPOCH_PTR: i32 = offset_of!(JitCallCtx, epoch_ptr) as i32;

/// Static relocation-free dispatch table loaded by Cranelift code through `ctx.helpers`.
#[repr(C)]
pub struct JitHelperTable {
    pub safepoint: unsafe extern "C" fn(*mut JitCallCtx) -> u64,
    pub arith_bin: unsafe extern "C" fn(*mut JitCallCtx, u64, u64, u64) -> u64,
    pub arith_un: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub cmp_slow: unsafe extern "C" fn(*mut JitCallCtx, u64, u64, u64) -> u64,
    pub eq_slow: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub equal: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub cons: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub car_slow: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub cdr_slow: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub list_n: unsafe extern "C" fn(*mut JitCallCtx, *mut u64, i64) -> u64,
    pub length: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub aref: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub aset: unsafe extern "C" fn(*mut JitCallCtx, u64, u64, u64) -> u64,
    pub nth: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub memq: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub varref: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub varset: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub varbind: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub unbind: unsafe extern "C" fn(*mut JitCallCtx, i64) -> u64,
    pub call_n: unsafe extern "C" fn(*mut JitCallCtx, *mut u64, i64) -> u64,
    pub call_self: unsafe extern "C" fn(*mut JitCallCtx, *mut u64, i64) -> u64,
    pub concat_n: unsafe extern "C" fn(*mut JitCallCtx, *mut u64, i64) -> u64,
    pub substring: unsafe extern "C" fn(*mut JitCallCtx, u64, u64, u64) -> u64,
    pub symbol_value: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub symbol_function: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub set_fn: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub fset_fn: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub get_prop: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub buffer_op0: unsafe extern "C" fn(*mut JitCallCtx, u64) -> u64,
    pub buffer_op1: unsafe extern "C" fn(*mut JitCallCtx, u64, u64) -> u64,
    pub insert_n: unsafe extern "C" fn(*mut JitCallCtx, *mut u64, i64) -> u64,
}

pub const H_SAFEPOINT: i32 = offset_of!(JitHelperTable, safepoint) as i32;
pub const H_ARITH_BIN: i32 = offset_of!(JitHelperTable, arith_bin) as i32;
pub const H_ARITH_UN: i32 = offset_of!(JitHelperTable, arith_un) as i32;
pub const H_CMP_SLOW: i32 = offset_of!(JitHelperTable, cmp_slow) as i32;
pub const H_EQ_SLOW: i32 = offset_of!(JitHelperTable, eq_slow) as i32;
pub const H_EQUAL: i32 = offset_of!(JitHelperTable, equal) as i32;
pub const H_CONS: i32 = offset_of!(JitHelperTable, cons) as i32;
pub const H_CAR_SLOW: i32 = offset_of!(JitHelperTable, car_slow) as i32;
pub const H_CDR_SLOW: i32 = offset_of!(JitHelperTable, cdr_slow) as i32;
pub const H_LIST_N: i32 = offset_of!(JitHelperTable, list_n) as i32;
pub const H_LENGTH: i32 = offset_of!(JitHelperTable, length) as i32;
pub const H_AREF: i32 = offset_of!(JitHelperTable, aref) as i32;
pub const H_ASET: i32 = offset_of!(JitHelperTable, aset) as i32;
pub const H_NTH: i32 = offset_of!(JitHelperTable, nth) as i32;
pub const H_MEMQ: i32 = offset_of!(JitHelperTable, memq) as i32;
pub const H_VARREF: i32 = offset_of!(JitHelperTable, varref) as i32;
pub const H_VARSET: i32 = offset_of!(JitHelperTable, varset) as i32;
pub const H_VARBIND: i32 = offset_of!(JitHelperTable, varbind) as i32;
pub const H_UNBIND: i32 = offset_of!(JitHelperTable, unbind) as i32;
pub const H_CALL_N: i32 = offset_of!(JitHelperTable, call_n) as i32;
pub const H_CALL_SELF: i32 = offset_of!(JitHelperTable, call_self) as i32;
pub const H_CONCAT_N: i32 = offset_of!(JitHelperTable, concat_n) as i32;
pub const H_SUBSTRING: i32 = offset_of!(JitHelperTable, substring) as i32;
pub const H_SYMBOL_VALUE: i32 = offset_of!(JitHelperTable, symbol_value) as i32;
pub const H_SYMBOL_FUNCTION: i32 = offset_of!(JitHelperTable, symbol_function) as i32;
pub const H_SET_FN: i32 = offset_of!(JitHelperTable, set_fn) as i32;
pub const H_FSET_FN: i32 = offset_of!(JitHelperTable, fset_fn) as i32;
pub const H_GET_PROP: i32 = offset_of!(JitHelperTable, get_prop) as i32;
pub const H_BUFFER_OP0: i32 = offset_of!(JitHelperTable, buffer_op0) as i32;
pub const H_BUFFER_OP1: i32 = offset_of!(JitHelperTable, buffer_op1) as i32;
pub const H_INSERT_N: i32 = offset_of!(JitHelperTable, insert_n) as i32;

pub const ARITH_OP_PLUS: u64 = 0;
pub const ARITH_OP_DIFF: u64 = 1;
pub const ARITH_OP_MULT: u64 = 2;
pub const ARITH_OP_QUO: u64 = 3;
pub const ARITH_OP_REM: u64 = 4;
pub const ARITH_OP_MAX: u64 = 5;
pub const ARITH_OP_MIN: u64 = 6;

pub const UNARY_OP_ADD1: u64 = 0;
pub const UNARY_OP_SUB1: u64 = 1;
pub const UNARY_OP_NEGATE: u64 = 2;

pub const CMP_OP_EQ_NUM: u64 = 0;
pub const CMP_OP_LT: u64 = 1;
pub const CMP_OP_GT: u64 = 2;
pub const CMP_OP_LE: u64 = 3;
pub const CMP_OP_GE: u64 = 4;

pub const BUF_OP0_POINT: u64 = 0;
pub const BUF_OP0_POINT_MIN: u64 = 1;
pub const BUF_OP0_POINT_MAX: u64 = 2;
pub const BUF_OP0_FOLLOWING_CHAR: u64 = 3;
pub const BUF_OP0_PRECEDING_CHAR: u64 = 4;
pub const BUF_OP0_EOLP: u64 = 5;
pub const BUF_OP0_EOBP: u64 = 6;
pub const BUF_OP0_BOLP: u64 = 7;
pub const BUF_OP0_BOBP: u64 = 8;
pub const BUF_OP0_CURRENT_BUFFER: u64 = 9;
pub const BUF_OP0_CURRENT_COLUMN: u64 = 10;

pub const BUF_OP1_GOTO_CHAR: u64 = 0;
pub const BUF_OP1_CHAR_AFTER: u64 = 1;
pub const BUF_OP1_SET_BUFFER: u64 = 2;
pub const BUF_OP1_INDENT_TO: u64 = 3;

#[inline(always)]
unsafe fn guard_jit_call<F: FnOnce() -> Lisp_Object>(ctx: *mut JitCallCtx, f: F) -> u64 {
    match catch_vm_nonlocal_or_host_exit(f) {
        HostUnwindOutcome::Ok(val) => val as u64,
        HostUnwindOutcome::NonLocal(exit) => {
            // SAFETY: Active Lisp thread inside `invoke_jit_entry`; records pending exit
            // cleanly without unwinding across `MAP_JIT` machine code frames.
            unsafe {
                set_comp_native_exit(exit);
                if !ctx.is_null() {
                    (*ctx).unwind_pending = 1;
                }
            }
            0
        }
        HostUnwindOutcome::HostExit(code) => {
            // SAFETY: Active Lisp thread inside `invoke_jit_entry`.
            unsafe {
                set_comp_native_host_exit(code);
                if !ctx.is_null() {
                    (*ctx).unwind_pending = 1;
                }
            }
            0
        }
    }
}

#[inline(always)]
fn obj_from_u64(raw: u64) -> Lisp_Object {
    raw as usize as Lisp_Object
}

unsafe extern "C" fn helper_safepoint(ctx: *mut JitCallCtx) -> u64 {
    // SAFETY: Executes on active Lisp thread with rooted `bc_frame`; catches non-local exits.
    unsafe {
        guard_jit_call(ctx, || {
            crate::bytecode::bc_periodic_gc_and_quit();
            Qnil()
        })
    }
}

unsafe extern "C" fn helper_arith_bin(ctx: *mut JitCallCtx, op: u64, a: u64, b: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread; delegates full numeric tower cleanly.
    unsafe {
        guard_jit_call(ctx, || {
            let mut args = [obj_from_u64(a), obj_from_u64(b)];
            match op {
                ARITH_OP_PLUS => crate::common::Fplus(2, args.as_mut_ptr()),
                ARITH_OP_DIFF => crate::common::Fminus(2, args.as_mut_ptr()),
                ARITH_OP_MULT => crate::common::Ftimes(2, args.as_mut_ptr()),
                ARITH_OP_QUO => crate::common::Fquo(2, args.as_mut_ptr()),
                ARITH_OP_REM => crate::common::Frem(args[0], args[1]),
                ARITH_OP_MAX => crate::common::Fmax(2, args.as_mut_ptr()),
                _ => crate::common::Fmin(2, args.as_mut_ptr()),
            }
        })
    }
}

unsafe extern "C" fn helper_arith_un(ctx: *mut JitCallCtx, op: u64, a: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread; handles bignum/float unary edge cases.
    unsafe {
        guard_jit_call(ctx, || {
            let mut args = [obj_from_u64(a)];
            match op {
                UNARY_OP_ADD1 => crate::common::Fadd1(args[0]),
                UNARY_OP_SUB1 => crate::common::Fsub1(args[0]),
                _ => crate::common::Fminus(1, args.as_mut_ptr()),
            }
        })
    }
}

unsafe extern "C" fn helper_cmp_slow(ctx: *mut JitCallCtx, op: u64, a: u64, b: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread; delegates bignum/float/marker comparisons.
    unsafe {
        guard_jit_call(ctx, || {
            let v1 = obj_from_u64(a);
            let v2 = obj_from_u64(b);
            let bits = crate::data::arithcompare(v1, v2);
            let matched = match op {
                CMP_OP_EQ_NUM => bits & (Cmp_EQ as cmp_bits_t) != 0,
                CMP_OP_LT => bits & (Cmp_LT as cmp_bits_t) != 0,
                CMP_OP_GT => bits & (Cmp_GT as cmp_bits_t) != 0,
                CMP_OP_LE => bits & ((Cmp_LT | Cmp_EQ) as cmp_bits_t) != 0,
                _ => bits & ((Cmp_GT | Cmp_EQ) as cmp_bits_t) != 0,
            };
            if matched { Qt() } else { Qnil() }
        })
    }
}

unsafe extern "C" fn helper_eq_slow(ctx: *mut JitCallCtx, a: u64, b: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread; preserves `EQ` semantics for symbol-with-pos.
    unsafe {
        guard_jit_call(ctx, || {
            if EQ(obj_from_u64(a), obj_from_u64(b)) {
                Qt()
            } else {
                Qnil()
            }
        })
    }
}

unsafe extern "C" fn helper_equal(ctx: *mut JitCallCtx, a: u64, b: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fequal(obj_from_u64(a), obj_from_u64(b))
        })
    }
}

unsafe extern "C" fn helper_cons(ctx: *mut JitCallCtx, car: u64, cdr: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread inside rooted JIT frame; lock-free Nursery
    // fast path cannot unwind, only falling back to `guard_jit_call(Fcons)` when full/non-idle.
    unsafe {
        let c = obj_from_u64(car);
        let d = obj_from_u64(cdr);
        if let Some(nval) = crate::gc_engine::try_alloc_nursery_cons(c, d) {
            (*consing_until_gc.as_mut_ptr()) -= core::mem::size_of::<Lisp_Cons>() as EMACS_INT;
            (*cons_cells_consed.as_mut_ptr()) += 1;
            return nval as u64;
        }
        guard_jit_call(ctx, || Fcons(c, d))
    }
}

unsafe extern "C" fn helper_car_slow(ctx: *mut JitCallCtx, val: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread; preserves `car` error/backtrace semantics.
    unsafe {
        guard_jit_call(ctx, || {
            let mut v = obj_from_u64(val);
            if CONSP(v) {
                XCAR(v)
            } else if NILP(v) {
                Qnil()
            } else {
                record_in_backtrace(Qcar(), &raw mut v, 1);
                wrong_type_argument(Qlistp(), v)
            }
        })
    }
}

unsafe extern "C" fn helper_cdr_slow(ctx: *mut JitCallCtx, val: u64) -> u64 {
    // SAFETY: Executes on active Lisp thread; preserves `cdr` error/backtrace semantics.
    unsafe {
        guard_jit_call(ctx, || {
            let mut v = obj_from_u64(val);
            if CONSP(v) {
                XCDR(v)
            } else if NILP(v) {
                Qnil()
            } else {
                record_in_backtrace(Qcdr(), &raw mut v, 1);
                wrong_type_argument(Qlistp(), v)
            }
        })
    }
}

unsafe extern "C" fn helper_list_n(ctx: *mut JitCallCtx, ptr: *mut u64, n: i64) -> u64 {
    // SAFETY: `ptr` points to `n` valid stacked `Lisp_Object` words in caller frame.
    unsafe {
        guard_jit_call(ctx, || {
            let args = ptr as *mut Lisp_Object;
            match n {
                1 => list1(*args),
                2 => list2(*args, *args.offset(1)),
                3 => list3(*args, *args.offset(1), *args.offset(2)),
                4 => list4(*args, *args.offset(1), *args.offset(2), *args.offset(3)),
                _ => crate::common::Flist(n as ptrdiff_t, args),
            }
        })
    }
}

unsafe extern "C" fn helper_length(ctx: *mut JitCallCtx, seq: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || crate::common::Flength(obj_from_u64(seq)))
    }
}

unsafe extern "C" fn helper_aref(ctx: *mut JitCallCtx, arr: u64, idx: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Faref(obj_from_u64(arr), obj_from_u64(idx))
        })
    }
}

unsafe extern "C" fn helper_aset(ctx: *mut JitCallCtx, arr: u64, idx: u64, val: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Faset(obj_from_u64(arr), obj_from_u64(idx), obj_from_u64(val))
        })
    }
}

unsafe extern "C" fn helper_nth(ctx: *mut JitCallCtx, n: u64, list: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fnth(obj_from_u64(n), obj_from_u64(list))
        })
    }
}

unsafe extern "C" fn helper_memq(ctx: *mut JitCallCtx, elt: u64, list: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fmemq(obj_from_u64(elt), obj_from_u64(list))
        })
    }
}

unsafe extern "C" fn helper_varref(ctx: *mut JitCallCtx, sym: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || crate::bytecode::bc_varref_slow(obj_from_u64(sym)))
    }
}

unsafe extern "C" fn helper_varset(ctx: *mut JitCallCtx, sym: u64, val: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            let s = obj_from_u64(sym);
            let v = obj_from_u64(val);
            if BARE_SYMBOL_P(s)
                && ((*XBARE_SYMBOL(s)).u.s.bits
                    & (SYMBOL_REDIRECT_MASK | SYMBOL_TRAPPED_WRITE_MASK))
                    == 0
            {
                SET_SYMBOL_VAL(XBARE_SYMBOL(s), v);
            } else {
                crate::bytecode::bc_varset_slow(s, v);
            }
            Qnil()
        })
    }
}

unsafe extern "C" fn helper_varbind(ctx: *mut JitCallCtx, sym: u64, val: u64) -> u64 {
    // SAFETY: Active Lisp thread; pushes onto `specpdl` matching bytecode `do_varbind`.
    unsafe {
        guard_jit_call(ctx, || {
            crate::bytecode::bc_varbind_slow(obj_from_u64(sym), obj_from_u64(val));
            Qnil()
        })
    }
}

unsafe extern "C" fn helper_unbind(ctx: *mut JitCallCtx, count_n: i64) -> u64 {
    // SAFETY: Active Lisp thread; unbinds `count_n` entries from `specpdl`.
    unsafe {
        guard_jit_call(ctx, || {
            let count_ref = specpdl_ref_add(SPECPDL_INDEX(), -(count_n as ptrdiff_t));
            unbind_to(count_ref, Qnil());
            Qnil()
        })
    }
}

unsafe extern "C" fn helper_call_n(
    ctx: *mut JitCallCtx,
    fun_and_args: *mut u64,
    nargs: i64,
) -> u64 {
    // SAFETY: `fun_and_args` holds `[fn, arg0, ..., arg_{n-1}]` on active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            let slice = fun_and_args as *mut Lisp_Object;
            crate::common::Ffuncall((nargs + 1) as ptrdiff_t, slice)
        })
    }
}

unsafe extern "C" fn helper_call_self(
    ctx: *mut JitCallCtx,
    args_ptr: *mut u64,
    nargs: i64,
) -> u64 {
    // SAFETY: Fast self-recursive JIT call; allocates a nested `bc_frame` inside `(*bc).stack`
    // so recursive invocations never alias caller `sp_slots` and GC sees every active stack slot.
    unsafe {
        let fun = obj_from_u64((*ctx).fun);
        let template = XFIXNUM(AREF(fun, CLOSURE_ARGLIST as isize));
        let entry: JitEntryFn = core::mem::transmute((*ctx).self_entry);
        let ct = *current_thread.as_mut_ptr();
        let bc = &raw mut (*ct).bc;
        let saved_fp = (*bc).fp as *mut bc_frame;
        let slot_count = (*ctx).max_stack.max(1);
        let frame_base: *mut Lisp_Object =
            fam_base(core::ptr::addr_of_mut!((*saved_fp).next_stack));
        let fp: *mut bc_frame = frame_base.offset(slot_count as isize) as *mut bc_frame;

        if core::ptr::addr_of_mut!((*fp).next_stack) as *const core::ffi::c_char
            > (*bc).stack_end as *const core::ffi::c_char
        {
            return guard_jit_call(ctx, || {
                error(c"Bytecode stack overflow".as_ptr());
            });
        }

        let depth_left = (*ctx).depth_left.saturating_sub(1);
        if depth_left == 0 {
            return guard_jit_call(ctx, || {
                error(c"Lisp nesting exceeds `max-lisp-eval-depth'".as_ptr());
            });
        }

        let pdl = (*ct).m_specpdl_ptr;
        let saved_offset = (pdl as isize) - ((*ct).m_specpdl as isize);
        let next_pdl = pdl.add(1);
        if next_pdl == (*ct).m_specpdl_end {
            return guard_jit_call(ctx, || {
                let mut tmp = vec![fun];
                let slice =
                    core::slice::from_raw_parts(args_ptr as *const Lisp_Object, nargs as usize);
                tmp.extend_from_slice(slice);
                crate::common::Ffuncall(tmp.len() as ptrdiff_t, tmp.as_mut_ptr())
            });
        }

        let prev_depth = (*ct).m_lisp_eval_depth;
        (*ct).m_lisp_eval_depth = prev_depth + 1;
        (*pdl).bt.kind = SPECPDL_BACKTRACE as u8;
        (*pdl).bt.debug_on_exit = 0;
        (*pdl).bt.function = fun;
        (*pdl).bt.args = args_ptr as *mut Lisp_Object;
        (*pdl).bt.nargs = nargs as ptrdiff_t;
        (*ct).m_specpdl_ptr = next_pdl;

        for i in 0..slot_count {
            *frame_base.add(i) = Qnil();
        }
        (*fp).fun = fun;
        (*fp).saved_top = std::ptr::null_mut();
        (*fp).saved_pc = std::ptr::null();
        (*fp).saved_fp = saved_fp;
        (*bc).fp = fp as *mut c_void;

        let mut sub_ctx = JitCallCtx {
            fun: (*ctx).fun,
            vectorp: (*ctx).vectorp,
            helpers: (*ctx).helpers,
            sp_slots: frame_base as *mut u64,
            bc_ptr: bc as *mut c_void,
            max_stack: slot_count,
            quit_counter: (*ctx).quit_counter.wrapping_add(1),
            unwind_pending: 0,
            qt_val: (*ctx).qt_val,
            depth_left,
            _pad: 0,
            self_entry: (*ctx).self_entry,
            self_sym: (*ctx).self_sym,
            expected_epoch: (*ctx).expected_epoch,
            epoch_ptr: (*ctx).epoch_ptr,
        };

        if (sub_ctx.quit_counter & 0x3ff) == 0 {
            let _ = helper_safepoint(&raw mut sub_ctx);
            if sub_ctx.unwind_pending != 0 {
                (*ctx).unwind_pending = 1;
                return 0;
            }
        }

        let res = if template == ((nargs as isize) << 8) | (nargs as isize) {
            entry(&raw mut sub_ctx, args_ptr, nargs)
        } else {
            guard_jit_call(&raw mut sub_ctx, || {
                let mut tmp = vec![fun];
                let slice =
                    core::slice::from_raw_parts(args_ptr as *const Lisp_Object, nargs as usize);
                tmp.extend_from_slice(slice);
                crate::common::Ffuncall(tmp.len() as ptrdiff_t, tmp.as_mut_ptr())
            })
        };

        if sub_ctx.unwind_pending != 0 {
            (*ctx).unwind_pending = 1;
            return 0;
        }
        (*bc).fp = saved_fp as *mut c_void;
        (*ct).m_lisp_eval_depth = prev_depth;
        let pdl_now = ((*ct).m_specpdl as *mut u8).offset(saved_offset) as *mut specbinding;
        (*ct).m_specpdl_ptr = pdl_now;
        res
    }
}

unsafe extern "C" fn helper_concat_n(ctx: *mut JitCallCtx, ptr: *mut u64, n: i64) -> u64 {
    // SAFETY: Active Lisp thread with `n` string/sequence args at `ptr`.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fconcat(n as ptrdiff_t, ptr as *mut Lisp_Object)
        })
    }
}

unsafe extern "C" fn helper_substring(ctx: *mut JitCallCtx, s: u64, from: u64, to: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fsubstring(obj_from_u64(s), obj_from_u64(from), obj_from_u64(to))
        })
    }
}

unsafe extern "C" fn helper_symbol_value(ctx: *mut JitCallCtx, s: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || crate::common::Fsymbol_value(obj_from_u64(s)))
    }
}

unsafe extern "C" fn helper_symbol_function(ctx: *mut JitCallCtx, s: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || crate::common::Fsymbol_function(obj_from_u64(s)))
    }
}

unsafe extern "C" fn helper_set_fn(ctx: *mut JitCallCtx, s: u64, v: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fset(obj_from_u64(s), obj_from_u64(v))
        })
    }
}

unsafe extern "C" fn helper_fset_fn(ctx: *mut JitCallCtx, s: u64, v: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Ffset(obj_from_u64(s), obj_from_u64(v))
        })
    }
}

unsafe extern "C" fn helper_get_prop(ctx: *mut JitCallCtx, s: u64, p: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Fget(obj_from_u64(s), obj_from_u64(p))
        })
    }
}

unsafe extern "C" fn helper_buffer_op0(ctx: *mut JitCallCtx, op: u64) -> u64 {
    // SAFETY: Active Lisp thread with valid current buffer.
    unsafe {
        guard_jit_call(ctx, || match op {
            BUF_OP0_POINT => make_fixed_natnum(PT!()),
            BUF_OP0_POINT_MIN => make_fixed_natnum(BEGV!()),
            BUF_OP0_POINT_MAX => make_fixed_natnum(ZV!()),
            BUF_OP0_FOLLOWING_CHAR => crate::common::Ffollowing_char(),
            BUF_OP0_PRECEDING_CHAR => crate::common::Fprevious_char(),
            BUF_OP0_EOLP => crate::common::Feolp(),
            BUF_OP0_EOBP => crate::common::Feobp(),
            BUF_OP0_BOLP => crate::common::Fbolp(),
            BUF_OP0_BOBP => crate::common::Fbobp(),
            BUF_OP0_CURRENT_BUFFER => crate::common::Fcurrent_buffer(),
            _ => make_fixed_natnum(current_column()),
        })
    }
}

unsafe extern "C" fn helper_buffer_op1(ctx: *mut JitCallCtx, op: u64, arg: u64) -> u64 {
    // SAFETY: Active Lisp thread.
    unsafe {
        guard_jit_call(ctx, || {
            let v = obj_from_u64(arg);
            match op {
                BUF_OP1_GOTO_CHAR => crate::common::Fgoto_char(v),
                BUF_OP1_CHAR_AFTER => crate::common::Fchar_after(v),
                BUF_OP1_SET_BUFFER => crate::common::Fset_buffer(v),
                _ => crate::common::Findent_to(v, Qnil()),
            }
        })
    }
}

unsafe extern "C" fn helper_insert_n(ctx: *mut JitCallCtx, ptr: *mut u64, n: i64) -> u64 {
    // SAFETY: Active Lisp thread with `n` args at `ptr`.
    unsafe {
        guard_jit_call(ctx, || {
            crate::common::Finsert(n as ptrdiff_t, ptr as *mut Lisp_Object)
        })
    }
}

static HELPER_TABLE: JitHelperTable = JitHelperTable {
    safepoint: helper_safepoint,
    arith_bin: helper_arith_bin,
    arith_un: helper_arith_un,
    cmp_slow: helper_cmp_slow,
    eq_slow: helper_eq_slow,
    equal: helper_equal,
    cons: helper_cons,
    car_slow: helper_car_slow,
    cdr_slow: helper_cdr_slow,
    list_n: helper_list_n,
    length: helper_length,
    aref: helper_aref,
    aset: helper_aset,
    nth: helper_nth,
    memq: helper_memq,
    varref: helper_varref,
    varset: helper_varset,
    varbind: helper_varbind,
    unbind: helper_unbind,
    call_n: helper_call_n,
    call_self: helper_call_self,
    concat_n: helper_concat_n,
    substring: helper_substring,
    symbol_value: helper_symbol_value,
    symbol_function: helper_symbol_function,
    set_fn: helper_set_fn,
    fset_fn: helper_fset_fn,
    get_prop: helper_get_prop,
    buffer_op0: helper_buffer_op0,
    buffer_op1: helper_buffer_op1,
    insert_n: helper_insert_n,
};

/// Invoke a compiled Cranelift Tier 1 function safely within a GC-rooted `bc_frame`
/// in `bc_thread_state`, handling argument validation and propagating any pending `NonLocalExit`.
pub unsafe fn invoke_jit_entry(
    entry: JitEntryFn,
    fun: Lisp_Object,
    args_template: ptrdiff_t,
    nargs: ptrdiff_t,
    args: *mut Lisp_Object,
    self_sym: Option<Lisp_Object>,
) -> Lisp_Object {
    // SAFETY: Executed on active Lisp thread under VM lock; pushes a genuine `bc_frame` onto
    // `(*ct).bc` so `mark_bytecode` sees `sp_slots` cleanly during any nested GC cycle.
    unsafe {
        let ct = *current_thread.as_mut_ptr();
        let bc = &raw mut (*ct).bc;
        let vector = AREF(fun, CLOSURE_CONSTANTS as isize);
        let max_stack = XFIXNAT(AREF(fun, CLOSURE_STACK_DEPTH as isize)).max(1) as usize;
        let max_args = ((args_template >> 8) & 0x7f) as usize;
        let slot_count = max_stack.max(max_args).max(1);

        let saved_fp = (*bc).fp as *mut bc_frame;
        let frame_base: *mut Lisp_Object =
            fam_base(core::ptr::addr_of_mut!((*saved_fp).next_stack));
        let fp: *mut bc_frame = frame_base.offset(slot_count as isize) as *mut bc_frame;
        if core::ptr::addr_of_mut!((*fp).next_stack) as *const core::ffi::c_char
            > (*bc).stack_end as *const core::ffi::c_char
        {
            error(c"Bytecode stack overflow".as_ptr());
        }

        // Fill `sp_slots` with `nil` so `mark_bytecode` never observes uninitialized words.
        for i in 0..slot_count {
            *frame_base.add(i) = Qnil();
        }
        let arg_top = if args_template == ((nargs << 8) | nargs) && nargs >= 0 {
            if nargs > 0 {
                core::ptr::copy_nonoverlapping(args, frame_base, nargs as usize);
            }
            frame_base.offset(nargs - 1)
        } else {
            crate::bytecode::bc_setup_frame_args(frame_base, args_template, nargs, args)
        };
        let actual_nargs = arg_top.offset_from(frame_base) + 1;

        (*fp).fun = fun;
        (*fp).saved_top = std::ptr::null_mut();
        (*fp).saved_pc = std::ptr::null();
        (*fp).saved_fp = saved_fp;
        (*bc).fp = fp as *mut c_void;

        let vectorp = fam_base(core::ptr::addr_of_mut!((*XVECTOR(vector)).contents)) as *const u64;
        let depth_left = (*max_lisp_eval_depth.as_mut_ptr())
            .saturating_sub((*ct).m_lisp_eval_depth as EMACS_INT)
            .max(1) as u32;
        let mut ctx = JitCallCtx {
            fun: fun as u64,
            vectorp,
            helpers: &raw const HELPER_TABLE,
            sp_slots: frame_base as *mut u64,
            bc_ptr: bc as *mut c_void,
            max_stack: slot_count,
            quit_counter: 1,
            unwind_pending: 0,
            qt_val: Qt() as u64,
            depth_left,
            _pad: 0,
            self_entry: entry as usize,
            self_sym: self_sym.map(|s| s as u64).unwrap_or(0),
            expected_epoch: current_function_def_epoch(),
            epoch_ptr: &raw const FUNCTION_DEF_EPOCH,
        };

        let result = entry(&raw mut ctx, frame_base as *const u64, actual_nargs as i64);
        if ctx.unwind_pending != 0 {
            // `unwind_to_catch` (or host exit) already restored `(*bc).fp`, `m_specpdl_ptr`,
            // and `m_lisp_eval_depth` to the target handler; do NOT overwrite `(*bc).fp`.
            check_and_propagate_comp_native_exit();
        }
        (*bc).fp = saved_fp as *mut c_void;
        result as usize as Lisp_Object
    }
}
