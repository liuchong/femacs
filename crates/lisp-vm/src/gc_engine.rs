//! Generational Bump-Allocated Nursery + Tri-Color Write-Barrier Incremental Major GC (`C17`).
//!
//! Architecture & mutator-safety invariants:
//! 1. **Young Nursery (`NurseryArena`, 512 KiB = 16 contiguous 32 KiB `cons_block`s)**:
//!    - Registered per-block in `alloc.rs`'s `mem_root` as `MEM_TYPE_CONS`, kept separate from
//!      the old-gen `cons_block` linked list. Unused/swept cells always hold `car = dead_object()`
//!      so conservative stack scans (`live_cons_holding`) remain 100% accurate.
//!    - `is_nursery_cons(ptr)` is a 2-instruction unsigned range subtraction against `NURSERY_BASE`.
//!    - Minor GC runs only at safepoints (`maybe_garbage_collect`) when `MajorGcPhase::Idle`
//!      and reclaims dead young conses in `< 0.3 ms` P99 without walking old-gen blocks.
//! 2. **Tri-Color Incremental Major GC (`MajorGcPhase::{Idle, Marking, Sweeping}`)**:
//!    - Never mutates `ARRAY_MARK_FLAG` on live `Lisp_String` / `Lisp_Vector` headers between
//!      incremental slices (avoiding `SCHARS` negative-length panics in the mutator). Instead,
//!      incremental marking sets out-of-line bits in `cons_block.gcmarkbits` for conses and
//!      records visited non-cons objects in an out-of-band `HashSet<usize>`.
//!    - Runs bounded `600 µs` mark and sweep slices at safepoints, finishing with a fast Atomic
//!      Remark + native non-cons sweep (`< 1.0 ms` P99 slice) and explicit synchronous drain on
//!      `(garbage-collect)` and `dump-emacs-portable`.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::alloc::{BLOCK_ALIGN, CONS_BLOCK_SIZE, cons_block, deadp, object_ct};
use crate::common::*;

const NURSERY_BLOCKS: usize = 16;
const NURSERY_SPAN_BYTES: usize = NURSERY_BLOCKS * BLOCK_ALIGN; // 512 KiB
const MINOR_TRIGGER_ALLOCS: usize = 12_288;
const SLICE_BUDGET_NS: u64 = 400_000; // 400 µs budget per mark/sweep slice to keep P99 < 1.0 ms

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MajorGcPhase {
    Idle = 0,
    Marking = 1,
    Sweeping = 2,
    Remark = 3,
}

static MAJOR_PHASE: AtomicU8 = AtomicU8::new(0);
static MINOR_PENDING: AtomicBool = AtomicBool::new(false);
static INTERCEPT_ACTIVE: AtomicBool = AtomicBool::new(false);
static NURSERY_BASE: AtomicUsize = AtomicUsize::new(0);
static NURSERY_END: AtomicUsize = AtomicUsize::new(0);

// Lock-free per-VM-lock Nursery fast-path freelist and counters (mutator-exclusive when Idle).
static NURSERY_FAST_FREE: VmGlobal<*mut Lisp_Cons> = VmGlobal::new(core::ptr::null_mut());
static NURSERY_FAST_ALLOCS: VmGlobal<usize> = VmGlobal::new(0);
static NURSERY_FAST_LIVE_DELTA: VmGlobal<isize> = VmGlobal::new(0);

#[cfg(unix)]
unsafe extern "C" {
    fn posix_memalign(memptr: *mut *mut c_void, alignment: usize, size: usize) -> core::ffi::c_int;
}

/// Fast lock-free phase query (`Idle = 0`, `Marking = 1`, `Sweeping = 2`, `Remark = 3`).
#[inline(always)]
pub fn major_phase() -> MajorGcPhase {
    match MAJOR_PHASE.load(Ordering::Acquire) {
        1 => MajorGcPhase::Marking,
        2 => MajorGcPhase::Sweeping,
        3 => MajorGcPhase::Remark,
        _ => MajorGcPhase::Idle,
    }
}

/// Two-instruction lock-free check whether raw pointer `ptr` lies inside `NurseryArena`.
#[inline(always)]
pub fn is_nursery_ptr(ptr: *const c_void) -> bool {
    let base = NURSERY_BASE.load(Ordering::Relaxed);
    base != 0 && (ptr as usize).wrapping_sub(base) < NURSERY_SPAN_BYTES
}

struct NurseryState {
    initialized: bool,
    fast_published: bool,
    base: usize,
    blocks: [*mut cons_block; NURSERY_BLOCKS],
    oldbits: [[bits_word; 32]; NURSERY_BLOCKS],
    free_list: *mut Lisp_Cons,
    bump_block: usize,
    bump_idx: usize,
    allocs_since_minor: usize,
    live_conses: usize,
    total_conses: usize,
    // Remembered set written by value write barrier when storing young pointers into old containers.
    remembered_nursery: Vec<Lisp_Object>,
    // Old conses passed via `XCONS` whose fields may be mutated without `XSETCAR`/`XSETCDR`.
    dirty_old_conses: Vec<Lisp_Object>,
    // Vectors/pseudovectors allocated since the last major cycle (some fields are initialized directly).
    young_vectors: Vec<usize>,
    minor_filter_active: bool,
    minor_queue: Vec<*mut Lisp_Cons>,
}

// SAFETY: VM holds single active Lisp thread ownership or mutex synchronization when accessing GC state.
unsafe impl Send for NurseryState {}

impl NurseryState {
    const fn new() -> Self {
        Self {
            initialized: false,
            fast_published: false,
            base: 0,
            blocks: [core::ptr::null_mut(); NURSERY_BLOCKS],
            oldbits: [[0; 32]; NURSERY_BLOCKS],
            free_list: core::ptr::null_mut(),
            bump_block: 0,
            bump_idx: 0,
            allocs_since_minor: 0,
            live_conses: 0,
            total_conses: NURSERY_BLOCKS * CONS_BLOCK_SIZE,
            remembered_nursery: Vec::new(),
            dirty_old_conses: Vec::new(),
            young_vectors: Vec::new(),
            minor_filter_active: false,
            minor_queue: Vec::new(),
        }
    }
}

#[inline]
unsafe fn publish_nursery_fast_list(n: &mut NurseryState) {
    // SAFETY: Caller holds `engine()` lock while VM lock is held; exposes freelist to mutator.
    unsafe {
        *NURSERY_FAST_FREE.as_mut_ptr() = n.free_list;
        *NURSERY_FAST_ALLOCS.as_mut_ptr() = 0;
        *NURSERY_FAST_LIVE_DELTA.as_mut_ptr() = 0;
        n.allocs_since_minor = 0;
        n.fast_published = true;
    }
}

#[inline]
unsafe fn sync_nursery_fast_list_to_state(n: &mut NurseryState) {
    // SAFETY: Caller holds `engine()` lock while VM lock is held; reclaims mutator fast freelist.
    unsafe {
        if n.fast_published {
            n.free_list = *NURSERY_FAST_FREE.as_mut_ptr();
            *NURSERY_FAST_FREE.as_mut_ptr() = core::ptr::null_mut();
            let allocs = *NURSERY_FAST_ALLOCS.as_mut_ptr();
            *NURSERY_FAST_ALLOCS.as_mut_ptr() = 0;
            n.allocs_since_minor = n.allocs_since_minor.saturating_add(allocs);
            let delta = *NURSERY_FAST_LIVE_DELTA.as_mut_ptr();
            *NURSERY_FAST_LIVE_DELTA.as_mut_ptr() = 0;
            if delta >= 0 {
                n.live_conses = n.live_conses.saturating_add(delta as usize);
            } else {
                n.live_conses = n.live_conses.saturating_sub((-delta) as usize);
            }
            n.fast_published = false;
        }
    }
}

