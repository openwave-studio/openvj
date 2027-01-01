/*{
    "DESCRIPTION": "The noise of a set tuned to no station, over the picture",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Glitch"],
    "OPENVJ": {"ID": "tv_static", "NAME": "Static"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "amount", "LABEL": "Amount", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 60, "UNIT": "%"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id A07), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
// The hashes are Dave Hoskins' "Hash without Sine" (MIT).

float h11(float p) { p = fract(p * 0.1031); p *= p + 33.33; p *= p + p; return fract(p); }
float h21(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
vec2 h22(vec2 p) { vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); return fract((q.xx + q.yz) * q.zy); }
float lum(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

// An empty channel: every line is its own, and along a line the noise can change no faster
// than the line itself can, so it is short dashes, not dots.

void main() {
    vec2 uv = isf_FragNormCoord;
    vec4 c = IMG_THIS_PIXEL(inputImage);
    vec2 res = vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    float t = mod(TIME, 3600.0);
    float ln = floor(uv.y * 480.0);
    float sd = ln * 1.37 + floor(t * 60.0) * 23.9 / 60.0;
    float sx = uv.x * res.x / 3.4 + h11(sd * 0.71) * 53.0;
    float si = floor(sx);
    float sf = fract(sx);
    float v = mix(h21(vec2(si, sd)), h21(vec2(si + 1.0, sd)), sf * sf * (3.0 - 2.0 * sf));
    v = smoothstep(0.2, 0.86, v);
    v *= v;
    // now and then a spark: a dash far brighter than the rest
    v += 0.5 * step(0.988, h21(vec2(floor(uv.x * res.x / 17.0 + h11(sd) * 9.0), sd * 1.9)));
    // the level of it is not even down the picture, and the unevenness drifts
    v *= 0.8 + 0.2 * sin(uv.y * 8.0 + t * 2.1) + 0.1 * sin(uv.y * 31.0 - t * 4.7);
    float k = amount / 100.0;
    vec3 noise = vec3(0.93, 0.97, 1.03) * clamp(v, 0.0, 1.0) * 0.74;
    gl_FragColor = vec4(clamp(mix(c.rgb * c.a, noise, k), 0.0, 1.0), max(c.a, k));
}
