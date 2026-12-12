#![forbid(unsafe_code)]
//! Persistent B-tree SumTree Rope (`RopeText`) with `(bytes, chars, lines, utf16, max_line_bytes)`
//! summaries and `O(1)` `Arc` snapshot cloning (`C14`).

use std::sync::Arc;

use super::simd::{
    simd_count_chars_multibyte, simd_count_newlines, simd_find_byte_backward,
    simd_find_byte_forward, simd_find_subslice_backward, simd_find_subslice_forward,
    simd_summarize_chunk,
};

pub const MAX_LEAF_BYTES: usize = 1024;
pub const MIN_LEAF_BYTES: usize = 256;
pub const MAX_CHILDREN: usize = 8;
pub const MIN_CHILDREN: usize = 4;

/// Monoidal text metrics aggregated at every internal and leaf node of `RopeText`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSummary {
    pub bytes: usize,
    pub chars: usize,
    pub lines: usize,
    pub utf16: usize,
    pub max_line_bytes: usize,
    pub first_line_bytes: usize,
    pub last_line_bytes: usize,
}

impl TextSummary {
    pub const ZERO: Self = Self {
        bytes: 0,
        chars: 0,
        lines: 0,
        utf16: 0,
        max_line_bytes: 0,
        first_line_bytes: 0,
        last_line_bytes: 0,
    };

    /// Combine two adjacent child summaries in left-to-right order.
    #[inline]
    pub fn add(self, rhs: Self) -> Self {
        if self.bytes == 0 {
            return rhs;
        }
        if rhs.bytes == 0 {
            return self;
        }
        let joined_mid = self.last_line_bytes + rhs.first_line_bytes;
        let first_line_bytes = if self.lines == 0 {
            joined_mid
        } else {
            self.first_line_bytes
        };
        let last_line_bytes = if rhs.lines == 0 {
            self.last_line_bytes + rhs.last_line_bytes
        } else {
            rhs.last_line_bytes
        };
        let max_line_bytes = self
            .max_line_bytes
            .max(rhs.max_line_bytes)
            .max(joined_mid);
        Self {
            bytes: self.bytes + rhs.bytes,
            chars: self.chars + rhs.chars,
            lines: self.lines + rhs.lines,
            utf16: self.utf16 + rhs.utf16,
            max_line_bytes,
            first_line_bytes,
            last_line_bytes,
        }
    }
}

#[derive(Clone, Debug)]
struct Node {
    height: u8,
    summary: TextSummary,
    kind: NodeKind,
}

#[derive(Clone, Debug)]
enum NodeKind {
    Leaf(Vec<u8>),
    Internal(Vec<Arc<Node>>),
}

impl Node {
    fn leaf(bytes: Vec<u8>, multibyte: bool) -> Arc<Self> {
        let summary = simd_summarize_chunk(&bytes, multibyte);
        Arc::new(Self {
            height: 0,
            summary,
            kind: NodeKind::Leaf(bytes),
        })
    }

    fn internal(children: Vec<Arc<Self>>) -> Arc<Self> {
        debug_assert!(!children.is_empty());
        let height = children[0].height + 1;
        let mut summary = TextSummary::ZERO;
        for child in &children {
            summary = summary.add(child.summary);
        }
        Arc::new(Self {
            height,
            summary,
            kind: NodeKind::Internal(children),
        })
    }

    fn recompute_summary(&mut self, multibyte: bool) {
        match &self.kind {
            NodeKind::Leaf(bytes) => {
                self.summary = simd_summarize_chunk(bytes, multibyte);
            }
            NodeKind::Internal(children) => {
                let mut summary = TextSummary::ZERO;
                for child in children {
                    summary = summary.add(child.summary);
                }
                self.summary = summary;
            }
        }
    }
}

/// Persistent copy-on-write B-tree SumTree Rope representing buffer text bytes.
#[derive(Clone, Debug)]
pub struct RopeText {
    root: Arc<Node>,
    multibyte: bool,
}

impl RopeText {
    /// Construct an empty rope with given multibyte flag.
    pub fn new(multibyte: bool) -> Self {
        Self {
            root: Node::leaf(Vec::new(), multibyte),
            multibyte,
        }
    }

    /// Bottom-up `O(N)` bulk construction from a single contiguous byte slice.
    pub fn from_bytes(bytes: &[u8], multibyte: bool) -> Self {
        Self::from_two_slices(bytes, &[], multibyte)
    }

