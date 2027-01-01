//! Guards the "frontend is embedded in the binary" invariant.
//!
//! Release builds must never silently ship an empty UI, so they fail unless
//! `web/dist/index.html` exists (run `make web-build` first). Debug builds may
//! omit it (the API can be developed with the Vite dev server instead).
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "build scripts talk to Cargo via stdout/stderr"
)]

use std::path::Path;
use std::process::ExitCode;

const DIST: &str = "../../web/dist";

fn main() -> ExitCode {
    let dist = Path::new(DIST);
    if dist.exists() {
        // Re-embed when assets change (hashed file names mean files come and go).
        println!("cargo:rerun-if-changed={DIST}");
    } else {
        println!("cargo:rerun-if-changed=build.rs");
    }

    let is_release = std::env::var("PROFILE").is_ok_and(|p| p == "release");
    if is_release && !dist.join("index.html").is_file() {
        eprintln!(
            "error: release builds embed the web UI, but {DIST}/index.html is missing.\n\
             Run `make web-build` (or `pnpm --dir web build`) first."
        );
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
