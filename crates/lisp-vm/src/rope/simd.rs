//! NEON / AVX2 SIMD text scanning primitives for `RopeText` chunks and search (`C14`).
//!
//! Zero external dependencies: uses `core::arch::aarch64` NEON intrinsics on Apple Silicon / AArch64,
//! runtime-detected AVX2 on `x86_64`, and a portable fallback elsewhere.

use super::tree::TextSummary;

#[cfg(target_arch = "aarch64")]
use core::arch::aarch64::*;
#[cfg(target_arch = "x86_64")]
use core::arch::x86_64::*;

/// Return active SIMD backend identifier for diagnostics.
pub fn active_simd_backend() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "neon"
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            "avx2"
        } else {
            "scalar"
        }
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        "scalar"
    }
}

/// Count occurrences of `b'\n'` in `bytes`.
#[inline]
pub fn simd_count_newlines(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON (`asimd`) is baseline and guaranteed present on all AArch64 targets;
        // pointer arithmetic strictly stays within `bytes[..len]`.
        return unsafe { neon_count_byte(bytes, b'\n') };
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: Guarded by runtime `avx2` feature detection; reads stay in `bytes`.
            return unsafe { avx2_count_byte(bytes, b'\n') };
        }
    }
    #[allow(unreachable_code)]
    bytes.iter().filter(|&&b| b == b'\n').count()
}

/// Count Emacs character heads in `bytes` (`(b & 0xC0) != 0x80`), matching `CHAR_HEAD_P`.
#[inline]
pub fn simd_count_chars_multibyte(bytes: &[u8]) -> usize {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON (`asimd`) is baseline on AArch64; loads remain strictly within `bytes`.
        return unsafe { neon_count_char_heads(bytes) };
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: Guarded by runtime `avx2` feature detection; reads stay in `bytes`.
            return unsafe { avx2_count_char_heads(bytes) };
        }
    }
    #[allow(unreachable_code)]
    bytes.iter().filter(|&&b| (b & 0xC0) != 0x80).count()
}

/// Find the first offset of `needle` in `haystack`.
#[inline]
pub fn simd_find_byte_forward(haystack: &[u8], needle: u8) -> Option<usize> {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on AArch64; loads stay strictly within `haystack`.
        return unsafe { neon_find_byte_forward(haystack, needle) };
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: Guarded by runtime `avx2` detection; reads stay in `haystack`.
            return unsafe { avx2_find_byte_forward(haystack, needle) };
        }
    }
    #[allow(unreachable_code)]
    haystack.iter().position(|&b| b == needle)
}

/// Find the last offset of `needle` in `haystack`.
#[inline]
pub fn simd_find_byte_backward(haystack: &[u8], needle: u8) -> Option<usize> {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on AArch64; loads stay strictly within `haystack`.
        return unsafe { neon_find_byte_backward(haystack, needle) };
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: Guarded by runtime `avx2` detection; reads stay in `haystack`.
            return unsafe { avx2_find_byte_backward(haystack, needle) };
        }
    }
    #[allow(unreachable_code)]
    haystack.iter().rposition(|&b| b == needle)
}

/// SIMD-accelerated forward literal byte subslice search.
#[inline]
pub fn simd_find_subslice_forward(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let nlen = needle.len();
    if nlen == 0 {
        return Some(0);
    }
    if haystack.len() < nlen {
        return None;
    }
    if nlen == 1 {
        return simd_find_byte_forward(haystack, needle[0]);
    }
    let first = needle[0];
    let last = needle[nlen - 1];
    let max_start = haystack.len() - nlen;

    #[cfg(target_arch = "aarch64")]
    if max_start >= 16 {
        // SAFETY: NEON is baseline on AArch64; `i + nlen <= haystack.len()` is preserved.
        return unsafe { neon_find_subslice_forward(haystack, needle) };
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    if max_start >= 32 && std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: Guarded by runtime `avx2` check; `i + nlen <= haystack.len()` is preserved.
        return unsafe { avx2_find_subslice_forward(haystack, needle) };
    }

    let mut pos = 0;
    while pos <= max_start {
        let Some(rel) = simd_find_byte_forward(&haystack[pos..=max_start], first) else {
            return None;
        };
        let idx = pos + rel;
        if haystack[idx + nlen - 1] == last && &haystack[idx..idx + nlen] == needle {
            return Some(idx);
        }
        pos = idx + 1;
    }
    None
}

