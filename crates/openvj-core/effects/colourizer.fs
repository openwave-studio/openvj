/*{
    "DESCRIPTION": "A video colourizer: brightness looked up in a turning wheel of colours, with raised edges",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Color"],
    "OPENVJ": {"ID": "colourizer", "NAME": "Colourizer"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "wheel", "LABEL": "Wheel", "TYPE": "long", "VALUES": [0, 1, 2, 3], "LABELS": ["Spectrum", "Ultraviolet", "Ember", "Magenta and cyan"], "DEFAULT": 0},
        {"NAME": "turns", "LABEL": "Turns", "TYPE": "float", "MIN": 0.1, "MAX": 4, "DEFAULT": 0.85},
        {"NAME": "phase", "LABEL": "Phase", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 55, "UNIT": "%", "WRAP": true},
        {"NAME": "speed", "LABEL": "Speed", "TYPE": "float", "MIN": -2, "MAX": 2, "DEFAULT": 0.1, "UNIT": "turns/s"},
        {"NAME": "levels", "LABEL": "Steps", "TYPE": "float", "MIN": 0, "MAX": 16, "DEFAULT": 0},
        {"NAME": "emboss", "LABEL": "Edges", "TYPE": "float", "MIN": 0, "MAX": 300, "DEFAULT": 110, "UNIT": "%"},
        {"NAME": "ripple", "LABEL": "Rings", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 30, "UNIT": "%"},
        {"NAME": "keep", "LABEL": "Shading", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 80, "UNIT": "%"},
        {"NAME": "gate", "LABEL": "Black gate", "TYPE": "float", "MIN": 0, "MAX": 50, "DEFAULT": 0, "UNIT": "%"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id B13), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Turns: how many times the wheel goes round from black to white. Steps cuts the colours
// into bands whose thresholds chatter, as a row of comparators does. Rings draws rings of
// interference. Shading keeps the picture's own light and dark under the colours. Below
// Black gate the colourizer is keyed off, so black stays black.

vec3 stop(int w, int i) {
    if (w == 0) {
        if (i == 0) return vec3(0.05, 0.2, 1.0);
        if (i == 1) return vec3(0.0, 0.85, 1.0);
        if (i == 2) return vec3(0.1, 1.0, 0.25);
        if (i == 3) return vec3(1.0, 0.95, 0.1);
        if (i == 4) return vec3(1.0, 0.45, 0.05);
        if (i == 5) return vec3(1.0, 0.1, 0.75);
        return vec3(0.45, 0.1, 1.0);
    }
    if (w == 1) {
        if (i == 0) return vec3(0.01, 0.0, 0.04);
        if (i == 1) return vec3(0.06, 0.02, 0.4);
        if (i == 2) return vec3(0.2, 0.15, 1.0);
        if (i == 3) return vec3(0.7, 0.2, 0.95);
        if (i == 4) return vec3(1.0, 0.45, 0.75);
        if (i == 5) return vec3(0.5, 0.95, 1.0);
        return vec3(0.95, 1.0, 1.0);
    }
    if (w == 2) {
        if (i == 0) return vec3(0.0, 0.0, 0.0);
        if (i == 1) return vec3(0.2, 0.01, 0.02);
        if (i == 2) return vec3(0.6, 0.1, 0.04);
        if (i == 3) return vec3(0.98, 0.41, 0.16);
        if (i == 4) return vec3(1.0, 0.7, 0.25);
        if (i == 5) return vec3(1.0, 0.9, 0.55);
        return vec3(1.0, 1.0, 0.92);
    }
    if (i == 0) return vec3(0.02, 0.0, 0.05);
    if (i == 1) return vec3(0.3, 0.0, 0.5);
    if (i == 2) return vec3(0.75, 0.05, 0.85);
    if (i == 3) return vec3(1.0, 0.25, 0.9);
    if (i == 4) return vec3(0.45, 0.35, 1.0);
    if (i == 5) return vec3(0.2, 0.7, 1.0);
    return vec3(0.5, 1.0, 1.0);
}

// The first wheel goes round; the others go up and come down again.
vec3 colour(float ph) {
    float x = wheel == 0 ? fract(ph) * 7.0 : (1.0 - abs(fract(ph * 0.5) * 2.0 - 1.0)) * 6.0;
    int i = int(floor(x));
    int j = i + 1;
    return mix(stop(wheel, i - (i / 7) * 7), stop(wheel, j - (j / 7) * 7), x - float(i));
}

// A slightly soft brightness, so the edges and bands are clean.
float soft(vec2 p) {
    vec2 o = 1.5 / vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    vec4 s = src(p + o) + src(p - o) + src(p + vec2(o.x, -o.y)) + src(p + vec2(-o.x, o.y));
    return lum(s.rgb) * 0.25;
}

void main() {
    vec2 p = isf_FragNormCoord;
    float t = mod(TIME, 3600.0);
    float l = soft(p);
    vec2 dd = vec2(3.0 / 1600.0, 3.0 / 1200.0);
    float e = soft(p + dd) - soft(p - dd);
    float em = emboss / 100.0;
    float val = clamp(l + e * em, 0.0, 1.0);
    float n = floor(levels + 0.5);
    if (n > 0.5) {
        val += 0.07 * (h21(vec2(floor(p.x * 400.0), floor(p.y * 300.0) + floor(t * 30.0) * 7.3)) - 0.5);
        val = (floor(clamp(val, 0.0, 0.999) * n) + 0.5) / n;
    }
    float ph = val * turns + phase / 100.0 + t * speed;
    ph += ripple / 100.0 * 0.5 * sin(length(vec2(p.x - 0.5, (p.y - 0.5) * 0.75)) * 60.0 - t * 30.0 * 0.35) * (0.3 + 0.7 * l);
    vec3 c = colour(ph) * mix(1.0, 0.18 + pow(l, 0.7), keep / 100.0) + max(e, 0.0) * em * 0.5 - max(-e, 0.0) * em * 0.3;
    if (gate > 0.0) c *= smoothstep(0.0, gate / 100.0, l);
    gl_FragColor = vec4(clamp(c, 0.0, 1.0), IMG_THIS_PIXEL(inputImage).a);
}
