//! Pure-Rust color management math + `moxcms` ICC transform support (`C11`).
//!
//! Implements IEEE-754 CIE xyY->XYZ, black-body white-point, CIEDE2000, and
//! CIE CAM02 forward/inverse viewing-condition transforms matching `lcms2`
//! precision, plus `moxcms` 8-bit sRGB/DisplayP3 ICC transforms.

#![forbid(unsafe_code)]

use core::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CieXyz {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CieXyy {
    pub x: f64,
    pub y: f64,
    pub cap_y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CieLab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CieJch {
    pub j: f64,
    pub c: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewingConditions {
    pub white_point: CieXyz,
    pub yb: f64,
    pub la: f64,
    pub surround: u32,
    pub d_value: f64,
}

/// Convert CIE xyY to CIE XYZ (`cmsxyY2XYZ`).
pub fn xyy_to_xyz(src: CieXyy) -> CieXyz {
    CieXyz {
        x: (src.x / src.y) * src.cap_y,
        y: src.cap_y,
        z: ((1.0 - src.x - src.y) / src.y) * src.cap_y,
    }
}

/// Compute CIE daylight chromaticity white point (xyY with Y = 1.0) from
/// correlated color temperature in Kelvin `[4000, 25000]` (`cmsWhitePointFromTemp`).
pub fn white_point_from_temp(temp_k: f64) -> Option<CieXyy> {
    if !(4000.0..=25000.0).contains(&temp_k) {
        return None;
    }
    let t = temp_k;
    let x = if t <= 7000.0 {
        -4.6070e9 / (t * t * t) + 2.9678e6 / (t * t) + 0.09911e3 / t + 0.244063
    } else {
        -2.0064e9 / (t * t * t) + 1.9018e6 / (t * t) + 0.24748e3 / t + 0.237040
    };
    let y = -3.000 * x * x + 2.870 * x - 0.275;
    Some(CieXyy { x, y, cap_y: 1.0 })
}

/// Compute CIEDE2000 perceptual color difference (`cmsCIE2000DeltaE`).
pub fn cie2000_delta_e(lab1: CieLab, lab2: CieLab, kl: f64, kc: f64, kh: f64) -> f64 {
    let atan2_deg = |b: f64, a: f64| -> f64 {
        if a == 0.0 && b == 0.0 {
            0.0
        } else {
            let deg = b.atan2(a) * (180.0 / PI);
            if deg < 0.0 {
                deg + 360.0
            } else {
                deg
            }
        }
    };

    let c1 = lab1.a.hypot(lab1.b);
    let c2 = lab2.a.hypot(lab2.b);
    let c_bar = 0.5 * (c1 + c2);
    let c_bar7 = c_bar.powi(7);
    let pow25_7 = 25.0_f64.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + pow25_7)).sqrt());

    let a1p = (1.0 + g) * lab1.a;
    let a2p = (1.0 + g) * lab2.a;
    let c1p = a1p.hypot(lab1.b);
    let c2p = a2p.hypot(lab2.b);

    let h1p = atan2_deg(lab1.b, a1p);
    let h2p = atan2_deg(lab2.b, a2p);

    let dlp = lab2.l - lab1.l;
    let dcp = c2p - c1p;

    let dhp = if c1p * c2p == 0.0 {
        0.0
    } else {
        let diff = h2p - h1p;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };
    let cap_dhp = 2.0 * (c1p * c2p).sqrt() * ((0.5 * dhp) * (PI / 180.0)).sin();

    let lp_bar = 0.5 * (lab1.l + lab2.l);
    let cp_bar = 0.5 * (c1p + c2p);

    let hp_bar = if c1p * c2p == 0.0 {
        h1p + h2p
    } else {
        let sum = h1p + h2p;
        if (h1p - h2p).abs() <= 180.0 {
            0.5 * sum
        } else if sum < 360.0 {
            0.5 * (sum + 360.0)
        } else {
            0.5 * (sum - 360.0)
        }
    };

    let deg_to_rad = PI / 180.0;
    let t = 1.0
        - 0.17 * ((hp_bar - 30.0) * deg_to_rad).cos()
        + 0.24 * ((2.0 * hp_bar) * deg_to_rad).cos()
        + 0.32 * ((3.0 * hp_bar + 6.0) * deg_to_rad).cos()
        - 0.20 * ((4.0 * hp_bar - 63.0) * deg_to_rad).cos();

    let d_theta = 30.0 * (-(((hp_bar - 275.0) / 25.0).powi(2))).exp();
    let cp_bar7 = cp_bar.powi(7);
    let rc = 2.0 * (cp_bar7 / (cp_bar7 + pow25_7)).sqrt();

    let l_term = (lp_bar - 50.0).powi(2);
    let sl = 1.0 + (0.015 * l_term) / (20.0 + l_term).sqrt();
    let sc = 1.0 + 0.045 * cp_bar;
    let sh = 1.0 + 0.015 * cp_bar * t;
    let rt = -(2.0 * d_theta * deg_to_rad).sin() * rc;

    let dl = dlp / (kl * sl);
    let dc = dcp / (kc * sc);
    let dh = cap_dhp / (kh * sh);

    (dl * dl + dc * dc + dh * dh + rt * dc * dh).sqrt()
}

