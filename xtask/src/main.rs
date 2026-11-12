//! `cargo xtask`: the repository checks, from the authoritative cargo graph.
//!
//! Usage: `cargo run -p pro100r-xtask [layers|sources|all]`. Exits with status
//! 1 and a readable list when a contract is broken.

use std::process::ExitCode;

use pro100r_xtask::{layers, source};

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_else(|| "all".to_string());
    let root = workspace_root();
    let mut failures = Vec::new();

    if command == "layers" || command == "all" {
        match metadata_model(&root) {
            Ok(model) => {
                for violation in layers::check(&model) {
                    failures.push(violation.message());
                }
            }
            Err(error) => failures.push(error),
        }
    }
    if command == "sources" || command == "all" {
        failures.extend(source::domain_toolkit_imports(&root));
        failures.extend(source::colours_outside_the_theme(&root));
    }

    if failures.is_empty() {
        println!("pro100r-xtask: all contracts hold");
        ExitCode::SUCCESS
    } else {
        eprintln!("pro100r-xtask: {} violation(s)", failures.len());
        for failure in failures {
            eprintln!("  - {failure}");
        }
        ExitCode::FAILURE
    }
}

/// The workspace root: the directory above this crate.
fn workspace_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the workspace")
        .to_path_buf()
}

/// Builds the layering model from `cargo metadata --no-deps`.
fn metadata_model(root: &std::path::Path) -> Result<layers::Model, String> {
    let output = std::process::Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .arg("metadata")
        .arg("--format-version")
        .arg("1")
        .arg("--no-deps")
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    layers::from_metadata(&String::from_utf8_lossy(&output.stdout))
}
