use pro100r_core::collision::EngineConflictReport;
use pro100r_core::document::{Project, Room, View};
use pro100r_core::scene::camera::{Camera, VIEWPORT};
use pro100r_core::scene::describe::{SceneDescription, ScenePrimitive};

fn main() {
    let project = Project::new("Preview", Room::new(4000.0, 3000.0, 2500.0).unwrap());
    let views = [
        ("perspective", View::Perspective),
        ("front", View::Front),
        ("rear", View::Rear),
        ("top", View::Top),
        ("bottom", View::Bottom),
    ];
    for (name, view) in views {
        let camera = Camera::for_view(view, &project.room, VIEWPORT);
        let scene = SceneDescription::build(
            &project,
            &camera,
            &EngineConflictReport::default(),
            &pro100r_core::scene::describe::SceneOptions::new(view),
        );
        let mut out = String::new();
        for p in &scene.primitives {
            match p {
                ScenePrimitive::Quad { corners, color } => {
                    let mut pts = Vec::new();
                    let mut ok = true;
                    for c in corners {
                        match camera.project(*c, VIEWPORT) {
                            Some(s) => pts.push([s.0, s.1]),
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok {
                        out.push_str(&format!(
                            "{{\"t\":\"q\",\"p\":{:?},\"c\":{:?}}}\n",
                            pts, color
                        ));
                    }
                }
                ScenePrimitive::Line {
                    from, to, color, ..
                } => {
                    if let (Some(a), Some(b)) = (
                        camera.project(*from, VIEWPORT),
                        camera.project(*to, VIEWPORT),
                    ) {
                        out.push_str(&format!(
                            "{{\"t\":\"l\",\"p\":[[{},{}],[{},{}]],\"c\":{:?}}}\n",
                            a.0, a.1, b.0, b.1, color
                        ));
                    }
                }
            }
        }
        std::fs::write(format!("/tmp/scene_{name}.json"), out).unwrap();
    }
}