/// Precomputed CIE CAM02 model matching LittleCMS2 `cmsCIECAM02Init`.
#[derive(Debug, Clone)]
pub struct CieCam02Model {
    #[allow(dead_code)]
    f: f64,
    c: f64,
    nc: f64,
    d_rgb: [f64; 3],
    n: f64,
    z: f64,
    nbb: f64,
    ncb: f64,
    fl: f64,
    aw: f64,
}

const D_CALCULATE: f64 = -1.0;

#[inline]
fn xyz_to_cat02(xyz: [f64; 3]) -> [f64; 3] {
    [
        0.7328 * xyz[0] + 0.4296 * xyz[1] - 0.1624 * xyz[2],
        -0.7036 * xyz[0] + 1.6975 * xyz[1] + 0.0061 * xyz[2],
        0.0030 * xyz[0] + 0.0136 * xyz[1] + 0.9834 * xyz[2],
    ]
}

#[inline]
fn cat02_to_xyz(rgb: [f64; 3]) -> [f64; 3] {
    [
        1.096124 * rgb[0] - 0.278869 * rgb[1] + 0.182745 * rgb[2],
        0.454369 * rgb[0] + 0.473533 * rgb[1] + 0.072098 * rgb[2],
        -0.009628 * rgb[0] - 0.005698 * rgb[1] + 1.015326 * rgb[2],
    ]
}

#[inline]
fn cat02_to_hpe(rgb: [f64; 3]) -> [f64; 3] {
    [
        0.7409792 * rgb[0] + 0.2180250 * rgb[1] + 0.0410058 * rgb[2],
        0.2853532 * rgb[0] + 0.6242014 * rgb[1] + 0.0904454 * rgb[2],
        -0.0096280 * rgb[0] - 0.0056980 * rgb[1] + 1.0153260 * rgb[2],
    ]
}

#[inline]
fn hpe_to_xyz(rgb_p: [f64; 3]) -> [f64; 3] {
    [
        1.910197 * rgb_p[0] - 1.112124 * rgb_p[1] + 0.201908 * rgb_p[2],
        0.370950 * rgb_p[0] + 0.629054 * rgb_p[1] - 0.000008 * rgb_p[2],
        0.000000 * rgb_p[0] + 0.000000 * rgb_p[1] + 1.000000 * rgb_p[2],
    ]
}

#[inline]
fn nonlinear_adaptation(c: f64, fl: f64) -> f64 {
    if c < 0.0 {
        let p = ((-fl * c) / 100.0).powf(0.42);
        0.1 - 400.0 * p / (27.13 + p)
    } else {
        let p = ((fl * c) / 100.0).powf(0.42);
        400.0 * p / (27.13 + p) + 0.1
    }
}

#[inline]
fn inv_nonlinear_adaptation(ca: f64, fl: f64) -> f64 {
    let c = ca - 0.1;
    let abs_c = c.abs();
    let sign = if c < 0.0 { -1.0 } else { 1.0 };
    if abs_c >= 400.0 {
        // Clamp extreme values safely without division by zero.
        return sign * 1e6;
    }
    let base = (27.13 * abs_c) / (400.0 - abs_c);
    sign * (100.0 / fl) * base.powf(1.0 / 0.42)
}

