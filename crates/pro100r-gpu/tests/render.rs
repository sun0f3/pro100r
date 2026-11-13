//! Headless P1 checks: the GPU scene (room + instanced panels), reversed
//! depth and near/far from the scene bounds. Skipped with a reason when the
//! machine has no adapter; `PRO100R_REQUIRE_GPU=1` turns the skip into a
//! failure.

use pro100r_core::collision::EngineConflictReport;
use pro100r_core::document::{Orientation, Panel, Project, Room, View};
use pro100r_core::geometry::Vec3;
use pro100r_core::scene::camera::{Camera, VIEWPORT};
use pro100r_core::scene::describe::SceneOptions;
use pro100r_core::scene::render::{
    ContactDraw, EdgeKind, EdgeSegment, PanelInstance, Quad, RenderScene,
};
use pro100r_gpu::Renderer;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    samples: u32,
}

fn gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let Some(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        if std::env::var_os("PRO100R_REQUIRE_GPU").is_some() {
            panic!("PRO100R_REQUIRE_GPU is set, but there is no GPU adapter");
        }
        eprintln!("skipping: no GPU adapter");
        return None;
    };
    let samples = if adapter
        .get_texture_format_features(wgpu::TextureFormat::Rgba8Unorm)
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
    {
        4
    } else {
        1
    };
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("pro100r-gpu test"),
            ..Default::default()
        },
        None,
    ))
    .expect("the adapter must open a device");
    Some(Gpu {
        device,
        queue,
        samples,
    })
}

const SIZE: [u32; 2] = [256, 256];

fn padded_row(width: u32) -> u32 {
    (width * 4).div_ceil(256) * 256
}

fn render(gpu: &Gpu, renderer: &mut Renderer, scene: &RenderScene) -> Vec<u8> {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("pro100r-gpu test"),
        });
    renderer.render(scene, &mut encoder, SIZE, 1.0);
    let bytes_per_row = padded_row(SIZE[0]);
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pro100r-gpu readback"),
        size: u64::from(bytes_per_row) * u64::from(SIZE[1]),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    {
        let texture = renderer.color_texture().expect("a rendered color texture");
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(SIZE[1]),
                },
            },
            wgpu::Extent3d {
                width: SIZE[0],
                height: SIZE[1],
                depth_or_array_layers: 1,
            },
        );
    }
    gpu.queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = gpu.device.poll(wgpu::Maintain::Wait);
    let pixels = slice.get_mapped_range().to_vec();
    pixels
}

fn centre(data: &[u8]) -> [u8; 4] {
    let at = (SIZE[1] / 2 * padded_row(SIZE[0]) + SIZE[0] / 2 * 4) as usize;
    data[at..at + 4].try_into().expect("four channels")
}

fn room() -> Room {
    Room::new(4000.0, 3000.0, 2500.0).expect("valid room")
}

fn camera(room: &Room) -> Camera {
    Camera::for_view(View::Perspective, room, VIEWPORT)
}

fn panel(center: Vec3, size: f64, color: [u8; 3]) -> Panel {
    let mut panel = Panel::new(center, Orientation::LengthAlongX);
    panel.length = size;
    panel.width = size;
    panel.thickness = size;
    panel.color = color;
    panel
}

fn empty_project(room: &Room) -> Project {
    Project::new("GPU", *room)
}

fn scene(project: &Project, camera: &Camera) -> RenderScene {
    RenderScene::build(
        project,
        camera,
        &EngineConflictReport::default(),
        &SceneOptions::new(View::Perspective),
    )
}

#[test]
fn a_near_panel_occludes_the_far_one() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = camera(&room);
    let forward = (camera.target - camera.position()).normalized();
    let near_center = camera.target;
    let far_center = camera.target + forward * 900.0;

    let near = panel(near_center, 900.0, [220, 130, 50]);
    let far = panel(far_center, 500.0, [50, 110, 220]);

    let mut project = empty_project(&room);
    project.panels.push(near.clone());
    project.panels.push(far.clone());
    let both = scene(&project, &camera);

    let mut far_only_project = empty_project(&room);
    far_only_project.panels.push(far);
    let far_only = scene(&far_only_project, &camera);

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    assert_eq!(renderer.size(), None);
    assert_eq!(renderer.sample_count(), gpu.samples);

    let with_near = render(&gpu, &mut renderer, &both);
    assert_eq!(renderer.size(), Some(SIZE));
    let pixel = centre(&with_near);
    assert!(
        pixel[0] > pixel[2],
        "the near (orange) panel must cover the centre, got {pixel:?}"
    );

    let without_near = render(&gpu, &mut renderer, &far_only);
    let pixel = centre(&without_near);
    assert!(
        pixel[2] > pixel[0],
        "the far (blue) panel must cover the centre without the near one, got {pixel:?}"
    );
    assert_ne!(with_near, without_near);
}

#[test]
fn an_orthographic_view_renders_the_panel() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = Camera::for_view(View::Top, &room, VIEWPORT);
    let mut project = empty_project(&room);
    let mut panel = panel(camera.target, 900.0, [220, 130, 50]);
    panel.thickness = 100.0;
    project.panels.push(panel);
    let scene = scene(&project, &camera);

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    let image = render(&gpu, &mut renderer, &scene);
    let pixel = centre(&image);
    assert!(
        pixel[0] > pixel[2],
        "the panel must cover the centre in Top view, got {pixel:?}"
    );
}

