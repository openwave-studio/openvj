/*{
    "DESCRIPTION": "A picture tube seen by a camera: scan lines, phosphor cells that glow, bulging glass",
    "CREDIT": "Dmitry Kurash (vhs.productions), ported for openVJ",
    "ISFVSN": "2",
    "CATEGORIES": ["Retro", "Stylize"],
    "OPENVJ": {"ID": "crt", "NAME": "CRT"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "tube", "LABEL": "Tube", "TYPE": "long", "VALUES": [0, 1, 2, 3, 4], "LABELS": ["Slot mask", "Aperture grille", "Portable set", "Deep scan lines", "Monochrome"], "DEFAULT": 0},
        {"NAME": "size", "LABEL": "Scale", "TYPE": "float", "MIN": 1, "MAX": 8, "DEFAULT": 2},
        {"NAME": "depth", "LABEL": "Depth", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "curve", "LABEL": "Curve", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 35, "UNIT": "%"},
        {"NAME": "glow", "LABEL": "Glow", "TYPE": "float", "MIN": 0, "MAX": 200, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "gain", "LABEL": "Brightness", "TYPE": "float", "MIN": 20, "MAX": 300, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "phosphor", "LABEL": "Phosphor", "TYPE": "color", "DEFAULT": [0.16, 1.0, 0.3, 1.0]}
    ],
    "PASSES": [
        {"TARGET": "haze", "WIDTH": "$WIDTH / 4.0", "HEIGHT": "$HEIGHT / 4.0", "FLOAT": true},
        {}
    ]
}*/

// Ported from vhs-productions by Dmitry Kurash (https://github.com/dmitrykurash/vhs-productions,
// filters E01 to E05, with its lens glow), © 2026 Dmitry Kurash, MIT licence: see THIRD_PARTY_NOTICES.md.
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

// Tube: a fine slot mask (cells in rows staggered like bricks), an aperture grille (unbroken
// stripes), a small portable set (few, fat cells), the fine tube fed a coarse picture (deep
// scan lines), or a one-phosphor monitor in the Phosphor colour. Scale makes the cells and scan
// lines larger; Depth is how hard they are cut into the picture. The tube works in linear light,
// where a lit cell can be many times brighter than white, so highlights glow.
//
// Pass 1 is a small soft copy of the picture's light, for the light scattered in the glass and
// the glow; pass 2 is the tube. The source's camera, housing and room are left out: the tube is
// seen from straight ahead.

const vec3 PR = vec3(1.0, 0.13, 0.03);
const vec3 PG = vec3(0.16, 1.0, 0.12);
const vec3 PB = vec3(0.05, 0.08, 1.0);
const vec3 WHITE = vec3(0.95, 1.0, 1.12);
const vec3 BLACK = vec3(0.0004, 0.0005, 0.0009);
const float ROW = 1.05;
const vec2 FILL = vec2(0.7, 0.78);
const float CORE = 0.8;
const vec2 SKIRT = vec2(0.2, 0.13);

vec3 sig(vec2 uv) {
    vec4 c = IMG_NORM_PIXEL(inputImage, clamp(uv, 0.002, 0.998));
    return pow(max(c.rgb * c.a, 0.0), vec3(2.4)) + BLACK;
}
vec3 emit(vec3 c) { return (c.r * PR + c.g * PG + c.b * PB) * WHITE; }

// One phosphor cell: a capsule that is a lamp. q is the place in it (triads from its middle),
// v how hard the beam drives it. A cell driven harder is fatter and hotter in the middle; every
// cell throws a skirt of light into the black round it.
float cell(vec2 q, float v, float aa, out float skirt) {
    float e = sqrt(clamp(v, 0.0, 1.0));
    vec2 he = vec2(FILL.x / 6.0, ROW * FILL.y * 0.5) * mix(0.7, 1.06, e);
    float r = min(he.x, he.y);
    vec2 d = abs(q) - he + r;
    float sd = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
    float cov = smoothstep(aa, -aa, sd);
    vec2 u = q / he;
    float core = mix(1.0, exp(-1.5 * dot(u, u)) * 1.75, CORE);
    skirt = exp(-max(sd, 0.0) / SKIRT.y);
    return cov * core;
}