impl CieCam02Model {
    pub fn init(vc: ViewingConditions) -> Self {
        let (f, c, nc) = match vc.surround {
            1 => (1.0, 0.69, 1.0),    // AVG_SURROUND
            2 => (0.9, 0.59, 0.9),    // DIM_SURROUND
            3 => (0.8, 0.525, 0.8),   // DARK_SURROUND
            4 => (0.8, 0.41, 0.8),    // CUTSHEET_SURROUND (LittleCMS2 mapping)
            _ => (1.0, 0.69, 1.0),
        };
        let d = if (vc.d_value - D_CALCULATE).abs() < 1e-12 {
            let calc = f * (1.0 - (1.0 / 3.6) * ((-vc.la - 42.0) / 92.0).exp());
            calc.clamp(0.0, 1.0)
        } else {
            vc.d_value
        };

        let wp = [vc.white_point.x, vc.white_point.y, vc.white_point.z];
        let rgb_w = xyz_to_cat02(wp);

        let n = vc.yb / wp[1];
        let z = 1.48 + n.sqrt();
        let nbb = 0.725 * n.powf(-0.2);
        let ncb = nbb;

        let k = 1.0 / (5.0 * vc.la + 1.0);
        let k4 = k * k * k * k;
        let fl = 0.2 * k4 * (5.0 * vc.la) + 0.1 * (1.0 - k4) * (1.0 - k4) * (5.0 * vc.la).cbrt();

        let d_rgb = [
            d * (wp[1] / rgb_w[0]) + 1.0 - d,
            d * (wp[1] / rgb_w[1]) + 1.0 - d,
            d * (wp[1] / rgb_w[2]) + 1.0 - d,
        ];

        let rgb_cw = [
            rgb_w[0] * d_rgb[0],
            rgb_w[1] * d_rgb[1],
            rgb_w[2] * d_rgb[2],
        ];
        let rgb_pw = cat02_to_hpe(rgb_cw);
        let rgb_aw = [
            nonlinear_adaptation(rgb_pw[0], fl),
            nonlinear_adaptation(rgb_pw[1], fl),
            nonlinear_adaptation(rgb_pw[2], fl),
        ];

        let aw = (2.0 * rgb_aw[0] + rgb_aw[1] + 0.05 * rgb_aw[2] - 0.305) * nbb;

        Self {
            f,
            c,
            nc,
            d_rgb,
            n,
            z,
            nbb,
            ncb,
            fl,
            aw,
        }
    }

    pub fn forward(&self, xyz: CieXyz) -> CieJch {
        let rgb = xyz_to_cat02([xyz.x, xyz.y, xyz.z]);
        let rgb_c = [
            rgb[0] * self.d_rgb[0],
            rgb[1] * self.d_rgb[1],
            rgb[2] * self.d_rgb[2],
        ];
        let rgb_p = cat02_to_hpe(rgb_c);
        let rgb_a = [
            nonlinear_adaptation(rgb_p[0], self.fl),
            nonlinear_adaptation(rgb_p[1], self.fl),
            nonlinear_adaptation(rgb_p[2], self.fl),
        ];

        let a = rgb_a[0] - (12.0 * rgb_a[1]) / 11.0 + rgb_a[2] / 11.0;
        let b = (rgb_a[0] + rgb_a[1] - 2.0 * rgb_a[2]) / 9.0;

        let mut h = b.atan2(a) * (180.0 / PI);
        if h < 0.0 {
            h += 360.0;
        }
        let h_rad = h * (PI / 180.0);

        let ac = (2.0 * rgb_a[0] + rgb_a[1] + 0.05 * rgb_a[2] - 0.305) * self.nbb;
        let j = 100.0 * (ac / self.aw).powf(self.c * self.z);

        let et = 0.25 * ((h_rad + 2.0).cos() + 3.8);
        let t_num = (50000.0 / 13.0) * self.nc * self.ncb * et * a.hypot(b);
        let t_den = rgb_a[0] + rgb_a[1] + (21.0 / 20.0) * rgb_a[2];
        let t = if t_den == 0.0 { 0.0 } else { t_num / t_den };

        let c_val = t.powf(0.9) * (j / 100.0).sqrt() * (1.64 - 0.29_f64.powf(self.n)).powf(0.73);

        CieJch { j, c: c_val, h }
    }

