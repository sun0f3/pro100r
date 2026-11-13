// Panel instances: one cube, one instance per panel. Shading deliberately
// matches the painter's per-face factor in sRGB so P1 is a visual no-op.
// Decor 1 samples the procedural wood texture; the panel colour tints it.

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
@group(1) @binding(0) var wood_texture: texture_2d<f32>;
@group(1) @binding(1) var wood_sampler: sampler;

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
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) decor: u32,
};

fn linear_to_srgb(value: vec3<f32>) -> vec3<f32> {
    let low = value * 12.92;
    let high = 1.055 * pow(value, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, value < vec3<f32>(0.0031308));
}

fn axis_component(value: vec3<f32>, axis: u32) -> f32 {
    if (axis == 0u) {
        return value.x;
    }
    if (axis == 1u) {
        return value.y;
    }
    return value.z;
}

@vertex
fn vs(vertex: VertexIn, instance: InstanceIn) -> VertexOut {
    let world = instance.center + vertex.position * instance.half;

    let length_axis = instance.axes & 3u;
    let width_axis = (instance.axes >> 2u) & 3u;
    let thickness_axis = 3u - length_axis - width_axis;

    // Normals are axis-aligned on the cube.
    var normal_axis = 0u;
    if (abs(vertex.normal.y) > 0.5) {
        normal_axis = 1u;
    } else if (abs(vertex.normal.z) > 0.5) {
        normal_axis = 2u;
    }

    // Large faces: length x width. Side faces: length x thickness. End faces:
    // width x thickness, so the grain still runs along the panel's length.
    var u_axis = length_axis;
    var v_axis = width_axis;
    if (normal_axis == length_axis) {
        u_axis = width_axis;
        v_axis = thickness_axis;
    } else if (normal_axis == width_axis) {
        v_axis = thickness_axis;
    }

    let local = vertex.position * instance.half;
    let u_coord = axis_component(local, u_axis) + axis_component(instance.half, u_axis);
    let v_coord = axis_component(local, v_axis) + axis_component(instance.half, v_axis);

    var out: VertexOut;
    out.clip = u.view_proj * vec4<f32>(world, 1.0);
    out.normal = vertex.normal;
    out.color = instance.color;
    out.flags = instance.flags;
    out.uv = vec2<f32>(u_coord / u.tile.x, v_coord / u.tile.y);
    out.decor = instance.decor;
    return out;
}

@fragment
fn fs(in: VertexOut) -> @location(0) vec4<f32> {
    let wood = textureSample(wood_texture, wood_sampler, in.uv);
    // The texture is sRGB, so sampling returns linear; the rest of this
    // shader works in gamma space like the painter.
    let tint = select(vec3<f32>(1.0), linear_to_srgb(wood.rgb), in.decor == 1u);

    let normal = normalize(in.normal);
    let light = normalize(u.light.xyz);
    let factor = 0.55 + 0.45 * abs(dot(normal, light));
    var color = in.color.rgb * tint * factor;
    if ((in.flags & 1u) != 0u) {
        // The painter draws the selection as a 30 % fill over the room; the
        // CPU premultiplies it the way egui does, in linear space.
        color = u.selection_fill.rgb;
    }
    return vec4<f32>(color, in.color.a);
}