    /// Bottom-up `O(N)` bulk construction from two slices (e.g., pre-gap + post-gap buffer slices).
    pub fn from_two_slices(before: &[u8], after: &[u8], multibyte: bool) -> Self {
        if before.is_empty() && after.is_empty() {
            return Self::new(multibyte);
        }
        let mut leaves = Vec::with_capacity((before.len() + after.len()) / MAX_LEAF_BYTES + 2);
        push_chunked_leaves(before, multibyte, &mut leaves);
        if !after.is_empty() {
            // Merge into last leaf if both are small and boundary doesn't break a char
            let merged_len = leaves
                .last()
                .map(|n| n.summary.bytes + after.len())
                .unwrap_or(usize::MAX);
            if merged_len <= MAX_LEAF_BYTES {
                let mut last = Arc::try_unwrap(leaves.pop().unwrap()).unwrap_or_else(|a| (*a).clone());
                if let NodeKind::Leaf(ref mut buf) = last.kind {
                    buf.extend_from_slice(after);
                }
                last.recompute_summary(multibyte);
                leaves.push(Arc::new(last));
            } else {
                push_chunked_leaves(after, multibyte, &mut leaves);
            }
        }
        let root = build_tree_from_nodes(leaves, multibyte);
        Self { root, multibyte }
    }

    #[inline]
    pub fn is_multibyte(&self) -> bool {
        self.multibyte
    }

    #[inline]
    pub fn summary(&self) -> TextSummary {
        self.root.summary
    }

    #[inline]
    pub fn byte_len(&self) -> usize {
        self.root.summary.bytes
    }

    #[inline]
    pub fn char_len(&self) -> usize {
        self.root.summary.chars
    }

    #[inline]
    pub fn line_count(&self) -> usize {
        self.root.summary.lines
    }

    #[inline]
    pub fn utf16_len(&self) -> usize {
        self.root.summary.utf16
    }

    #[inline]
    pub fn depth(&self) -> usize {
        usize::from(self.root.height)
    }

    pub fn chunk_count(&self) -> usize {
        fn count(node: &Node) -> usize {
            match &node.kind {
                NodeKind::Leaf(_) => 1,
                NodeKind::Internal(children) => children.iter().map(|c| count(c)).sum(),
            }
        }
        count(&self.root)
    }

    /// Fetch byte at 0-based `byte_offset` in `O(log N)`.
    #[inline]
    pub fn byte_at(&self, byte_offset: usize) -> u8 {
        debug_assert!(byte_offset < self.byte_len());
        let (chunk, start) = self.chunk_at_byte(byte_offset);
        chunk[byte_offset - start]
    }

