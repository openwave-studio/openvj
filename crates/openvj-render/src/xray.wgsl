// The X-Ray effect (see xray.rs): anatomy meshes drawn over a picture where a head was
// tracked. The glow is X-Ray Mirror's (Hashem Al-Ghaili, MIT): surfaces light up where
// they turn away from the viewer and stay see-through where they face them.

struct U {
    // Rows of the matrix from head coordinates (cm) to the picture: x and y in picture
    // widths from the top left (y down), z smaller towards the viewer.
    head0: vec4f,
    head1: vec4f,
    head2: vec4f,
    // Rows of the mesh's own placement in head coordinates (size, jaw swing, swell).
    local0: vec4f,
    local1: vec4f,
    local2: vec4f,
    // rgb and opacity.
    colour: vec4f,
    // gain, feather, 1 to fade out down the neck, unused.
    look: vec4f,
    // The part of the picture the target shows (x and y scale), the picture's height over
    // its width, unused.
    screen: vec4f,
}

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var src: texture_2d<f32>;

struct FullOut {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> FullOut {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    var out: FullOut;
    out.pos = vec4f(p * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(p.x, 1.0 - p.y);
    return out;
}

@fragment
fn fs_copy(in: FullOut) -> @location(0) vec4f {
    return textureSampleLevel(src, samp, in.uv, 0.0);
}

struct MeshOut {
    @builtin(position) pos: vec4f,
    @location(0) normal: vec3f,
    // Height in head coordinates, for the fade down the neck.
    @location(1) height: f32,
}

fn rows(a: vec4f, b: vec4f, c: vec4f, p: vec4f) -> vec3f {
    return vec3f(dot(a, p), dot(b, p), dot(c, p));
}

@vertex
fn vs_mesh(@location(0) position: vec3f, @location(1) normal: vec3f) -> MeshOut {
    let local = rows(u.local0, u.local1, u.local2, vec4f(position, 1.0));
    let pic = rows(u.head0, u.head1, u.head2, vec4f(local, 1.0));
    let uv = (vec2f(pic.x, pic.y / u.screen.z) - 0.5) / u.screen.xy + 0.5;
    var out: MeshOut;
    out.pos = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.5, 1.0);
    let n = rows(u.local0, u.local1, u.local2, vec4f(normal, 0.0));
    out.normal = rows(u.head0, u.head1, u.head2, vec4f(n, 0.0));
    out.height = local.y;
    return out;
}

// How much of a fragment is drawn: surfaces turning away at the outline fade out (Feather),
// and the neck fades instead of ending in a hard edge.
fn softness(in: MeshOut, facing: f32) -> f32 {
    var soft = 1.0;
    if u.look.y > 0.001 {
        soft = smoothstep(0.0, u.look.y, facing);
    }
    if u.look.z > 0.5 {
        soft *= smoothstep(-12.4, -9.2, in.height);
    }
    return soft;
}

// Edges glow, flat areas stay see-through. Drawn additively; the target keeps its alpha.
@fragment
fn fs_glow(in: MeshOut) -> @location(0) vec4f {
    let facing = abs(normalize(in.normal).z);
    let rim = pow(1.0 - facing, 2.1);
    let a = clamp((0.035 + 0.95 * rim) * u.look.x * u.colour.a, 0.0, 4.0) * softness(in, facing);
    return vec4f(u.colour.rgb * a, 0.0);
}

// The dark veil in the shape of the head that hides the real face.
@fragment
fn fs_veil(in: MeshOut) -> @location(0) vec4f {
    let facing = abs(normalize(in.normal).z);
    return vec4f(u.colour.rgb, u.colour.a * softness(in, facing));
}
