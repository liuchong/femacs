//! Static Tree-sitter ABI 15+ linkage anchor (`C13`).
//!
//! Ensures the statically compiled Rust-managed `tree-sitter` runtime
//! (v0.26, language ABI 13..=15) resolves every `ts_*` C symbol needed by
//! `crates/lisp-vm/src/ported/src/treesit.rs` with zero external dylib.

#![forbid(unsafe_code)]

/// Supported grammar ABI range (`(min, max)`) built into the static runtime.
pub const fn runtime_abi_range() -> (usize, usize) {
    (
        tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION,
        tree_sitter::LANGUAGE_VERSION,
    )
}

/// Retain `tree-sitter` static archive objects (`libtree-sitter.a`) in the final link unit.
pub fn anchor() {
    let mut parser = tree_sitter::Parser::new();
    let _ = core::hint::black_box((
        tree_sitter::LANGUAGE_VERSION,
        tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION,
        &mut parser,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_treesit_abi15_ready() {
        let (min_abi, max_abi) = runtime_abi_range();
        assert!(min_abi <= 13);
        assert!(max_abi >= 15);
        anchor();
    }
}
