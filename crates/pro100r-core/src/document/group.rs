use crate::document::panel::Panel;
use crate::geometry::Aabb;

/// The stable identity of a [`Group`]. A panel refers to its group by id, so
/// deleting a panel or reordering the panel list never re-points a membership.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct GroupId(pub u64);

impl GroupId {
    pub fn new(value: u64) -> Self {
        Self(value)
    }

    /// The raw id, for labels and widget names.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// A named set of panels moved as one object. Groups are flat: a group
/// contains panels, never other groups. The membership itself lives on
/// [`Panel::group`] so the existing complete-panel undo snapshots carry it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
}

impl Group {
    pub fn new(id: GroupId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }

    /// The bounding box that describes the group: the union of the boxes of
    /// the panels that name this group. `None` for a group with no members.
    pub fn aabb(&self, panels: &[Panel]) -> Option<Aabb> {
        let mut members = panels
            .iter()
            .filter(|panel| panel.group == Some(self.id))
            .map(Panel::aabb);
        let first = members.next()?;
        Some(members.fold(first, |union, aabb| {
            Aabb::new(
                crate::geometry::Vec3::new(
                    union.min.x.min(aabb.min.x),
                    union.min.y.min(aabb.min.y),
                    union.min.z.min(aabb.min.z),
                ),
                crate::geometry::Vec3::new(
                    union.max.x.max(aabb.max.x),
                    union.max.y.max(aabb.max.y),
                    union.max.z.max(aabb.max.z),
                ),
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Orientation, Room};
    use crate::geometry::Vec3;

    fn panel(x: f64, z: f64) -> Panel {
        let mut panel = Panel::new(Vec3::new(x, 1000.0, z), Orientation::LengthAlongX);
        panel.length = 600.0;
        panel.width = 400.0;
        panel.thickness = 16.0;
        panel
    }

    #[test]
    fn a_group_aabb_unites_its_members_only() {
        let group = Group::new(GroupId::new(7), "Frame");
        let mut left = panel(1000.0, 500.0);
        let mut right = panel(2000.0, 1500.0);
        left.group = Some(group.id);
        right.group = Some(group.id);
        let stranger = panel(3000.0, 2000.0);

        let aabb = group
            .aabb(&[left, right, stranger])
            .expect("the group has members");
        assert_eq!(aabb.min.x, 700.0);
        assert_eq!(aabb.max.x, 2300.0);
        assert_eq!(aabb.min.z, 492.0);
        assert_eq!(aabb.max.z, 1508.0);
    }

    #[test]
    fn an_empty_group_has_no_aabb() {
        let group = Group::new(GroupId::new(1), "Empty");
        assert!(group.aabb(&[panel(0.0, 0.0)]).is_none());
    }

    #[test]
    fn a_group_belongs_to_the_project() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut project = crate::document::Project::new("Test", room);
        let mut first = panel(1000.0, 500.0);
        let mut second = panel(2000.0, 500.0);
        first.group = Some(GroupId::new(1));
        second.group = Some(GroupId::new(1));
        project.groups.push(Group::new(GroupId::new(1), "Frame"));
        project.panels = vec![first, second];

        assert_eq!(project.group_members(GroupId::new(1)), vec![0, 1]);
        assert!(project.group_aabb(GroupId::new(1)).is_some());
        assert!(project.group(GroupId::new(2)).is_none());
    }
}