    /// Return `(chunk_slice, chunk_start_byte_offset)` containing `byte_offset` in `O(log N)`.
    pub fn chunk_at_byte(&self, mut byte_offset: usize) -> (&[u8], usize) {
        let mut node = &self.root;
        let mut base = 0usize;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => return (bytes.as_slice(), base),
                NodeKind::Internal(children) => {
                    let mut chosen = children.len() - 1;
                    for (idx, child) in children.iter().enumerate() {
                        let cb = child.summary.bytes;
                        if byte_offset < cb || idx + 1 == children.len() {
                            chosen = idx;
                            break;
                        }
                        byte_offset -= cb;
                        base += cb;
                    }
                    node = &children[chosen];
                }
            }
        }
    }

    /// Return `(prev_chunk_slice, prev_chunk_start_byte_offset)` immediately preceding
    /// the chunk starting at `chunk_start_byte > 0`.
    pub fn prev_chunk_before(&self, chunk_start_byte: usize) -> Option<(&[u8], usize)> {
        if chunk_start_byte == 0 {
            return None;
        }
        Some(self.chunk_at_byte(chunk_start_byte - 1))
    }

    /// Iterate over all leaf chunks overlapping `[start_byte, end_byte)`.
    pub fn for_each_chunk_in_range<F>(&self, start_byte: usize, end_byte: usize, mut f: F)
    where
        F: FnMut(usize, &[u8]) -> bool,
    {
        if start_byte >= end_byte || start_byte >= self.byte_len() {
            return;
        }
        let end_clamped = end_byte.min(self.byte_len());
        fn visit<F: FnMut(usize, &[u8]) -> bool>(
            node: &Node,
            node_start: usize,
            start_byte: usize,
            end_byte: usize,
            f: &mut F,
        ) -> bool {
            let node_end = node_start + node.summary.bytes;
            if node_end <= start_byte || node_start >= end_byte {
                return true;
            }
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    let lo = start_byte.saturating_sub(node_start);
                    let hi = (end_byte - node_start).min(bytes.len());
                    if lo < hi {
                        return f(node_start + lo, &bytes[lo..hi]);
                    }
                    true
                }
                NodeKind::Internal(children) => {
                    let mut off = node_start;
                    for child in children {
                        let next_off = off + child.summary.bytes;
                        if next_off > start_byte && off < end_byte {
                            if !visit(child, off, start_byte, end_byte, f) {
                                return false;
                            }
                        }
                        off = next_off;
                        if off >= end_byte {
                            break;
                        }
                    }
                    true
                }
            }
        }
        visit(&self.root, 0, start_byte, end_clamped, &mut f);
    }

    /// Copy `[start_byte, end_byte)` into `dst` (which must have length `end_byte - start_byte`).
    pub fn copy_byte_range(&self, start_byte: usize, end_byte: usize, dst: &mut [u8]) {
        debug_assert_eq!(dst.len(), end_byte.saturating_sub(start_byte));
        let mut cursor = 0usize;
        self.for_each_chunk_in_range(start_byte, end_byte, |_off, slice| {
            let take = slice.len();
            dst[cursor..cursor + take].copy_from_slice(slice);
            cursor += take;
            true
        });
    }

    /// Materialize `[start_byte, end_byte)` into a `Vec<u8>`.
    pub fn to_vec_range(&self, start_byte: usize, end_byte: usize) -> Vec<u8> {
        let len = end_byte.saturating_sub(start_byte);
        let mut out = vec![0u8; len];
        if len > 0 {
            self.copy_byte_range(start_byte, end_byte, &mut out);
        }
        out
    }

    /// Persistent `O(log N)` insertion of `data` at 0-based `byte_offset`.
    pub fn insert_bytes(&mut self, byte_offset: usize, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let byte_offset = byte_offset.min(self.byte_len());
        if self.byte_len() == 0 {
            *self = Self::from_bytes(data, self.multibyte);
            return;
        }

        let extra = insert_node(&mut self.root, byte_offset, data, self.multibyte);
        if !extra.is_empty() {
            let old_root = Arc::clone(&self.root);
            let mut children = Vec::with_capacity(1 + extra.len());
            children.push(old_root);
            children.extend(extra);
            self.root = build_tree_from_nodes(children, self.multibyte);
        }
    }

    /// Persistent `O(log N)` deletion of `[start_byte, end_byte)`.
    pub fn delete_byte_range(&mut self, start_byte: usize, end_byte: usize) {
        let total = self.byte_len();
        let start = start_byte.min(total);
        let end = end_byte.min(total);
        if start >= end {
            return;
        }
        if start == 0 && end == total {
            *self = Self::new(self.multibyte);
            return;
        }
        delete_node(&mut self.root, start, end, self.multibyte);
        collapse_single_child_roots(&mut self.root);
    }

    /// Convert 0-based `char_offset` to 0-based `byte_offset` in `O(log N)`.
    pub fn char_to_byte(&self, mut char_offset: usize) -> usize {
        if !self.multibyte || self.root.summary.bytes == self.root.summary.chars {
            return char_offset.min(self.root.summary.bytes);
        }
        if char_offset >= self.root.summary.chars {
            return self.root.summary.bytes;
        }
        let mut node = &self.root;
        let mut byte_acc = 0usize;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    return byte_acc + leaf_char_to_byte(bytes, char_offset);
                }
                NodeKind::Internal(children) => {
                    for child in children {
                        if child.summary.bytes == child.summary.chars {
                            if char_offset <= child.summary.chars {
                                return byte_acc + char_offset;
                            }
                            char_offset -= child.summary.chars;
                            byte_acc += child.summary.bytes;
                            continue;
                        }
                        if char_offset < child.summary.chars {
                            node = child;
                            break;
                        }
                        if char_offset == child.summary.chars {
                            return byte_acc + child.summary.bytes;
                        }
                        char_offset -= child.summary.chars;
                        byte_acc += child.summary.bytes;
                    }
                }
            }
        }
    }

    /// Convert 0-based char-head `byte_offset` to 0-based `char_offset` in `O(log N)`.
    pub fn byte_to_char(&self, mut byte_offset: usize) -> usize {
        if !self.multibyte || self.root.summary.bytes == self.root.summary.chars {
            return byte_offset.min(self.root.summary.bytes);
        }
        if byte_offset >= self.root.summary.bytes {
            return self.root.summary.chars;
        }
        let mut node = &self.root;
        let mut char_acc = 0usize;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    return char_acc + simd_count_chars_multibyte(&bytes[..byte_offset]);
                }
                NodeKind::Internal(children) => {
                    for child in children {
                        if byte_offset < child.summary.bytes {
                            node = child;
                            break;
                        }
                        if byte_offset == child.summary.bytes {
                            return char_acc + child.summary.chars;
                        }
                        byte_offset -= child.summary.bytes;
                        char_acc += child.summary.chars;
                    }
                }
            }
        }
    }

    /// Seek 0-based `line_idx` start `(byte_offset, char_offset)` in `O(log N)`.
    pub fn line_to_byte_and_char(&self, line_idx: usize) -> (usize, usize) {
        if line_idx == 0 {
            return (0, 0);
        }
        if line_idx > self.root.summary.lines {
            return (self.root.summary.bytes, self.root.summary.chars);
        }
        let mut rem_newlines = line_idx;
        let mut node = &self.root;
        let mut byte_acc = 0usize;
        let mut char_acc = 0usize;
        let multibyte = self.multibyte;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    let mut pos = 0usize;
                    while rem_newlines > 0 {
                        if let Some(rel) = simd_find_byte_forward(&bytes[pos..], b'\n') {
                            pos += rel + 1;
                            rem_newlines -= 1;
                        } else {
                            pos = bytes.len();
                            break;
                        }
                    }
                    let extra_chars = if !multibyte {
                        pos
                    } else {
                        simd_count_chars_multibyte(&bytes[..pos])
                    };
                    return (byte_acc + pos, char_acc + extra_chars);
                }
                NodeKind::Internal(children) => {
                    for child in children {
                        if rem_newlines <= child.summary.lines {
                            node = child;
                            break;
                        }
                        rem_newlines -= child.summary.lines;
                        byte_acc += child.summary.bytes;
                        char_acc += child.summary.chars;
                    }
                }
            }
        }
    }

    /// Return `(0-based line, 0-based byte_col)` for 0-based `byte_offset` in `O(log N)`.
    pub fn byte_to_line_col(&self, byte_offset: usize) -> (usize, usize) {
        let clamped = byte_offset.min(self.byte_len());
        let line = self.count_newlines_before(clamped);
        let (line_start, _) = self.line_to_byte_and_char(line);
        (line, clamped - line_start)
    }

    /// Count newlines strictly before `byte_offset` in `O(log N)`.
    pub fn count_newlines_before(&self, mut byte_offset: usize) -> usize {
        if byte_offset >= self.root.summary.bytes {
            return self.root.summary.lines;
        }
        let mut node = &self.root;
        let mut line_acc = 0usize;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    return line_acc + simd_count_newlines(&bytes[..byte_offset]);
                }
                NodeKind::Internal(children) => {
                    for child in children {
                        if byte_offset < child.summary.bytes {
                            node = child;
                            break;
                        }
                        if byte_offset == child.summary.bytes {
                            return line_acc + child.summary.lines;
                        }
                        byte_offset -= child.summary.bytes;
                        line_acc += child.summary.lines;
                    }
                }
            }
        }
    }

    /// Convert 0-based char-head `byte_offset` to 0-based UTF-16 code unit offset in `O(log N)`.
    pub fn byte_to_utf16(&self, mut byte_offset: usize) -> usize {
        if !self.multibyte || self.root.summary.bytes == self.root.summary.utf16 {
            return byte_offset.min(self.root.summary.bytes);
        }
        if byte_offset >= self.root.summary.bytes {
            return self.root.summary.utf16;
        }
        let mut node = &self.root;
        let mut u16_acc = 0usize;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    return u16_acc
                        + simd_summarize_chunk(&bytes[..byte_offset], true).utf16;
                }
                NodeKind::Internal(children) => {
                    for child in children {
                        if byte_offset < child.summary.bytes {
                            node = child;
                            break;
                        }
                        if byte_offset == child.summary.bytes {
                            return u16_acc + child.summary.utf16;
                        }
                        byte_offset -= child.summary.bytes;
                        u16_acc += child.summary.utf16;
                    }
                }
            }
        }
    }

    /// Convert 0-based `utf16_offset` to 0-based `byte_offset` in `O(log N)`.
    pub fn utf16_to_byte(&self, mut utf16_offset: usize) -> usize {
        if !self.multibyte || self.root.summary.bytes == self.root.summary.utf16 {
            return utf16_offset.min(self.root.summary.bytes);
        }
        if utf16_offset >= self.root.summary.utf16 {
            return self.root.summary.bytes;
        }
        let mut node = &self.root;
        let mut byte_acc = 0usize;
        loop {
            match &node.kind {
                NodeKind::Leaf(bytes) => {
                    let mut i = 0usize;
                    let mut rem = utf16_offset;
                    while i < bytes.len() && rem > 0 {
                        let b = bytes[i];
                        let step_bytes;
                        let step_u16;
                        if (b & 0x80) == 0 {
                            step_bytes = 1;
                            step_u16 = 1;
                        } else {
                            let mut clen = 1usize;
                            while i + clen < bytes.len() && (bytes[i + clen] & 0xC0) == 0x80 {
                                clen += 1;
                            }
                            step_bytes = clen;
                            step_u16 = if (0xF0..=0xF4).contains(&b) && clen == 4 {
                                2
                            } else {
                                1
                            };
                        }
                        if rem < step_u16 {
                            break;
                        }
                        rem -= step_u16;
                        i += step_bytes;
                    }
                    return byte_acc + i;
                }
                NodeKind::Internal(children) => {
                    for child in children {
                        if utf16_offset < child.summary.utf16 {
                            node = child;
                            break;
                        }
                        if utf16_offset == child.summary.utf16 {
                            return byte_acc + child.summary.bytes;
                        }
                        utf16_offset -= child.summary.utf16;
                        byte_acc += child.summary.bytes;
                    }
                }
            }
        }
    }

    /// Find the `count`-th newline moving forward within `[start_byte, end_byte)`.
    /// Returns `(result_byte, result_char, remaining_count)` matching Emacs `find_newline` semantics:
    /// if fewer than `count` newlines exist, returns `(end_byte, char_at_end, count - found)`.
    pub fn find_nth_newline_forward(
        &self,
        start_byte: usize,
        end_byte: usize,
        count: usize,
    ) -> (usize, usize, usize) {
        if count == 0 {
            return (start_byte, self.byte_to_char(start_byte), 0);
        }
        let end = end_byte.min(self.byte_len());
        if start_byte >= end {
            return (end, self.byte_to_char(end), count);
        }
        let lines_before_start = self.count_newlines_before(start_byte);
        let lines_before_end = self.count_newlines_before(end);
        let avail = lines_before_end - lines_before_start;
        if avail >= count {
            // The target newline is the (lines_before_start + count - 1)-th newline (0-based),
            // and `line_to_byte_and_char` yields the position immediately AFTER that newline!
            let target_line = lines_before_start + count;
            let (b, c) = self.line_to_byte_and_char(target_line);
            (b, c, 0)
        } else {
            (end, self.byte_to_char(end), count - avail)
        }
    }

    /// Find `abs_count`-th newline backward starting at `start_byte` down toward `beg_byte`.
    /// When `abs_count` newlines are found, stops right AFTER the `abs_count`-th preceding newline.
    /// Returns `(result_byte, result_char, remaining_abs_count)`.
    pub fn find_nth_newline_backward(
        &self,
        start_byte: usize,
        beg_byte: usize,
        abs_count: usize,
    ) -> (usize, usize, usize) {
        if abs_count == 0 {
            return (start_byte, self.byte_to_char(start_byte), 0);
        }
        let beg = beg_byte.min(self.byte_len());
        let start = start_byte.min(self.byte_len());
        if start <= beg {
            return (beg, self.byte_to_char(beg), abs_count);
        }
        let lines_before_beg = self.count_newlines_before(beg);
        let lines_before_start = self.count_newlines_before(start);
        let avail = lines_before_start - lines_before_beg;
        if avail >= abs_count {
            let target_line = lines_before_start + 1 - abs_count;
            let (b, c) = self.line_to_byte_and_char(target_line);
            (b, c, 0)
        } else {
            (beg, self.byte_to_char(beg), abs_count - avail)
        }
    }

    /// SIMD-accelerated forward literal search within `[start_byte, end_byte)`.
    pub fn find_bytes_forward(
        &self,
        start_byte: usize,
        end_byte: usize,
        needle: &[u8],
    ) -> Option<usize> {
        let end = end_byte.min(self.byte_len());
        if needle.is_empty() {
            return (start_byte <= end).then_some(start_byte);
        }
        if start_byte + needle.len() > end {
            return None;
        }
        if needle.len() == 1 {
            let b = needle[0];
            let mut found = None;
            self.for_each_chunk_in_range(start_byte, end, |off, slice| {
                if let Some(rel) = simd_find_byte_forward(slice, b) {
                    found = Some(off + rel);
                    return false;
                }
                true
            });
            return found;
        }

        let nlen = needle.len();
        let mut tail_buf: Vec<u8> = Vec::with_capacity((nlen - 1) * 2);
        let mut found = None;
        self.for_each_chunk_in_range(start_byte, end, |off, slice| {
            if !tail_buf.is_empty() {
                let prev_len = tail_buf.len();
                let take = slice.len().min(nlen - 1);
                tail_buf.extend_from_slice(&slice[..take]);
                if let Some(rel) = simd_find_subslice_forward(&tail_buf, needle) {
                    found = Some(off - prev_len + rel);
                    return false;
                }
                if slice.len() < nlen - 1 {
                    if tail_buf.len() > nlen - 1 {
                        let drain = tail_buf.len() - (nlen - 1);
                        tail_buf.drain(..drain);
                    }
                    return true;
                }
                tail_buf.clear();
            }
            if slice.len() >= nlen {
                if let Some(rel) = simd_find_subslice_forward(slice, needle) {
                    found = Some(off + rel);
                    return false;
                }
            }
            let keep = slice.len().min(nlen - 1);
            tail_buf.extend_from_slice(&slice[slice.len() - keep..]);
            true
        });
        found
    }

    /// SIMD-accelerated backward literal search within `[beg_byte, end_byte)`.
    pub fn find_bytes_backward(
        &self,
        beg_byte: usize,
        end_byte: usize,
        needle: &[u8],
    ) -> Option<usize> {
        let end = end_byte.min(self.byte_len());
        if needle.is_empty() {
            return (beg_byte <= end).then_some(end);
        }
        if beg_byte + needle.len() > end {
            return None;
        }
        if needle.len() == 1 {
            let b = needle[0];
            let mut cursor = end;
            while cursor > beg_byte {
                let (chunk, cstart) = self.chunk_at_byte(cursor - 1);
                let lo = beg_byte.saturating_sub(cstart);
                let hi = (cursor - cstart).min(chunk.len());
                if let Some(rel) = simd_find_byte_backward(&chunk[lo..hi], b) {
                    return Some(cstart + lo + rel);
                }
                cursor = cstart.max(beg_byte);
            }
            return None;
        }

        let nlen = needle.len();
        let mut cursor = end;
        let mut right_head: Vec<u8> = Vec::with_capacity((nlen - 1) * 2);
        while cursor > beg_byte {
            let (chunk, cstart) = self.chunk_at_byte(cursor - 1);
            let lo = beg_byte.saturating_sub(cstart);
            let hi = (cursor - cstart).min(chunk.len());
            let slice = &chunk[lo..hi];

            if !right_head.is_empty() {
                let left_keep = slice.len().min(nlen - 1);
                let mut bridge = Vec::with_capacity(left_keep + right_head.len());
                bridge.extend_from_slice(&slice[slice.len() - left_keep..]);
                bridge.extend_from_slice(&right_head);
                if let Some(rel) = simd_find_subslice_backward(&bridge, needle) {
                    return Some(cstart + hi - left_keep + rel);
                }
                if slice.len() < nlen - 1 {
                    bridge.truncate(nlen - 1);
                    right_head = bridge;
                    cursor = cstart.max(beg_byte);
                    continue;
                }
                right_head.clear();
            }

            if slice.len() >= nlen {
                if let Some(rel) = simd_find_subslice_backward(slice, needle) {
                    return Some(cstart + lo + rel);
                }
            }

            let keep = slice.len().min(nlen - 1);
            right_head.extend_from_slice(&slice[..keep]);
            cursor = cstart.max(beg_byte);
        }
        None
    }
}

