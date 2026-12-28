// The Shapes generator: every copy is one instanced quad. The vertex shader works out where
// the copy stands (its arrangement), where it is in the wave and what that does to it; the
// fragment shader draws the shape as a distance function and looks its colour up in the
// colour pool strip. `position` and `wave` in openvj-core/src/shapes.rs are the same maths.
//
// It shares the engine's bind group (see shaders.wgsl), with the uniforms read as:
//   params      count, size, spacing, rotation (radians)
//   kind        shape | arrangement << 8 | style << 16 | wave << 24
//   mode        spread | cycle << 8
//   opacity     wave phase 0..1        opaque_base  wave cycles across the arrangement
//   crop        scale, spin, fade and push depth
//   uv_scale    x: 1 when tex_a is a picture to take colours from, y: image tint
//   tex_a       the colour pool, a strip one texel high, or that picture
//   tex_b       the image drawn as the shape (shape 6)

struct Uniforms {
    res: vec2f,
    time: f32,
    beat: f32,
    params: vec4f,
    kind: u32,
    mode: u32,
    opacity: f32,
    opaque_base: f32,
    uv_scale: vec2f,
    uv_offset: vec2f,
    crop: vec4f,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var tex_a: texture_2d<f32>;
@group(0) @binding(3) var tex_b: texture_2d<f32>;

const TAU: f32 = 6.2831853;
const GOLDEN_ANGLE: f32 = 2.3999632;

struct VOut {
    @builtin(position) pos: vec4f,
    // −1..1 across the quad.
    @location(0) local: vec2f,
    // Where in the pool strip the fill and the outline colours are, and the opacity.
    @location(1) @interpolate(flat) look: vec3f,
    // Where the copy rests in the picture, for colours taken from one.
    @location(2) @interpolate(flat) at: vec2f,
};

// The same hash as `unit_hash` in openvj-core/src/palette.rs (PCG).
fn pcg(index: u32, seed: u32) -> f32 {
    var x = index * 747796405u + seed * 2891336453u + 1u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    x = (x >> 22u) ^ x;
    return f32(x >> 8u) / 16777216.0;
}

fn rot(a: f32) -> mat2x2f {
    let c = cos(a);
    let s = sin(a);
    return mat2x2f(c, s, -s, c);
}

fn lattice(p: vec2f, seed: u32) -> f32 {
    let q = vec2i(p);
    return pcg(u32(q.x * 73856093) ^ u32(q.y * 19349663), seed);
}

fn vnoise(p: vec2f, seed: u32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = mix(lattice(i, seed), lattice(i + vec2f(1.0, 0.0), seed), w.x);
    let b = mix(lattice(i + vec2f(0.0, 1.0), seed), lattice(i + vec2f(1.0, 1.0), seed), w.x);
    return mix(a, b, w.y);
}

// Resting place (xyz, in half picture heights) and room (w) of copy i of n.
fn place(arrangement: u32, i: f32, n: f32, aspect: f32, spacing: f32) -> vec4f {
    switch arrangement {
        // Grid, Hex
        case 0u, 1u: {
            let hex = arrangement == 1u;
            let cols = max(ceil(sqrt(n * aspect)), 1.0);
            let rows = ceil(n / cols);
            let row_step = select(1.0, 0.8660254, hex);
            let cell = min(2.0 * aspect / (cols + select(0.0, 0.5, hex)), 2.0 / (rows * row_step)) * spacing;
            let col = i % cols;
            let row = floor(i / cols);
            var shift = 0.0;
            if hex {
                shift = select(-0.25, 0.25, row % 2.0 == 1.0);
            }
            return vec4f((col + 0.5 - cols / 2.0 + shift) * cell, (rows / 2.0 - row - 0.5) * cell * row_step, 0.0, cell);
        }
        // Circle
        case 2u: {
            let r = 0.7 * spacing;
            let a = i / n * TAU;
            return vec4f(r * sin(a), r * cos(a), 0.0, clamp(TAU * r / n, 0.12 * spacing, 0.5 * spacing));
        }
        // Polar: one in the middle, then rings of 6, 12, 18…
        case 3u: {
            let rings = select(ceil((-3.0 + sqrt(9.0 + 12.0 * (n - 1.0))) / 6.0 - 1e-4), 0.0, n - 1.0 < 1.0);
            let cell = 0.95 * spacing / (rings + 0.5);
            if i < 1.0 {
                return vec4f(0.0, 0.0, 0.0, cell);
            }
            let k = ceil((-3.0 + sqrt(9.0 + 12.0 * i)) / 6.0 - 1e-4);
            let a = (i - 1.0 - 3.0 * k * (k - 1.0)) / (6.0 * k) * TAU;
            return vec4f(k * cell * sin(a), k * cell * cos(a), 0.0, cell);
        }
        // Spiral
        case 4u: {
            let r = sqrt((i + 0.5) / n) * 0.95 * spacing;
            let a = i * GOLDEN_ANGLE;
            return vec4f(r * cos(a), r * sin(a), 0.0, 1.6 * spacing / sqrt(n));
        }
        // Sphere (fibonacci)
        default: {
            let y = 1.0 - 2.0 * (i + 0.5) / n;
            let r = sqrt(max(1.0 - y * y, 0.0));
            let a = i * GOLDEN_ANGLE;
            let radius = 0.8 * spacing;
            return vec4f(radius * r * cos(a), radius * y, radius * r * sin(a), 2.6 * spacing / sqrt(n));
        }
    }
}

fn wave_at(shape: u32, phase: f32, cycle: u32, copy: u32) -> f32 {
    let p = fract(phase);
    switch shape {
        case 0u: { return 0.5 - 0.5 * cos(p * TAU); }
        case 1u: { return 1.0 - abs(2.0 * p - 1.0); }
        case 2u: { return p; }
        case 3u: { return select(0.0, 1.0, p < 0.5); }
        case 4u: { return pow(1.0 - p, 4.0); }
        // Random: a new value each cycle, its own for every copy.
        case 5u: { return pcg(copy, cycle + 11u); }
        // Noise loop: a walk around a circle in noise, a different circle for every copy.
        default: {
            let c = vec2f(cos(p * TAU), sin(p * TAU)) * 1.25 + vec2f(pcg(copy, 5u), pcg(copy, 6u)) * 40.0 + 50.0;
            return clamp(0.5 + (vnoise(c, 3u) - 0.5) * 2.2, 0.0, 1.0);
        }
    }
}

@vertex
fn vs_shapes(@builtin(vertex_index) vi: u32, @builtin(instance_index) inst: u32) -> VOut {
    var corners = array<vec2f, 6>(
        vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0),
        vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
    );
    let corner = corners[vi];
    let count = max(u32(u.params.x), 1u);
    let arrangement = (u.kind >> 8u) & 0xffu;
    let sphere = arrangement == 5u;
    let copy = inst % count;
    let aspect = u.res.x / max(u.res.y, 1.0);
    let spacing = u.params.z;
    let rest = place(arrangement, f32(copy), f32(count), aspect, spacing);