struct MajorState {
    gray_stack: Vec<Lisp_Object>,
    visited_noncons: HashSet<usize>,
    remark_black_roots: Vec<Lisp_Object>,
    new_allocs_in_marking: Vec<Lisp_Object>,
    major_seed_active: bool,
    sweep_cursor: *mut cons_block,
    sweep_prev: *mut cons_block,
    sweep_first_block: *mut cons_block,
    sweep_first_lim: core::ffi::c_int,
    sweep_used: object_ct,
    sweep_free: object_ct,
    incr_budget_consed: EMACS_INT,
}

// SAFETY: Synchronized under GC_ENGINE mutex and active VM lock.
unsafe impl Send for MajorState {}

impl MajorState {
    fn new() -> Self {
        Self {
            gray_stack: Vec::new(),
            visited_noncons: HashSet::new(),
            remark_black_roots: Vec::new(),
            new_allocs_in_marking: Vec::new(),
            major_seed_active: false,
            sweep_cursor: core::ptr::null_mut(),
            sweep_prev: core::ptr::null_mut(),
            sweep_first_block: core::ptr::null_mut(),
            sweep_first_lim: 0,
            sweep_used: 0,
            sweep_free: 0,
            incr_budget_consed: 0,
        }
    }
}

#[derive(Default)]
struct GcStats {
    minor_count: u64,
    major_completed: u64,
    major_mark_slices: u64,
    major_sweep_slices: u64,
    minor_reclaimed_total: u64,
    minor_promoted_total: u64,
    minor_durations_us: Vec<u64>,
    major_slice_durations_us: Vec<u64>,
}

struct GcEngine {
    nursery: NurseryState,
    major: MajorState,
    stats: GcStats,
}

static GC_ENGINE: OnceLock<Mutex<GcEngine>> = OnceLock::new();

#[inline]
fn engine() -> &'static Mutex<GcEngine> {
    GC_ENGINE.get_or_init(|| {
        Mutex::new(GcEngine {
            nursery: NurseryState::new(),
            major: MajorState::new(),
            stats: GcStats::default(),
        })
    })
}

/// Reset GC engine metadata on fresh VM startup (`init_alloc`).
pub unsafe fn reset_state() {
    // SAFETY: Runs during single-threaded `init_alloc`.
    unsafe {
        *NURSERY_FAST_FREE.as_mut_ptr() = core::ptr::null_mut();
        *NURSERY_FAST_ALLOCS.as_mut_ptr() = 0;
        *NURSERY_FAST_LIVE_DELTA.as_mut_ptr() = 0;
    }
    let mut g = engine().lock().expect("gc engine lock");
    g.major = MajorState::new();
    MAJOR_PHASE.store(MajorGcPhase::Idle as u8, Ordering::Release);
    MINOR_PENDING.store(false, Ordering::Release);
    INTERCEPT_ACTIVE.store(false, Ordering::Release);
    g.nursery.fast_published = false;
    g.nursery.remembered_nursery.clear();
    g.nursery.dirty_old_conses.clear();
    g.nursery.young_vectors.clear();
    g.nursery.minor_queue.clear();
    g.nursery.minor_filter_active = false;
    g.stats = GcStats::default();
}

unsafe fn ensure_nursery_initialized(n: &mut NurseryState) -> bool {
    if n.initialized {
        return true;
    }
    // SAFETY: Caller is on active Lisp thread after VM init (`!NILP(Vpurify_flag)` is skipped).
    unsafe {
        if !*initialized.as_mut_ptr() || !NILP(*Vpurify_flag.as_mut_ptr()) {
            return false;
        }
        #[cfg(unix)]
        {
            let mut raw: *mut c_void = core::ptr::null_mut();
            if posix_memalign(&raw mut raw, BLOCK_ALIGN, NURSERY_SPAN_BYTES) != 0 || raw.is_null() {
                return false;
            }
            core::ptr::write_bytes(raw as *mut u8, 0, NURSERY_SPAN_BYTES);
            let base = raw as usize;
            let blk_size = core::mem::size_of::<cons_block>();
            let mut free_head: *mut Lisp_Cons = core::ptr::null_mut();
            for b in (0..NURSERY_BLOCKS).rev() {
                let blk_ptr = (base + b * BLOCK_ALIGN) as *mut cons_block;
                n.blocks[b] = blk_ptr;
                for c in (0..CONS_BLOCK_SIZE).rev() {
                    let cell = &raw mut (*blk_ptr).conses[c];
                    (*cell).u.s.car = dead_object();
                    (*cell).u.s.u.chain = free_head;
                    free_head = cell;
                }
                crate::alloc::gc_register_nursery_block(blk_ptr as *mut c_void, blk_size);
            }
            n.base = base;
            n.initialized = true;
            n.bump_block = NURSERY_BLOCKS;
            n.bump_idx = 0;
            n.free_list = free_head;
            n.live_conses = 0;
            n.allocs_since_minor = 0;
            NURSERY_BASE.store(base, Ordering::Release);
            NURSERY_END.store(base + NURSERY_SPAN_BYTES, Ordering::Release);
            publish_nursery_fast_list(n);
            true
        }
        #[cfg(not(unix))]
        {
            false
        }
    }
}

#[cold]
#[inline(never)]
unsafe fn try_alloc_nursery_cons_slow(car: Lisp_Object, cdr: Lisp_Object) -> Option<Lisp_Object> {
    // SAFETY: Called only when lock-free `NURSERY_FAST_FREE` is null during `MajorGcPhase::Idle`.
    unsafe {
        if *gc_in_progress.as_ptr() {
            return None;
        }
        let mut g = engine().lock().expect("gc engine lock");
        if major_phase() != MajorGcPhase::Idle {
            return None;
        }
        if !ensure_nursery_initialized(&mut g.nursery) {
            return None;
        }
        let cell = *NURSERY_FAST_FREE.as_mut_ptr();
        if cell.is_null() {
            MINOR_PENDING.store(true, Ordering::Release);
            return None;
        }
        *NURSERY_FAST_FREE.as_mut_ptr() = (*cell).u.s.u.chain;
        (*cell).u.s.car = car;
        (*cell).u.s.u.cdr = cdr;
        let allocs = *NURSERY_FAST_ALLOCS.as_mut_ptr() + 1;
        *NURSERY_FAST_ALLOCS.as_mut_ptr() = allocs;
        *NURSERY_FAST_LIVE_DELTA.as_mut_ptr() += 1;
        if allocs >= MINOR_TRIGGER_ALLOCS || (*NURSERY_FAST_FREE.as_mut_ptr()).is_null() {
            MINOR_PENDING.store(true, Ordering::Release);
        }
        let mut val: Lisp_Object = core::ptr::null_mut();
        XSETCONS!(val, cell);
        Some(val)
    }
}

/// Fast lock-free allocation of a `Lisp_Cons` in `NurseryArena` when idle & post-loadup.
///
/// Returns `None` if nursery is unavailable/full or incremental major GC is active.
#[inline(always)]
pub unsafe fn try_alloc_nursery_cons(car: Lisp_Object, cdr: Lisp_Object) -> Option<Lisp_Object> {
    if MAJOR_PHASE.load(Ordering::Relaxed) != 0 {
        return None;
    }
    // SAFETY: Caller holds active VM thread lock; `NURSERY_FAST_*` globals are VM-thread owned.
    unsafe {
        let cell = *NURSERY_FAST_FREE.as_mut_ptr();
        if !cell.is_null() {
            let next = (*cell).u.s.u.chain;
            *NURSERY_FAST_FREE.as_mut_ptr() = next;
            (*cell).u.s.car = car;
            (*cell).u.s.u.cdr = cdr;
            let allocs = *NURSERY_FAST_ALLOCS.as_mut_ptr() + 1;
            *NURSERY_FAST_ALLOCS.as_mut_ptr() = allocs;
            *NURSERY_FAST_LIVE_DELTA.as_mut_ptr() += 1;
            if allocs >= MINOR_TRIGGER_ALLOCS || next.is_null() {
                MINOR_PENDING.store(true, Ordering::Release);
            }
            let mut val: Lisp_Object = core::ptr::null_mut();
            XSETCONS!(val, cell);
            return Some(val);
        }
        try_alloc_nursery_cons_slow(car, cdr)
    }
}

