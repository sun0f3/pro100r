//! The egui-wgpu bridge: install the renderer into the callback resources and
//! add one paint callback per viewport frame.

use std::sync::atomic::{AtomicBool, Ordering};

use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use pro100r_core::scene::render::RenderScene;

use crate::Renderer;

static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Whether a renderer has been installed for this process.
pub fn installed() -> bool {
    INSTALLED.load(Ordering::Relaxed)
}

/// Creates the renderer once and puts it into `egui_wgpu`'s callback
/// resources. Cheap to call every frame.
pub fn install(rs: &egui_wgpu::RenderState) -> bool {
    {
        let mut renderer = rs.renderer.write();
        if renderer.callback_resources.contains::<Renderer>() {
            INSTALLED.store(true, Ordering::Relaxed);
            return true;
        }
        let samples = if rs
            .adapter
            .get_texture_format_features(rs.target_format)
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
        {
            4
        } else {
            1
        };
        renderer.callback_resources.insert(Renderer::new(
            rs.device.clone(),
            rs.queue.clone(),
            rs.target_format,
            samples,
        ));
    }
    INSTALLED.store(true, Ordering::Relaxed);
    true
}

/// The viewport's paint callback: one scene, drawn into its own target and
/// blitted into egui's pass.
pub struct ViewportCallback {
    rect: egui::Rect,
    scene: RenderScene,
}

impl ViewportCallback {
    pub fn new(rect: egui::Rect, scene: RenderScene) -> Self {
        Self { rect, scene }
    }

    fn size_px(&self, screen: &ScreenDescriptor) -> [u32; 2] {
        let pixels_per_point = screen.pixels_per_point.max(0.1);
        [
            (self.rect.width() * pixels_per_point).round().max(1.0) as u32,
            (self.rect.height() * pixels_per_point).round().max(1.0) as u32,
        ]
    }
}

impl CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(renderer) = callback_resources.get_mut::<Renderer>() else {
            return Vec::new();
        };
        renderer.render(
            &self.scene,
            encoder,
            self.size_px(screen),
            screen.pixels_per_point,
        );
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(renderer) = callback_resources.get::<Renderer>() else {
            return;
        };
        renderer.paint(render_pass, &info);
    }
}
