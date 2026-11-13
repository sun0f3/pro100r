//! The crate-layering contract.
//!
//! The domain must stay usable without a window: `pro100r-core` and
//! `pro100r-engine` may not depend on a UI toolkit, directly or through a
//! shared crate, and no crate may depend upwards. The compiler cannot express
//! "this crate must not know about egui", so the contract is data here and a
//! check over the workspace manifests.
//!
//! The model comes from either `cargo metadata` (the authoritative graph, used
//! by `cargo xtask`) or from a small manifest reader (used by the tests, which
//! must not shell out to cargo while cargo is running them).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// How a workspace package participates in the layering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// A layered crate: a dependency may only point down the layer stack.
    Layer(u8),
    /// An application or tool binary: it may depend on anything.
    Exempt,
}

/// The layer table. Every workspace package must appear here; a new crate that
/// is not registered fails the check instead of silently escaping it.
pub const TABLE: &[(&str, Class)] = &[
    ("pro100r-core", Class::Layer(2)),
    ("pro100r-engine", Class::Layer(4)),
    ("pro100r-gpu", Class::Layer(5)),
    ("pro100r-ui", Class::Layer(6)),
    ("pro100r", Class::Exempt),
    ("pro100r-xtask", Class::Exempt),
];

/// The crates that bring a window, a GPU surface or a browser into the graph.
///
/// A layered crate below [`UI_MIN_LAYER`] may not reach one of them, directly
/// or transitively: that is what keeps the domain headless and testable.
pub const UI_CRATES: &[&str] = &[
    "egui",
    "eframe",
    "egui-winit",
    "egui-wgpu",
    "egui_glow",
    "epaint",
    "emath",
    "ecolor",
    "winit",
    "wgpu",
    "glow",
    "gpui",
    "gpui-pre",
    "gpui-pre-platform",
    "gpui_platform",
];

/// The lowest layer allowed to depend on a UI crate.
pub const UI_MIN_LAYER: u8 = 5;

/// One package of the workspace graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    /// Every dependency name: workspace packages and external crates alike.
    pub deps: Vec<String>,
}

/// The workspace graph as the checks need it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub packages: Vec<Package>,
}

impl Model {
    /// Every package by name.
    fn by_name(&self) -> BTreeMap<&str, &Package> {
        self.packages
            .iter()
            .map(|package| (package.name.as_str(), package))
            .collect()
    }

    /// The package's dependency closure: its dependencies and everything they
    /// depend on, following workspace packages and keeping external names as
    /// leaves.
    fn closure(&self, package: &Package) -> BTreeSet<String> {
        let by_name = self.by_name();
        let mut seen = BTreeSet::new();
        let mut stack: Vec<&str> = package.deps.iter().map(String::as_str).collect();
        while let Some(name) = stack.pop() {
            if !seen.insert(name.to_string()) {
                continue;
            }
            if let Some(next) = by_name.get(name) {
                stack.extend(next.deps.iter().map(String::as_str));
            }
        }
        seen
    }
}

/// A rule the workspace breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    /// The package is not registered in [`TABLE`].
    Unregistered { package: String },
    /// A layered package depends on a package at the same or a higher layer.
    Upward { package: String, dep: String },
    /// A package below [`UI_MIN_LAYER`] reaches a UI crate, directly or
    /// through its dependency closure.
    ToolkitBelowUi {
        package: String,
        dep: String,
        layer: u8,
    },
}

impl Violation {
    /// A readable message for a build log.
    pub fn message(&self) -> String {
        match self {
            Violation::Unregistered { package } => format!(
                "{package} is not registered in xtask/src/layers.rs TABLE; register it with its layer"
            ),
            Violation::Upward { package, dep } => format!(
                "{package} depends on {dep}, which is at the same or a higher layer; depend downwards only"
            ),
            Violation::ToolkitBelowUi { package, dep, layer } => format!(
                "{package} (layer {layer}) reaches the UI crate {dep}; crates below layer {UI_MIN_LAYER} must stay headless"
            ),
        }
    }
}

