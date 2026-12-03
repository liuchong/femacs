//! C-ABI color-management bridge delegating to `lcms_math` (`C11`).
//!
//! Exports all 7 `cms*` symbols required by `crates/lisp-vm/src/ported/src/lcms.rs`
//! with zero `liblcms2` dylib dependency.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_double, c_int, c_uint, c_void};

use crate::lcms_math::{
    cie2000_delta_e, white_point_from_temp, xyy_to_xyz, CieCam02Model, CieJch, CieLab, CieXyy,
    CieXyz, ViewingConditions,
};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct cmsCIEXYZ {
    pub X: c_double,
    pub Y: c_double,
    pub Z: c_double,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct cmsCIExyY {
    pub x: c_double,
    pub y: c_double,
    pub Y: c_double,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct cmsCIELab {
    pub L: c_double,
    pub a: c_double,
    pub b: c_double,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct cmsJCh {
    pub J: c_double,
    pub C: c_double,
    pub h: c_double,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct cmsViewingConditions {
    pub whitePoint: cmsCIEXYZ,
    pub Yb: c_double,
    pub La: c_double,
    pub surround: c_uint,
    pub D_value: c_double,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsxyY2XYZ(dest: *mut cmsCIEXYZ, source: *const cmsCIExyY) {
    if dest.is_null() || source.is_null() {
        return;
    }
    // SAFETY: Non-null C-ABI pointers to POD structs owned by the caller.
    unsafe {
        let src = *source;
        let out = xyy_to_xyz(CieXyy {
            x: src.x,
            y: src.y,
            cap_y: src.Y,
        });
        *dest = cmsCIEXYZ {
            X: out.x,
            Y: out.y,
            Z: out.z,
        };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsCIE2000DeltaE(
    lab1: *const cmsCIELab,
    lab2: *const cmsCIELab,
    kl: c_double,
    kc: c_double,
    kh: c_double,
) -> c_double {
    if lab1.is_null() || lab2.is_null() {
        return 0.0;
    }
    // SAFETY: Non-null C-ABI pointers to `cmsCIELab` POD structs.
    unsafe {
        let l1 = *lab1;
        let l2 = *lab2;
        cie2000_delta_e(
            CieLab {
                l: l1.L,
                a: l1.a,
                b: l1.b,
            },
            CieLab {
                l: l2.L,
                a: l2.a,
                b: l2.b,
            },
            kl,
            kc,
            kh,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsWhitePointFromTemp(
    white_point: *mut cmsCIExyY,
    temp_k: c_double,
) -> c_int {
    if white_point.is_null() {
        return 0;
    }
    let Some(wp) = white_point_from_temp(temp_k) else {
        return 0;
    };
    // SAFETY: Non-null writable pointer to caller-owned `cmsCIExyY`.
    unsafe {
        *white_point = cmsCIExyY {
            x: wp.x,
            y: wp.y,
            Y: wp.cap_y,
        };
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsCIECAM02Init(
    _context_id: *mut c_void,
    p_vc: *const cmsViewingConditions,
) -> *mut c_void {
    if p_vc.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies initialized `cmsViewingConditions` struct.
    let vc = unsafe { *p_vc };
    let model = Box::new(CieCam02Model::init(ViewingConditions {
        white_point: CieXyz {
            x: vc.whitePoint.X,
            y: vc.whitePoint.Y,
            z: vc.whitePoint.Z,
        },
        yb: vc.Yb,
        la: vc.La,
        surround: vc.surround,
        d_value: vc.D_value,
    }));
    Box::into_raw(model).cast::<c_void>()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsCIECAM02Done(h_model: *mut c_void) {
    if h_model.is_null() {
        return;
    }
    // SAFETY: `h_model` was returned by `cmsCIECAM02Init` and is freed once here.
    unsafe {
        drop(Box::from_raw(h_model.cast::<CieCam02Model>()));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsCIECAM02Forward(
    h_model: *mut c_void,
    p_in: *const cmsCIEXYZ,
    p_out: *mut cmsJCh,
) {
    if h_model.is_null() || p_in.is_null() || p_out.is_null() {
        return;
    }
    // SAFETY: Valid `CieCam02Model` handle paired with caller-owned input/output POD pointers.
    unsafe {
        let model = &*(h_model.cast::<CieCam02Model>());
        let xyz = *p_in;
        let out = model.forward(CieXyz {
            x: xyz.X,
            y: xyz.Y,
            z: xyz.Z,
        });
        *p_out = cmsJCh {
            J: out.j,
            C: out.c,
            h: out.h,
        };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmsCIECAM02Reverse(
    h_model: *mut c_void,
    p_in: *const cmsJCh,
    p_out: *mut cmsCIEXYZ,
) {
    if h_model.is_null() || p_in.is_null() || p_out.is_null() {
        return;
    }
    // SAFETY: Valid `CieCam02Model` handle paired with caller-owned input/output POD pointers.
    unsafe {
        let model = &*(h_model.cast::<CieCam02Model>());
        let jch = *p_in;
        let out = model.reverse(CieJch {
            j: jch.J,
            c: jch.C,
            h: jch.h,
        });
        *p_out = cmsCIEXYZ {
            X: out.x,
            Y: out.y,
            Z: out.z,
        };
    }
}

pub fn anchor() {
    let _ = (
        cmsxyY2XYZ as *const (),
        cmsCIE2000DeltaE as *const (),
        cmsWhitePointFromTemp as *const (),
        cmsCIECAM02Init as *const (),
        cmsCIECAM02Done as *const (),
        cmsCIECAM02Forward as *const (),
        cmsCIECAM02Reverse as *const (),
    );
}