void main() {
    if (PASSINDEX == 0) {
        vec2 px = 2.0 / RENDERSIZE;
        vec3 sum = vec3(0.0);
        for (int y = -2; y <= 2; y++) {
            for (int x = -2; x <= 2; x++) {
                sum += sig(isf_FragNormCoord + vec2(float(x), float(y)) * px);
            }
        }
        gl_FragColor = vec4(sum / 25.0, 1.0);
        return;
    }
    // the tube: lines and triads across the picture, how deep the lines are cut from afar and
    // across single cells, beam width in lines (dark, bright)
    float lines = 480.0;
    float scan = 0.8;
    float scanNear = 0.0;
    vec2 beam = vec2(0.24, 0.42);
    float triads = 560.0;
    int maskType = 1;
    float halo = 0.05;
    if (tube == 1) { maskType = 2; triads = 430.0; lines = 440.0; scan = 0.9; }
    else if (tube == 2) { triads = 230.0; lines = 250.0; scan = 1.0; beam = vec2(0.24, 0.36); }
    else if (tube == 3) { lines = 220.0; scan = 1.0; scanNear = 0.85; beam = vec2(0.2, 0.29); }
    else if (tube == 4) { lines = 400.0; scan = 0.75; beam = vec2(0.26, 0.42); halo = 0.09; }
    lines /= size;
    triads /= size;
    float cut = depth / 100.0;
    scan *= cut;
    scanNear *= cut;

    // the glass bulges: the picture is squeezed toward its edges, and its corners are round
    float t = mod(TIME, 3600.0);
    float aspect = RENDERSIZE.y / RENDERSIZE.x;
    float k = curve / 100.0 * 0.45;
    vec2 c = isf_FragNormCoord - 0.5;
    vec2 ca = c * vec2(1.0, aspect);
    c *= (1.0 + k * dot(ca, ca)) / (1.0 + k * 0.25 * (1.0 + aspect * aspect) * 0.6);
    vec2 uv = c + 0.5;
    float corner = 0.11 * curve / 100.0 * 2.0;
    vec2 h = c * 2.0 * vec2(1.0, aspect);
    vec2 dq = abs(h) - vec2(1.0, aspect) + corner;
    float sdf = length(max(dq, 0.0)) + min(max(dq.x, dq.y), 0.0) - corner;
    float face = 1.0 - smoothstep(-0.012, 0.002, sdf);
    vec2 cuv = clamp(uv, 0.002, 0.998);
    float fw = 1.0 / RENDERSIZE.x;

    // ---- the beam: the two nearest scan lines, each a gaussian whose width grows with brightness
    float y = uv.y * lines;
    float ly = lines / RENDERSIZE.y;
    float yi = floor(y - 0.5);
    vec3 lit = vec3(0.0);
    for (int i = 0; i < 2; i++) {
        float yc = yi + 0.5 + float(i);
        float d = y - yc;
        vec3 s = sig(vec2(cuv.x, clamp(yc / lines, 0.002, 0.998)));
        vec3 bw = mix(vec3(beam.x), vec3(beam.y), sqrt(clamp(s, 0.0, 1.0)));
        lit += s * exp(-0.5 * d * d / (bw * bw)) / (bw * 2.5066);
    }
    vec3 even = sig(cuv);
    vec3 col = mix(even, lit, scan * (1.0 - smoothstep(0.3, 0.75, ly)));
    vec3 soft = IMG_NORM_PIXEL(haze, cuv).rgb;

    // ---- phosphor
    vec3 em;
    if (tube == 4) {
        float l = dot(col, vec3(0.3, 0.59, 0.11));
        em = phosphor.rgb * l + vec3(0.55, 0.6, 0.5) * l * l * 0.5;
        em += phosphor.rgb * dot(soft, vec3(0.3, 0.59, 0.11)) * halo;
        soft = phosphor.rgb * dot(soft, vec3(0.3, 0.59, 0.11));
    } else {
        // From far away the tube is a picture with lines in it. From close by it is cells, and
        // each cell is lit as a whole by what the beam gives it: the picture is made of them.
        vec2 m = vec2(uv.x, uv.y * aspect) * triads;
        float mp = fw * triads;
        float near = smoothstep(0.25, 0.12, mp);
        float stripe = m.x * 3.0;
        float ci = floor(stripe);
        vec3 on = vec3(0.0);
        vec3 sk = vec3(0.0);
        for (int j = -1; j <= 1; j++) {
            float cj = ci + float(j);
            float ch = mod(cj, 3.0);
            float tri = floor(cj / 3.0);
            float off = maskType == 1 ? 0.5 * mod(tri, 2.0) : 0.0;
            float yr = m.y / ROW + off;
            float r0 = floor(yr);
            float side = fract(yr) > 0.5 ? 1.0 : -1.0;
            vec3 sel = vec3(ch < 0.5 ? 1.0 : 0.0, abs(ch - 1.0) < 0.5 ? 1.0 : 0.0, ch > 1.5 ? 1.0 : 0.0);
            float cx = (cj + 0.5) / 3.0;
            for (int n = 0; n < 2; n++) {
                float r = r0 + (n == 0 ? 0.0 : side);
                vec2 q = vec2((stripe - cj - 0.5) / 3.0, (yr - r - 0.5) * ROW);
                if (maskType == 2) q.y = 0.0;
                // what the beam gives this cell: the picture at its middle
                vec2 cc = vec2(cx / triads, (r + 0.5 - off) * ROW / triads / aspect);
                float own = dot(sig(maskType == 2 ? vec2(cc.x, uv.y) : cc), sel);
                if (scanNear > 0.0) {
                    // a coarse picture on a fine tube: each scan line is a band a cell or two high
                    float bwn = mix(beam.x, beam.y, sqrt(clamp(own, 0.0, 1.0)));
                    float d0 = y - yi - 0.5;
                    float d1 = d0 - 1.0;
                    own *= mix(1.0, (exp(-0.5 * d0 * d0 / (bwn * bwn)) + exp(-0.5 * d1 * d1 / (bwn * bwn))) / (bwn * 2.5066), scanNear);
                }
                float v = mix(dot(col, sel), own, near);
                float skirt;
                float cv = cell(q, v, max(mp * 0.9, 0.01), skirt);
                if (j == 0 && n == 0) on += sel * v * cv;
                sk += sel * v * skirt;
            }
        }
        float avg = FILL.x * (maskType == 2 ? 1.0 : FILL.y) * mix(1.0, 0.86, CORE) / 3.0;
        vec3 cells = (on + sk * SKIRT.x) / avg;
        // when a triad is smaller than a pixel the eye, and the camera, see its average
        float away = smoothstep(0.1, 0.42, mp);
        cells = mix(cells, col * (1.0 + 0.45 * SKIRT.x / avg), away);
        em = emit(mix(col, cells, cut)) + emit(soft) * halo;
        soft = emit(soft);
    }
    // brightness falls off toward the corners of a tube
    vec2 cq = c * 2.0;
    em *= 1.0 - 0.35 * dot(cq * cq, cq * cq) * 0.5;
    // a camera does not see a whole field at once: a soft bar of extra light rolls down the
    // picture, and no two frames are quite as bright as each other
    float ph = fract(uv.y * 0.85 - t * 30.0 * 0.0131);
    float bar = smoothstep(0.0, 0.07, ph) * smoothstep(0.4, 0.07, ph);
    em *= 1.0 + 0.1 * (bar - 0.22);
    em *= 1.0 + 0.012 * sin(t * 30.0 * 2.7) + 0.014 * (h11(floor(t * 30.0) * 0.731) - 0.5);
    // light spreading in the lens
    em += soft * 0.22 * glow / 100.0;
    em *= gain / 100.0 * face;
    // the camera's shoulder: the brightest channel sets the curve, so a bright cell keeps its colour
    float peak = max(em.r, max(em.g, em.b));
    em = mix(em * ((1.0 - exp(-peak)) / max(peak, 0.0001)), 1.0 - exp(-em), 0.3);
    em = pow(em * 1.25, vec3(1.0 / 2.2));
    // the phosphors are not pure, which the gamma above makes much of: put the colour back
    em = mix(vec3(dot(em, vec3(0.3, 0.59, 0.11))), em, 1.35);
    gl_FragColor = vec4(clamp(em, 0.0, 1.0), IMG_THIS_PIXEL(inputImage).a);
}