    pub fn reverse(&self, jch: CieJch) -> CieXyz {
        let h_rad = jch.h * (PI / 180.0);
        let t = if jch.j == 0.0 || jch.c == 0.0 {
            0.0
        } else {
            let denom = (jch.j / 100.0).sqrt() * (1.64 - 0.29_f64.powf(self.n)).powf(0.73);
            (jch.c / denom).powf(1.0 / 0.9)
        };

        let et = 0.25 * ((h_rad + 2.0).cos() + 3.8);
        let ac = self.aw * (jch.j / 100.0).powf(1.0 / (self.c * self.z));

        let p1 = (50000.0 / 13.0) * self.nc * self.ncb * et / t;
        let p2 = ac / self.nbb + 0.305;
        let p3 = 21.0 / 20.0;

        let (a, b) = if t == 0.0 {
            (0.0, 0.0)
        } else if h_rad.sin().abs() >= h_rad.cos().abs() {
            let p4 = p1 / h_rad.sin();
            let b_val = (p2 * (2.0 + p3) * (460.0 / 1403.0))
                / (p4 + (2.0 + p3) * (220.0 / 1403.0) * (h_rad.cos() / h_rad.sin())
                    - (27.0 / 1403.0)
                    + p3 * (6300.0 / 1403.0));
            let a_val = b_val * (h_rad.cos() / h_rad.sin());
            (a_val, b_val)
        } else {
            let p5 = p1 / h_rad.cos();
            let a_val = (p2 * (2.0 + p3) * (460.0 / 1403.0))
                / (p5 + (2.0 + p3) * (220.0 / 1403.0)
                    - ((27.0 / 1403.0) - p3 * (6300.0 / 1403.0)) * (h_rad.sin() / h_rad.cos()));
            let b_val = a_val * (h_rad.sin() / h_rad.cos());
            (a_val, b_val)
        };

        let rgb_a = [
            (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0,
            (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0,
            (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0,
        ];

        let rgb_p = [
            inv_nonlinear_adaptation(rgb_a[0], self.fl),
            inv_nonlinear_adaptation(rgb_a[1], self.fl),
            inv_nonlinear_adaptation(rgb_a[2], self.fl),
        ];

        let xyz_t = hpe_to_xyz(rgb_p);
        let rgb_c = xyz_to_cat02(xyz_t);
        let rgb = [
            rgb_c[0] / self.d_rgb[0],
            rgb_c[1] / self.d_rgb[1],
            rgb_c[2] / self.d_rgb[2],
        ];
        let xyz = cat02_to_xyz(rgb);

        CieXyz {
            x: xyz[0],
            y: xyz[1],
            z: xyz[2],
        }
    }
}

/// Transform 8-bit RGB pixels from sRGB to Display P3 using pure-Rust `moxcms`.
pub fn transform_srgb8_to_display_p3(src_rgb: &[u8], dst_rgb: &mut [u8]) -> Result<(), String> {
    if src_rgb.len() != dst_rgb.len() || src_rgb.len() % 3 != 0 {
        return Err("sRGB->P3 buffer length mismatch".to_string());
    }
    let src = moxcms::ColorProfile::new_srgb();
    let dst = moxcms::ColorProfile::new_display_p3();
    let tx = src
        .create_transform_8bit(
            moxcms::Layout::Rgb,
            &dst,
            moxcms::Layout::Rgb,
            moxcms::TransformOptions::default(),
        )
        .map_err(|e| format!("moxcms transform failed: {e:?}"))?;
    tx.transform(src_rgb, dst_rgb)
        .map_err(|e| format!("moxcms transform execution failed: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_math_and_srgb_to_p3() {
        let wp = white_point_from_temp(6504.0).expect("D65 temp");
        let xyz = xyy_to_xyz(CieXyy { x: wp.x, y: wp.y, cap_y: 1.0 });
        assert!((xyz.y - 1.0).abs() < 1e-6);

        let same = cie2000_delta_e(CieLab { l: 50.0, a: 10.0, b: -20.0 }, CieLab { l: 50.0, a: 10.0, b: -20.0 }, 1.0, 1.0, 1.0);
        assert!(same.abs() < 1e-9);
        let diff = cie2000_delta_e(CieLab { l: 50.0, a: 0.0, b: 0.0 }, CieLab { l: 60.0, a: 0.0, b: 0.0 }, 1.0, 1.0, 1.0);
        assert!(diff > 5.0);

        let vc = ViewingConditions {
            white_point: CieXyz { x: 95.047, y: 100.0, z: 108.883 },
            yb: 20.0,
            la: 63.66,
            surround: 1,
            d_value: -1.0,
        };
        let model = CieCam02Model::init(vc);
        let sample = CieXyz { x: 25.0, y: 30.0, z: 15.0 };
        let jch = model.forward(sample);
        let back = model.reverse(jch);
        assert!((back.x - sample.x).abs() < 0.05);
        assert!((back.y - sample.y).abs() < 0.05);
        assert!((back.z - sample.z).abs() < 0.05);

        let srgb_red = [255u8, 0, 0];
        let mut p3_red = [0u8; 3];
        transform_srgb8_to_display_p3(&srgb_red, &mut p3_red).expect("sRGB->P3");
        // Pure sRGB red is less saturated in Display P3 (green channel rises slightly above 0).
        assert!(p3_red[0] > 200 && p3_red[1] > 0);
        assert!(transform_srgb8_to_display_p3(&[1, 2], &mut [0, 0]).is_err());
    }
}
