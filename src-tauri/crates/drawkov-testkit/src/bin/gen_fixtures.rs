//! `gen-fixtures` — generate all committable fixture files.
//!
//! Usage:
//! ```text
//! cargo run -p drawkov-testkit --bin gen-fixtures [-- --out <dir>]
//! ```
//!
//! Defaults to writing into the workspace-root `fixtures/` directory.
//! Manually-captured fixtures (PNG goldens, .ora, .aseprite) are documented in
//! `fixtures/README.md` — this binary only writes the JSON fixtures it can generate.

use std::path::PathBuf;

use drawkov_testkit::fixtures::generate_all;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_dir = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(|| PathBuf::from("fixtures"));

    println!("[gen-fixtures] writing to {}", out_dir.display());

    if let Err(e) = generate_all(&out_dir) {
        eprintln!("[gen-fixtures] ERROR: {e}");
        std::process::exit(1);
    }

    println!("[gen-fixtures] done.");
    println!("  See fixtures/README.md for manual-TODO items (PNG goldens, .ora, .aseprite).");
}