/// The class of `name`, if it is registered.
pub fn class_of(name: &str) -> Option<Class> {
    TABLE
        .iter()
        .find(|(crate_name, _)| *crate_name == name)
        .map(|(_, class)| *class)
}

/// Checks the workspace graph against the layering contract.
pub fn check(model: &Model) -> Vec<Violation> {
    let mut violations = Vec::new();
    for package in &model.packages {
        let Some(class) = class_of(&package.name) else {
            violations.push(Violation::Unregistered {
                package: package.name.clone(),
            });
            continue;
        };
        let Class::Layer(layer) = class else {
            continue;
        };
        for dep in &package.deps {
            // A toolkit below the UI layer is the more specific violation; the
            // upward rule does not apply to external crates at all.
            if is_ui_crate(dep) && layer < UI_MIN_LAYER {
                violations.push(Violation::ToolkitBelowUi {
                    package: package.name.clone(),
                    dep: dep.clone(),
                    layer,
                });
                continue;
            }
            let Some(dep_class) = class_of(dep) else {
                continue;
            };
            let Class::Layer(dep_layer) = dep_class else {
                continue;
            };
            if dep_layer >= layer {
                violations.push(Violation::Upward {
                    package: package.name.clone(),
                    dep: dep.clone(),
                });
            }
        }
        // The direct rule does not see a toolkit reached through a shared
        // crate; the closure does.
        for reached in model.closure(package) {
            if is_ui_crate(&reached) && layer < UI_MIN_LAYER && !package.deps.contains(&reached) {
                violations.push(Violation::ToolkitBelowUi {
                    package: package.name.clone(),
                    dep: reached,
                    layer,
                });
            }
        }
    }
    violations.sort_by_key(|violation| format!("{violation:?}"));
    violations.dedup();
    violations
}

/// Whether `name` brings a UI toolkit into the graph.
pub fn is_ui_crate(name: &str) -> bool {
    UI_CRATES
        .iter()
        .any(|ui| ui == &name || name.starts_with(&format!("{ui}-")))
}

/// Builds the model from `cargo metadata --format-version 1 --no-deps` output.
pub fn from_metadata(json: &str) -> Result<Model, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| format!("cargo metadata is not JSON: {error}"))?;
    let packages = value["packages"]
        .as_array()
        .ok_or_else(|| "cargo metadata has no packages array".to_string())?;
    let mut model = Model::default();
    for package in packages {
        let name = package["name"]
            .as_str()
            .ok_or_else(|| "a package has no name".to_string())?
            .to_string();
        let deps = package["dependencies"]
            .as_array()
            .map(|deps| {
                deps.iter()
                    .filter_map(|dep| dep["name"].as_str().map(str::to_string))
                    .fold(Vec::new(), |mut unique, dep| {
                        if !unique.contains(&dep) {
                            unique.push(dep);
                        }
                        unique
                    })
            })
            .unwrap_or_default();
        model.packages.push(Package { name, deps });
    }
    model.packages.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(model)
}

/// Builds the model from the workspace manifests, without invoking cargo.
///
/// This is deliberately a small TOML-subset reader: it reads the package name
/// and the dependency table names, which is all the contract needs. The
/// authoritative graph still comes from `cargo metadata` in `cargo xtask`.
pub fn from_workspace(root: &Path) -> Result<Model, String> {
    let mut manifests = Vec::new();
    for dir in ["crates", "apps"] {
        let dir = root.join(dir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let manifest = entry.path().join("Cargo.toml");
            if manifest.exists() {
                manifests.push(manifest);
            }
        }
    }
    let xtask = root.join("xtask/Cargo.toml");
    if xtask.exists() {
        manifests.push(xtask);
    }
    if manifests.is_empty() {
        return Err(format!("no crate manifests found under {}", root.display()));
    }
    let mut model = Model::default();
    for manifest in manifests {
        let source = std::fs::read_to_string(&manifest)
            .map_err(|error| format!("cannot read {}: {error}", manifest.display()))?;
        model.packages.push(parse_manifest(&source));
    }
    model.packages.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(model)
}

