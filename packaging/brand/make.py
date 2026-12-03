#!/usr/bin/env python3
"""Draws openVJ's brand assets: the app icon, the wordmark and the lockup.

The letters o, p, e, n and J are openDJ's wordmark outlines (same maintainer,
github.com/openwave-studio/opendj); the V is drawn here to match them. The mark is
the Diamond Pulse, drawn like openDJ's rings: a bold outer square, thin inner
lines and a solid centre, in the cyan accent on a deep teal tile.

Run from the repository root:  python3 packaging/brand/make.py
It writes packaging/macos/AppIcon.svg, packaging/brand/*.svg and
crates/openvj-app/ui/brand.slint. Render AppIcon.png from AppIcon.svg afterwards
(see packaging/macos/README.md).
"""
import math, re

ACCENT = '#4FE6DA'
INK = ('#D4FFFB', '#1FAFA4')           # satin ink, light to dark along the diagonal
TILE = ('#123A3D', '#06100F')          # deep teal tile
LIGHT = '#7FFFF3'
WORD = '#FAFAFA'

# ---- wordmark -------------------------------------------------------------
OPEN = [  # o p e n, from openDJ's brand kit
 "M836 290H898C938 290 958 315 940 359L930 383C917 417 894 435 856 435H793C754 435 736 412 750 373L761 343C772 312 800 290 836 290Z M835 323H879C902 323 910 333 901 355L891 380C885 394 873 401 853 401H809C789 401 781 392 789 374L800 348C806 332 818 323 835 323Z",
 "M982 289H1084C1125 289 1148 314 1134 351L1121 382C1106 417 1083 435 1040 435H970L944 499H903Z M1016 322H1072C1091 322 1101 332 1093 349L1080 379C1074 393 1060 401 1043 401H981L1007 330C1009 325 1012 322 1016 322Z",
 "M1222 289H1293C1323 289 1339 307 1327 335C1318 359 1297 374 1270 374H1183C1175 392 1182 401 1200 401H1295L1282 435H1186C1145 435 1128 411 1144 370L1154 343C1168 308 1192 289 1222 289Z M1193 347H1270C1280 347 1286 340 1289 331C1291 325 1287 322 1280 322H1224C1207 322 1199 331 1193 347Z",
 "M1364 289H1469C1508 289 1525 310 1510 347L1475 435H1435L1469 348C1476 330 1471 322 1453 322H1391L1348 435H1307Z",
]
J = "M1821 315H1918L1864 426C1844 474 1804 499 1747 499H1663L1681 455H1743C1777 455 1800 443 1818 406L1844 351C1846 348 1843 347 1840 347H1807Z"
SLANT = 79 / 192          # openDJ's italic shear (the D's stem)
TOP, BASE, BOTTOM = 243, 435, 499
X0 = 736


V_TOP, V_W, V_LEAN = 258, 272, 0.55   # 8% shorter than the D's cap height (243)


def rpoly(pts, radii):
    """Closed polygon with corner i rounded by radii[i] (quadratic)."""
    out = []
    for i, p1 in enumerate(pts):
        p0, p2, r = pts[i - 1], pts[(i + 1) % len(pts)], radii[i]
        if not r:
            out.append(f'L{p1[0]:.1f} {p1[1]:.1f}'); continue
        def toward(a, b):
            t = min(r / math.hypot(b[0] - a[0], b[1] - a[1]), 0.45)
            return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
        a, c = toward(p1, p0), toward(p1, p2)
        out.append(f'L{a[0]:.1f} {a[1]:.1f}Q{p1[0]:.1f} {p1[1]:.1f} {c[0]:.1f} {c[1]:.1f}')
    return 'M' + ''.join(out)[1:] + 'Z'


def _v(top, W, lean):
    """Designed upright, then sheared like the rest of the word. The left arm
    leans part way towards the italic stems so the V moves with the n and J; the
    arms get different horizontal widths so both read the same weight after the
    shear; the foot is flat with rounded corners. Returns (path, J shift)."""
    H, foot, sl, sr = BASE - top, 96, 44, 58
    fl, fr = W / 2 - foot / 2, W / 2 + foot / 2
    a = fl * (1 - lean)
    L = lambda y: a + (fl - a) * (y - top) / H
    R = lambda y: W + (fr - W) * (y - top) / H
    yy = max(top, 340)                      # same gap after the n as between letters
    x0 = 1562 - L(yy) - SLANT * (BASE - yy)
    yi = min(top + (W - sr - a - sl) / (((fl - a) - (fr - W)) / H), BASE - 36)
    up = [(a, top), (a + sl, top), (L(yi) + sl, yi), (R(yi) - sr, yi), (W - sr, top), (W, top), (fr, BASE), (fl, BASE)]
    pts = [(x0 + x + SLANT * (BASE - y), y) for x, y in up]
    d = rpoly(pts, [0, 0, 18, 18, 0, 0, 30, 30])
    # J sits as far from the V's right arm as openDJ's J from its D, at the J's top bar.
    j = x0 + R(315) + SLANT * (BASE - 315) + 44 - 1821
    return d, j


