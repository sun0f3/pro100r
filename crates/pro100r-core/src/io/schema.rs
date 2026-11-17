use crate::cutting::SheetFormat;
use crate::document::panel::{DimensionLocks, Material, Orientation, Panel};
use crate::document::project::Project;
use crate::document::room::{Room, RoomError};
use crate::document::session::{CollisionMode, View};
use crate::document::{Group, GroupId};
use crate::geometry::Vec3;
use std::collections::BTreeSet;

/// The schema version written into every saved project. Bump on a breaking
/// change to the format; loaders must handle older versions explicitly.
pub const SCHEMA_VERSION: u32 = 1;

/// Why a saved project could not be turned back into a live document.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadError {
    /// The file was written by a different (incompatible) schema version.
    UnsupportedVersion { found: u32 },
    /// The file parsed but its contents violate the document invariants.
    Invalid(String),
}

/// The versioned JSON representation of the saved document: the project plus
/// the session state (view, collision mode) needed to restore the context.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ProjectFile {
    pub schema_version: u32,
    pub name: String,
    pub room: RoomFile,
    pub panels: Vec<PanelFile>,
    /// Missing in older files: they load with no groups.
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Missing in older files: they load with the default sheet.
    #[serde(default)]
    pub sheet: SheetFormat,
    pub view: View,
    pub collision_mode: CollisionMode,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct RoomFile {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct PanelFile {
    pub position: [f64; 3],
    pub length: f64,
    pub width: f64,
    pub thickness: f64,
    pub orientation: Orientation,
    pub material: Material,
    pub color: [u8; 3],
    /// Missing in older files: they load as flat.
    #[serde(default)]
    pub decor: u8,
    pub name: Option<String>,
    pub locks: LocksFile,
    /// Missing in older files: the panel belongs to no group.
    #[serde(default)]
    pub group: Option<GroupId>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct LocksFile {
    pub length: bool,
    pub width: bool,
    pub thickness: bool,
}

impl ProjectFile {
    /// The savable representation of the live document triple.
    pub fn from_project(
        project: &Project,
        view: View,
        collision_mode: CollisionMode,
    ) -> ProjectFile {
        ProjectFile {
            schema_version: SCHEMA_VERSION,
            name: project.name.clone(),
            room: RoomFile {
                width: project.room.width,
                depth: project.room.depth,
                height: project.room.height,
            },
            panels: project
                .panels
                .iter()
                .map(|p| PanelFile {
                    position: [p.position.x, p.position.y, p.position.z],
                    length: p.length,
                    width: p.width,
                    thickness: p.thickness,
                    orientation: p.orientation,
                    material: p.material,
                    color: p.color,
                    decor: p.decor,
                    name: p.name.clone(),
                    locks: LocksFile {
                        length: p.locks.length,
                        width: p.locks.width,
                        thickness: p.locks.thickness,
                    },
                    group: p.group,
                })
                .collect(),
            groups: project.groups.clone(),
            sheet: project.sheet,
            view,
            collision_mode,
        }
    }

    /// Rebuilds the live document triple. Rejects files written by a
    /// different schema version and files violating the invariants —
    /// never silently misreads them.
    pub fn into_project(self) -> Result<(Project, View, CollisionMode), LoadError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(LoadError::UnsupportedVersion {
                found: self.schema_version,
            });
        }
        let room = Room::new(self.room.width, self.room.depth, self.room.height)
            .map_err(|error| LoadError::Invalid(format!("invalid room: {error:?}")))?;
        let mut project = Project::new(self.name, room);
        let mut group_ids = BTreeSet::new();
        for group in &self.groups {
            if !group_ids.insert(group.id) {
                return Err(LoadError::Invalid(format!(
                    "duplicate group id {}",
                    group.id.get()
                )));
            }
        }
        project.groups = self.groups;
        project.sheet = self.sheet;
        for (index, panel) in self.panels.into_iter().enumerate() {
            if let Some(group) = panel.group {
                if !group_ids.contains(&group) {
                    return Err(LoadError::Invalid(format!(
                        "panel {index} names missing group {}",
                        group.get()
                    )));
                }
            }
            let [x, y, z] = panel.position;
            let mut rebuilt = Panel::new(Vec3::new(x, y, z), panel.orientation);
            rebuilt.length = panel.length;
            rebuilt.width = panel.width;
            rebuilt.thickness = panel.thickness;
            rebuilt.material = panel.material;
            rebuilt.color = panel.color;
            rebuilt.decor = panel.decor;
            rebuilt.name = panel.name;
            rebuilt.locks = DimensionLocks {
                length: panel.locks.length,
                width: panel.locks.width,
                thickness: panel.locks.thickness,
            };
            rebuilt.group = panel.group;
            if rebuilt.length <= 0.0 || rebuilt.width <= 0.0 || rebuilt.thickness <= 0.0 {
                return Err(LoadError::Invalid(format!(
                    "panel {index} has a non-positive dimension"
                )));
            }
            project.panels.push(rebuilt);
        }
        Ok((project, self.view, self.collision_mode))
    }
}

impl From<RoomError> for LoadError {
    fn from(error: RoomError) -> Self {
        LoadError::Invalid(format!("invalid room: {error:?}"))
    }
}
