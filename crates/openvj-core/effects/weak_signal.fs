/*{
    "DESCRIPTION": "A weak analogue signal: smeared edges, late colour, frayed lines, snow and a ghost",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Glitch"],
    "OPENVJ": {"ID": "weak_signal", "NAME": "Weak Signal"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "smear", "LABEL": "Smear", "TYPE": "float", "MIN": 0.35, "MAX": 10, "DEFAULT": 3, "UNIT": "px"},
        {"NAME": "lag", "LABEL": "Colour lag", "TYPE": "float", "MIN": 0, "MAX": 16, "DEFAULT": 5, "UNIT": "px"},
        {"NAME": "jitter", "LABEL": "Jitter", "TYPE": "float", "MIN": 0, "MAX": 14, "DEFAULT": 2, "UNIT": "px"},
        {"NAME": "snow", "LABEL": "Snow", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 15, "UNIT": "%"},
        {"NAME": "ghost", "LABEL": "Ghost", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 12, "UNIT": "%"},
        {"NAME": "sway", "LABEL": "Sway", "TYPE": "float", "MIN": 0, "MAX": 40, "DEFAULT": 3, "UNIT": "px"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter ids A01, A02, A03, A08, A09 and A10), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Sizes are in pixels of a 1600-wide picture, as in the source, whatever the composition's size.

void main() {
    vec2 uv = isf_FragNormCoord;
    vec2 p = uv;
    vec2 res = vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    float t = mod(TIME, 3600.0);
    float ln = floor(p.y * 480.0);
    // each line starts a little early or late, and the whole picture sways
    float n = h21(vec2(ln, t)) - 0.5;
    p.x += (jitter * n + sway * sin(p.y * 9.0 + t * 0.9)) / res.x;
    // bandwidth: the line cannot change faster than this, and colour lags behind brightness
    vec4 acc = vec4(0.0);
    vec4 wsum = vec4(0.0);
    float s = max(smear, 0.35);
    float cs = lag / s;
    for (int i = -3; i <= 3; i++) {
        float fi = float(i);
        vec4 c = src(p + vec2(fi * s / res.x, 0.0));
        vec4 w = exp(-0.5 * vec4((fi + cs) * (fi + cs), fi * fi, (fi - cs) * (fi - cs), fi * fi) / 1.4);
        acc += c * w;
        wsum += w;
    }
    vec4 col = acc / wsum;
    if (ghost > 0.0) col.rgb += ghost / 100.0 * src(p - vec2(0.021, 0.0)).rgb;
    float sn = h21(floor(uv * res * vec2(0.5, 1.0)) + t * 13.7);
    col.rgb += snow / 100.0 * (sn - 0.42) * 0.6;
    float a = max(col.a, snow / 100.0 * IMG_THIS_PIXEL(inputImage).a);
    gl_FragColor = vec4(clamp(col.rgb, 0.0, 1.0), clamp(a, 0.0, 1.0));
}