/// SIMD-accelerated backward literal byte subslice search.
#[inline]
pub fn simd_find_subslice_backward(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let nlen = needle.len();
    if nlen == 0 {
        return Some(haystack.len());
    }
    if haystack.len() < nlen {
        return None;
    }
    if nlen == 1 {
        return simd_find_byte_backward(haystack, needle[0]);
    }
    let first = needle[0];
    let last = needle[nlen - 1];
    let mut end = haystack.len() - nlen + 1;
    while end > 0 {
        let Some(idx) = simd_find_byte_backward(&haystack[..end], first) else {
            return None;
        };
        if haystack[idx + nlen - 1] == last && &haystack[idx..idx + nlen] == needle {
            return Some(idx);
        }
        end = idx;
    }
    None
}

/// Compute `TextSummary` for one Rope leaf chunk using SIMD fast paths for pure-ASCII chunks.
pub fn simd_summarize_chunk(bytes: &[u8], multibyte: bool) -> TextSummary {
    let len = bytes.len();
    if len == 0 {
        return TextSummary::ZERO;
    }

    if !multibyte {
        let (lines, first_line_bytes, max_line_bytes, last_line_bytes) =
            summarize_lines(bytes);
        return TextSummary {
            bytes: len,
            chars: len,
            lines,
            utf16: len,
            max_line_bytes,
            first_line_bytes,
            last_line_bytes,
        };
    }

    // Fast path: check if entire chunk is pure ASCII (`(b & 0x80) == 0`).
    if is_all_ascii(bytes) {
        let (lines, first_line_bytes, max_line_bytes, last_line_bytes) =
            summarize_lines(bytes);
        return TextSummary {
            bytes: len,
            chars: len,
            lines,
            utf16: len,
            max_line_bytes,
            first_line_bytes,
            last_line_bytes,
        };
    }

    let chars = simd_count_chars_multibyte(bytes);
    let (lines, first_line_bytes, max_line_bytes, last_line_bytes) = summarize_lines(bytes);
    let utf16 = count_utf16_units_multibyte(bytes);
    TextSummary {
        bytes: len,
        chars,
        lines,
        utf16,
        max_line_bytes,
        first_line_bytes,
        last_line_bytes,
    }
}

#[inline]
fn is_all_ascii(bytes: &[u8]) -> bool {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is baseline on AArch64; loads remain strictly within `bytes`.
        return unsafe { neon_is_all_ascii(bytes) };
    }
    #[cfg(all(not(target_arch = "aarch64"), target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: Guarded by runtime `avx2` detection; reads stay in `bytes`.
            return unsafe { avx2_is_all_ascii(bytes) };
        }
    }
    #[allow(unreachable_code)]
    bytes.iter().all(|&b| b < 0x80)
}

#[inline]
fn summarize_lines(bytes: &[u8]) -> (usize, usize, usize, usize) {
    let mut lines = 0usize;
    let mut first_line_bytes = bytes.len();
    let mut max_line_bytes = 0usize;
    let mut cur_start = 0usize;
    while cur_start <= bytes.len() {
        if cur_start == bytes.len() {
            break;
        }
        if let Some(rel) = simd_find_byte_forward(&bytes[cur_start..], b'\n') {
            if lines == 0 {
                first_line_bytes = rel;
            }
            if rel > max_line_bytes {
                max_line_bytes = rel;
            }
            lines += 1;
            cur_start += rel + 1;
        } else {
            let tail = bytes.len() - cur_start;
            if tail > max_line_bytes {
                max_line_bytes = tail;
            }
            if lines == 0 {
                first_line_bytes = tail;
            }
            return (lines, first_line_bytes, max_line_bytes, tail);
        }
    }
    (lines, first_line_bytes, max_line_bytes, 0)
}

