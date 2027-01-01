/*{
    "DESCRIPTION": "The picture as an early home computer would hold it: a few levels and a pattern of dots",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Stylize"],
    "OPENVJ": {"ID": "ordered_dither", "NAME": "Ordered Dither"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "size", "LABEL": "Dot size", "TYPE": "float", "MIN": 1, "MAX": 20, "DEFAULT": 5, "UNIT": "px"},
        {"NAME": "levels", "LABEL": "Levels", "TYPE": "float", "MIN": 2, "MAX": 8, "DEFAULT": 2},
        {"NAME": "mono", "LABEL": "One colour", "TYPE": "bool", "DEFAULT": false},
        {"NAME": "tint", "LABEL": "Tint", "TYPE": "color", "DEFAULT": [1, 1, 1, 1]}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id A15), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Each colour is cut to Levels shades, and a 4 x 4 Bayer pattern of dots stands in for the
// shades between. One colour keeps only the brightness, in Tint.

float bayer2(vec2 p) { return p.y < 0.5 ? 2.0 * p.x : 3.0 - 2.0 * p.x; }

void main() {
    vec2 res = vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    float d = max(size, 0.5);
    vec2 cellp = floor(isf_FragNormCoord * res / d);
    vec4 c = src((cellp + 0.5) * d / res);
    vec2 bi = mod(cellp, 4.0);
    float th = (4.0 * bayer2(mod(bi, 2.0)) + bayer2(floor(bi / 2.0)) + 0.5) / 16.0;
    float n = max(floor(levels + 0.5) - 1.0, 1.0);
    vec3 o;
    if (mono) {
        float l = pow(clamp(lum(c.rgb), 0.0, 1.0), 0.8);
        o = tint.rgb * floor(l * n + th) / n;
    } else {
        o = floor(clamp(c.rgb, 0.0, 1.0) * n + th) / n;
    }
    gl_FragColor = vec4(o, c.a);
}
