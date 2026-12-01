#![forbid(unsafe_code)]

//! Workspace-pinned `cargo x` task runner entry point for FEmacs.

use std::process::exit;

fn main() {
    let code = match cargo_x::run_os(std::env::args_os().skip(1)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error:#}");
            1
        }
    };
    exit(code);
}
