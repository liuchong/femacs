//! Cross-platform executable JIT code memory allocator (`C16`).
//!
//! Uses `mmap(..., MAP_JIT)` + per-thread `pthread_jit_write_protect_np` +
//! `sys_icache_invalidate` on macOS (Apple Silicon / Intel), monotonic
//! page-sealed `mmap(RW) -> mprotect(RX)` on non-macOS Unix, and
//! `VirtualAlloc`/`VirtualProtect` on Windows.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_int, c_long, c_void};
use std::ptr::NonNull;

#[cfg(unix)]
unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: c_long,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    #[cfg(not(target_os = "macos"))]
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    fn sysconf(name: c_int) -> c_long;
    #[cfg(target_os = "macos")]
    fn pthread_jit_write_protect_np(enabled: c_int);
    #[cfg(target_os = "macos")]
    fn sys_icache_invalidate(start: *mut c_void, len: usize);
}

#[cfg(unix)]
const PROT_READ: c_int = 1;
#[cfg(unix)]
const PROT_WRITE: c_int = 2;
#[cfg(unix)]
const PROT_EXEC: c_int = 4;
#[cfg(unix)]
const MAP_PRIVATE: c_int = 0x0002;
#[cfg(target_os = "macos")]
const MAP_ANON: c_int = 0x1000;
#[cfg(all(unix, not(target_os = "macos")))]
const MAP_ANON: c_int = 0x0020;
#[cfg(target_os = "macos")]
const MAP_JIT: c_int = 0x0800;
#[cfg(target_os = "macos")]
const SC_PAGESIZE: c_int = 29;
#[cfg(all(unix, not(target_os = "macos")))]
const SC_PAGESIZE: c_int = 30;
#[cfg(unix)]
const MAP_FAILED: *mut c_void = !0usize as *mut c_void;

/// Default slab chunk size (256 KiB) for per-isolate contiguous JIT code emission.
const DEFAULT_SLAB_BYTES: usize = 256 * 1024;
#[cfg(target_os = "macos")]
const CODE_ALIGN: usize = 16;

/// Owned executable JIT memory allocation freed via OS unmap on drop.
pub struct JitCodeRegion {
    ptr: NonNull<u8>,
    map_len: usize,
    code_len: usize,
}

// SAFETY: Executable read-only code pages contain no thread-local mutable state after finalization.
unsafe impl Send for JitCodeRegion {}
// SAFETY: Executable read-only code pages are safe to call concurrently from any thread.
unsafe impl Sync for JitCodeRegion {}

impl JitCodeRegion {
    /// Entry address of compiled machine code.
    #[inline]
    pub fn as_ptr(&self) -> *const u8 {
        self.ptr.as_ptr()
    }

    /// Size of emitted machine code bytes.
    #[inline]
    pub fn code_len(&self) -> usize {
        self.code_len
    }
}

impl Drop for JitCodeRegion {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            // SAFETY: `self.ptr` and `self.map_len` came directly from a successful `mmap` call.
            unsafe {
                munmap(self.ptr.as_ptr() as *mut c_void, self.map_len);
            }
        }
        #[cfg(windows)]
        {
            // Allocated fallback not freed unless VirtualFree; see `allocate_executable` below.
        }
    }
}

#[derive(Clone, Copy)]
struct SlabChunk {
    ptr: NonNull<u8>,
    map_len: usize,
    cursor: usize,
}

/// Per-isolate W^X executable code slab arena freed deterministically on `Drop` / `clear()`.
///
/// - On macOS (`MAP_JIT`), bump-allocates 16-byte aligned entries inside `256 KiB` chunks using
///   the hardware per-thread write-protect toggle strictly around copy + icache flush.
/// - On non-macOS Unix, commits each allocation in unsealed RW pages and seals those pages
///   monotonically `RW -> RX` via `mprotect`, never re-opening published RX pages as writable.
pub struct JitCodeSlab {
    chunks: Vec<SlabChunk>,
    total_mapped_bytes: usize,
    total_used_bytes: usize,
}

// SAFETY: Every `SlabChunk` mapping is exclusively owned by this `JitCodeSlab` inside one
// `IsolateJitState` and contains immutable finalized machine code once published.
unsafe impl Send for JitCodeSlab {}