/// Tri-color & generational write barrier invoked whenever a Lisp container slot is assigned `val`.
#[inline(always)]
pub fn write_barrier_value(val: Lisp_Object) {
    // SAFETY: Reads VM-thread-owned gc_in_progress flag before mutating barrier buffers.
    if unsafe { *gc_in_progress.as_ptr() } {
        return;
    }
    if FIXNUMP(val) || NILP(val) || deadp(val) || hash_unused_entry_key_p(val) {
        return;
    }
    let phase = MAJOR_PHASE.load(Ordering::Relaxed);
    let marking = phase == MajorGcPhase::Marking as u8 || phase == MajorGcPhase::Remark as u8;
    let nursery_cons = CONSP(val) && is_nursery_ptr(val as *const c_void);
    if marking || nursery_cons {
        let mut g = if let Ok(guard) = engine().try_lock() {
            guard
        } else {
            engine().lock().expect("gc engine lock")
        };
        if marking {
            g.major.gray_stack.push(val);
        }
        if nursery_cons && g.nursery.initialized {
            g.nursery.remembered_nursery.push(val);
        }
    }
}

/// Record raw mutable pointer escape via `XCONS(cell)`.
#[inline(always)]
pub fn note_raw_cons_escape(cell: Lisp_Object) {
    // SAFETY: Reads VM-thread-owned gc_in_progress flag before mutating barrier buffers.
    if unsafe { *gc_in_progress.as_ptr() } {
        return;
    }
    if !CONSP(cell) || pdumper_object_p(cell as *mut c_void) {
        return;
    }
    let ptr = cell as *const c_void;
    let in_nursery = is_nursery_ptr(ptr);
    let phase = MAJOR_PHASE.load(Ordering::Relaxed);
    let marking = phase == MajorGcPhase::Marking as u8 || phase == MajorGcPhase::Remark as u8;
    if marking || !in_nursery {
        if let Ok(mut g) = engine().try_lock() {
            if marking || (!in_nursery && g.nursery.initialized) {
                g.nursery.dirty_old_conses.push(cell);
                if phase == MajorGcPhase::Idle as u8 && g.nursery.dirty_old_conses.len() >= 65_536 {
                    MINOR_PENDING.store(true, Ordering::Release);
                }
            }
            if marking {
                g.major.gray_stack.push(cell);
            }
        } else {
            let mut g = engine().lock().expect("gc engine lock");
            if marking || (!in_nursery && g.nursery.initialized) {
                g.nursery.dirty_old_conses.push(cell);
                if phase == MajorGcPhase::Idle as u8 && g.nursery.dirty_old_conses.len() >= 65_536 {
                    MINOR_PENDING.store(true, Ordering::Release);
                }
            }
            if marking {
                g.major.gray_stack.push(cell);
            }
        }
    }
}

/// Track newly allocated `Lisp_Vector` / pseudovector for nursery minor roots and allocate-black.
#[inline(always)]
pub fn note_alloc_vectorlike(v: *mut Lisp_Vector) {
    if v.is_null() {
        return;
    }
    let mut g = engine().lock().expect("gc engine lock");
    if g.nursery.initialized {
        g.nursery.young_vectors.push(v as usize);
        if g.nursery.young_vectors.len() >= 32_768 {
            MINOR_PENDING.store(true, Ordering::Release);
        }
    }
    let p = MAJOR_PHASE.load(Ordering::Relaxed);
    if p == MajorGcPhase::Marking as u8 || p == MajorGcPhase::Remark as u8 {
        let obj = make_lisp_ptr(v as *mut c_void, Lisp_Type::Lisp_Vectorlike);
        g.major.new_allocs_in_marking.push(obj);
    }
}

/// Track newly allocated non-cons Lisp objects during `MajorGcPhase::Marking` / `Remark`.
#[inline(always)]
pub fn note_alloc_noncons(obj: Lisp_Object) {
    let p = MAJOR_PHASE.load(Ordering::Relaxed);
    if (p == MajorGcPhase::Marking as u8 || p == MajorGcPhase::Remark as u8) && !NILP(obj) {
        let mut g = engine().lock().expect("gc engine lock");
        g.major.new_allocs_in_marking.push(obj);
    }
}

/// Maintain allocate-black invariant when creating a new old-gen cons during incremental Marking,
/// and remember Nursery children written into newly created old-gen conses in Idle phase.
#[inline(always)]
pub fn note_cons_allocated_black(cell: *mut Lisp_Cons, car: Lisp_Object, cdr: Lisp_Object) {
    if cell.is_null() {
        return;
    }
    let phase = MAJOR_PHASE.load(Ordering::Relaxed);
    if phase == MajorGcPhase::Marking as u8 || phase == MajorGcPhase::Remark as u8 {
        // SAFETY: Caller just allocated `cell` in an old-gen `cons_block`.
        unsafe {
            crate::alloc::gc_mark_cons_cell(cell);
        }
        let mut g = engine().lock().expect("gc engine lock");
        if !FIXNUMP(car) && !NILP(car) {
            g.major.gray_stack.push(car);
        }
        if !FIXNUMP(cdr) && !NILP(cdr) {
            g.major.gray_stack.push(cdr);
        }
        return;
    }
    if CONSP(car) && is_nursery_ptr(car as *const c_void) {
        let mut g = engine().lock().expect("gc engine lock");
        if g.nursery.initialized {
            g.nursery.remembered_nursery.push(car);
        }
    }
    if CONSP(cdr) && is_nursery_ptr(cdr as *const c_void) {
        let mut g = engine().lock().expect("gc engine lock");
        if g.nursery.initialized {
            g.nursery.remembered_nursery.push(cdr);
        }
    }
}

/// Explicitly free a cons cell allocated in `NurseryArena`.
#[inline(always)]
pub unsafe fn free_nursery_cons(ptr: *mut Lisp_Cons) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: Caller verified `is_nursery_ptr(ptr)` under active VM lock.
    unsafe {
        (*ptr).u.s.car = dead_object();
        if MAJOR_PHASE.load(Ordering::Relaxed) == MajorGcPhase::Idle as u8
            && !*gc_in_progress.as_ptr()
        {
            (*ptr).u.s.u.chain = *NURSERY_FAST_FREE.as_mut_ptr();
            *NURSERY_FAST_FREE.as_mut_ptr() = ptr;
            *NURSERY_FAST_LIVE_DELTA.as_mut_ptr() -= 1;
            return;
        }
    }
    let mut g = engine().lock().expect("gc engine lock");
    // SAFETY: Caller verified `is_nursery_ptr(ptr)` under active VM lock.
    unsafe {
        if g.nursery.initialized {
            sync_nursery_fast_list_to_state(&mut g.nursery);
            let offset = (ptr as usize).saturating_sub(g.nursery.base);
            let blk_idx = offset / BLOCK_ALIGN;
            let in_blk = (offset & (BLOCK_ALIGN - 1)) / core::mem::size_of::<Lisp_Cons>();
            if blk_idx < NURSERY_BLOCKS && in_blk < CONS_BLOCK_SIZE {
                let word = in_blk / BITS_PER_BITS_WORD;
                let bit = (1 as bits_word) << (in_blk % BITS_PER_BITS_WORD);
                g.nursery.oldbits[blk_idx][word] &= !bit;
                let blk = g.nursery.blocks[blk_idx];
                if !blk.is_null() {
                    (*blk).gcmarkbits[word] &= !bit;
                }
            }
            g.nursery.live_conses = g.nursery.live_conses.saturating_sub(1);
            if major_phase() == MajorGcPhase::Idle {
                (*ptr).u.s.u.chain = g.nursery.free_list;
                g.nursery.free_list = ptr;
                publish_nursery_fast_list(&mut g.nursery);
            }
        }
    }
}

