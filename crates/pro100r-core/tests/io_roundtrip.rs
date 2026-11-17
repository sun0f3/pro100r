use pro100r_core::cutting::SheetFormat;
use pro100r_core::decor::WOOD;
use pro100r_core::document::{
    CollisionMode, Group, GroupId, Material, Orientation, Panel, Project, Room, View,
};
use pro100r_core::geometry::Vec3;
use pro100r_core::io::schema::{LoadError, ProjectFile};
use pro100r_core::io::storage;

fn sample_project() -> (Project, View, CollisionMode) {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut project = Project::new("Кухня", room);

    let mut panel = Panel::new(Vec3::new(1000.0, 200.0, 300.0), Orientation::LengthAlongY);
    panel.length = 1234.0;
    panel.width = 567.0;
    panel.thickness = 25.0;
    panel.material = Material::Mdf;
    panel.color = [10, 20, 30];
    panel.decor = WOOD;
    panel.name = Some("Полка".into());
    panel.locks.length = true;
    panel.locks.width = false;
    panel.locks.thickness = false;
    project.panels.push(panel);

    (project, View::Top, CollisionMode::Advanced)
}

#[test]
fn a_project_survives_a_json_round_trip() {
    let (project, view, mode) = sample_project();
    let file = ProjectFile::from_project(&project, view, mode);
    let json = serde_json::to_string_pretty(&file).unwrap();
    let parsed: ProjectFile = serde_json::from_str(&json).unwrap();
    let (restored, rview, rmode) = parsed.into_project().unwrap();

    assert_eq!(restored.name, project.name);
    assert_eq!(restored.room, project.room);
    assert_eq!(restored.panels.len(), 1);

    let before = &project.panels[0];
    let after = &restored.panels[0];
    assert_eq!(after.position, before.position);
    assert_eq!(after.length, before.length);
    assert_eq!(after.width, before.width);
    assert_eq!(after.thickness, before.thickness);
    assert_eq!(after.orientation, before.orientation);
    assert_eq!(after.material, before.material);
    assert_eq!(after.color, before.color);
    assert_eq!(after.decor, before.decor);
    assert_eq!(after.name, before.name);
    assert_eq!(after.locks, before.locks);

    assert_eq!(rview, View::Top);
    assert_eq!(rmode, CollisionMode::Advanced);
}

#[test]
fn the_saved_json_records_the_schema_version() {
    let (project, view, mode) = sample_project();
    let file = ProjectFile::from_project(&project, view, mode);
    let json = serde_json::to_string(&file).unwrap();
    assert!(
        json.contains("\"schema_version\":1"),
        "the schema version must be written"
    );
}

#[test]
fn an_unknown_schema_version_is_reported() {
    let json = r#"{"schema_version":999,"name":"x","room":{"width":1,"depth":1,"height":1},"panels":[],"view":"Perspective","collision_mode":"Basic"}"#;
    let file: ProjectFile = serde_json::from_str(json).unwrap();
    assert!(matches!(
        file.into_project(),
        Err(pro100r_core::io::schema::LoadError::UnsupportedVersion { found: 999 })
    ));
}