    // The arrangement's rotation: in the picture plane, or around the sphere's upright axis.
    var p = rest.xyz;
    if sphere {
        let xz = rot(u.params.w) * p.xz;
        p = vec3f(xz.x, p.y, xz.y);
    } else {
        p = vec3f(rot(u.params.w) * p.xy, 0.0);
    }

    // Where this copy is in the wave.
    let spread = u.mode & 0xffu;
    var offset = f32(copy) / f32(count);
    if spread == 1u {
        offset = length(rest.xyz) / max(spacing, 0.001);
    } else if spread == 2u {
        offset = (p.x / aspect + 1.0) * 0.5;
    } else if spread == 3u {
        offset = pcg(copy, 7u);
    }
    let phase = u.opacity - offset * u.opaque_base + 64.0;
    let cycle = (u.mode >> 8u) + u32(floor(phase));
    let w = wave_at((u.kind >> 24u) & 0xffu, phase, cycle, copy);
    let swing = w * 2.0 - 1.0;

    let home = vec2f(p.x / aspect * 0.5 + 0.5, 0.5 - p.y * 0.5);
    let depth = u.crop;
    var size = rest.w * u.params.y * max(1.0 + depth.x * swing, 0.0);
    let spin = depth.y * w * TAU;
    var alpha = 1.0 - depth.z * (1.0 - w);
    let outwards = normalize(p + vec3f(0.0, 1e-5, 0.0));
    p += outwards * depth.w * w * 0.5 * spacing;