#[inline]
fn leaf_char_to_byte(bytes: &[u8], mut char_offset: usize) -> usize {
    if char_offset == 0 {
        return 0;
    }
    for (idx, &b) in bytes.iter().enumerate() {
        if (b & 0xC0) != 0x80 {
            if char_offset == 0 {
                return idx;
            }
            char_offset -= 1;
        }
    }
    bytes.len()
}

fn find_chunk_split_point(bytes: &[u8], target: usize, multibyte: bool) -> usize {
    if !multibyte || target >= bytes.len() || target == 0 {
        return target.min(bytes.len());
    }
    let mut pos = target;
    while pos > 0 && (bytes[pos] & 0xC0) == 0x80 {
        pos -= 1;
    }
    if pos == 0 {
        pos = target;
        while pos < bytes.len() && (bytes[pos] & 0xC0) == 0x80 {
            pos += 1;
        }
    }
    pos
}

fn push_chunked_leaves(bytes: &[u8], multibyte: bool, out: &mut Vec<Arc<Node>>) {
    let mut off = 0usize;
    while off < bytes.len() {
        let remain = bytes.len() - off;
        let take = if remain <= MAX_LEAF_BYTES {
            remain
        } else {
            let cut = find_chunk_split_point(&bytes[off..], MAX_LEAF_BYTES, multibyte);
            if cut == 0 {
                remain.min(MAX_LEAF_BYTES)
            } else {
                cut
            }
        };
        out.push(Node::leaf(bytes[off..off + take].to_vec(), multibyte));
        off += take;
    }
}

