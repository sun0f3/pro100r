// Unlit coloured geometry: room surfaces, grid/axis/edge lines and translucent
// decals (the Dev shadow). Colours are sRGB and the target is a gamma-space
// format, so they pass through unchanged; alpha is used by the blended passes.

struct Uniforms {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    light: vec4<f32>,
    selection: vec4<f32>,
    selection_fill: vec4<f32>,
    viewport: vec4<f32>,
    tile: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs(vertex: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = u.view_proj * vec4<f32>(vertex.position, 1.0);
    out.color = vertex.color;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    return in.color;
}
