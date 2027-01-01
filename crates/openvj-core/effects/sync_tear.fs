/*{
    "DESCRIPTION": "Bands of lines let go and are pulled sideways, full of noise; the horizontal hold slips",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Glitch"],
    "OPENVJ": {"ID": "sync_tear", "NAME": "Sync Tear"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "tear", "LABEL": "Tear", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 60, "UNIT": "%"},
        {"NAME": "slip", "LABEL": "Slip", "TYPE": "float", "MIN": -60, "MAX": 60, "DEFAULT": 0, "UNIT": "%"},
        {"NAME": "rate", "LABEL": "Rate", "TYPE": "float", "MIN": 1, "MAX": 60, "DEFAULT": 30, "UNIT": "Hz"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter ids A04 and A11), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Tear: up to three bands, in new places Rate times a second. Slip: each line starts later
// than the one above, so the picture leans over and wraps round, with the blanking between.

void main() {
    vec2 uv = isf_FragNormCoord;
    vec2 p = uv;
    float t = floor(mod(TIME, 3600.0) * rate) / 30.0;
    float ln = floor(p.y * 480.0);
    float k = tear / 100.0;
    float n = h21(vec2(ln, t)) - 0.5;
    float band = 0.0;
    for (int i = 0; i < 3; i++) {
        float c = h11(t * 1.31 + float(i) * 7.7);
        float w = 0.02 + 0.07 * h11(t * 0.77 + float(i) * 3.1);
        band += smoothstep(w, 0.0, abs(p.y - c)) * (h11(t + float(i) * 5.3) - 0.35);
    }
    p.x += k * band * 0.22 + k * n * 0.012;
    float s = slip / 100.0;
    p.x += s * (1.0 + 2.6 * (p.y - 0.5));
    float blank = 1.0;
    if (abs(s) > 0.0001) {
        blank = 1.0 - smoothstep(0.455, 0.47, abs(fract(p.x) - 0.5));
        p.x = fract(p.x);
    }
    vec4 col = src(p);
    col.rgb *= blank;
    col.rgb += k * abs(band) * (h21(vec2(floor(uv.x * 90.0), ln + t)) - 0.3) * 0.5;
    float a = max(col.a, IMG_THIS_PIXEL(inputImage).a * max(1.0 - blank, min(k * abs(band) * 4.0, 1.0)));
    gl_FragColor = vec4(clamp(col.rgb, 0.0, 1.0), a);
}