fn build_tree_from_nodes(mut level: Vec<Arc<Node>>, multibyte: bool) -> Arc<Node> {
    if level.is_empty() {
        return Node::leaf(Vec::new(), multibyte);
    }
    if level.len() == 1 {
        return level.pop().unwrap();
    }
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(MAX_CHILDREN));
        let mut i = 0usize;
        while i < level.len() {
            let remaining = level.len() - i;
            let take = if remaining <= MAX_CHILDREN {
                remaining
            } else if remaining - MAX_CHILDREN < MIN_CHILDREN {
                remaining / 2
            } else {
                MAX_CHILDREN
            };
            let group = level[i..i + take].to_vec();
            next.push(Node::internal(group));
            i += take;
        }
        level = next;
    }
    level.pop().unwrap()
}

fn split_leaf_if_needed(bytes: Vec<u8>, multibyte: bool) -> Vec<Arc<Node>> {
    if bytes.len() <= MAX_LEAF_BYTES {
        return vec![Node::leaf(bytes, multibyte)];
    }
    let mut out = Vec::new();
    push_chunked_leaves(&bytes, multibyte, &mut out);
    out
}

fn insert_node(
    node_arc: &mut Arc<Node>,
    mut offset: usize,
    data: &[u8],
    multibyte: bool,
) -> Vec<Arc<Node>> {
    let node = Arc::make_mut(node_arc);
    match &mut node.kind {
        NodeKind::Leaf(bytes) => {
            if bytes.len() + data.len() <= MAX_LEAF_BYTES {
                if !multibyte && offset == bytes.len() {
                    node.summary = node.summary.add(simd_summarize_chunk(data, false));
                    bytes.extend_from_slice(data);
                } else {
                    bytes.splice(offset..offset, data.iter().copied());
                    node.summary = simd_summarize_chunk(bytes, multibyte);
                }
                return Vec::new();
            }
            let mut combined = Vec::with_capacity(bytes.len() + data.len());
            combined.extend_from_slice(&bytes[..offset]);
            combined.extend_from_slice(data);
            combined.extend_from_slice(&bytes[offset..]);
            let mut pieces = split_leaf_if_needed(combined, multibyte);
            let first = pieces.remove(0);
            *node = (*first).clone();
            pieces
        }
        NodeKind::Internal(children) => {
            let mut target_idx = children.len() - 1;
            for (idx, child) in children.iter().enumerate() {
                let cb = child.summary.bytes;
                if offset <= cb || idx + 1 == children.len() {
                    target_idx = idx;
                    break;
                }
                offset -= cb;
            }
            let extra = insert_node(&mut children[target_idx], offset, data, multibyte);
            if !extra.is_empty() {
                children.splice(target_idx + 1..target_idx + 1, extra);
            }
            if children.len() <= MAX_CHILDREN {
                node.recompute_summary(multibyte);
                return Vec::new();
            }
            let all = core::mem::take(children);
            let mut chunks: Vec<Arc<Node>> = Vec::with_capacity(all.len().div_ceil(MAX_CHILDREN));
            let mut i = 0usize;
            while i < all.len() {
                let rem = all.len() - i;
                let take = if rem <= MAX_CHILDREN {
                    rem
                } else if rem - MAX_CHILDREN < MIN_CHILDREN {
                    rem / 2
                } else {
                    MAX_CHILDREN
                };
                chunks.push(Node::internal(all[i..i + take].to_vec()));
                i += take;
            }
            let first = chunks.remove(0);
            *node = (*first).clone();
            chunks
        }
    }
}

