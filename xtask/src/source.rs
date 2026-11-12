//! Source-level contracts: which imports a crate may spell, and where colours
//! may live.
//!
//! The layering check reads dependency edges, so it cannot see a toolkit
//! reached through a macro, a re-export or a `#[cfg]` import inside a domain
//! file. These scans read the sources directly: the domain files may not name a
//! toolkit at all, and the palette lives in exactly one file.

use std::path::{Path, PathBuf};

/// The files a module directory contains, recursively.
pub fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect(dir, &mut files);
    files.sort();
    files
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// The import forms that would tie a headless crate to a UI toolkit.
const TOOLKIT_PATTERNS: &[&str] = &[
    "use egui",
    "egui::",
    "use eframe",
    "eframe::",
    "use gpui",
    "gpui::",
    "extern crate egui",
    "extern crate gpui",
];

/// The domains that must stay headless.
const DOMAIN_DIRS: &[&str] = &["crates/pro100r-core/src", "crates/pro100r-engine/src"];

/// Every toolkit import found under the domain crates, as `file: pattern`.
pub fn domain_toolkit_imports(root: &Path) -> Vec<String> {
    let mut offences = Vec::new();
    for dir in DOMAIN_DIRS {
        for file in rust_files(&root.join(dir)) {
            let Ok(source) = std::fs::read_to_string(&file) else {
                continue;
            };
            for pattern in TOOLKIT_PATTERNS {
                if source.contains(pattern) {
                    offences.push(format!("{}: `{pattern}`", file.display()));
                }
            }
        }
    }
    offences
}

/// Every hardcoded colour found outside the theme, as `file: pattern`.
pub fn colours_outside_the_theme(root: &Path) -> Vec<String> {
    const PATTERNS: &[&str] = &["rgb(0x", "rgba(0x", "hsla("];
    let mut offences = Vec::new();
    for crate_dir in ["crates", "apps"] {
        let dir = root.join(crate_dir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let src = entry.path().join("src");
            if !src.is_dir() {
                continue;
            }
            for file in rust_files(&src) {
                if file.file_name().and_then(|name| name.to_str()) == Some("theme.rs") {
                    continue;
                }
                let Ok(source) = std::fs::read_to_string(&file) else {
                    continue;
                };
                for pattern in PATTERNS {
                    if source.contains(pattern) {
                        offences.push(format!("{}: `{pattern}`", file.display()));
                    }
                }
            }
        }
    }
    offences
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the workspace root")
            .to_path_buf()
    }

    #[test]
    fn the_domain_names_no_ui_toolkit() {
        let offences = domain_toolkit_imports(&root());
        assert!(
            offences.is_empty(),
            "the domain must stay headless:\n{}",
            offences.join("\n")
        );
    }

    #[test]
    fn colours_live_only_in_the_theme() {
        let offences = colours_outside_the_theme(&root());
        assert!(
            offences.is_empty(),
            "colours must come from theme::Tokens:\n{}",
            offences.join("\n")
        );
    }

    #[test]
    fn a_scanner_reports_an_offence_it_finds() {
        let dir = std::env::temp_dir().join(format!("pro100r-xtask-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("crates/pro100r-core/src")).unwrap();
        std::fs::create_dir_all(dir.join("crates/pro100r-ui/src")).unwrap();
        std::fs::write(
            dir.join("crates/pro100r-core/src/lib.rs"),
            "use egui::Context;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/pro100r-ui/src/lib.rs"),
            "let colour = rgb(0xff0000);\n",
        )
        .unwrap();
        let toolkit = domain_toolkit_imports(&dir);
        assert!(!toolkit.is_empty(), "the domain scan must catch `use egui`");
        let colours = colours_outside_the_theme(&dir);
        assert!(!colours.is_empty(), "the theme scan must catch `rgb(0x`");
        std::fs::remove_dir_all(&dir).ok();
    }
}