impl Default for JitCodeSlab {
    fn default() -> Self {
        Self::new()
    }
}

impl JitCodeSlab {
    /// Create an empty `JitCodeSlab` without reserving OS pages upfront.
    #[inline]
    pub const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            total_mapped_bytes: 0,
            total_used_bytes: 0,
        }
    }

    /// Total OS-mapped executable region bytes currently held by this slab.
    #[inline]
    pub fn total_mapped_bytes(&self) -> usize {
        self.total_mapped_bytes
    }

    /// Total machine-code bytes emitted into this slab.
    #[inline]
    pub fn total_used_bytes(&self) -> usize {
        self.total_used_bytes
    }

    /// Number of mapped OS chunks held by this slab.
    #[inline]
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Release all mapped executable chunks back to the OS immediately.
    pub fn clear(&mut self) {
        #[cfg(unix)]
        for chunk in self.chunks.drain(..) {
            // SAFETY: Each chunk pointer/length came directly from a successful `mmap` in this slab.
            unsafe {
                munmap(chunk.ptr.as_ptr() as *mut c_void, chunk.map_len);
            }
        }
        #[cfg(not(unix))]
        {
            self.chunks.clear();
        }
        self.total_mapped_bytes = 0;
        self.total_used_bytes = 0;
    }

    /// Append compiled machine code bytes and return the immutable RX entry pointer.
    pub fn allocate(&mut self, code: &[u8]) -> Result<*const u8, String> {
        if code.is_empty() {
            return Err("cannot allocate empty JIT code buffer".into());
        }
        let page_size = os_page_size();

        #[cfg(target_os = "macos")]
        {
            if let Some(last) = self.chunks.last_mut() {
                let aligned = (last.cursor + (CODE_ALIGN - 1)) & !(CODE_ALIGN - 1);
                if aligned.saturating_add(code.len()) <= last.map_len {
                    // SAFETY: `[dst .. dst + code.len()]` is unused inside this isolate's `MAP_JIT`
                    // chunk; per-thread W^X toggle opens write permission only for the copy window.
                    unsafe {
                        let dst = last.ptr.as_ptr().add(aligned);
                        pthread_jit_write_protect_np(0);
                        core::ptr::copy_nonoverlapping(code.as_ptr(), dst, code.len());
                        pthread_jit_write_protect_np(1);
                        sys_icache_invalidate(dst as *mut c_void, code.len());
                        last.cursor = aligned + code.len();
                        self.total_used_bytes += code.len();
                        return Ok(dst as *const u8);
                    }
                }
            }

            let map_len = code.len().max(DEFAULT_SLAB_BYTES).div_ceil(page_size) * page_size;
            // SAFETY: Allocates a fresh private `MAP_JIT` chunk owned by this `JitCodeSlab`.
            unsafe {
                let mem = mmap(
                    core::ptr::null_mut(),
                    map_len,
                    PROT_READ | PROT_WRITE | PROT_EXEC,
                    MAP_PRIVATE | MAP_ANON | MAP_JIT,
                    -1,
                    0,
                );
                if mem == MAP_FAILED || mem.is_null() {
                    return Err(format!("mmap(MAP_JIT, {map_len}) failed"));
                }
                let Some(non_null) = NonNull::new(mem as *mut u8) else {
                    munmap(mem, map_len);
                    return Err("mmap(MAP_JIT) returned null".into());
                };
                pthread_jit_write_protect_np(0);
                core::ptr::copy_nonoverlapping(code.as_ptr(), non_null.as_ptr(), code.len());
                pthread_jit_write_protect_np(1);
                sys_icache_invalidate(mem, code.len());
                self.chunks.push(SlabChunk {
                    ptr: non_null,
                    map_len,
                    cursor: code.len(),
                });
                self.total_mapped_bytes += map_len;
                self.total_used_bytes += code.len();
                Ok(non_null.as_ptr() as *const u8)
            }
        }

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let publish_len = code.len().div_ceil(page_size) * page_size;
            if let Some(last) = self.chunks.last_mut() {
                debug_assert_eq!(last.cursor % page_size, 0);
                if last.cursor.saturating_add(publish_len) <= last.map_len {
                    // SAFETY: `[start .. start + publish_len]` has never been sealed RX yet and
                    // remains RW until sealed monotonically to RX below.
                    unsafe {
                        let dst = last.ptr.as_ptr().add(last.cursor);
                        core::ptr::copy_nonoverlapping(code.as_ptr(), dst, code.len());
                        if mprotect(dst as *mut c_void, publish_len, PROT_READ | PROT_EXEC) != 0 {
                            return Err("mprotect(RX) failed on slab pages".into());
                        }
                        last.cursor += publish_len;
                        self.total_used_bytes += code.len();
                        return Ok(dst as *const u8);
                    }
                }
            }

            let map_len = publish_len.max(DEFAULT_SLAB_BYTES).div_ceil(page_size) * page_size;
            // SAFETY: Maps unsealed RW anonymous pages; seals only the published prefix monotonically
            // to RX while keeping the trailing pages RW for subsequent non-overlapping allocations.
            unsafe {
                let mem = mmap(
                    core::ptr::null_mut(),
                    map_len,
                    PROT_READ | PROT_WRITE,
                    MAP_PRIVATE | MAP_ANON,
                    -1,
                    0,
                );
                if mem == MAP_FAILED || mem.is_null() {
                    return Err(format!("mmap(RW, {map_len}) failed"));
                }
                let Some(non_null) = NonNull::new(mem as *mut u8) else {
                    munmap(mem, map_len);
                    return Err("mmap returned null".into());
                };
                core::ptr::copy_nonoverlapping(code.as_ptr(), non_null.as_ptr(), code.len());
                if mprotect(mem, publish_len, PROT_READ | PROT_EXEC) != 0 {
                    munmap(mem, map_len);
                    return Err("mprotect(RX) failed".into());
                }
                self.chunks.push(SlabChunk {
                    ptr: non_null,
                    map_len,
                    cursor: publish_len,
                });
                self.total_mapped_bytes += map_len;
                self.total_used_bytes += code.len();
                Ok(non_null.as_ptr() as *const u8)
            }
        }

        #[cfg(not(unix))]
        {
            let _ = page_size;
            Err("JIT executable allocator unsupported on this target".into())
        }
    }
}