fn delete_node(node_arc: &mut Arc<Node>, start: usize, end: usize, multibyte: bool) {
    if start >= end {
        return;
    }
    let node = Arc::make_mut(node_arc);
    match &mut node.kind {
        NodeKind::Leaf(bytes) => {
            let hi = end.min(bytes.len());
            let lo = start.min(hi);
            bytes.drain(lo..hi);
            node.summary = simd_summarize_chunk(bytes, multibyte);
        }
        NodeKind::Internal(children) => {
            let mut off = 0usize;
            let mut next_children: Vec<Arc<Node>> = Vec::with_capacity(children.len());
            for mut child in children.drain(..) {
                let cb = child.summary.bytes;
                let child_end = off + cb;
                if child_end <= start || off >= end {
                    next_children.push(child);
                } else if start <= off && end >= child_end {
                    // Entire subtree deleted.
                } else {
                    let sub_start = start.saturating_sub(off);
                    let sub_end = (end - off).min(cb);
                    delete_node(&mut child, sub_start, sub_end, multibyte);
                    if child.summary.bytes > 0 {
                        next_children.push(child);
                    }
                }
                off = child_end;
            }

            if next_children.is_empty() {
                *node = Node {
                    height: 0,
                    summary: TextSummary::ZERO,
                    kind: NodeKind::Leaf(Vec::new()),
                };
                return;
            }

            // Coalesce adjacent undersized leaves or internal nodes to keep height logarithmic.
            if node.height == 1 {
                let mut merged: Vec<Arc<Node>> = Vec::with_capacity(next_children.len());
                for child in next_children {
                    let can_merge = merged.last().is_some_and(|prev| {
                        prev.summary.bytes + child.summary.bytes <= MAX_LEAF_BYTES
                            && (prev.summary.bytes < MIN_LEAF_BYTES
                                || child.summary.bytes < MIN_LEAF_BYTES)
                    });
                    if can_merge {
                        let mut prev = merged.pop().unwrap();
                        let prev_mut = Arc::make_mut(&mut prev);
                        if let (NodeKind::Leaf(lhs), NodeKind::Leaf(rhs)) =
                            (&mut prev_mut.kind, &child.kind)
                        {
                            lhs.extend_from_slice(rhs);
                            prev_mut.summary = simd_summarize_chunk(lhs, multibyte);
                        }
                        merged.push(prev);
                    } else {
                        merged.push(child);
                    }
                }
                *children = merged;
            } else {
                let mut normalized: Vec<Arc<Node>> = Vec::with_capacity(next_children.len());
                let target_height = node.height - 1;
                for mut child in next_children {
                    if child.height < target_height {
                        // Flatten grandchildren when an internal child dropped height.
                        collect_at_height(child, target_height, multibyte, &mut normalized);
                    } else {
                        let can_merge_internal = normalized.last().is_some_and(|prev| {
                            if let (NodeKind::Internal(l), NodeKind::Internal(r)) =
                                (&prev.kind, &child.kind)
                            {
                                (l.len() < MIN_CHILDREN || r.len() < MIN_CHILDREN)
                                    && l.len() + r.len() <= MAX_CHILDREN
                            } else {
                                false
                            }
                        });
                        if can_merge_internal {
                            let mut prev = normalized.pop().unwrap();
                            let prev_mut = Arc::make_mut(&mut prev);
                            if let (NodeKind::Internal(lhs), NodeKind::Internal(rhs)) =
                                (&mut prev_mut.kind, &child.kind)
                            {
                                lhs.extend(rhs.iter().cloned());
                                prev_mut.recompute_summary(multibyte);
                            }
                            normalized.push(prev);
                        } else {
                            normalized.push(child);
                        }
                    }
                }
                *children = normalized;
            }
            node.recompute_summary(multibyte);
        }
    }
}