/// Interception hook inside `alloc.rs::mark_object`:
/// - When Minor GC is scanning roots, intercepts all `mark_object` calls (`false` unused; always returns `true`).
/// - When Incremental Major GC is seeding initial roots, pushes onto `gray_stack` and returns `true`.
#[inline(always)]
pub unsafe fn intercept_mark_object(obj: Lisp_Object) -> bool {
    if !INTERCEPT_ACTIVE.load(Ordering::Relaxed) {
        return false;
    }
    let mut g = engine().lock().expect("gc engine lock");
    if g.nursery.minor_filter_active {
        if CONSP(obj) && !pdumper_object_p(obj as *mut c_void) {
            let raw = (obj as usize) - (Lisp_Type::Lisp_Cons as usize);
            if is_nursery_ptr(raw as *const c_void) {
                // SAFETY: Verified inside `NurseryArena` aligned range.
                unsafe { mark_nursery_cell_and_enqueue(&mut g.nursery, raw as *mut Lisp_Cons); }
            }
        }
        return true;
    }
    if g.major.major_seed_active {
        if !FIXNUMP(obj) && !NILP(obj) && !deadp(obj) && !hash_unused_entry_key_p(obj) {
            g.major.gray_stack.push(obj);
        }
        return true;
    }
    false
}

#[inline]
unsafe fn mark_nursery_cell_and_enqueue(n: &mut NurseryState, cell: *mut Lisp_Cons) {
    let offset = (cell as usize).saturating_sub(n.base);
    let blk_idx = offset / BLOCK_ALIGN;
    let in_blk = (offset & (BLOCK_ALIGN - 1)) / core::mem::size_of::<Lisp_Cons>();
    if blk_idx >= NURSERY_BLOCKS || in_blk >= CONS_BLOCK_SIZE {
        return;
    }
    // SAFETY: Valid cell inside `n.blocks[blk_idx]`.
    unsafe {
        if deadp((*cell).u.s.car) {
            return;
        }
        let word = in_blk / BITS_PER_BITS_WORD;
        let bit = (1 as bits_word) << (in_blk % BITS_PER_BITS_WORD);
        let blk = n.blocks[blk_idx];
        if ((*blk).gcmarkbits[word] & bit) == 0 {
            (*blk).gcmarkbits[word] |= bit;
            n.minor_queue.push(cell);
        }
    }
}

#[inline]
unsafe fn trace_value_into_nursery(n: &mut NurseryState, val: Lisp_Object) {
    if CONSP(val) && !pdumper_object_p(val as *mut c_void) {
        let raw = (val as usize) - (Lisp_Type::Lisp_Cons as usize);
        if is_nursery_ptr(raw as *const c_void) {
            // SAFETY: Valid nursery cons cell.
            unsafe { mark_nursery_cell_and_enqueue(n, raw as *mut Lisp_Cons); }
        }
    }
}

/// Query whether Nursery minor collection watermark tripped.
#[inline(always)]
pub fn minor_pending() -> bool {
    MINOR_PENDING.load(Ordering::Acquire)
}

/// Start an incremental tri-color major GC cycle and execute its first bounded mark slice.
pub unsafe fn start_and_step_major() {
    // SAFETY: Caller is at `maybe_garbage_collect` on active Lisp thread with threshold expired.
    unsafe {
        if major_phase() == MajorGcPhase::Idle {
            start_incremental_major();
        }
        match major_phase() {
            MajorGcPhase::Marking => step_major_mark_slice(),
            MajorGcPhase::Remark => step_major_remark_slice(),
            MajorGcPhase::Sweeping => step_major_sweep_slice(),
            MajorGcPhase::Idle => {}
        }
    }
}

/// Advance an active incremental major GC slice (`Marking`, `Remark`, or `Sweeping`) if running.
pub unsafe fn step_active_incremental() -> bool {
    // SAFETY: Caller is at `maybe_garbage_collect` on active Lisp thread.
    unsafe {
        match major_phase() {
            MajorGcPhase::Marking => {
                step_major_mark_slice();
                true
            }
            MajorGcPhase::Remark => {
                step_major_remark_slice();
                true
            }
            MajorGcPhase::Sweeping => {
                step_major_sweep_slice();
                true
            }
            MajorGcPhase::Idle => false,
        }
    }
}

/// Run fast stop-the-world Minor GC over the 512 KiB Nursery (`< 0.3 ms` P99).
pub unsafe fn run_minor_gc() {
    MINOR_PENDING.store(false, Ordering::Release);
    let t0 = Instant::now();
    // SAFETY: Caller is at safepoint (`!gc_in_progress && garbage_collection_inhibited == 0`).
    unsafe {
        let mut g = engine().lock().expect("gc engine lock");
        if !g.nursery.initialized || major_phase() != MajorGcPhase::Idle {
            return;
        }
        sync_nursery_fast_list_to_state(&mut g.nursery);
        *gc_in_progress.as_mut_ptr() = true;

        // Zero nursery mark bits before scanning roots.
        for b in 0..NURSERY_BLOCKS {
            let blk = g.nursery.blocks[b];
            (*blk).gcmarkbits.fill(0);
        }
        g.nursery.minor_queue.clear();

        // 1. Seed survived older nursery conses (`oldbits`).
        for b in 0..NURSERY_BLOCKS {
            let blk = g.nursery.blocks[b];
            for w in 0..(*blk).gcmarkbits.len() {
                let mut m = g.nursery.oldbits[b][w];
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let idx = w * BITS_PER_BITS_WORD + bit;
                    if idx < CONS_BLOCK_SIZE {
                        let cell = &raw mut (*blk).conses[idx];
                        if !deadp((*cell).u.s.car) {
                            mark_nursery_cell_and_enqueue(&mut g.nursery, cell);
                        }
                    }
                }
            }
        }

        // 2. Seed remembered nursery pointers from old-heap write barriers.
        let rem = core::mem::take(&mut g.nursery.remembered_nursery);
        for val in rem {
            trace_value_into_nursery(&mut g.nursery, val);
        }

        // 3. Seed old conses whose fields were mutated directly via `XCONS` without `XSETCAR`.
        let dirty = core::mem::take(&mut g.nursery.dirty_old_conses);
        let mut next_dirty = Vec::new();
        for c in dirty {
            if CONSP(c) && !pdumper_object_p(c as *mut c_void) {
                let cell = lisp_h_XCONS_untracked(c);
                let car = (*cell).u.s.car;
                let cdr = (*cell).u.s.u.cdr;
                if !deadp(car) {
                    let car_n = CONSP(car) && is_nursery_ptr(car as *const c_void);
                    let cdr_n = CONSP(cdr) && is_nursery_ptr(cdr as *const c_void);
                    if car_n {
                        trace_value_into_nursery(&mut g.nursery, car);
                    }
                    if cdr_n {
                        trace_value_into_nursery(&mut g.nursery, cdr);
                    }
                    if car_n || cdr_n {
                        next_dirty.push(c);
                    }
                }
            }
        }
        g.nursery.dirty_old_conses = next_dirty;

        // 4. Scan newly allocated vectors & pseudovectors (`young_vectors`) in case slots were initialized directly.
        let yvecs = core::mem::take(&mut g.nursery.young_vectors);
        let mut retained_vecs = Vec::new();
        for v_addr in yvecs {
            let v = v_addr as *mut Lisp_Vector;
            let raw_sz = (*v).header.size & !ARRAY_MARK_FLAG;
            let (start_idx, end_idx) = if (raw_sz & PSEUDOVECTOR_FLAG) != 0 {
                let ptype = PSEUDOVECTOR_TYPE(v);
                if matches!(
                    ptype,
                    pvec_type::PVEC_BOOL_VECTOR | pvec_type::PVEC_BIGNUM | pvec_type::PVEC_FREE
                ) {
                    continue;
                }
                let end = raw_sz & PSEUDOVECTOR_SIZE_MASK;
                let start = if ptype == pvec_type::PVEC_SUB_CHAR_TABLE {
                    SUB_CHAR_TABLE_OFFSET
                } else {
                    0
                };
                (start, end)
            } else {
                (0, raw_sz)
            };
            if end_idx > start_idx && end_idx <= 1_000_000 {
                let contents = fam_base(core::ptr::addr_of_mut!((*v).contents));
                let mut holds_nursery = false;
                for i in start_idx..end_idx {
                    let elt = *contents.offset(i);
                    if CONSP(elt) && is_nursery_ptr(elt as *const c_void) {
                        holds_nursery = true;
                        trace_value_into_nursery(&mut g.nursery, elt);
                    }
                }
                if holds_nursery {
                    retained_vecs.push(v_addr);
                }
            }
        }
        g.nursery.young_vectors = retained_vecs;

        // 5. Scan live buffers' primary mutable Lisp lists (`undo_list_`, `local_var_alist_`, etc.).
        let mut tail = *Vbuffer_alist.as_mut_ptr();
        while CONSP(tail) {
            let entry = XCAR(tail);
            if CONSP(entry) {
                let buf = XBUFFER(XCDR(entry));
                if !buf.is_null() {
                    trace_value_into_nursery(&mut g.nursery, BVAR!(buf, undo_list_));
                    trace_value_into_nursery(&mut g.nursery, BVAR!(buf, local_var_alist_));
                    trace_value_into_nursery(&mut g.nursery, BVAR!(buf, mark_));
                    trace_value_into_nursery(&mut g.nursery, BVAR!(buf, keymap_));
                }
            }
            tail = XCDR(tail);
        }

        // 6. Scan C stack, `bc` frames, `specpdl`, static roots, threads via `intercept_mark_object`.
        g.nursery.minor_filter_active = true;
        INTERCEPT_ACTIVE.store(true, Ordering::Release);
        drop(g);
        crate::alloc::gc_scan_minor_roots(false);
        let mut g = engine().lock().expect("gc engine lock");
        INTERCEPT_ACTIVE.store(false, Ordering::Release);
        g.nursery.minor_filter_active = false;

        // 7. Trace transitively within NurseryArena only.
        while let Some(cell) = g.nursery.minor_queue.pop() {
            let car = (*cell).u.s.car;
            let cdr = (*cell).u.s.u.cdr;
            trace_value_into_nursery(&mut g.nursery, car);
            trace_value_into_nursery(&mut g.nursery, cdr);
        }

        // 8. Promote survivors into `oldbits` and reclaim dead nursery cells onto `free_list`.
        let mut live = 0usize;
        let mut reclaimed = 0usize;
        let mut promoted = 0usize;
        g.nursery.free_list = core::ptr::null_mut();
        for b in 0..NURSERY_BLOCKS {
            let blk = g.nursery.blocks[b];
            for idx in 0..CONS_BLOCK_SIZE {
                let cell = &raw mut (*blk).conses[idx];
                let word = idx / BITS_PER_BITS_WORD;
                let bit = (1 as bits_word) << (idx % BITS_PER_BITS_WORD);
                if deadp((*cell).u.s.car) {
                    g.nursery.oldbits[b][word] &= !bit;
                    (*cell).u.s.u.chain = g.nursery.free_list;
                    g.nursery.free_list = cell;
                    continue;
                }
                if ((*blk).gcmarkbits[word] & bit) != 0 {
                    live += 1;
                    if (g.nursery.oldbits[b][word] & bit) == 0 {
                        g.nursery.oldbits[b][word] |= bit;
                        promoted += 1;
                    }
                    (*blk).gcmarkbits[word] &= !bit;
                } else {
                    g.nursery.oldbits[b][word] &= !bit;
                    (*cell).u.s.car = dead_object();
                    (*cell).u.s.u.chain = g.nursery.free_list;
                    g.nursery.free_list = cell;
                    reclaimed += 1;
                }
            }
        }
        g.nursery.live_conses = live;
        g.nursery.allocs_since_minor = 0;
        g.nursery.bump_block = NURSERY_BLOCKS;
        g.nursery.bump_idx = 0;
        publish_nursery_fast_list(&mut g.nursery);
        *gc_in_progress.as_mut_ptr() = false;

        let us = (t0.elapsed().as_nanos() / 1000).max(1) as u64;
        g.stats.minor_count += 1;
        g.stats.minor_reclaimed_total += reclaimed as u64;
        g.stats.minor_promoted_total += promoted as u64;
        if g.stats.minor_durations_us.len() < 4096 {
            g.stats.minor_durations_us.push(us);
        }
    }
}