#[test]
fn a_translucent_decal_draws() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let (right, up) = camera.screen_basis();
    let center = camera.target;
    let half = 300.0;
    let corners = [
        center - right * half - up * half,
        center + right * half - up * half,
        center + right * half + up * half,
        center - right * half + up * half,
    ];
    let scene = RenderScene {
        room: Vec::new(),
        panels: Vec::new(),
        lines: Vec::new(),
        decals: vec![Quad {
            corners,
            color: [255, 0, 0, 128],
        }],
        contacts: Vec::new(),
        bounds: room.bounds(),
        camera,
        background: [255, 255, 255, 255],
        selection: [0.2, 0.52, 1.0, 0.3],
    };

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    let image = render(&gpu, &mut renderer, &scene);
    let pixel = centre(&image);
    assert!(
        pixel[0] > pixel[1] + 20 && pixel[0] > pixel[2] + 20,
        "the red decal must tint the white background, got {pixel:?}"
    );
}

fn empty_scene(camera: Camera, room: &Room) -> RenderScene {
    RenderScene {
        room: Vec::new(),
        panels: Vec::new(),
        lines: Vec::new(),
        decals: Vec::new(),
        contacts: Vec::new(),
        bounds: room.bounds(),
        camera,
        background: [255, 255, 255, 255],
        selection: [0.2, 0.52, 1.0, 0.3],
    }
}

fn world(point: Vec3) -> [f32; 3] {
    [point.x as f32, point.y as f32, point.z as f32]
}

fn count_red(data: &[u8]) -> usize {
    data.as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 150 && pixel[1] < 120 && pixel[2] < 120)
        .count()
}

#[test]
fn a_thicker_line_covers_more_pixels() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    let (right, _) = camera.screen_basis();
    let center = camera.target;
    let line = |width: f32| EdgeSegment {
        from: world(center - right * 700.0),
        to: world(center + right * 700.0),
        color: [220, 0, 0, 255],
        width,
        kind: EdgeKind::Body,
    };
    let mut thin = empty_scene(camera, &room);
    thin.lines.push(line(1.0));
    let mut thick = empty_scene(camera, &room);
    thick.lines.push(line(3.0));

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    let thin_pixels = count_red(&render(&gpu, &mut renderer, &thin));
    let thick_pixels = count_red(&render(&gpu, &mut renderer, &thick));
    assert!(
        thick_pixels > thin_pixels + 10,
        "3 px line {thick_pixels} should cover more than 1 px {thin_pixels}"
    );
}

#[test]
fn a_line_behind_a_panel_is_hidden() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = camera(&room);
    let forward = (camera.target - camera.position()).normalized();
    let (right, _) = camera.screen_basis();
    let near = panel(camera.target, 900.0, [220, 130, 50]);
    let far = panel(camera.target + forward * 900.0, 500.0, [50, 110, 220]);
    let mut project = empty_project(&room);
    project.panels.push(near);
    project.panels.push(far);
    let mut scene = scene(&project, &camera);
    scene.lines.push(EdgeSegment {
        from: world(camera.target + forward * 900.0 - right * 200.0),
        to: world(camera.target + forward * 900.0 + right * 200.0),
        color: [0, 255, 0, 255],
        width: 3.0,
        kind: EdgeKind::Body,
    });

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    let image = render(&gpu, &mut renderer, &scene);
    let pixel = centre(&image);
    assert!(
        pixel[1] < pixel[0],
        "the green line behind the near panel must be hidden, got {pixel:?}"
    );
}

#[test]
fn a_line_crossing_the_near_plane_is_clipped() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let eye = camera.position();
    let forward = camera.view_direction();
    let (right, _) = camera.screen_basis();
    let mut scene = empty_scene(camera, &room);
    scene.lines.push(EdgeSegment {
        from: world(eye - forward * 500.0 - right * 800.0),
        to: world(camera.target + right * 800.0),
        color: [220, 0, 0, 255],
        width: 3.0,
        kind: EdgeKind::Body,
    });

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    let image = render(&gpu, &mut renderer, &scene);
    assert!(
        count_red(&image) > 0,
        "the front part of the clipped line must draw"
    );
}

#[test]
fn a_contact_patch_draws_through_a_panel() {
    let Some(gpu) = gpu() else {
        return;
    };
    let room = room();
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let (right, up) = camera.screen_basis();
    let center = camera.target;
    let half = 220.0;
    let corners = [
        center - right * half - up * half,
        center + right * half - up * half,
        center + right * half + up * half,
        center - right * half + up * half,
    ];
    let panel = PanelInstance {
        center: world(center),
        half: [400.0, 400.0, 400.0],
        color: [220, 130, 50, 255],
        flags: 0,
        length_axis: 0,
        width_axis: 1,
        decor: 0,
    };
    let scene = RenderScene {
        room: Vec::new(),
        panels: vec![panel],
        lines: Vec::new(),
        decals: Vec::new(),
        contacts: vec![ContactDraw {
            corners,
            fill: [0, 255, 0, 255],
            rim: [0, 180, 0, 255],
            rim_width: 2.0,
        }],
        bounds: room.bounds(),
        camera,
        background: [255, 255, 255, 255],
        selection: [0.2, 0.52, 1.0, 0.3],
    };

    let mut renderer = Renderer::new(
        gpu.device.clone(),
        gpu.queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
        gpu.samples,
    );
    let image = render(&gpu, &mut renderer, &scene);
    let pixel = centre(&image);
    assert!(
        pixel[1] > pixel[0] && pixel[1] > pixel[2],
        "the contact fill must draw over the panel, got {pixel:?}"
    );
}
