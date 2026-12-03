//! C-ABI termcap/terminfo implementation retiring external `-lncurses` (`C12`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, CStr};
use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{LazyLock, Mutex};

use femacs_tty::terminfo::{builtin_entry, evaluate_tparm, load_terminfo, TerminfoEntry};

#[repr(transparent)]
pub struct TerminfoGlobal<T>(UnsafeCell<T>);

// SAFETY: Termcap globals `PC`, `BC`, `UP` preserve C-ABI single-writer VM terminal layout.
unsafe impl<T> Sync for TerminfoGlobal<T> {}

impl<T> TerminfoGlobal<T> {
    pub const fn new(val: T) -> Self {
        Self(UnsafeCell::new(val))
    }
}

#[unsafe(no_mangle)]
pub static PC: TerminfoGlobal<c_char> = TerminfoGlobal::new(0);
#[unsafe(no_mangle)]
pub static BC: TerminfoGlobal<*mut c_char> = TerminfoGlobal::new(core::ptr::null_mut());
#[unsafe(no_mangle)]
pub static UP: TerminfoGlobal<*mut c_char> = TerminfoGlobal::new(core::ptr::null_mut());

struct TerminfoState {
    active: TerminfoEntry,
    cached_strs: HashMap<String, *mut c_char>,
}

// SAFETY: Cached `*mut c_char` pointers belong to leaked `CString`s kept for process lifetime.
unsafe impl Send for TerminfoState {}

static STATE: LazyLock<Mutex<TerminfoState>> = LazyLock::new(|| {
    Mutex::new(TerminfoState {
        active: builtin_entry("xterm-256color"),
        cached_strs: HashMap::new(),
    })
});

static LAST_TPARM: Mutex<Option<CString>> = Mutex::new(None);
static LAST_TGOTO: Mutex<Option<CString>> = Mutex::new(None);

fn intern_cap_ptr(st: &mut TerminfoState, key: &str, val: &str) -> *mut c_char {
    if let Some(&ptr) = st.cached_strs.get(key) {
        return ptr;
    }
    let cstr = CString::new(val).unwrap_or_default();
    let ptr = cstr.into_raw();
    st.cached_strs.insert(key.to_string(), ptr);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tgetent(_bp: *mut c_char, name: *const c_char) -> c_int {
    let term_name = if name.is_null() {
        "dumb"
    } else {
        // SAFETY: Caller provides NUL-terminated terminal name.
        unsafe { CStr::from_ptr(name) }.to_str().unwrap_or("dumb")
    };
    let entry = load_terminfo(term_name);
    if let Ok(mut guard) = STATE.lock() {
        guard.active = entry;
        guard.cached_strs.clear();
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tgetflag(id: *const c_char) -> c_int {
    if id.is_null() {
        return 0;
    }
    // SAFETY: Caller provides NUL-terminated 2-char termcap id.
    let cap = unsafe { CStr::from_ptr(id) }.to_str().unwrap_or("");
    STATE
        .lock()
        .map(|g| g.active.get_flag_cap(cap))
        .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tgetnum(id: *const c_char) -> c_int {
    if id.is_null() {
        return -1;
    }
    // SAFETY: Caller provides NUL-terminated 2-char termcap id.
    let cap = unsafe { CStr::from_ptr(id) }.to_str().unwrap_or("");
    STATE
        .lock()
        .map(|g| g.active.get_num_cap(cap))
        .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tgetstr(id: *const c_char, _area: *mut *mut c_char) -> *mut c_char {
    if id.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller provides NUL-terminated 2-char termcap id.
    let cap = unsafe { CStr::from_ptr(id) }.to_str().unwrap_or("");
    let Ok(mut guard) = STATE.lock() else {
        return core::ptr::null_mut();
    };
    let Some(val) = guard.active.get_str_cap(cap).map(str::to_string) else {
        return core::ptr::null_mut();
    };
    let key = format!("tc:{cap}:{val}");
    intern_cap_ptr(&mut guard, &key, &val)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tigetflag(id: *const c_char) -> c_int {
    if id.is_null() {
        return -1;
    }
    // SAFETY: Caller provides NUL-terminated terminfo flag name.
    let cap = unsafe { CStr::from_ptr(id) }.to_str().unwrap_or("");
    STATE
        .lock()
        .map(|g| if g.active.bools.get(cap).copied().unwrap_or(false) { 1 } else { 0 })
        .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tigetstr(id: *const c_char) -> *mut c_char {
    if id.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller provides NUL-terminated terminfo capability name.
    let cap = unsafe { CStr::from_ptr(id) }.to_str().unwrap_or("");
    let Ok(mut guard) = STATE.lock() else {
        return core::ptr::null_mut();
    };
    let Some(val) = guard.active.strs.get(cap).cloned() else {
        return core::ptr::null_mut();
    };
    let key = format!("ti:{cap}:{val}");
    intern_cap_ptr(&mut guard, &key, &val)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_terminfo_tparm(
    template: *const c_char,
    arg1: c_int,
    arg2: c_int,
    arg3: c_int,
    arg4: c_int,
) -> *mut c_char {
    if template.is_null() {
        return c"".as_ptr().cast_mut();
    }
    // SAFETY: Caller provides NUL-terminated terminfo format string.
    let tmpl = unsafe { CStr::from_ptr(template) }
        .to_string_lossy()
        .into_owned();
    let rendered = evaluate_tparm(&tmpl, [arg1, arg2, arg3, arg4]);
    let cstr = CString::new(rendered).unwrap_or_default();
    let ptr = cstr.as_ptr().cast_mut();
    if let Ok(mut slot) = LAST_TPARM.lock() {
        *slot = Some(cstr);
    }
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tgoto(cm: *const c_char, destcol: c_int, destline: c_int) -> *mut c_char {
    if cm.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller provides NUL-terminated cursor motion capability string.
    let tmpl = unsafe { CStr::from_ptr(cm) }.to_string_lossy().into_owned();
    let rendered = evaluate_tparm(&tmpl, [destline, destcol, 0, 0]);
    let cstr = CString::new(rendered).unwrap_or_default();
    let ptr = cstr.as_ptr().cast_mut();
    if let Ok(mut slot) = LAST_TGOTO.lock() {
        *slot = Some(cstr);
    }
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn tputs(
    str_: *const c_char,
    _affcnt: c_int,
    putc_fn: Option<unsafe extern "C" fn(c_int) -> c_int>,
) {
    if str_.is_null() {
        return;
    }
    let Some(outc) = putc_fn else {
        return;
    };
    // SAFETY: Caller provides valid NUL-terminated terminal control string and output callback.
    let bytes = unsafe { CStr::from_ptr(str_) }.to_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'<' {
            if let Some(rel_end) = bytes[i + 2..].iter().position(|&b| b == b'>') {
                i = i + 2 + rel_end + 1;
                continue;
            }
        }
        // SAFETY: Output callback takes single byte promoted to `c_int`.
        unsafe { outc(bytes[i] as c_int) };
        i += 1;
    }
}

pub fn anchor() {
    let _ = (
        tgetent as *const (),
        tgetflag as *const (),
        tgetnum as *const (),
        tgetstr as *const (),
        tgoto as *const (),
        tputs as *const (),
        tigetflag as *const (),
        tigetstr as *const (),
        femacs_terminfo_tparm as *const (),
        &PC as *const _ as *const (),
        &BC as *const _ as *const (),
        &UP as *const _ as *const (),
    );
}
