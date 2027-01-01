/*{
    "DESCRIPTION": "A thermal camera's read-out: brightness in stepped heat colours",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Color"],
    "OPENVJ": {"ID": "thermal_camera", "NAME": "Thermal Camera"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "heat", "LABEL": "Heat", "TYPE": "float", "MIN": 10, "MAX": 200, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "steps", "LABEL": "Steps", "TYPE": "float", "MIN": 2, "MAX": 32, "DEFAULT": 14},
        {"NAME": "negative", "LABEL": "Negative", "TYPE": "bool", "DEFAULT": false}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id B09), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
// The hashes are Dave Hoskins' "Hash without Sine" (MIT).

float h11(float p) { p = fract(p * 0.1031); p *= p + 33.33; p *= p + p; return fract(p); }
float h21(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec2 h22(vec2 p) { vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
float lum(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

// The scale runs from black through blue, cyan and white to yellow, orange and red. Heat
// moves the picture along it; Negative makes dark areas read hot.

vec3 scale(float v) {
    float n = max(floor(steps + 0.5), 2.0);
    v = floor(clamp(v, 0.0, 1.0) * n + 0.5) / n;
    vec3 c = vec3(0.02);
    c = mix(c, vec3(0.03, 0.07, 0.47), smoothstep(0.0, 0.14, v));
    c = mix(c, vec3(0.09, 0.22, 1.0), smoothstep(0.14, 0.32, v));
    c = mix(c, vec3(0.13, 0.78, 0.95), smoothstep(0.32, 0.5, v));
    c = mix(c, vec3(0.96, 0.98, 1.0), smoothstep(0.5, 0.6, v));
    c = mix(c, vec3(1.0, 0.89, 0.3), smoothstep(0.6, 0.7, v));
    c = mix(c, vec3(1.0, 0.54, 0.1), smoothstep(0.7, 0.84, v));
    c = mix(c, vec3(0.95, 0.16, 0.1), smoothstep(0.84, 1.0, v));
    return c;
}

void main() {
    vec4 c = IMG_THIS_PIXEL(inputImage);
    float g = lum(c.rgb * c.a);
    if (negative) g = 1.0 - g;
    gl_FragColor = vec4(scale(g * heat / 100.0), c.a);
}
