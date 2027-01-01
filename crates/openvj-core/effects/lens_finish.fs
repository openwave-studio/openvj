/*{
    "DESCRIPTION": "What a camera's lens and the print add last: barrel distortion, colour fringes, vignette and grain",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Stylize"],
    "OPENVJ": {"ID": "lens_finish", "NAME": "Lens Finish"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "distort", "LABEL": "Distortion", "TYPE": "float", "MIN": 0, "MAX": 50, "DEFAULT": 14, "UNIT": "%"},
        {"NAME": "fringe", "LABEL": "Colour fringes", "TYPE": "float", "MIN": 0, "MAX": 12, "DEFAULT": 1.9, "UNIT": "%"},
        {"NAME": "vignette", "LABEL": "Vignette", "TYPE": "float", "MIN": 0, "MAX": 300, "DEFAULT": 110, "UNIT": "%"},
        {"NAME": "grain", "LABEL": "Grain", "TYPE": "float", "MIN": 0, "MAX": 40, "DEFAULT": 6, "UNIT": "%"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id C03), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// The defaults are those of a wide lens; a plain one has 5, 1.2, 100 and 4.5.

void main() {
    float t = mod(TIME, 3600.0);
    float aspect = RENDERSIZE.y / RENDERSIZE.x;
    float k = distort / 100.0;
    vec2 c = isf_FragNormCoord - 0.5;
    vec2 a = c * vec2(1.0, aspect);
    c *= (1.0 + k * dot(a, a)) / (1.0 + k * 0.25);
    vec2 ca = c * vec2(1.0, aspect);
    float r2 = dot(ca, ca);
    // a lens focuses each colour at a slightly different size: seven steps along the spectrum
    vec3 col = vec3(0.0);
    vec3 wsum = vec3(0.0);
    float alpha = 0.0;
    for (int i = 0; i < 7; i++) {
        float tt = float(i) / 6.0;
        float sc = 1.0 + fringe / 100.0 * (tt - 0.5) * (0.25 + 3.0 * r2);
        vec3 w = max(vec3(1.0 - abs(tt - 0.0) * 2.2, 1.0 - abs(tt - 0.5) * 2.6, 1.0 - abs(tt - 1.0) * 2.2), 0.0);
        vec4 s = src(0.5 + c * sc);
        col += s.rgb * w;
        wsum += w;
        alpha = max(alpha, s.a);
    }
    col /= wsum;
    col *= mix(1.0, pow(max(1.0 - r2 * 1.25, 0.0), 2.2), min(vignette / 100.0, 1.0));
    col *= pow(max(1.0 - r2 * 1.25, 0.0), 2.2 * max(vignette / 100.0 - 1.0, 0.0));
    // the noise of the sensor: fine, coarse and a little in colour, more of it in the dark
    vec2 px = isf_FragNormCoord * vec2(1920.0, 1920.0 * aspect);
    px = floor(px);
    float g1 = h21(px + t * 61.7) - 0.5;
    float g2 = h21(floor(px * 0.5) + t * 17.3) - 0.5;
    vec3 gc = vec3(h21(px * 1.3 + t * 7.1), h21(px * 1.7 + t * 3.3), h21(px * 0.9 + t * 9.9)) - 0.5;
    col += (g1 * 0.7 + g2 * 0.5 + gc * 0.35) * grain / 100.0 * (0.55 + 0.45 * (1.0 - lum(col))) * alpha;
    gl_FragColor = vec4(clamp(col, 0.0, 1.0), alpha);
}
