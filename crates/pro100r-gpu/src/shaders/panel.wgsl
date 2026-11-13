// Panel instances: one cube, one instance per panel. The shading deliberately
// matches the painter's `lit_color` (a per-face factor in sRGB) so P1 is a
// visual no-op on unselected, non-intersecting panels.

struct Uniforms {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    light: vec4<f32>,
    selection: vec4<f32>,
    selection_fill: vec4<f32>,
    viewport: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct InstanceIn {
    @location(2) center: vec3<f32>,
    @location(3) half: vec3<f32>,
    @location(4) color: vec4<f32>,
    @location(5) @interpolate(flat) flags: u32,
    @location(6) @interpolate(flat) axes: u32,
    @location(7) @interpolate(flat) decor: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) flags: u32,
};

@vertex
fn vs(vertex: VertexIn, instance: InstanceIn) -> VertexOut {
    let world = instance.center + vertex.position * instance.half;
    var out: VertexOut;
    out.clip = u.view_proj * vec4<f32>(world, 1.0);
    out.normal = vertex.normal;
    out.color = instance.color;
    out.flags = instance.flags;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    let normal = normalize(in.normal);
    let light = normalize(u.light.xyz);
    let factor = 0.55 + 0.45 * abs(dot(normal, light));
    var color = in.color.rgb * factor;
    if ((in.flags & 1u) != 0u) {
        // The painter draws the selection as a 30 % fill over the room; the
        // CPU premultiplies it the way egui does, in linear space.
        color = u.selection_fill.rgb;
    }
    return vec4<f32>(color, in.color.a);
}