#[test]
fn saving_to_an_explicit_path_creates_missing_directories() {
    let dir = std::env::temp_dir().join("pro100r-save-to-test");
    std::fs::remove_dir_all(&dir).ok();
    let path = dir.join("nested").join("Кухня.json");
    let (project, view, mode) = sample_project();

    storage::save_to(&path, &project, view, mode).unwrap();

    assert!(path.exists(), "the save must create the parent directory");
    let (loaded, lview, lmode) = storage::load(&path).unwrap();
    assert_eq!(loaded.name, "Кухня");
    assert_eq!(loaded.panels.len(), 1);
    assert_eq!(lview, View::Top);
    assert_eq!(lmode, CollisionMode::Advanced);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_project_list_reads_the_names_and_skips_other_json() {
    let dir = std::env::temp_dir().join("pro100r-project-list-test");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let file = ProjectFile::from_project(
        &Project::new("Кухня", room),
        View::Perspective,
        CollisionMode::Basic,
    );
    std::fs::write(
        dir.join("kitchen.json"),
        serde_json::to_string(&file).unwrap(),
    )
    .unwrap();
    let file = ProjectFile::from_project(
        &Project::new("Спальня", room),
        View::Top,
        CollisionMode::Advanced,
    );
    std::fs::write(
        dir.join("bedroom.json"),
        serde_json::to_string(&file).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("notes.json"), "{\"not\": \"a project\"}").unwrap();

    let mut names: Vec<String> = storage::list_projects_in(&dir)
        .into_iter()
        .map(|project| project.name)
        .collect();
    names.sort();
    assert_eq!(names, vec!["Кухня".to_string(), "Спальня".to_string()]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn saving_and_loading_a_file_preserves_the_project() {
    let dir = std::env::temp_dir().join("pro100r-io-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("roundtrip.json");
    let (project, view, mode) = sample_project();

    std::fs::write(
        &path,
        serde_json::to_string_pretty(&ProjectFile::from_project(&project, view, mode)).unwrap(),
    )
    .unwrap();
    let (loaded, lview, lmode) = storage::load(&path).unwrap();

    assert_eq!(loaded.panels[0].length, 1234.0);
    assert_eq!(loaded.panels[0].name.as_deref(), Some("Полка"));
    assert_eq!(lview, View::Top);
    assert_eq!(lmode, CollisionMode::Advanced);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_old_file_without_decor_loads_flat() {
    let (project, view, mode) = sample_project();
    let file = ProjectFile::from_project(&project, view, mode);
    let mut json = serde_json::to_value(&file).unwrap();
    json["panels"][0]
        .as_object_mut()
        .expect("a panel object")
        .remove("decor");
    let parsed: ProjectFile = serde_json::from_value(json).unwrap();
    let (restored, _, _) = parsed.into_project().unwrap();
    assert_eq!(restored.panels[0].decor, pro100r_core::decor::FLAT);
}

/// A project with a two-panel group.
fn grouped_project() -> Project {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut project = Project::new("Шкаф", room);
    let group = Group::new(GroupId::new(7), "Frame");
    for x in [1000.0, 2000.0] {
        let mut panel = Panel::new(Vec3::new(x, 1000.0, 800.0), Orientation::LengthAlongZ);
        panel.group = Some(group.id);
        project.panels.push(panel);
    }
    project.groups.push(group);
    project
}

#[test]
fn groups_survive_a_json_round_trip() {
    let project = grouped_project();
    let file = ProjectFile::from_project(&project, View::Perspective, CollisionMode::Basic);
    let json = serde_json::to_string_pretty(&file).unwrap();
    let parsed: ProjectFile = serde_json::from_str(&json).unwrap();
    let (restored, _, _) = parsed.into_project().unwrap();

    assert_eq!(restored.groups.len(), 1);
    assert_eq!(restored.groups[0].name, "Frame");
    assert_eq!(restored.groups[0].id, GroupId::new(7));
    assert_eq!(restored.panels[0].group, Some(GroupId::new(7)));
    assert_eq!(restored.panels[1].group, Some(GroupId::new(7)));
}

#[test]
fn an_old_file_without_groups_loads_with_no_groups() {
    let project = grouped_project();
    let file = ProjectFile::from_project(&project, View::Perspective, CollisionMode::Basic);
    let mut json = serde_json::to_value(&file).unwrap();
    json.as_object_mut()
        .expect("a project object")
        .remove("groups");
    for panel in json["panels"].as_array_mut().expect("panels") {
        panel.as_object_mut().expect("a panel").remove("group");
    }
    let parsed: ProjectFile = serde_json::from_value(json).unwrap();
    let (restored, _, _) = parsed.into_project().unwrap();
    assert!(restored.groups.is_empty());
    assert!(restored.panels.iter().all(|panel| panel.group.is_none()));
}

#[test]
fn a_panel_naming_a_missing_group_is_rejected() {
    let project = grouped_project();
    let file = ProjectFile::from_project(&project, View::Perspective, CollisionMode::Basic);
    let mut json = serde_json::to_value(&file).unwrap();
    json["groups"] = serde_json::json!([]);
    let parsed: ProjectFile = serde_json::from_value(json).unwrap();
    assert!(matches!(
        parsed.into_project(),
        Err(LoadError::Invalid(message)) if message.contains("missing group")
    ));
}

#[test]
fn duplicate_group_ids_are_rejected() {
    let project = grouped_project();
    let file = ProjectFile::from_project(&project, View::Perspective, CollisionMode::Basic);
    let mut json = serde_json::to_value(&file).unwrap();
    let group = json["groups"][0].clone();
    json["groups"] = serde_json::json!([group.clone(), group]);
    let parsed: ProjectFile = serde_json::from_value(json).unwrap();
    assert!(matches!(
        parsed.into_project(),
        Err(LoadError::Invalid(message)) if message.contains("duplicate group id")
    ));
}

fn room() -> Room {
    Room::new(4000.0, 3000.0, 2500.0).unwrap()
}

#[test]
fn the_sheet_format_round_trips_through_a_file() {
    let mut project = Project::new("Test", room());
    project.sheet = SheetFormat {
        length: 2440.0,
        width: 1220.0,
        kerf: 3.0,
        trim: 8.0,
    };
    let file = ProjectFile::from_project(&project, View::Perspective, CollisionMode::Basic);
    let json = serde_json::to_string(&file).unwrap();
    let (loaded, _, _) = serde_json::from_str::<ProjectFile>(&json)
        .unwrap()
        .into_project()
        .unwrap();
    assert_eq!(loaded.sheet, project.sheet);
}

#[test]
fn a_file_without_a_sheet_loads_the_default_format() {
    let file = ProjectFile::from_project(
        &Project::new("Test", room()),
        View::Perspective,
        CollisionMode::Basic,
    );
    let json = serde_json::to_value(&file).unwrap();
    let mut object = json.as_object().unwrap().clone();
    object.remove("sheet");
    let restored: ProjectFile = serde_json::from_value(serde_json::Value::Object(object)).unwrap();
    let (project, _, _) = restored.into_project().unwrap();
    assert_eq!(project.sheet, SheetFormat::default());
}
