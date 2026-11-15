use std::path::{Path, PathBuf};

use crate::document::project::Project;
use crate::document::session::CollisionMode;
use crate::document::session::View;
use crate::io::schema::ProjectFile;

/// Why a save failed. Displayed in the status line via `to_string()`.
#[derive(Clone, Debug)]
pub enum SaveError {
    Io(String),
    Serialize(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Io(message) => write!(f, "I/O error: {message}"),
            SaveError::Serialize(message) => write!(f, "serialization error: {message}"),
        }
    }
}

/// A recently modified project file, for the startup screen's list.
#[derive(Clone, Debug)]
pub struct RecentProject {
    pub path: PathBuf,
    /// The project's display name, read from the file's contents.
    pub name: String,
    pub modified: std::time::SystemTime,
}

/// The app's user-data directory. The `PRO100R_DATA_DIR` environment
/// variable overrides it, which makes the storage layer testable without
/// touching the user's real data directory.
pub fn data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("PRO100R_DATA_DIR") {
        return PathBuf::from(override_dir);
    }
    // macOS: ~/Library/Application Support/pro100r
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join("Library/Application Support")
        .join("pro100r")
}

/// The directory saved project files live in.
pub fn project_dir() -> PathBuf {
    data_dir().join("projects")
}

/// A sanitized file path for a project name: characters outside the
/// alphanumeric range (non-ASCII letters are kept) become '_', plus `.json`.
pub fn project_path(name: &str) -> PathBuf {
    let sanitized: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    project_dir().join(format!("{sanitized}.json"))
}

/// Saves the document triple to an explicit path, creating the parent
/// directory when it does not exist yet. The file is plain JSON with the
/// schema version from [`ProjectFile`].
pub fn save_to(
    path: &Path,
    project: &Project,
    view: View,
    mode: CollisionMode,
) -> Result<(), SaveError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| SaveError::Io(e.to_string()))?;
        }
    }
    let file = ProjectFile::from_project(project, view, mode);
    let json =
        serde_json::to_string_pretty(&file).map_err(|e| SaveError::Serialize(e.to_string()))?;
    std::fs::write(path, json).map_err(|e| SaveError::Io(e.to_string()))
}

/// Saves the project under its own name. Saving twice under the same name
/// overwrites the same file — one file per project name is the intended
/// behaviour (a full project manager is out of scope).
pub fn save(project: &Project, view: View, mode: CollisionMode) -> Result<PathBuf, SaveError> {
    let path = project_path(&project.name);
    save_to(&path, project, view, mode)?;
    Ok(path)
}

/// Loads a project file written by `save`.
pub fn load(path: &Path) -> Result<(Project, View, CollisionMode), crate::io::schema::LoadError> {
    let json = std::fs::read_to_string(path)
        .map_err(|e| crate::io::schema::LoadError::Invalid(format!("cannot read the file: {e}")))?;
    let file: ProjectFile = serde_json::from_str(&json).map_err(|e| {
        crate::io::schema::LoadError::Invalid(format!("cannot parse the file: {e}"))
    })?;
    file.into_project()
}

/// Every project file in `dir`, newest first. Files that are not project
/// JSON are skipped rather than reported: the directory is shared with
/// whatever else the user keeps there.
pub fn list_projects_in(dir: &Path) -> Vec<RecentProject> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut recent: Vec<RecentProject> = entries
        .flatten()
        .filter(|entry| entry.path().extension().and_then(|e| e.to_str()) == Some("json"))
        .filter_map(|entry| {
            let path = entry.path();
            let modified = entry.metadata().ok()?.modified().ok()?;
            let contents = std::fs::read_to_string(&path).ok()?;
            let file: ProjectFile = serde_json::from_str(&contents).ok()?;
            Some(RecentProject {
                path,
                name: file.name,
                modified,
            })
        })
        .collect();
    recent.sort_by_key(|recent| std::cmp::Reverse(recent.modified));
    recent
}

/// Every project file in the app's data directory, newest first.
pub fn list_projects() -> Vec<RecentProject> {
    list_projects_in(&project_dir())
}

/// Recently modified project files, newest first, up to `limit`.
pub fn list_recent(limit: usize) -> Vec<RecentProject> {
    let mut recent = list_projects();
    recent.truncate(limit);
    recent
}
