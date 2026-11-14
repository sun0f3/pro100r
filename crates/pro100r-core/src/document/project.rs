use crate::document::group::{Group, GroupId};
use crate::document::panel::Panel;
use crate::document::room::Room;
use crate::geometry::Aabb;

/// The project: a named room and the panels placed in it. The live document
/// is the triple `(Project, View, CollisionMode)` held by the engine; there
/// is no separate `Document` type.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    pub room: Room,
    pub panels: Vec<Panel>,
    /// The project's groups. A group's membership is stored on its panels
    /// (`Panel::group`), so the list itself only owns identity and name.
    pub groups: Vec<Group>,
}

impl Project {
    pub fn new(name: impl Into<String>, room: Room) -> Project {
        Project {
            name: name.into(),
            room,
            panels: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// The group with this id, if the project has it.
    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|group| group.id == id)
    }

    /// The panel indices that belong to `id`, in document order.
    pub fn group_members(&self, id: GroupId) -> Vec<usize> {
        self.panels
            .iter()
            .enumerate()
            .filter(|(_, panel)| panel.group == Some(id))
            .map(|(index, _)| index)
            .collect()
    }

    /// The box describing the group: the union of its members' boxes.
    pub fn group_aabb(&self, id: GroupId) -> Option<Aabb> {
        self.group(id)?.aabb(&self.panels)
    }
}