    var visible = true;
    if sphere {
        // The far half is drawn first (instances 0..count), then the near half over it.
        let near = inst >= count;
        visible = (p.z >= 0.0) == near;
        let persp = 1.0 / (1.6 - p.z * 0.6);
        p = vec3f(p.xy * persp * 1.6, p.z);
        size *= persp * 1.6;
        alpha *= mix(0.4, 1.0, clamp(p.z / (0.8 * spacing) * 0.5 + 0.5, 0.0, 1.0));
    }

    var o: VOut;
    let xy = p.xy + rot(spin) * corner * size * 0.5;
    o.pos = vec4f(xy.x / aspect, xy.y, 0.0, 1.0);
    if !visible || size <= 0.0 || alpha <= 0.0 {
        o.pos = vec4f(2.0, 2.0, 2.0, 1.0);
    }
    o.local = corner;
    o.look = vec3f(pcg(copy, 0u), pcg(copy, 1u), alpha);
    o.at = home;
    return o;
}

fn sd_box(p: vec2f, half: vec2f) -> f32 {
    let d = abs(p) - half;
    return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0);
}

fn sd_triangle(q: vec2f, r: f32) -> f32 {
    let k = 1.7320508;
    var p = vec2f(abs(q.x) - r, -q.y + r / k);
    if p.x + k * p.y > 0.0 {
        p = vec2f(p.x - k * p.y, -k * p.x - p.y) / 2.0;
    }
    p.x -= clamp(p.x, -2.0 * r, 0.0);
    return -length(p) * sign(p.y);
}

fn sd_hexagon(q: vec2f, r: f32) -> f32 {
    let k = vec3f(-0.8660254, 0.5, 0.5773503);
    var p = abs(q);
    p -= 2.0 * min(dot(k.xy, p), 0.0) * k.xy;
    p -= vec2f(clamp(p.x, -k.z * r, k.z * r), r);
    return length(p) * sign(p.y);
}

fn shape_distance(shape: u32, p: vec2f) -> f32 {
    switch shape {
        case 0u: { return sd_box(p, vec2f(0.86)); }
        case 1u: { return length(p) - 0.9; }
        case 2u: { return sd_triangle(vec2f(p.x, 0.2 - p.y), 0.82); }
        case 3u: { return sd_hexagon(p, 0.8); }
        case 4u: { return abs(length(p) - 0.66) - 0.22; }
        default: { return min(sd_box(p, vec2f(0.88, 0.27)), sd_box(p, vec2f(0.27, 0.88))); }
    }
}

fn pool_colour(at: f32) -> vec3f {
    let width = i32(textureDimensions(tex_a).x);
    return textureLoad(tex_a, vec2i(clamp(i32(at * f32(width)), 0, width - 1), 0), 0).rgb;
}

// Premultiplied colour, blended over the copies drawn before.
@fragment
fn fs_shapes(in: VOut) -> @location(0) vec4f {
    let shape = u.kind & 0xffu;
    let from_picture = u.uv_scale.x > 0.5;
    var colour = pool_colour(in.look.x);
    var second = pool_colour(in.look.y);
    if from_picture {
        colour = textureSampleLevel(tex_a, samp, clamp(in.at, vec2f(0.0), vec2f(1.0)), 0.0).rgb;
        second = mix(colour, vec3f(1.0), 0.6);
    }
    if shape == 6u {
        // An image: its own colours, tinted towards the copy's colour.
        let texel = textureSampleLevel(tex_b, samp, vec2f(in.local.x, -in.local.y) * 0.5 + 0.5, 0.0);
        let a = texel.a * in.look.z;
        return vec4f(mix(texel.rgb, texel.rgb * colour, u.uv_scale.y) * a, a);
    }
    let d = shape_distance(shape, in.local);
    let aa = max(fwidth(d), 1e-4);
    let inside = 1.0 - smoothstep(-aa, aa, d);
    let line = 0.07;
    let edge = inside * smoothstep(-aa, aa, d + 2.0 * line);
    let style = (u.kind >> 16u) & 0xffu;
    var cover = inside;
    if style == 1u {
        cover = edge;
    } else if style == 2u {
        colour = mix(colour, second, edge);
    }
    let a = cover * in.look.z;
    return vec4f(colour * a, a);
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

// The engine's textures carry straight alpha: divide the colour back out.
@fragment
fn fs_unpremultiply(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let c = textureLoad(tex_a, vec2i(pos.xy), 0);
    return vec4f(c.rgb / max(c.a, 1e-4), c.a);
}