def v_glyph(top=None, W=None, lean=None):
    return _v(top or V_TOP, W or V_W, V_LEAN if lean is None else lean)[0]


def j_shift(top=None, W=None, lean=None):
    return _v(top or V_TOP, W or V_W, V_LEAN if lean is None else lean)[1]


def x1(**k): return round(1918 + j_shift(**k), 1)


def shift(d, dx, dy):
    """Moves an absolute path made of M L H C Q Z commands."""
    out, cmd = [], None
    for tok in re.findall(r'[MLHCQZ]|-?[\d.]+', d):
        if tok.isalpha():
            cmd = tok; out.append(tok); n = 0; continue
        v = float(tok)
        if cmd == 'H': v += dx
        else: v += dx if n % 2 == 0 else dy
        n += 1
        out.append(f'{v:g}')
    return re.sub(r' ?([MLHCQZ]) ?', r'\1', ' '.join(out)).strip()


def _segments(sub):
    """One subpath (absolute M L H C Q) as a start point and (cmd, points) segments."""
    toks = re.findall(r'[MLHCQ]|-?[\d.]+', sub)
    segs, cur, i, cmd, start = [], None, 0, None, None
    while i < len(toks):
        if toks[i].isalpha():
            cmd = toks[i]; i += 1; continue
        n = {'M': 2, 'L': 2, 'H': 1, 'C': 6, 'Q': 4}[cmd]
        v = [float(t) for t in toks[i:i + n]]; i += n
        if cmd == 'M': start = cur = (v[0], v[1]); cmd = 'L'; continue
        if cmd == 'H': segs.append(('L', [(v[0], cur[1])]))
        else: segs.append((cmd, [(v[j], v[j + 1]) for j in range(0, n, 2)]))
        cur = segs[-1][1][-1]
    return start, segs


def _area(start, segs):
    pts = [start] + [s[1][-1] for s in segs]
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1]))


def _emit(start, segs):
    f = lambda q: f'{q[0]:g} {q[1]:g}'
    return 'M' + f(start) + ''.join(c + ' '.join(f(q) for q in pts) for c, pts in segs) + 'Z'


def _reverse(start, segs):
    ends = [start] + [s[1][-1] for s in segs]
    out = []
    for (c, pts), prev in zip(reversed(segs), reversed(ends[:-1])):
        out.append((c, list(reversed(pts[:-1])) + [prev]))
    return ends[-1], out


def nonzero(d):
    """Winds every hole against its outline, so the counters of o, p and e stay
    open whatever fill rule the renderer uses."""
    subs = [x for x in re.split(r'Z', d) if x.strip()]
    parsed = [_segments(x) for x in subs]
    sign = _area(*parsed[0]) > 0
    out = _emit(*parsed[0])
    for st, sg in parsed[1:]:
        if (_area(st, sg) > 0) == sign:
            st, sg = _reverse(st, sg)
        out += _emit(st, sg)
    return out


def letters(dx=0, dy=0, **k):
    raw = [shift(p, dx, dy) for p in OPEN] + [shift(v_glyph(**k), dx, dy), shift(J, j_shift(**k) + dx, dy)]
    return [nonzero(d) for d in raw]


# ---- mark -----------------------------------------------------------------
def rrect(half, rot, rxf=0.17, cx=0, cy=0):
    """Rounded square centred on cx,cy, turned by rot degrees, as path data."""
    r = 2 * half * rxf; a = math.radians(rot)
    P = lambda x, y: (cx + x * math.cos(a) - y * math.sin(a), cy + x * math.sin(a) + y * math.cos(a))
    h, s = half, half - r
    seq = [((-s, -h), (s, -h), (h, -s)), ((h, s), (s, h)), ((-s, h), (-h, s)), ((-h, -s), (-s, -h))]
    p = lambda q: f'{q[0]:.2f} {q[1]:.2f}'
    d = f'M{p(P(-s, -h))}L{p(P(s, -h))}A{r:.2f} {r:.2f} 0 0 1 {p(P(h, -s))}'
    d += f'L{p(P(h, s))}A{r:.2f} {r:.2f} 0 0 1 {p(P(s, h))}'
    d += f'L{p(P(-s, h))}A{r:.2f} {r:.2f} 0 0 1 {p(P(-h, s))}'
    d += f'L{p(P(-h, -s))}A{r:.2f} {r:.2f} 0 0 1 {p(P(-s, -h))}Z'
    return d

# (half, rotation, stroke); stroke 0 = filled. Full size, then a bolder one for small sizes.
MARK = [(68, 45, 18), (46, 30, 5), (29, 15, 4), (9, 0, 0)]
MARK_SMALL = [(68, 45, 22), (42, 30, 9), (13, 0, 0)]


def mark_svg(ink, parts=MARK, cx=0, cy=0, scale=1.0):
    s = ''
    for half, rot, sw in parts:
        d = rrect(half * scale, rot, cx=cx, cy=cy)
        s += (f'<path d="{d}" fill="{ink}"/>' if sw == 0 else
              f'<path d="{d}" fill="none" stroke="{ink}" stroke-width="{sw * scale:g}" stroke-linejoin="round"/>')
    return s


