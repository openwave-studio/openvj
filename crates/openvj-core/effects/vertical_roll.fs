/*{
    "DESCRIPTION": "The vertical hold lets go: the picture rolls, with the black bar between pictures",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Geometry"],
    "OPENVJ": {"ID": "vertical_roll", "NAME": "Vertical Roll"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "speed", "LABEL": "Speed", "TYPE": "float", "MIN": -3, "MAX": 3, "DEFAULT": 0.6, "UNIT": "rolls/s"},
        {"NAME": "position", "LABEL": "Position", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 0, "UNIT": "%", "WRAP": true},
        {"NAME": "fields", "LABEL": "Split fields", "TYPE": "bool", "DEFAULT": true},
        {"NAME": "hook", "LABEL": "Hook", "TYPE": "float", "MIN": -30, "MAX": 30, "DEFAULT": 8, "UNIT": "%"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter ids A05 and A06), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Speed rolls the picture by itself; Position moves it by hand, so a tempo shape mapped to it
// rolls the picture once per cycle. Split fields: every other line is half a frame further on,
// like the two fields of a rolling interlaced picture. Hook: the top lines of each picture lean.

void main() {
    vec2 p = isf_FragNormCoord;
    float t = mod(TIME, 3600.0);
    float roll = position / 100.0 + t * speed;
    float ln = floor(p.y * 480.0);
    float r = roll + (fields && mod(ln, 2.0) > 0.5 ? speed / 60.0 : 0.0);
    float rolled = p.y + r;
    float moving = step(0.0005, abs(speed) + position);
    float bar = smoothstep(0.0, 0.012, abs(fract(rolled) - 0.5) - 0.465) * moving;
    p.y = fract(rolled);
    p.x += hook / 100.0 * exp(-p.y * 11.0) * moving;
    vec4 c = src(p);
    float a = max(c.a, bar * IMG_THIS_PIXEL(inputImage).a);
    gl_FragColor = vec4(c.rgb * (1.0 - bar), a);
}