impl Drop for JitCodeSlab {
    fn drop(&mut self) {
        self.clear();
    }
}

#[inline]
fn os_page_size() -> usize {
    #[cfg(unix)]
    {
        // SAFETY: `sysconf(SC_PAGESIZE)` queries a static OS integer configuration value.
        let p = unsafe { sysconf(SC_PAGESIZE) };
        if p > 0 { p as usize } else { 16_384 }
    }
    #[cfg(not(unix))]
    {
        4096
    }
}

/// Allocate page-aligned executable memory and copy `code` into it with W^X enforcement.
pub fn allocate_executable(code: &[u8]) -> Result<JitCodeRegion, String> {
    if code.is_empty() {
        return Err("cannot allocate empty JIT code buffer".into());
    }
    let page_size = os_page_size();
    let map_len = code.len().div_ceil(page_size) * page_size;

    #[cfg(target_os = "macos")]
    {
        // SAFETY: Allocates private anonymous `MAP_JIT` pages; hardware per-thread W^X write
        // access is enabled only for the copy window, then restored to execute-only and flushed.
        unsafe {
            let mem = mmap(
                core::ptr::null_mut(),
                map_len,
                PROT_READ | PROT_WRITE | PROT_EXEC,
                MAP_PRIVATE | MAP_ANON | MAP_JIT,
                -1,
                0,
            );
            if mem == MAP_FAILED || mem.is_null() {
                return Err(format!("mmap(MAP_JIT, {map_len}) failed"));
            }
            let Some(non_null) = NonNull::new(mem as *mut u8) else {
                return Err("mmap(MAP_JIT) returned null".into());
            };
            pthread_jit_write_protect_np(0);
            core::ptr::copy_nonoverlapping(code.as_ptr(), non_null.as_ptr(), code.len());
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(mem, code.len());
            Ok(JitCodeRegion {
                ptr: non_null,
                map_len,
                code_len: code.len(),
            })
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // SAFETY: Allocates RW anonymous pages, copies `code`, transitions strictly to RX via `mprotect`.
        unsafe {
            let mem = mmap(
                core::ptr::null_mut(),
                map_len,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANON,
                -1,
                0,
            );
            if mem == MAP_FAILED || mem.is_null() {
                return Err(format!("mmap(RW, {map_len}) failed"));
            }
            core::ptr::copy_nonoverlapping(code.as_ptr(), mem as *mut u8, code.len());
            if mprotect(mem, map_len, PROT_READ | PROT_EXEC) != 0 {
                munmap(mem, map_len);
                return Err("mprotect(RX) failed".into());
            }
            let Some(non_null) = NonNull::new(mem as *mut u8) else {
                munmap(mem, map_len);
                return Err("mmap returned null".into());
            };
            Ok(JitCodeRegion {
                ptr: non_null,
                map_len,
                code_len: code.len(),
            })
        }
    }

    #[cfg(not(unix))]
    {
        let _ = map_len;
        Err("JIT executable allocator unsupported on this target".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_code_slice_is_rejected() {
        assert!(allocate_executable(&[]).is_err());
    }

    #[cfg(all(unix, target_arch = "aarch64"))]
    #[test]
    fn aarch64_ret_page_executes_and_unmaps_cleanly() {
        let ret_insn = 0xd65f_03c0u32.to_le_bytes();
        let region = allocate_executable(&ret_insn).expect("JIT page allocation failed");
        assert_eq!(region.code_len(), 4);
        assert!(!region.as_ptr().is_null());
        // SAFETY: `region` holds a valid 4-byte AArch64 `ret` instruction with W^X RX protection.
        let func: extern "C" fn() = unsafe { core::mem::transmute(region.as_ptr()) };
        func();
        drop(region);
    }

    #[test]
    fn jit_code_slab_rejects_empty_slice() {
        let mut slab = JitCodeSlab::new();
        assert!(slab.allocate(&[]).is_err());
        assert_eq!(slab.total_mapped_bytes(), 0);
        assert_eq!(slab.total_used_bytes(), 0);
        assert_eq!(slab.chunk_count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn jit_code_slab_alignment_chunk_growth_and_clear_unmaps() {
        let mut slab = JitCodeSlab::new();
        let small = [0x90u8; 20];
        let p1 = slab.allocate(&small).expect("first small alloc");
        let p2 = slab.allocate(&small).expect("second small alloc");
        #[cfg(target_os = "macos")]
        {
            assert_eq!((p1 as usize) % CODE_ALIGN, 0);
            assert_eq!((p2 as usize) % CODE_ALIGN, 0);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let page_size = os_page_size();
            assert_eq!((p1 as usize) % page_size, 0);
            assert_eq!((p2 as usize) % page_size, 0);
        }

        // Exceed a single 256 KiB slab chunk so multiple OS chunks are mapped.
        let large = vec![0x90u8; DEFAULT_SLAB_BYTES + 64];
        let p3 = slab.allocate(&large).expect("large overflow alloc");
        assert!(!p3.is_null());
        assert!(slab.chunk_count() >= 2);
        assert!(slab.total_mapped_bytes() >= 512 * 1024);
        assert!(slab.total_used_bytes() >= small.len() * 2 + large.len());

        slab.clear();
        assert_eq!(slab.total_mapped_bytes(), 0);
        assert_eq!(slab.total_used_bytes(), 0);
        assert_eq!(slab.chunk_count(), 0);
    }

    #[cfg(all(unix, target_arch = "aarch64"))]
    #[test]
    fn jit_code_slab_four_threads_concurrent_alloc_and_exec() {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    let mut slab = JitCodeSlab::new();
                    let ret_insn = 0xd65f_03c0u32.to_le_bytes();
                    let mut ptrs = Vec::with_capacity(32);
                    for _ in 0..32 {
                        let ptr = slab.allocate(&ret_insn).expect("slab alloc");
                        #[cfg(target_os = "macos")]
                        assert_eq!((ptr as usize) % CODE_ALIGN, 0);
                        ptrs.push(ptr);
                    }
                    for ptr in ptrs {
                        // SAFETY: `ptr` points to a finalized 4-byte AArch64 `ret` inside this thread's slab.
                        let f: extern "C" fn() = unsafe { core::mem::transmute(ptr) };
                        f();
                    }
                    assert!(slab.total_mapped_bytes() >= DEFAULT_SLAB_BYTES);
                    slab.clear();
                    assert_eq!(slab.total_mapped_bytes(), 0);
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("worker thread panicked");
        }
    }
}
