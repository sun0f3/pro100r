//! Guards the theme contract: UI and scene code must not spell out colours.
//!
//! The palette lives in `src/theme.rs`; every other file uses `Tokens` (or
//! the `theme::scene` constants). A literal here is how a second palette
//! starts and the dark theme silently drifts.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn colours_live_only_in_the_theme() {
    let mut files = Vec::new();
    rust_files(Path::new("src"), &mut files);
    assert!(!files.is_empty(), "the source tree must be found");
    for file in files {
        if file == Path::new("src/theme.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&file).expect("the file must be readable");
        for pattern in ["rgb(0x", "rgba(0x", "hsla("] {
            assert!(
                !source.contains(pattern),
                "{} hardcodes a colour (`{pattern}`); use theme::Tokens",
                file.display()
            );
        }
    }
}
