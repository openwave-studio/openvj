/*{
    "DESCRIPTION": "Slices of the picture slide sideways, blocks jump out of place and colours part",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Glitch"],
    "OPENVJ": {"ID": "digital_glitch", "NAME": "Digital Glitch"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "amount", "LABEL": "Amount", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 50, "UNIT": "%"},
        {"NAME": "rate", "LABEL": "Rate", "TYPE": "float", "MIN": 1, "MAX": 60, "DEFAULT": 15, "UNIT": "Hz"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id A16), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
// The hashes are Dave Hoskins' "Hash without Sine" (MIT).

float h11(float p) { p = fract(p * 0.1031); p *= p + 33.33; p *= p + p; return fract(p); }
float h21(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec2 h22(vec2 p) { vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
float lum(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

// The picture at p; outside it there is nothing.
vec4 src(vec2 p) {
    if (p.x < 0.0 || p.x > 1.0 || p.y < 0.0 || p.y > 1.0) return vec4(0.0);
    vec4 c = IMG_NORM_PIXEL(inputImage, p);
    return vec4(c.rgb * c.a, c.a);
}

// A new pattern of faults Rate times a second. Map Amount to a beat hit for glitches on the beat.

void main() {
    vec2 uv = isf_FragNormCoord;
    vec2 p = uv;
    vec2 res = vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    float g = amount / 100.0;
    float gs = floor(mod(TIME, 3600.0) * rate);
    float ln = floor(p.y * 480.0);
    float split = 0.0;
    float lost = 0.0;
    float stripe = 0.0;
    for (int i = 0; i < 2; i++) {
        float rows = i == 0 ? 9.0 : 37.0;
        float b = floor(p.y * rows + h11(gs * 1.3 + float(i)) * 5.0);
        float r = h21(vec2(b, gs + float(i) * 11.0));
        if (r < g * (i == 0 ? 0.5 : 0.28)) {
            p.x += (h21(vec2(b, gs * 1.7 + 3.0)) - 0.5) * (i == 0 ? 0.42 : 0.16) * g;
            float kind = h21(vec2(b, gs * 2.3 + 5.0));
            if (kind < 0.22) p.x = min(p.x, 0.15 + 0.7 * h21(vec2(b, gs + 7.0)));
            else if (kind < 0.5) split += (h21(vec2(b, gs + 9.0)) - 0.5) * 0.09 * g;
            else if (kind > 0.9) lost = 1.0;
            else if (kind > 0.78) stripe = 1.0;
        }
    }
    vec2 blk = floor(p * vec2(11.0, 8.0));
    if (h21(blk + gs * 3.3) < g * 0.16) p += (h22(blk + gs) - 0.5) * vec2(0.34, 0.2);
    p = fract(p);
    vec4 col = src(p);
    if (abs(split) > 0.0005) {
        col.r = src(fract(p + vec2(split, 0.0))).r;
        col.b = src(fract(p - vec2(split, 0.0))).b;
    }
    // a slice that carries no picture, only the noise of the fault
    vec3 noise = vec3(0.1 + 0.3 * h21(vec2(floor(uv.x * res.x / 9.0), ln + gs))) * vec3(0.8, 0.9, 1.0);
    col.rgb = mix(col.rgb, noise, lost * 0.8);
    // a slice that has lost every other pair of lines
    col.rgb *= 1.0 - stripe * step(0.5, fract(uv.y * res.y / 6.0));
    gl_FragColor = vec4(clamp(col.rgb, 0.0, 1.0), max(col.a, lost * 0.8 * IMG_THIS_PIXEL(inputImage).a));
}