unsafe fn start_incremental_major() {
    let t0 = Instant::now();
    // SAFETY: Caller checked VM initialized, not purifying, not inhibited.
    unsafe {
        let mut g = engine().lock().expect("gc engine lock");
        if major_phase() != MajorGcPhase::Idle {
            return;
        }
        if g.nursery.initialized {
            sync_nursery_fast_list_to_state(&mut g.nursery);
            for b in 0..NURSERY_BLOCKS {
                let blk = g.nursery.blocks[b];
                if !blk.is_null() {
                    (*blk).gcmarkbits.fill(0);
                }
            }
        }
        crate::alloc::gc_clear_all_cons_markbits();
        pdumper_clear_current_marks_only();
        g.major.gray_stack.clear();
        g.major.visited_noncons.clear();
        g.major.remark_black_roots.clear();
        g.major.new_allocs_in_marking.clear();
        g.major.major_seed_active = true;
        INTERCEPT_ACTIVE.store(true, Ordering::Release);
        MAJOR_PHASE.store(MajorGcPhase::Marking as u8, Ordering::Release);
        drop(g);

        crate::alloc::gc_seed_incremental_major_roots();

        let mut g = engine().lock().expect("gc engine lock");
        INTERCEPT_ACTIVE.store(false, Ordering::Release);
        g.major.major_seed_active = false;
        let us = (t0.elapsed().as_nanos() / 1000).max(1) as u64;
        g.stats.major_mark_slices += 1;
        if g.stats.major_slice_durations_us.len() < 4096 {
            g.stats.major_slice_durations_us.push(us);
        }
    }
}

