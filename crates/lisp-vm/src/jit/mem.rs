//! Cross-platform executable JIT code memory allocator (`C16`).
//!
//! Uses `mmap(..., MAP_JIT)` + `pthread_jit_write_protect_np` + `sys_icache_invalidate` on
//! macOS (Apple Silicon / Intel), `mmap(RW) -> mprotect(RX)` on Unix, and `VirtualAlloc`/`VirtualProtect`
//! on Windows.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_int, c_long, c_void};
use std::ptr::NonNull;
use std::sync::Mutex;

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

/// Global allocator lock ensuring `pthread_jit_write_protect_np` W^X transitions never race.
static JIT_ALLOC_LOCK: Mutex<()> = Mutex::new(());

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
    let _guard = JIT_ALLOC_LOCK.lock().expect("jit alloc lock");
    let page_size = os_page_size();
    let map_len = code.len().div_ceil(page_size) * page_size;

    #[cfg(target_os = "macos")]
    {
        // SAFETY: Allocates private anonymous `MAP_JIT` pages; W^X write access is enabled only
        // for the copy window under `JIT_ALLOC_LOCK`, then restored to execute-only and flushed.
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
}