def app_icon():
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256" role="img" aria-label="openVJ">
<title>openVJ</title>
<defs>
  <linearGradient id="ink" x1=".15" y1="0" x2=".85" y2="1"><stop stop-color="{INK[0]}"/><stop offset="1" stop-color="{INK[1]}"/></linearGradient>
  <linearGradient id="tile" x1="0" y1="0" x2=".8" y2="1"><stop stop-color="{TILE[0]}"/><stop offset="1" stop-color="{TILE[1]}"/></linearGradient>
  <radialGradient id="light" cx=".28" cy="0" r="1"><stop stop-color="{LIGHT}" stop-opacity=".2"/><stop offset="1" stop-color="{LIGHT}" stop-opacity="0"/></radialGradient>
  <linearGradient id="edge" x2=".4" y2="1"><stop stop-color="#FFFFFF" stop-opacity=".32"/><stop offset=".45" stop-color="#FFFFFF" stop-opacity=".05"/><stop offset="1" stop-color="#FFFFFF" stop-opacity=".12"/></linearGradient>
</defs>
<rect x="2" y="2" width="252" height="252" rx="57" fill="url(#tile)"/>
<rect x="2" y="2" width="252" height="252" rx="57" fill="url(#light)"/>
{mark_svg("url(#ink)", cx=128, cy=128)}
<rect x="2.75" y="2.75" width="250.5" height="250.5" rx="56.25" fill="none" stroke="url(#edge)" stroke-width="1.5"/>
</svg>
'''


def wordmark_svg(fill=WORD):
    w, h = x1() - X0, BOTTOM - TOP
    body = ''.join(f'<path d="{d}"/>' for d in letters(-X0, -TOP))
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" role="img" aria-label="openVJ">'
            f'<title>openVJ</title><g fill="{fill}" fill-rule="evenodd">{body}</g></svg>\n')


def lockup_svg(fill=WORD):
    mh = (BOTTOM - TOP) * 1.15           # mark 15% taller than the type, like openDJ
    sc = mh / 200; gap = 75
    mw = 200 * sc
    w, h = mw + gap + (x1() - X0), mh
    oy = (mh - (BOTTOM - TOP)) / 2
    word = ''.join(f'<path d="{d}"/>' for d in letters(-X0 + mw + gap, -TOP + oy))
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:.0f} {h:.0f}" role="img" aria-label="openVJ">'
            f'<title>openVJ</title><defs><linearGradient id="ink" x1=".15" y1="0" x2=".85" y2="1"><stop stop-color="{INK[0]}"/>'
            f'<stop offset="1" stop-color="{INK[1]}"/></linearGradient></defs>'
            f'{mark_svg("url(#ink)", cx=mw / 2, cy=mh / 2, scale=sc)}<g fill="{fill}" fill-rule="evenodd">{word}</g></svg>\n')


def slint():
    words = ' '.join(letters(-X0, -TOP))
    mk = lambda i: rrect(MARK_SMALL[i][0], MARK_SMALL[i][1], cx=100, cy=100)
    return f'''// Generated by packaging/brand/make.py: edit that script, not this file.
// openVJ's mark and wordmark as vector paths, so they stay sharp at any size.
import {{ Theme }} from "theme.slint";

// The Diamond Pulse, in its bolder small-size cut, in the accent.
export component BrandMark inherits Rectangle {{
    in property <color> ink: Theme.accent;
    width: 22px;
    height: 22px;
    Path {{
        width: parent.width; height: parent.height;
        viewbox-width: 200; viewbox-height: 200;
        fill: transparent; stroke: root.ink; stroke-width: parent.width * {MARK_SMALL[0][2]} / 200;
        commands: "{mk(0)}";
    }}
    Path {{
        width: parent.width; height: parent.height;
        viewbox-width: 200; viewbox-height: 200;
        fill: transparent; stroke: root.ink; stroke-width: parent.width * {MARK_SMALL[1][2]} / 200;
        commands: "{mk(1)}";
    }}
    Path {{
        width: parent.width; height: parent.height;
        viewbox-width: 200; viewbox-height: 200;
        fill: root.ink;
        commands: "{mk(2)}";
    }}
}}

// "openVJ" in openDJ's letterforms. Set the height; the width follows.
export component Wordmark inherits Path {{
    in property <color> ink: Theme.text;
    height: 18px;
    width: self.height * {x1() - X0} / {BOTTOM - TOP};
    viewbox-width: {x1() - X0};
    viewbox-height: {BOTTOM - TOP};
    fill: root.ink;
    fill-rule: evenodd;
    commands: "{words}";
}}
'''


if __name__ == '__main__':
    open('packaging/macos/AppIcon.svg', 'w').write(app_icon())
    open('packaging/brand/openvj-wordmark.svg', 'w').write(wordmark_svg())
    open('packaging/brand/openvj-lockup.svg', 'w').write(lockup_svg())
    open('crates/openvj-app/ui/brand.slint', 'w').write(slint())
