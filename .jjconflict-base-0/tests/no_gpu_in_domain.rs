use std::path::{Path, PathBuf};

/// Every source file of a domain module.
fn module_files(module: &str) -> Vec<PathBuf> {
    let dir = Path::new("src").join(module);
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_domain_modules_do_not_mention_gpui() {
    for module in ["geometry", "document", "engine", "io", "scene"] {
        for file in module_files(module) {
            let source = std::fs::read_to_string(&file).expect("the file must be readable");
            // Match the actual import forms, not the bare word: a comment
            // saying "this module must not depend on GPUI" is fine.
            for pattern in ["use gpui", "extern crate gpui", "gpui::"] {
                assert!(
                    !source.contains(pattern),
                    "{} must not reference gpui (found `{pattern}`)",
                    file.display()
                );
            }
        }
    }
}

#[test]
fn the_engine_does_not_depend_on_the_scene_or_app_layers() {
    for file in module_files("engine") {
        let source = std::fs::read_to_string(&file).expect("the file must be readable");
        assert!(
            !source.contains("crate::scene"),
            "{} must not depend on scene",
            file.display()
        );
        assert!(
            !source.contains("crate::app"),
            "{} must not depend on app",
            file.display()
        );
    }
}