fn collect_at_height(
    node: Arc<Node>,
    target_height: u8,
    multibyte: bool,
    out: &mut Vec<Arc<Node>>,
) {
    if node.height == target_height {
        out.push(node);
        return;
    }
    let missing = (target_height - node.height) as usize;
    let mut wrapped = node;
    for _ in 0..missing {
        wrapped = Node::internal(vec![wrapped]);
    }
    let _ = multibyte;
    out.push(wrapped);
}

fn collapse_single_child_roots(root: &mut Arc<Node>) {
    loop {
        let single = match &root.kind {
            NodeKind::Internal(children) if children.len() == 1 => Some(Arc::clone(&children[0])),
            NodeKind::Internal(children) if children.is_empty() => None,
            _ => None,
        };
        if let Some(child) = single {
            *root = child;
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rope_coordinates_edits_and_cow_snapshots() {
        let sample = "alpha\nbeta 中\ngamma 🚀\n";
        let mut rope = RopeText::from_bytes(sample.as_bytes(), true);
        let snap = rope.clone();

        assert_eq!(rope.byte_len(), sample.len());
        assert_eq!(rope.char_to_byte(rope.byte_to_char(rope.byte_len())), sample.len());
        let (line2_byte, _) = rope.line_to_byte_and_char(2);
        assert_eq!(rope.byte_to_line_col(line2_byte), (2, 0));

        let emoji_start = rope
            .find_bytes_forward(0, rope.byte_len(), "🚀".as_bytes())
            .expect("emoji found");
        let utf16_before = rope.byte_to_utf16(emoji_start);
        let utf16_after = rope.byte_to_utf16(emoji_start + 4);
        assert_eq!(utf16_after - utf16_before, 2);
        assert_eq!(rope.utf16_to_byte(utf16_after), emoji_start + 4);

        rope.insert_bytes(line2_byte, b"inserted-");
        assert!(rope.find_bytes_forward(0, rope.byte_len(), b"inserted-gamma").is_some());
        assert!(snap.find_bytes_forward(0, snap.byte_len(), b"inserted-gamma").is_none());

        rope.delete_byte_range(line2_byte, line2_byte + 9);
        assert_eq!(
            rope.to_vec_range(0, rope.byte_len()),
            snap.to_vec_range(0, snap.byte_len())
        );
    }

    #[test]
    fn rope_cross_chunk_split_and_search() {
        let mut big = Vec::with_capacity(96 * 1024);
        for i in 0..4096 {
            big.extend_from_slice(format!("row-{i:04}-payload-text\n").as_bytes());
        }
        let mut rope = RopeText::from_bytes(&big, true);
        assert!(rope.chunk_count() > 4);
        assert!(rope.depth() >= 1);

        let mid = big.len() / 2;
        rope.insert_bytes(mid, b"<<SPLIT_MARK>>");
        let fwd = rope
            .find_bytes_forward(0, rope.byte_len(), b"<<SPLIT_MARK>>")
            .expect("forward hit");
        let bwd = rope
            .find_bytes_backward(0, rope.byte_len(), b"<<SPLIT_MARK>>")
            .expect("backward hit");
        assert_eq!(fwd, mid);
        assert_eq!(bwd, mid);
    }
}
