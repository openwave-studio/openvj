/*{
    "DESCRIPTION": "A halftone screen: one round dot in every cell, sized by the brightness under it",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Stylize"],
    "OPENVJ": {"ID": "halftone", "NAME": "Halftone"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "pitch", "LABEL": "Pitch", "TYPE": "float", "MIN": 4, "MAX": 48, "DEFAULT": 13, "UNIT": "px"},
        {"NAME": "gain", "LABEL": "Brightness", "TYPE": "float", "MIN": 10, "MAX": 200, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "keep", "LABEL": "Keep colour", "TYPE": "bool", "DEFAULT": false},
        {"NAME": "tint", "LABEL": "Tint", "TYPE": "color", "DEFAULT": [0.78, 0.9, 1, 1]}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id B07), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Pitch is the distance between dots, in pixels of a 1600-wide picture. Keep colour gives
// each dot the picture's colour instead of Tint.

void main() {
    vec2 res = vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    vec2 px = isf_FragNormCoord * res;
    vec2 id = floor(px / pitch);
    vec2 c = (id + 0.5) * pitch;
    // the brightness under the cell: its middle and four points round it
    vec2 q = c / res;
    vec2 o = 0.25 * pitch / res;
    vec4 s = (src(q) * 2.0 + src(q + o) + src(q - o) + src(q + vec2(o.x, -o.y)) + src(q + vec2(-o.x, o.y))) / 6.0;
    float g = lum(s.rgb);
    float r = 0.56 * pitch * sqrt(clamp(g * 1.15, 0.0, 1.0));
    float a = smoothstep(r + 0.8, r - 0.8, length(px - c)) * step(0.6, r);
    vec3 ink = keep ? s.rgb / max(g, 0.001) * (0.45 + 0.55 * g) : tint.rgb * (0.45 + 0.55 * g);
    gl_FragColor = vec4(clamp(ink * gain / 100.0 * a, 0.0, 1.0), IMG_THIS_PIXEL(inputImage).a);
}