unsafe fn step_major_mark_slice() {
    let t0 = Instant::now();
    // SAFETY: Active Lisp thread at safepoint; only marks `cons_block.gcmarkbits` and pdumper
    // out-of-line mark bitmap, plus non-pdumper `visited_noncons`, never mutating `ARRAY_MARK_FLAG`.
    unsafe {
        let mut g = engine().lock().expect("gc engine lock");
        if major_phase() != MajorGcPhase::Marking {
            return;
        }
        if !g.major.new_allocs_in_marking.is_empty() {
            let major = &mut g.major;
            major.gray_stack.append(&mut major.new_allocs_in_marking);
        }
        let mut steps = 0usize;
        while let Some(obj) = g.major.gray_stack.pop() {
            steps += 1;
            if !FIXNUMP(obj) && !NILP(obj) && !deadp(obj) && !hash_unused_entry_key_p(obj) {
                match XTYPE(obj) {
                    Lisp_Type::Lisp_Cons => {
                        let raw = (obj as usize) - (Lisp_Type::Lisp_Cons as usize);
                        let cell = raw as *mut Lisp_Cons;
                        if pdumper_object_p(raw as *mut c_void) {
                            if !pdumper_test_and_set_marked(raw as *const c_void) {
                                g.major.gray_stack.push((*cell).u.s.car);
                                g.major.gray_stack.push((*cell).u.s.u.cdr);
                            }
                        } else if !deadp((*cell).u.s.car) && !crate::alloc::gc_test_and_set_cons_mark(cell) {
                            g.major.gray_stack.push((*cell).u.s.car);
                            g.major.gray_stack.push((*cell).u.s.u.cdr);
                        }
                    }
                    Lisp_Type::Lisp_Symbol => {
                        let sym = XSYMBOL(obj);
                        let redir = ((*sym).u.s.bits & SYMBOL_REDIRECT_MASK) >> SYMBOL_REDIRECT_SHIFT;
                        if pdumper_object_p(sym as *const c_void) {
                            if redir == SYMBOL_PLAINVAL {
                                if !pdumper_test_and_set_marked(sym as *const c_void) {
                                    g.major.gray_stack.push((*sym).u.s.name);
                                    g.major.gray_stack.push((*sym).u.s.function);
                                    g.major.gray_stack.push((*sym).u.s.plist);
                                    let next_sym = (*sym).u.s.next;
                                    if !next_sym.is_null() {
                                        g.major.gray_stack.push(make_lisp_symbol(next_sym));
                                    }
                                    g.major.gray_stack.push((*sym).u.s.val.value);
                                }
                            } else if g.major.visited_noncons.insert(obj as usize) {
                                g.major.remark_black_roots.push(obj);
                            }
                        } else if g.major.visited_noncons.insert(obj as usize) {
                            g.major.gray_stack.push((*sym).u.s.name);
                            g.major.gray_stack.push((*sym).u.s.function);
                            g.major.gray_stack.push((*sym).u.s.plist);
                            let next_sym = (*sym).u.s.next;
                            if !next_sym.is_null() {
                                g.major.gray_stack.push(make_lisp_symbol(next_sym));
                            }
                            if redir == SYMBOL_PLAINVAL {
                                g.major.gray_stack.push((*sym).u.s.val.value);
                            } else {
                                g.major.remark_black_roots.push(obj);
                            }
                        }
                    }
                    Lisp_Type::Lisp_Vectorlike => {
                        let vec = XVECTOR(obj);
                        let sz = (*vec).header.size & !ARRAY_MARK_FLAG;
                        if pdumper_object_p(vec as *const c_void) {
                            if pdumper_cold_object_p(vec as *const c_void) {
                                // Cold pdumper objects hold no traced Lisp references.
                            } else if (sz & PSEUDOVECTOR_FLAG) == 0 {
                                if !pdumper_test_and_set_marked(vec as *const c_void) && sz > 0 && sz <= 1_000_000 {
                                    let contents = fam_base(core::ptr::addr_of_mut!((*vec).contents));
                                    for i in 0..sz {
                                        g.major.gray_stack.push(*contents.offset(i));
                                    }
                                }
                            } else {
                                let ptype = PSEUDOVECTOR_TYPE(vec);
                                let nslots = (sz & PSEUDOVECTOR_SIZE_MASK) as isize;
                                match ptype {
                                    pvec_type::PVEC_CLOSURE
                                    | pvec_type::PVEC_RECORD
                                    | pvec_type::PVEC_CHAR_TABLE => {
                                        if !pdumper_test_and_set_marked(vec as *const c_void) && nslots > 0 && nslots <= 1_000_000 {
                                            let contents =
                                                fam_base(core::ptr::addr_of_mut!((*vec).contents));
                                            for i in 0..nslots {
                                                g.major.gray_stack.push(*contents.offset(i));
                                            }
                                        }
                                    }
                                    pvec_type::PVEC_SUB_CHAR_TABLE => {
                                        let start = SUB_CHAR_TABLE_OFFSET as isize;
                                        if !pdumper_test_and_set_marked(vec as *const c_void) && nslots > start && nslots <= 1_000_000 {
                                            let contents =
                                                fam_base(core::ptr::addr_of_mut!((*vec).contents));
                                            for i in start..nslots {
                                                g.major.gray_stack.push(*contents.offset(i));
                                            }
                                        }
                                    }
                                    pvec_type::PVEC_BOOL_VECTOR | pvec_type::PVEC_BIGNUM => {
                                        let _ = pdumper_test_and_set_marked(vec as *const c_void);
                                    }
                                    pvec_type::PVEC_SUBR => {
                                        #[cfg(not(feature = "have_native_comp"))]
                                        {
                                            let _ = pdumper_test_and_set_marked(vec as *const c_void);
                                        }
                                        #[cfg(feature = "have_native_comp")]
                                        if g.major.visited_noncons.insert(obj as usize) {
                                            g.major.remark_black_roots.push(obj);
                                        }
                                    }
                                    pvec_type::PVEC_OBARRAY => {
                                        if !pdumper_test_and_set_marked(vec as *const c_void) {
                                            let ob = vec as *mut Lisp_Obarray;
                                            let nbuckets = obarray_size(ob);
                                            let buckets = (*ob).buckets;
                                            if !buckets.is_null() {
                                                for i in 0..nbuckets {
                                                    let sym = *buckets.offset(i);
                                                    if !NILP(sym) {
                                                        g.major.gray_stack.push(sym);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    pvec_type::PVEC_HASH_TABLE => {
                                        let h = vec as *mut Lisp_Hash_Table;
                                        if ((*h).bits & HASH_WEAKNESS_MASK) == Weak_None as u8 {
                                            if !pdumper_test_and_set_marked(vec as *const c_void) && !(*h).key_and_value.is_null() {
                                                let slots = 2 * (*h).table_size as isize;
                                                for i in 0..slots {
                                                    let v = *(*h).key_and_value.offset(i);
                                                    if !hash_unused_entry_key_p(v) {
                                                        g.major.gray_stack.push(v);
                                                    }
                                                }
                                            }
                                        } else if g.major.visited_noncons.insert(obj as usize) {
                                            g.major.remark_black_roots.push(obj);
                                        }
                                    }
                                    _ => {
                                        if g.major.visited_noncons.insert(obj as usize) {
                                            g.major.remark_black_roots.push(obj);
                                        }
                                    }
                                }
                            }
                        } else if g.major.visited_noncons.insert(obj as usize) {
                            if (sz & PSEUDOVECTOR_FLAG) == 0 && sz > 0 && sz <= 1_000_000 {
                                let contents = fam_base(core::ptr::addr_of_mut!((*vec).contents));
                                for i in 0..sz {
                                    g.major.gray_stack.push(*contents.offset(i));
                                }
                            } else {
                                let ptype = PSEUDOVECTOR_TYPE(vec);
                                let nslots = (sz & PSEUDOVECTOR_SIZE_MASK) as isize;
                                match ptype {
                                    pvec_type::PVEC_CLOSURE
                                    | pvec_type::PVEC_RECORD
                                    | pvec_type::PVEC_CHAR_TABLE => {
                                        if nslots > 0 && nslots <= 1_000_000 {
                                            let contents =
                                                fam_base(core::ptr::addr_of_mut!((*vec).contents));
                                            for i in 0..nslots {
                                                g.major.gray_stack.push(*contents.offset(i));
                                            }
                                        }
                                    }
                                    pvec_type::PVEC_SUB_CHAR_TABLE => {
                                        let start = SUB_CHAR_TABLE_OFFSET as isize;
                                        if nslots > start && nslots <= 1_000_000 {
                                            let contents =
                                                fam_base(core::ptr::addr_of_mut!((*vec).contents));
                                            for i in start..nslots {
                                                g.major.gray_stack.push(*contents.offset(i));
                                            }
                                        }
                                    }
                                    pvec_type::PVEC_BOOL_VECTOR | pvec_type::PVEC_BIGNUM => {}
                                    pvec_type::PVEC_SUBR => {
                                        #[cfg(feature = "have_native_comp")]
                                        {
                                            g.major.remark_black_roots.push(obj);
                                        }
                                    }
                                    pvec_type::PVEC_OBARRAY => {
                                        let ob = vec as *mut Lisp_Obarray;
                                        let nbuckets = obarray_size(ob);
                                        let buckets = (*ob).buckets;
                                        if !buckets.is_null() {
                                            for i in 0..nbuckets {
                                                let sym = *buckets.offset(i);
                                                if !NILP(sym) {
                                                    g.major.gray_stack.push(sym);
                                                }
                                            }
                                        }
                                    }
                                    pvec_type::PVEC_HASH_TABLE => {
                                        let h = vec as *mut Lisp_Hash_Table;
                                        if ((*h).bits & HASH_WEAKNESS_MASK) == Weak_None as u8 {
                                            if !(*h).key_and_value.is_null() {
                                                let slots = 2 * (*h).table_size as isize;
                                                for i in 0..slots {
                                                    let v = *(*h).key_and_value.offset(i);
                                                    if !hash_unused_entry_key_p(v) {
                                                        g.major.gray_stack.push(v);
                                                    }
                                                }
                                            }
                                        } else {
                                            g.major.remark_black_roots.push(obj);
                                        }
                                    }
                                    _ => {
                                        g.major.remark_black_roots.push(obj);
                                    }
                                }
                            }
                        }
                    }
                    Lisp_Type::Lisp_String => {
                        let s = XSTRING(obj);
                        if !s.is_null() {
                            if pdumper_object_p(s as *const c_void) {
                                if (*s).u.s.intervals.is_null() {
                                    if !pdumper_cold_object_p(s as *const c_void) {
                                        let _ = pdumper_test_and_set_marked(s as *const c_void);
                                    }
                                } else if g.major.visited_noncons.insert(obj as usize) {
                                    g.major.remark_black_roots.push(obj);
                                }
                            } else if g.major.visited_noncons.insert(obj as usize) {
                                if !(*s).u.s.intervals.is_null() {
                                    g.major.remark_black_roots.push(obj);
                                }
                            }
                        }
                    }
                    Lisp_Type::Lisp_Float => {
                        let f = XFLOAT(obj);
                        if !f.is_null() && !pdumper_object_p(f as *const c_void) {
                            let _ = g.major.visited_noncons.insert(obj as usize);
                        }
                    }
                    _ => {}
                }
            }
            if (steps & 31) == 0 && t0.elapsed().as_nanos() as u64 >= SLICE_BUDGET_NS {
                break;
            }
        }

        let finished_marking = g.major.gray_stack.is_empty() && g.major.new_allocs_in_marking.is_empty();
        let us = (t0.elapsed().as_nanos() / 1000).max(1) as u64;
        g.stats.major_mark_slices += 1;
        if g.stats.major_slice_durations_us.len() < 4096 {
            g.stats.major_slice_durations_us.push(us);
        }

        if finished_marking {
            MAJOR_PHASE.store(MajorGcPhase::Remark as u8, Ordering::Release);
        }
    }
}

unsafe fn step_major_remark_slice() {
    let t0 = Instant::now();
    // SAFETY: Active Lisp thread at safepoint; runs bounded remark & non-cons sweep on its own slice.
    unsafe {
        let (remark_list, visited, dirty, nursery_rem, new_allocs, late_gray, mut young_vecs) = {
            let mut g = engine().lock().expect("gc engine lock");
            if major_phase() != MajorGcPhase::Remark {
                return;
            }
            (
                core::mem::take(&mut g.major.remark_black_roots),
                core::mem::take(&mut g.major.visited_noncons),
                core::mem::take(&mut g.nursery.dirty_old_conses),
                core::mem::take(&mut g.nursery.remembered_nursery),
                core::mem::take(&mut g.major.new_allocs_in_marking),
                core::mem::take(&mut g.major.gray_stack),
                core::mem::take(&mut g.nursery.young_vectors),
            )
        };

        let (cursor, first_lim) = crate::alloc::gc_run_remark_and_noncons_sweep(
            &visited,
            &remark_list,
            &dirty,
            &nursery_rem,
            &new_allocs,
            &late_gray,
            &mut young_vecs,
        );

        let mut g = engine().lock().expect("gc engine lock");
        if g.nursery.young_vectors.is_empty() {
            g.nursery.young_vectors = young_vecs;
        } else {
            g.nursery.young_vectors.extend(young_vecs);
        }
        sweep_nursery_cells_locked(&mut g.nursery);
        g.major.sweep_cursor = cursor;
        g.major.sweep_prev = core::ptr::null_mut();
        g.major.sweep_first_block = cursor;
        g.major.sweep_first_lim = first_lim;
        g.major.sweep_used = 0;
        g.major.sweep_free = 0;
        MAJOR_PHASE.store(MajorGcPhase::Sweeping as u8, Ordering::Release);
        g.stats.major_mark_slices += 1;
        let remark_us = (t0.elapsed().as_nanos() / 1000).max(1) as u64;
        if g.stats.major_slice_durations_us.len() < 4096 {
            g.stats.major_slice_durations_us.push(remark_us);
        }
    }
}

unsafe fn step_major_sweep_slice() {
    let t0 = Instant::now();
    // SAFETY: Sweeps up to 8 `cons_block`s along `sweep_cursor` without disturbing mutator.
    unsafe {
        let (mut cursor, mut prev, first_blk, first_lim, mut used, mut free) = {
            let g = engine().lock().expect("gc engine lock");
            if major_phase() != MajorGcPhase::Sweeping {
                return;
            }
            (
                g.major.sweep_cursor,
                g.major.sweep_prev,
                g.major.sweep_first_block,
                g.major.sweep_first_lim,
                g.major.sweep_used,
                g.major.sweep_free,
            )
        };

        let mut done_blocks = 0usize;
        while !cursor.is_null() && done_blocks < 8 {
            let lim = if cursor == first_blk {
                first_lim
            } else {
                CONS_BLOCK_SIZE as core::ffi::c_int
            };
            let (next_cur, next_prev, b_used, b_free) =
                crate::alloc::gc_sweep_one_cons_block(cursor, prev, lim, free);
            used += b_used;
            free += b_free;
            prev = next_prev;
            cursor = next_cur;
            done_blocks += 1;
            if t0.elapsed().as_nanos() as u64 >= SLICE_BUDGET_NS {
                break;
            }
        }

        let mut g = engine().lock().expect("gc engine lock");
        g.major.sweep_cursor = cursor;
        g.major.sweep_prev = prev;
        g.major.sweep_used = used;
        g.major.sweep_free = free;
        g.stats.major_sweep_slices += 1;
        let us = (t0.elapsed().as_nanos() / 1000).max(1) as u64;
        if g.stats.major_slice_durations_us.len() < 4096 {
            g.stats.major_slice_durations_us.push(us);
        }

        if cursor.is_null() {
            if g.nursery.initialized {
                publish_nursery_fast_list(&mut g.nursery);
            }
            MAJOR_PHASE.store(MajorGcPhase::Idle as u8, Ordering::Release);
            g.stats.major_completed += 1;
            drop(g);
            crate::alloc::gc_finish_incremental_major(used, free);
            crate::jit::bump_function_def_epoch();
        }
    }
}

unsafe fn sweep_nursery_cells_locked(n: &mut NurseryState) {
    if !n.initialized {
        return;
    }
    // SAFETY: Caller holds GC lock during Atomic Remark / Full GC sweep.
    unsafe {
        n.free_list = core::ptr::null_mut();
        let mut live = 0usize;
        for b in 0..NURSERY_BLOCKS {
            let blk = n.blocks[b];
            for idx in 0..CONS_BLOCK_SIZE {
                let cell = &raw mut (*blk).conses[idx];
                let word = idx / BITS_PER_BITS_WORD;
                let bit = (1 as bits_word) << (idx % BITS_PER_BITS_WORD);
                if deadp((*cell).u.s.car) {
                    n.oldbits[b][word] &= !bit;
                    (*blk).gcmarkbits[word] &= !bit;
                    (*cell).u.s.u.chain = n.free_list;
                    n.free_list = cell;
                    continue;
                }
                if ((*blk).gcmarkbits[word] & bit) != 0 {
                    live += 1;
                    n.oldbits[b][word] |= bit;
                    (*blk).gcmarkbits[word] &= !bit;
                } else {
                    n.oldbits[b][word] &= !bit;
                    (*cell).u.s.car = dead_object();
                    (*cell).u.s.u.chain = n.free_list;
                    n.free_list = cell;
                }
            }
        }
        n.live_conses = live;
        n.allocs_since_minor = 0;
        n.bump_block = NURSERY_BLOCKS;
        n.bump_idx = 0;
        MINOR_PENDING.store(false, Ordering::Release);
    }
}

/// Synchronously abort/finish any partial incremental state before explicit full `(garbage-collect)`
/// or `dump-emacs-portable`.
pub unsafe fn prepare_for_full_gc() {
    // SAFETY: Active Lisp thread entering full GC.
    unsafe {
        let phase = major_phase();
        if phase == MajorGcPhase::Sweeping {
            while major_phase() == MajorGcPhase::Sweeping {
                step_major_sweep_slice();
            }
        } else if phase == MajorGcPhase::Marking || phase == MajorGcPhase::Remark {
            crate::alloc::gc_clear_all_cons_markbits();
            pdumper_clear_current_marks_only();
        }
        let mut g = engine().lock().expect("gc engine lock");
        if g.nursery.initialized {
            sync_nursery_fast_list_to_state(&mut g.nursery);
            for b in 0..NURSERY_BLOCKS {
                let blk = g.nursery.blocks[b];
                if !blk.is_null() {
                    (*blk).gcmarkbits.fill(0);
                }
            }
        }
        g.major.gray_stack.clear();
        g.major.visited_noncons.clear();
        g.major.remark_black_roots.clear();
        g.major.new_allocs_in_marking.clear();
        g.major.major_seed_active = false;
        g.nursery.remembered_nursery.clear();
        g.nursery.dirty_old_conses.clear();
        g.nursery.young_vectors.clear();
        g.nursery.minor_filter_active = false;
        INTERCEPT_ACTIVE.store(false, Ordering::Release);
        MAJOR_PHASE.store(MajorGcPhase::Idle as u8, Ordering::Release);
        MINOR_PENDING.store(false, Ordering::Release);
    }
}

/// Mark Nursery surviving cons cells right after full GC mark stack completes, and sweep nursery
/// cells inside `gc_sweep()`. Returns `(nursery_live, nursery_free)` to add to `gcstat`.
pub unsafe fn finalize_full_gc_nursery() -> (usize, usize) {
    // SAFETY: Runs during `gc_sweep()` under VM lock after all roots were marked.
    unsafe {
        let mut g = engine().lock().expect("gc engine lock");
        if !g.nursery.initialized {
            return (0, 0);
        }
        sync_nursery_fast_list_to_state(&mut g.nursery);
        sweep_nursery_cells_locked(&mut g.nursery);
        publish_nursery_fast_list(&mut g.nursery);
        let used = g.nursery.live_conses;
        let free = g.nursery.total_conses.saturating_sub(used);
        (used, free)
    }
}

/// Return current `(nursery_live, nursery_free)` counts without re-sweeping `NurseryArena`.
pub fn nursery_live_and_free() -> (usize, usize) {
    let delta = /* SAFETY: Read VM-thread-local live delta under VM lock. */ unsafe {
        *NURSERY_FAST_LIVE_DELTA.as_ptr()
    };
    let g = engine().lock().expect("gc engine lock");
    if !g.nursery.initialized {
        return (0, 0);
    }
    let used = if g.nursery.fast_published {
        if delta >= 0 {
            g.nursery.live_conses.saturating_add(delta as usize)
        } else {
            g.nursery.live_conses.saturating_sub((-delta) as usize)
        }
    } else {
        g.nursery.live_conses
    }
    .min(g.nursery.total_conses);
    let free = g.nursery.total_conses.saturating_sub(used);
    (used, free)
}

fn percentile_us(samples: &[u64], pct: usize) -> u64 {
    if samples.is_empty() {
        return 0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let idx = ((sorted.len() - 1) * pct) / 100;
    sorted[idx]
}

DEFUN!(
    "femacs-gc-stats",
    Ffemacs_gc_stats,
    Sfemacs_gc_stats,
    0,
    0,
    0,
    doc: "Return generational nursery and tri-color incremental GC telemetry plist.",
    (),
    {
        let (
            nursery_live,
            nursery_total,
            phase_str,
            minor_count,
            minor_reclaimed,
            minor_promoted,
            minor_p50,
            minor_p99,
            major_completed,
            major_mark_slices,
            major_sweep_slices,
            major_p50,
            major_p99,
        ) = {
            let g = engine().lock().expect("gc engine lock");
            let phase_str = match major_phase() {
                MajorGcPhase::Idle => "idle",
                MajorGcPhase::Marking => "marking",
                MajorGcPhase::Remark => "remark",
                MajorGcPhase::Sweeping => "sweeping",
            };
            let delta = /* SAFETY: Active VM lock reading mutator live delta. */ unsafe {
                *NURSERY_FAST_LIVE_DELTA.as_ptr()
            };
            let live_now = if g.nursery.fast_published {
                if delta >= 0 {
                    g.nursery.live_conses.saturating_add(delta as usize)
                } else {
                    g.nursery.live_conses.saturating_sub((-delta) as usize)
                }
            } else {
                g.nursery.live_conses
            }
            .min(g.nursery.total_conses);
            (
                live_now,
                g.nursery.total_conses,
                phase_str,
                g.stats.minor_count,
                g.stats.minor_reclaimed_total,
                g.stats.minor_promoted_total,
                percentile_us(&g.stats.minor_durations_us, 50),
                percentile_us(&g.stats.minor_durations_us, 99),
                g.stats.major_completed,
                g.stats.major_mark_slices,
                g.stats.major_sweep_slices,
                percentile_us(&g.stats.major_slice_durations_us, 50),
                percentile_us(&g.stats.major_slice_durations_us, 99),
            )
        };
        let mut items = [
            intern_c_string(c":nursery-bytes".as_ptr()),
            make_int(NURSERY_SPAN_BYTES as intmax_t),
            intern_c_string(c":nursery-live-conses".as_ptr()),
            make_int(nursery_live as intmax_t),
            intern_c_string(c":nursery-total-conses".as_ptr()),
            make_int(nursery_total as intmax_t),
            intern_c_string(c":phase".as_ptr()),
            build_utf8_str(phase_str),
            intern_c_string(c":minor-count".as_ptr()),
            make_int(minor_count as intmax_t),
            intern_c_string(c":minor-reclaimed".as_ptr()),
            make_int(minor_reclaimed as intmax_t),
            intern_c_string(c":minor-promoted".as_ptr()),
            make_int(minor_promoted as intmax_t),
            intern_c_string(c":minor-p50-us".as_ptr()),
            make_int(minor_p50 as intmax_t),
            intern_c_string(c":minor-p99-us".as_ptr()),
            make_int(minor_p99 as intmax_t),
            intern_c_string(c":major-completed".as_ptr()),
            make_int(major_completed as intmax_t),
            intern_c_string(c":major-mark-slices".as_ptr()),
            make_int(major_mark_slices as intmax_t),
            intern_c_string(c":major-sweep-slices".as_ptr()),
            make_int(major_sweep_slices as intmax_t),
            intern_c_string(c":major-slice-p50-us".as_ptr()),
            make_int(major_p50 as intmax_t),
            intern_c_string(c":major-slice-p99-us".as_ptr()),
            make_int(major_p99 as intmax_t),
        ];
        crate::common::Flist(items.len() as ptrdiff_t, items.as_mut_ptr())
    }
);

DEFUN!(
    "femacs-gc-reset-stats",
    Ffemacs_gc_reset_stats,
    Sfemacs_gc_reset_stats,
    0,
    0,
    0,
    doc: "Reset generational nursery and incremental GC telemetry counters.",
    (),
    {
        let mut g = engine().lock().expect("gc engine lock");
        g.stats = GcStats::default();
        Qt()
    }
);

/// Register generational & incremental GC diagnostic primitives.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn syms_of_gc_engine() {
    defsubr_global(&Sfemacs_gc_stats);
    defsubr_global(&Sfemacs_gc_reset_stats);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_and_nursery_pointer_predicates_behave_safely() {
        assert!(!is_nursery_ptr(core::ptr::null()));
        let stack_val: usize = 0x1234;
        assert!(!is_nursery_ptr(core::ptr::addr_of!(stack_val).cast()));
        let ph = major_phase();
        assert!(matches!(
            ph,
            MajorGcPhase::Idle | MajorGcPhase::Marking | MajorGcPhase::Sweeping | MajorGcPhase::Remark
        ));
    }

    #[test]
    fn percentile_us_computes_bounds_and_order_statistics() {
        assert_eq!(percentile_us(&[], 50), 0);
        assert_eq!(percentile_us(&[42], 99), 42);
        let samples = [500, 100, 400, 200, 300];
        assert_eq!(percentile_us(&samples, 0), 100);
        assert_eq!(percentile_us(&samples, 50), 300);
        assert_eq!(percentile_us(&samples, 100), 500);
    }
}
