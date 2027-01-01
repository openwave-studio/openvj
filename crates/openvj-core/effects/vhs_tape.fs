/*{
    "DESCRIPTION": "Played off a worn VHS tape: leaning lines, coarse late colour, cold blacks and a torn band where the heads lose the track",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Glitch"],
    "OPENVJ": {"ID": "vhs_tape", "NAME": "VHS Tape"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "wear", "LABEL": "Wear", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 90, "UNIT": "%"},
        {"NAME": "tracking", "LABEL": "Tracking error", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 35, "UNIT": "%"},
        {"NAME": "hold", "LABEL": "Hold", "TYPE": "float", "MIN": 1, "MAX": 6, "DEFAULT": 2, "UNIT": "frames"}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filter id A13), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Tracking error: about 35 is a worn tape, 85 one that has nearly lost its track. Hold: how
// many thirtieths of a second each pattern of faults stays before a new one.

void main() {
    vec2 uv = isf_FragNormCoord;
    vec2 p = uv;
    vec2 res = vec2(1600.0, 1600.0 * RENDERSIZE.y / RENDERSIZE.x);
    float tape = wear / 100.0;
    float track = tracking / 100.0;
    float ts = floor(mod(TIME, 3600.0) * 30.0 / max(floor(hold + 0.5), 1.0));
    float ln = floor(p.y * 480.0);
    // no vertical is straight, the top lines lean like a flag, the bottom lines, recorded while
    // the heads change over, are sheared, and where the heads lose the track a band of lines
    // tears sideways
    float tb = h21(vec2(ln, ts * 1.7)) - 0.5;
    p.x += tape * (tb * 0.0022 + 0.0035 * sin(p.y * 23.0 + ts * 0.9) + 0.002 * sin(p.y * 61.0 - ts * 1.3));
    p.x += tape * 0.045 * exp(-p.y * 26.0) * (0.6 + 0.4 * sin(ts * 2.1));
    float heads = smoothstep(0.962, 0.972, p.y);
    p.x += tape * heads * (0.035 + 0.05 * h11(ts * 3.3) + 0.012 * tb);
    float by = fract(0.83 - ts * 0.061);
    float bh = 0.02 + 0.1 * track;
    float tband = smoothstep(bh, bh * 0.35, abs(p.y - by)) * step(0.02, track);
    p.x += tband * track * (0.05 * (h21(vec2(ln, ts)) - 0.5) + 0.06 * sin((p.y - by) / bh * 3.0));

    vec4 c0 = src(p);
    vec3 col = c0.rgb;
    // colour is recorded far more coarsely than brightness and lands late: red on one side of
    // an edge and blue on the other; highlights smear to the right
    float wpx = 5.5 / res.x;
    vec3 cl = src(p - vec2(wpx * 1.6, 0.0)).rgb;
    vec3 cr = src(p + vec2(wpx * 1.6, 0.0)).rgb;
    vec3 cw = (src(p - vec2(wpx * 3.5, 0.0)).rgb + cl + cr + src(p + vec2(wpx * 3.5, 0.0)).rgb) * 0.25;
    float y0 = lum(col);
    vec3 late = vec3(cl.r, cw.g, cr.b);
    vec3 chroma = late - lum(late);
    vec3 taped = vec3(y0 + 0.35 * (y0 - lum(cw))) + chroma * 1.25;
    taped += max(lum(src(p - vec2(0.012, 0.0)).rgb) - 0.75, 0.0) * 0.5;
    // slow blotches of false colour, wide along the lines
    float fc = sin(uv.y * 37.0 + ts * 0.7 + sin(uv.x * 2.3 + ts)) * sin(uv.y * 5.0 - ts * 0.3);
    taped += 0.035 * fc * vec3(1.0, -0.4, -0.9);
    // tape noise in streaks along the lines, drop-outs, the torn band full of snow
    float st = h21(vec2(floor(uv.x * res.x / 14.0), ln + ts * 7.0)) - 0.5;
    taped += st * (0.05 + 0.5 * tband * track + 0.3 * heads);
    float dropLine = step(0.9965 - 0.004 * track, h21(vec2(ln, ts * 5.1)));
    float dropAt = h21(vec2(ln, ts * 9.7));
    taped += dropLine * smoothstep(0.0, 0.01, uv.x - dropAt) * smoothstep(0.16, 0.02, uv.x - dropAt) * 0.8;
    // colour noise: coarse speckle of false colour along the lines, and blotches where the oxide is worn
    vec2 cn = vec2(floor(uv.x * res.x / 26.0), floor(ln / 2.0));
    taped += (vec3(h21(cn + ts * 3.1), h21(cn + ts * 4.7), h21(cn + ts * 6.3)) - 0.5) * vec3(0.055, 0.025, 0.07);
    vec2 sq = vec2(uv.x * 5.0, uv.y * 21.0) + ts * 0.37;
    vec2 si = floor(sq);
    vec2 sf = fract(sq);
    sf = sf * sf * (3.0 - 2.0 * sf);
    float blot = mix(mix(h21(si), h21(si + vec2(1.0, 0.0)), sf.x), mix(h21(si + vec2(0.0, 1.0)), h21(si + vec2(1.0, 1.0)), sf.x), sf.y);
    taped += smoothstep(0.74, 0.92, blot) * (h21(vec2(floor(uv.x * res.x / 5.0), ln + ts)) - 0.35) * 0.2 * (0.3 + track);
    // the hue of the whole picture wanders
    float hw = 0.07 * sin(ts * 0.53 + uv.y * 3.0);
    taped = mix(taped, taped.gbr, max(hw, 0.0));
    taped = mix(taped, taped.brg, max(-hw, 0.0));
    // the blacks of a tape are never black, and they are cold; the level pumps
    taped = taped * (0.93 + 0.07 * sin(ts * 1.9)) + vec3(0.03, 0.032, 0.055);
    col = mix(col, taped, tape);
    // the tape fills the whole frame wherever the layer has a picture
    float a = max(c0.a, IMG_THIS_PIXEL(inputImage).a);
    gl_FragColor = vec4(clamp(col, 0.0, 1.0) , a);
}
