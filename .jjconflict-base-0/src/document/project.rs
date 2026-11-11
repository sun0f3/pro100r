use crate::document::panel::Panel;
use crate::document::room::Room;

/// The project: a named room and the panels placed in it. The live document
/// is the triple `(Project, View, CollisionMode)` held by the engine; there
/// is no separate `Document` type.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    pub room: Room,
    pub panels: Vec<Panel>,
}

impl Project {
    pub fn new(name: impl Into<String>, room: Room) -> Project {
        Project {
            name: name.into(),
            room,
            panels: Vec::new(),
        }
    }
}
