//! Draws every screen of the application to a PNG file in `target/visual/` of
//! the workspace, with a headless renderer, for a person to look at.
//!
//! Run it with `cargo test -p mbook-ui --features visual --test visual`.
//! `MBOOK_VISUAL_LANGUAGE=ru` draws the interface in Russian, into
//! `target/visual/ru/`. `MBOOK_VISUAL_SKIP=1` draws nothing: CI sets it for
//! `cargo test --workspace` and draws the screens in a job of its own, with
//! `--profile screens`.
//!
//! The renderer of macOS needs the main thread, which the harness of tests
//! does not give to a test: this test has a `main` of its own.

use std::error::Error;
use std::io::{self, Write as _};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::var_os("MBOOK_VISUAL_SKIP").is_some_and(|skip| !skip.is_empty()) {
        writeln!(
            io::stdout().lock(),
            "visual: skipped, MBOOK_VISUAL_SKIP is set"
        )?;
        return Ok(());
    }
    let language = std::env::var("MBOOK_VISUAL_LANGUAGE").unwrap_or_else(|_| "en".to_owned());
    let mut out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/visual");
    if language != "en" {
        out.push(&language);
    }
    let files = mbook_ui::visual::render_screens(&out, &language)?;
    let mut stdout = io::stdout().lock();
    if files.is_empty() {
        writeln!(
            stdout,
            "visual: skipped, this system has no headless renderer"
        )?;
    }
    for file in files {
        writeln!(stdout, "visual: {}", file.display())?;
    }
    Ok(())
}