#[inline]
fn count_utf16_units_multibyte(bytes: &[u8]) -> usize {
    // Each valid Emacs char starts at a byte `(b & 0xC0) != 0x80`.
    // 4-byte non-BMP Unicode scalars `U+10000..=U+10FFFF` have lead byte `0xF0..=0xF4`
    // and valid continuation bytes following them (`surrogate pair = 2 UTF-16 code units`).
    // All other chars (1..3 bytes UTF-8, raw 8-bit `0xC0..=0xC1`, or extended `0xF8..`) take 1 code unit.
    let mut units = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if (b & 0x80) == 0 {
            units += 1;
            i += 1;
        } else if (b & 0xC0) == 0x80 {
            // Stray continuation byte (should not happen at chunk starts)
            i += 1;
        } else if (0xF0..=0xF4).contains(&b) {
            // Count continuation bytes to distinguish 4-byte UTF-8 astral vs 5-byte extended
            let mut clen = 1usize;
            while i + clen < bytes.len() && (bytes[i + clen] & 0xC0) == 0x80 {
                clen += 1;
            }
            units += if clen == 4 { 2 } else { 1 };
            i += clen;
        } else {
            units += 1;
            i += 1;
        }
    }
    units
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn neon_is_all_ascii(bytes: &[u8]) -> bool {
    let mut ptr = bytes.as_ptr();
    let len = bytes.len();
    let end = ptr.wrapping_add(len);
    // SAFETY: Caller passes valid `bytes`; loop bounds guarantee 16-byte reads sit inside `bytes`.
    unsafe {
        let high = vdupq_n_u8(0x80);
        let mut acc = vdupq_n_u8(0);
        while ptr.add(16) <= end {
            let chunk = vld1q_u8(ptr);
            acc = vorrq_u8(acc, vandq_u8(chunk, high));
            ptr = ptr.add(16);
        }
        if vmaxvq_u8(acc) != 0 {
            return false;
        }
        while ptr < end {
            if *ptr >= 0x80 {
                return false;
            }
            ptr = ptr.add(1);
        }
    }
    true
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn neon_count_byte(bytes: &[u8], needle: u8) -> usize {
    let mut ptr = bytes.as_ptr();
    let len = bytes.len();
    let end = ptr.wrapping_add(len);
    let mut total = 0usize;
    // SAFETY: Caller passes valid `bytes`; loop bounds guarantee 16-byte loads sit inside `bytes`.
    unsafe {
        let target = vdupq_n_u8(needle);
        let ones = vdupq_n_u8(1);
        // Accumulate matches in 16-byte lanes up to 240 steps to avoid u8 lane overflow.
        while ptr.add(16) <= end {
            let mut acc = vdupq_n_u8(0);
            let mut batch = 0usize;
            while batch < 240 && ptr.add(16) <= end {
                let v = vld1q_u8(ptr);
                let cmp = vceqq_u8(v, target);
                acc = vaddq_u8(acc, vandq_u8(cmp, ones));
                ptr = ptr.add(16);
                batch += 1;
            }
            total += vaddlvq_u8(acc) as usize;
        }
        while ptr < end {
            if *ptr == needle {
                total += 1;
            }
            ptr = ptr.add(1);
        }
    }
    total
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn neon_count_char_heads(bytes: &[u8]) -> usize {
    let mut ptr = bytes.as_ptr();
    let len = bytes.len();
    let end = ptr.wrapping_add(len);
    let mut continuations = 0usize;
    // SAFETY: Caller passes valid `bytes`; loop bounds guarantee 16-byte loads sit inside `bytes`.
    unsafe {
        let mask = vdupq_n_u8(0xC0);
        let cont = vdupq_n_u8(0x80);
        let ones = vdupq_n_u8(1);
        while ptr.add(16) <= end {
            let mut acc = vdupq_n_u8(0);
            let mut batch = 0usize;
            while batch < 240 && ptr.add(16) <= end {
                let v = vld1q_u8(ptr);
                let masked = vandq_u8(v, mask);
                let is_cont = vceqq_u8(masked, cont);
                acc = vaddq_u8(acc, vandq_u8(is_cont, ones));
                ptr = ptr.add(16);
                batch += 1;
            }
            continuations += vaddlvq_u8(acc) as usize;
        }
        while ptr < end {
            if (*ptr & 0xC0) == 0x80 {
                continuations += 1;
            }
            ptr = ptr.add(1);
        }
    }
    len - continuations
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn neon_find_byte_forward(bytes: &[u8], needle: u8) -> Option<usize> {
    let base = bytes.as_ptr();
    let mut ptr = base;
    let end = base.wrapping_add(bytes.len());
    // SAFETY: Caller passes valid `bytes`; loop bounds guarantee 16-byte loads sit inside `bytes`.
    unsafe {
        let target = vdupq_n_u8(needle);
        while ptr.add(16) <= end {
            let cmp = vceqq_u8(vld1q_u8(ptr), target);
            if vmaxvq_u8(cmp) != 0 {
                let mut lane_buf = [0u8; 16];
                vst1q_u8(lane_buf.as_mut_ptr(), cmp);
                for (j, &m) in lane_buf.iter().enumerate() {
                    if m != 0 {
                        return Some(ptr.offset_from(base) as usize + j);
                    }
                }
            }
            ptr = ptr.add(16);
        }
        while ptr < end {
            if *ptr == needle {
                return Some(ptr.offset_from(base) as usize);
            }
            ptr = ptr.add(1);
        }
    }
    None
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn neon_find_byte_backward(bytes: &[u8], needle: u8) -> Option<usize> {
    let base = bytes.as_ptr();
    let mut ptr = base.wrapping_add(bytes.len());
    // SAFETY: Caller passes valid `bytes`; downward stepping stays in `[base, base+len]`.
    unsafe {
        let target = vdupq_n_u8(needle);
        while ptr.offset_from(base) >= 16 {
            let block = ptr.sub(16);
            let cmp = vceqq_u8(vld1q_u8(block), target);
            if vmaxvq_u8(cmp) != 0 {
                let mut lane_buf = [0u8; 16];
                vst1q_u8(lane_buf.as_mut_ptr(), cmp);
                let base_off = block.offset_from(base) as usize;
                for j in (0..16).rev() {
                    if lane_buf[j] != 0 {
                        return Some(base_off + j);
                    }
                }
            }
            ptr = block;
        }
        while ptr > base {
            ptr = ptr.sub(1);
            if *ptr == needle {
                return Some(ptr.offset_from(base) as usize);
            }
        }
    }
    None
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn neon_find_subslice_forward(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let nlen = needle.len();
    let max_start = haystack.len() - nlen;
    let first = needle[0];
    let last = needle[nlen - 1];
    let base = haystack.as_ptr();
    let mut pos = 0usize;

    // SAFETY: Caller verified `max_start >= 16` and `nlen >= 2`; reads stay within `haystack`.
    unsafe {
        let vfirst = vdupq_n_u8(first);
        let vlast = vdupq_n_u8(last);
        while pos + 16 <= max_start + 1 {
            let a = vld1q_u8(base.add(pos));
            let b = vld1q_u8(base.add(pos + nlen - 1));
            let cmp = vandq_u8(vceqq_u8(a, vfirst), vceqq_u8(b, vlast));
            if vmaxvq_u8(cmp) != 0 {
                let mut mask_bytes = [0u8; 16];
                vst1q_u8(mask_bytes.as_mut_ptr(), cmp);
                for (j, &m) in mask_bytes.iter().enumerate() {
                    if m != 0 {
                        let cand = pos + j;
                        if &haystack[cand..cand + nlen] == needle {
                            return Some(cand);
                        }
                    }
                }
            }
            pos += 16;
        }
    }

    while pos <= max_start {
        if haystack[pos] == first
            && haystack[pos + nlen - 1] == last
            && &haystack[pos..pos + nlen] == needle
        {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2_is_all_ascii(bytes: &[u8]) -> bool {
    let mut ptr = bytes.as_ptr();
    let end = ptr.wrapping_add(bytes.len());
    // SAFETY: Caller verified AVX2 support; loop bounds keep 32-byte unaligned loads in `bytes`.
    unsafe {
        while ptr.add(32) <= end {
            let v = _mm256_loadu_si256(ptr as *const __m256i);
            if _mm256_movemask_epi8(v) != 0 {
                return false;
            }
            ptr = ptr.add(32);
        }
        while ptr < end {
            if *ptr >= 0x80 {
                return false;
            }
            ptr = ptr.add(1);
        }
    }
    true
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2_count_byte(bytes: &[u8], needle: u8) -> usize {
    let mut ptr = bytes.as_ptr();
    let end = ptr.wrapping_add(bytes.len());
    let mut total = 0usize;
    // SAFETY: Caller verified AVX2 support; loop bounds keep 32-byte unaligned loads in `bytes`.
    unsafe {
        let target = _mm256_set1_epi8(needle as i8);
        while ptr.add(32) <= end {
            let v = _mm256_loadu_si256(ptr as *const __m256i);
            let mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, target)) as u32;
            total += mask.count_ones() as usize;
            ptr = ptr.add(32);
        }
        while ptr < end {
            if *ptr == needle {
                total += 1;
            }
            ptr = ptr.add(1);
        }
    }
    total
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2_count_char_heads(bytes: &[u8]) -> usize {
    let mut ptr = bytes.as_ptr();
    let end = ptr.wrapping_add(bytes.len());
    let mut continuations = 0usize;
    // SAFETY: Caller verified AVX2 support; loop bounds keep 32-byte unaligned loads in `bytes`.
    unsafe {
        let mask_c0 = _mm256_set1_epi8(0xC0u8 as i8);
        let eq_80 = _mm256_set1_epi8(0x80u8 as i8);
        while ptr.add(32) <= end {
            let v = _mm256_loadu_si256(ptr as *const __m256i);
            let cmp = _mm256_cmpeq_epi8(_mm256_and_si256(v, mask_c0), eq_80);
            let m = _mm256_movemask_epi8(cmp) as u32;
            continuations += m.count_ones() as usize;
            ptr = ptr.add(32);
        }
        while ptr < end {
            if (*ptr & 0xC0) == 0x80 {
                continuations += 1;
            }
            ptr = ptr.add(1);
        }
    }
    bytes.len() - continuations
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2_find_byte_forward(bytes: &[u8], needle: u8) -> Option<usize> {
    let base = bytes.as_ptr();
    let mut ptr = base;
    let end = base.wrapping_add(bytes.len());
    // SAFETY: Caller verified AVX2 support; loop bounds keep 32-byte unaligned loads in `bytes`.
    unsafe {
        let target = _mm256_set1_epi8(needle as i8);
        while ptr.add(32) <= end {
            let v = _mm256_loadu_si256(ptr as *const __m256i);
            let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, target)) as u32;
            if m != 0 {
                return Some(ptr.offset_from(base) as usize + m.trailing_zeros() as usize);
            }
            ptr = ptr.add(32);
        }
        while ptr < end {
            if *ptr == needle {
                return Some(ptr.offset_from(base) as usize);
            }
            ptr = ptr.add(1);
        }
    }
    None
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2_find_byte_backward(bytes: &[u8], needle: u8) -> Option<usize> {
    let base = bytes.as_ptr();
    let mut ptr = base.wrapping_add(bytes.len());
    // SAFETY: Caller verified AVX2 support; downward loop keeps 32-byte reads within `bytes`.
    unsafe {
        let target = _mm256_set1_epi8(needle as i8);
        while ptr.offset_from(base) >= 32 {
            let block = ptr.sub(32);
            let v = _mm256_loadu_si256(block as *const __m256i);
            let m = _mm256_movemask_epi8(_mm256_cmpeq_epi8(v, target)) as u32;
            if m != 0 {
                let bit = 31 - m.leading_zeros() as usize;
                return Some(block.offset_from(base) as usize + bit);
            }
            ptr = block;
        }
        while ptr > base {
            ptr = ptr.sub(1);
            if *ptr == needle {
                return Some(ptr.offset_from(base) as usize);
            }
        }
    }
    None
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2_find_subslice_forward(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let nlen = needle.len();
    let max_start = haystack.len() - nlen;
    let first = needle[0];
    let last = needle[nlen - 1];
    let base = haystack.as_ptr();
    let mut pos = 0usize;

    // SAFETY: Caller verified AVX2 support and `max_start >= 32`; reads stay inside `haystack`.
    unsafe {
        let vfirst = _mm256_set1_epi8(first as i8);
        let vlast = _mm256_set1_epi8(last as i8);
        while pos + 32 <= max_start + 1 {
            let a = _mm256_loadu_si256(base.add(pos) as *const __m256i);
            let b = _mm256_loadu_si256(base.add(pos + nlen - 1) as *const __m256i);
            let cmp = _mm256_and_si256(
                _mm256_cmpeq_epi8(a, vfirst),
                _mm256_cmpeq_epi8(b, vlast),
            );
            let mut m = _mm256_movemask_epi8(cmp) as u32;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                let cand = pos + bit;
                if &haystack[cand..cand + nlen] == needle {
                    return Some(cand);
                }
                m &= m - 1;
            }
            pos += 32;
        }
    }

    while pos <= max_start {
        if haystack[pos] == first
            && haystack[pos + nlen - 1] == last
            && &haystack[pos..pos + nlen] == needle
        {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simd_backend_and_lane_boundaries_match_scalar() {
        let backend = active_simd_backend();
        #[cfg(target_arch = "aarch64")]
        assert_eq!(backend, "neon");
        assert!(!backend.is_empty());

        for len in [0usize, 1, 5, 16, 31, 32, 65, 257] {
            let mut buf = Vec::with_capacity(len);
            for i in 0..len {
                buf.push(if i % 7 == 0 { b'\n' } else { b'a' + (i % 26) as u8 });
            }
            let expected_nl = buf.iter().filter(|&&b| b == b'\n').count();
            assert_eq!(simd_count_newlines(&buf), expected_nl);
            assert_eq!(simd_count_chars_multibyte(&buf), len);
            assert_eq!(
                simd_find_byte_forward(&buf, b'\n'),
                buf.iter().position(|&b| b == b'\n')
            );
            assert_eq!(
                simd_find_byte_backward(&buf, b'\n'),
                buf.iter().rposition(|&b| b == b'\n')
            );
        }
    }

    #[test]
    fn simd_subslice_and_multibyte_summary_handle_utf8_and_surrogates() {
        let mut hay = b"prefix-0123456789abcdef-needle-middle-needle-tail-".to_vec();
        hay.extend_from_slice("中文🚀xyz\n".as_bytes());
        assert_eq!(simd_find_subslice_forward(&hay, b"needle"), Some(24));
        assert_eq!(simd_find_subslice_backward(&hay, b"needle"), Some(38));
        assert_eq!(simd_find_subslice_forward(&hay, b"missing"), None);
        assert_eq!(simd_find_subslice_backward(&hay, b"missing"), None);
        assert_eq!(simd_find_subslice_forward(&hay, b""), Some(0));
        assert_eq!(simd_find_subslice_backward(&hay, b""), Some(hay.len()));

        let summary = simd_summarize_chunk(hay.as_slice(), true);
        assert_eq!(summary.bytes, hay.len());
        assert_eq!(summary.lines, 1);
        // "中文" = 2 BMP chars (2 UTF-16), "🚀" = 1 non-BMP char (2 UTF-16); ascii delta = +1 utf16 unit.
        assert_eq!(summary.utf16, summary.chars + 1);
    }
}