/// Reads a package's name and dependency names from its manifest.
fn parse_manifest(source: &str) -> Package {
    let mut name = String::new();
    let mut deps = Vec::new();
    let mut section = String::new();
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line.trim_matches(|c| c == '[' || c == ']').to_string();
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_matches('"');
        if section == "package" && key == "name" {
            name = line
                .split_once('=')
                .map(|(_, value)| value.trim().trim_matches('"').to_string())
                .unwrap_or_default();
        } else if section.ends_with("dependencies") {
            deps.push(key.to_string());
        }
    }
    deps.sort();
    deps.dedup();
    Package { name, deps }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(packages: &[(&str, &[&str])]) -> Model {
        Model {
            packages: packages
                .iter()
                .map(|(name, deps)| Package {
                    name: name.to_string(),
                    deps: deps.iter().map(|dep| dep.to_string()).collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn the_workspace_satisfies_the_contract() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the workspace root");
        let model = from_workspace(root).expect("the workspace manifests must be readable");
        let violations = check(&model);
        assert!(
            violations.is_empty(),
            "the workspace breaks the layering contract: {:?}",
            violations
                .iter()
                .map(Violation::message)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unregistered_crate_is_an_error() {
        let violations = check(&model(&[("mystery", &["pro100r-core"])]));
        assert!(matches!(
            violations.as_slice(),
            [Violation::Unregistered { package }] if package == "mystery"
        ));
    }

    #[test]
    fn an_upward_dependency_is_an_error() {
        let violations = check(&model(&[
            ("pro100r-core", &["pro100r-ui"]),
            ("pro100r-ui", &[]),
        ]));
        assert!(
            violations
                .iter()
                .any(|violation| matches!(violation, Violation::Upward { dep, .. } if dep == "pro100r-ui")),
            "expected an upward violation, got {violations:?}"
        );
    }

    #[test]
    fn a_toolkit_below_the_ui_layer_is_an_error() {
        let violations = check(&model(&[("pro100r-engine", &["egui"])]));
        assert!(
            violations.iter().any(|violation| matches!(
                violation,
                Violation::ToolkitBelowUi { dep, layer: 4, .. } if dep == "egui"
            )),
            "expected a toolkit violation, got {violations:?}"
        );
    }

    #[test]
    fn a_toolkit_reached_through_a_shared_crate_is_an_error() {
        // `pro100r-core` does not name `egui`, but its dependency does. The
        // direct-edge rule alone would miss this, which is the hole the
        // transitive closure closes.
        let violations = check(&model(&[
            ("pro100r-core", &["theme"]),
            ("theme", &["egui"]),
        ]));
        assert!(
            violations.iter().any(|violation| matches!(
                violation,
                Violation::ToolkitBelowUi { package, dep, .. }
                    if package == "pro100r-core" && dep == "egui"
            )),
            "expected a transitive toolkit violation, got {violations:?}"
        );
    }

    #[test]
    fn the_ui_layer_may_reach_a_toolkit_through_a_shared_crate() {
        let violations = check(&model(&[
            ("pro100r-core", &[]),
            ("pro100r-gpu", &["pro100r-core", "wgpu"]),
            ("pro100r-ui", &["pro100r-gpu", "egui"]),
        ]));
        assert!(
            violations.is_empty(),
            "the UI layer may reach wgpu through pro100r-gpu: {violations:?}"
        );
    }

    #[test]
    fn the_ui_layer_may_depend_on_a_toolkit() {
        let violations = check(&model(&[
            ("pro100r-core", &[]),
            ("pro100r-engine", &["pro100r-core"]),
            ("pro100r-ui", &["pro100r-engine", "pro100r-core", "egui"]),
        ]));
        assert!(
            violations.is_empty(),
            "the UI crate may hold egui: {violations:?}"
        );
    }
}
