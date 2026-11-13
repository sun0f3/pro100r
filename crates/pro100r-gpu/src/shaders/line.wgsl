// Screen-space line quads: each instance is one segment expanded into a
// two-triangle quad whose width is in logical pixels. Expanding in the vertex
// shader (rather than using LineList) gives width, MSAA coverage and correct
// depth at both endpoints; the opaque pass hides the edges behind panels.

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

struct LineIn {
    @location(0) begin: vec3<f32>,
    @location(1) finish: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) width: f32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) index: u32, line: LineIn) -> VertexOut {
    let a = u.view_proj * vec4<f32>(line.begin, 1.0);
    let b = u.view_proj * vec4<f32>(line.finish, 1.0);

    // Perspective endpoints are clipped against the near plane on the CPU;
    // the guard keeps division finite if a caller bypasses that.
    let ndc_a = a.xy / max(a.w, 1e-6);
    let ndc_b = b.xy / max(b.w, 1e-6);

    // Direction in screen pixels (Y grows downwards). The perpendicular is
    // the line's normal in screen space.
    var direction = vec2<f32>(
        (ndc_b.x - ndc_a.x) * u.viewport.x,
        (ndc_a.y - ndc_b.y) * u.viewport.y,
    );
    let span = length(direction);
    if (span < 1e-5) {
        direction = vec2<f32>(1.0, 0.0);
    } else {
        direction = direction / span;
    }
    let normal = vec2<f32>(-direction.y, direction.x);

    let endpoint = select(0.0, 1.0, index == 2u || index == 4u || index == 5u);
    let side = select(-1.0, 1.0, index == 1u || index == 2u || index == 4u);
    var clip = select(a, b, endpoint > 0.5);

    let offset = normal * (line.width * 0.5);
    let ndc_offset = vec2<f32>(
        offset.x * 2.0 / u.viewport.x,
        -offset.y * 2.0 / u.viewport.y,
    );
    clip = vec4<f32>(clip.xy + ndc_offset * clip.w * side, clip.zw);

    var out: VertexOut;
    out.clip = clip;
    out.color = line.color;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    return in.color;
}
