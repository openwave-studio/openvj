#!/usr/bin/env python3
"""Imports MIT-licensed shader packs into shaders/<pack>/.

Packs (see PACKS below):
  - gl-transitions: transitions between two pictures (https://github.com/gl-transitions/gl-transitions),
    .glsl files that openVJ reads as they are
  - vidvox: the ISF collection VDMX ships (https://github.com/Vidvox/ISF-Files)
  - gnomalab: Gnomalab's VDMX ISF Effects Suite (https://github.com/Gnomalab/VDMX-ISF-Effects-Suite)
  - fosfora: fosfora's pieces (https://github.com/kevinraymond/fosfora), .pfx files with WGSL
    shaders that openVJ reads as they are (MIT or Apache 2.0); scaling its pictures needs Pillow

Each pack gets its own folder, which is the pack's name in openVJ's library, with the
upstream LICENSE and a NOTICE.md. Files are copied unchanged.

The script:
  1. fetches each pack's pinned commit (or uses --src <pack>=<checkout>),
  2. copies the .fs files (.glsl for gl-transitions), and the pictures they import, into one flat folder per pack,
  3. drops the files openVJ can't load yet (checked with the check_isf example over the
     whole shaders/ folder, so an id already used by another bundled pack also drops out),
  4. writes LICENSE and NOTICE.md.

Run from the repo root:  python3 scripts/import-isf-packs.py [--only <pack>] [--src <pack>=<dir>]
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

PACKS = {
    "gl-transitions": {
        "title": "GL Transitions",
        "repo": "https://github.com/gl-transitions/gl-transitions.git",
        "url": "https://github.com/gl-transitions/gl-transitions",
        "commit": "938f483816ad85bfb93d5ea20201e9be211f3d07",
        "folder": "transitions",
        "glob": "*.glsl",
        "holder": "© 2017-present gl-transitions contributors",
        "credit": "gl-transitions contributors",
        "licence": "They are under the MIT licence (see LICENSE in this folder) unless a file's own header\n"
        "names another one (two do: BSD 2 Clause and BSD 3 Clause, with their notices in the file).",
    },
    "vidvox": {
        "title": "Vidvox ISF files",
        "repo": "https://github.com/Vidvox/ISF-Files.git",
        "url": "https://github.com/Vidvox/ISF-Files",
        "commit": "395072d48b3ce7351ccb20a5fda54470591324df",
        "folder": "ISF",
        "holder": "© Vidvox and the ISF contributors",
        "credit": "Vidvox",
        # Files that load but don't draw right in openVJ, with the reason.
        "skip": {
            "Vertex Manipulator.fs": "expects its corner points in pixels; draws nothing with openVJ's 0 to 1 points",
        },
    },
    "gnomalab": {
        "title": "Gnomalab VDMX ISF Effects Suite",
        "repo": "https://github.com/Gnomalab/VDMX-ISF-Effects-Suite.git",
        "url": "https://github.com/Gnomalab/VDMX-ISF-Effects-Suite",
        "commit": "518a412f988a64c2a720123f439fe975abd7a6ce",
        "folder": "ISF",
        "holder": "© 2026 Juan José Fernández Rivero (Gnomalab)",
        "credit": "Gnomalab",
    },
}

# fosfora's pieces are not ISF: `.pfx` files with WGSL shaders, which openVJ hosts as they are.
FOSFORA = {
    "title": "fosfora",
    "repo": "https://github.com/kevinraymond/fosfora.git",
    "url": "https://github.com/kevinraymond/fosfora",
    "commit": "96497a6d95385bd18f767f2b99db4c0711e88ce7",
    # Shared shader libraries every piece is compiled with, and the finish (bloom, tone map).
    "libs": ["noise", "palette", "sdf", "tonemap", "chronoflow", "overlay_lib"],
    "builtin": ["bloom_extract", "bloom_blur", "post_composite"],
    # What the particle pieces are compiled with and drawn by (crates/openvj-particles).
    "particle_libs": ["particle_lib", "hash", "lattice_uniforms", "volumetric_uniforms"],
    "particle_builtin": [
        "particle_sim",
        "particle_render",
        "particle_render_trail",
        "particle_render_wboit",
        "particle_prepare_indirect",
        "particle_sort",
        "particle_sort_keygen",
        "wboit_composite",
        "image_scatter",
        "helix_sweep",
    ],
    "particle_builtin_globs": ["compute_raster_*", "spatial_hash_*", "lattice_*", "volumetric_*"],
    # Pieces left out: Splat plays a Gaussian-splat scene it downloads.
    "skip": ["splat"],
    # Pictures some particle pieces are made of, scaled down to this many pixels a side.
    "picture_size": 1024,
}

SHADERS = Path("shaders")


def import_fosfora(src: Path) -> int:
    """Copies fosfora's pieces into shaders/fosfora: `<name>.pfx` at the top (so the folder
    is the pack), their shaders under shaders/, the pictures they name under images/."""
    out = SHADERS / "fosfora"
    if out.exists():
        shutil.rmtree(out)
    (out / "shaders" / "lib").mkdir(parents=True)
    (out / "shaders" / "builtin").mkdir()
    commit = subprocess.run(["git", "-C", str(src), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    kept, waiting, pictures = {}, [], set()
    shader_dir = src / "assets" / "shaders"
    for path in sorted((src / "assets" / "effects").glob("*.pfx")):
        pfx = json.loads(path.read_text())
        if pfx.get("hidden"):
            continue
        if path.stem in FOSFORA["skip"]:
            waiting.append((path.name, pfx["name"]))
            continue
        shutil.copy(path, out / path.name)
        kept[out / path.name] = pfx
        shaders = [p["shader"] for p in pfx.get("passes", [])] or [pfx["shader"]]
        # A particle section names its simulation and field shaders, and maybe pictures.
        particles = pfx.get("particles") or {}
        for part in (particles, particles.get("reaction_diffusion") or {}, particles.get("trail_field") or {}):
            if part.get("compute_shader"):
                shaders.append(part["compute_shader"])
        for shader in shaders:
            shutil.copy(shader_dir / shader, out / "shaders" / shader)
        pictures |= set(re.findall(r'"(?:image:)?([^"/:]+\.(?:png|jpe?g))"', path.read_text()))
    for lib in FOSFORA["libs"] + FOSFORA["particle_libs"]:
        shutil.copy(shader_dir / "lib" / f"{lib}.wgsl", out / "shaders" / "lib")
    builtin = [shader_dir / "builtin" / f"{name}.wgsl" for name in FOSFORA["builtin"] + FOSFORA["particle_builtin"]]
    for pattern in FOSFORA["particle_builtin_globs"]:
        builtin += sorted((shader_dir / "builtin").glob(f"{pattern}.wgsl"))
    for path in builtin:
        shutil.copy(path, out / "shaders" / "builtin")
    if pictures:
        from PIL import Image  # only this pack needs Pillow

        (out / "images").mkdir()
        size = FOSFORA["picture_size"]
        for name in sorted(pictures):
            picture = Image.open(src / "assets" / "images" / name)
            picture.thumbnail((size, size), Image.LANCZOS)
            picture.save(out / "images" / name, optimize=True)
    for licence in ("LICENSE-MIT", "LICENSE-APACHE"):
        shutil.copy(src / licence, out / licence)

    check = subprocess.run(
        ["cargo", "run", "--quiet", "-p", "openvj-render", "--example", "check_isf", "--", str(SHADERS)],
        capture_output=True,
        text=True,
    )
    if check.returncode not in (0, 1):
        sys.stderr.write(check.stderr)
        return 1
    broken = []
    for line in check.stdout.splitlines():
        if line.startswith("ERROR\t"):
            _, p, msg = line.split("\t", 2)
            if Path(p) in kept:
                Path(p).unlink()
                del kept[Path(p)]
                broken.append((Path(p).name, msg))

    lines = [
        "# fosfora",
        "",
        f"These pieces come from [fosfora]({FOSFORA['url']}) (commit `{commit}`),",
        "© 2025-2026 Kevin Raymond, under the MIT licence or the Apache licence 2.0, at your choice",
        "(see LICENSE-MIT and LICENSE-APACHE in this folder). openVJ loads them at runtime as data",
        "files: each `.pfx` file here with the WGSL shaders it names in `shaders/`. `shaders/lib`",
        "holds fosfora's shared shader libraries and `shaders/builtin` its finish (bloom and the",
        "final composite) and the shaders of its particle system, which openVJ compiles in.",
        "`images` holds the pictures some particle pieces are made of.",
        "",
        "Imported with `scripts/import-isf-packs.py --only fosfora`. Files are unchanged, except",
        f"the pictures, which are scaled down to {FOSFORA['picture_size']} pixels a side; the `.pfx` files sit in",
        "`assets/effects`, the shaders in `assets/shaders` and the pictures in `assets/images` upstream.",
        "",
        "The Rust code that runs the particle pieces, `crates/openvj-particles` in openVJ's",
        "source, is adapted from fosfora's own particle system under the same licence.",
        "",
        f"## Included ({len(kept)} pieces)",
        "",
        "| File | Name | Kind |",
        "| --- | --- | --- |",
    ]
    for p in sorted(kept):
        reads_under = any("@backdrop" in q.get("inputs", []) for q in kept[p].get("passes", []))
        kind = "effect" if reads_under else "particles" if kept[p].get("particles") else "generator"
        lines.append(f"| {p.name} | {kept[p]['name']} | {kind} |")
    lines += ["", f"## Not included ({len(waiting)} pieces)", ""]
    lines += [", ".join(name for _, name in waiting) + " (plays a Gaussian-splat scene that it downloads)."]
    lines += ["", f"## Left out: don't load in openVJ yet ({len(broken)} files)", ""]
    lines += [f"- `{p}`: {m}" for p, m in sorted(broken)]
    (out / "NOTICE.md").write_text("\n".join(lines) + "\n")
    print(f"fosfora: {len(kept)} pieces in {out}, {len(waiting)} not included, {len(broken)} left out")
    return 0


def header(src: str) -> dict:
    m = re.search(r"/\*\s*(\{.*?\})\s*\*/", src, re.S)
    if not m:
        return {}
    try:
        return json.loads(m.group(1))
    except json.JSONDecodeError:
        return {}


def comment_header(src: str) -> dict:
    """The `// Author: …` line of a gl-transitions file, as an ISF CREDIT."""
    m = re.search(r"^\s*//\s*Author:\s*(.+)$", src, re.M)
    return {"CREDIT": m.group(1).strip()} if m else {}


def fetch(pack: dict, tmp: Path, name: str) -> Path:
    src = tmp / name
    subprocess.run(["git", "clone", "--quiet", "--filter=blob:none", pack["repo"], str(src)], check=True)
    subprocess.run(["git", "-C", str(src), "checkout", "--quiet", pack["commit"]], check=True)
    return src


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", choices=sorted([*PACKS, "fosfora"]), action="append", help="import just this pack")
    ap.add_argument("--src", action="append", default=[], metavar="PACK=DIR", help="an existing checkout of a pack")
    args = ap.parse_args()
    checkouts = dict(s.split("=", 1) for s in args.src)
    names = args.only or sorted([*PACKS, "fosfora"])
    tmp = Path(tempfile.mkdtemp(prefix="isf-packs-"))
    if "fosfora" in names:
        names.remove("fosfora")
        src = Path(checkouts["fosfora"]) if "fosfora" in checkouts else fetch(FOSFORA, tmp, "fosfora")
        if import_fosfora(src):
            return 1

    kept = {}  # pack -> {out path: header}
    sources = {}  # pack -> (checkout, commit)
    for name in names:
        pack = PACKS[name]
        src = Path(checkouts[name]) if name in checkouts else fetch(pack, tmp, name)
        commit = subprocess.run(
            ["git", "-C", str(src), "rev-parse", "HEAD"], capture_output=True, text=True
        ).stdout.strip() or "unknown"
        sources[name] = (src, commit)
        out = SHADERS / name
        if out.exists():
            shutil.rmtree(out)
        out.mkdir(parents=True)
        kept[name] = {}
        glob = pack.get("glob", "*.fs")
        for path in sorted((src / pack["folder"]).rglob(glob)):
            dest = out / path.name
            if dest.exists():
                continue
            data = path.read_bytes()
            dest.write_bytes(data)
            text = data.decode("utf-8", "replace")
            kept[name][dest] = header(text) if glob == "*.fs" else comment_header(text)
            # Pictures the file imports (`IMPORTED`), which sit next to it.
            imported = kept[name][dest].get("IMPORTED") or {}
            entries = imported.values() if isinstance(imported, dict) else imported
            for entry in entries:
                image = path.parent / str(entry.get("PATH", ""))
                if image.is_file():
                    shutil.copy(image, out / image.name)
            # The vertex shader beside the file, which openVJ compiles with it.
            vs = path.with_suffix(".vs")
            if vs.exists():
                shutil.copy(vs, out / vs.name)

    # Drop what openVJ can't load, checking every bundled pack together.
    check = subprocess.run(
        ["cargo", "run", "--quiet", "-p", "openvj-render", "--example", "check_isf", "--", str(SHADERS)],
        capture_output=True,
        text=True,
    )
    if check.returncode not in (0, 1):
        sys.stderr.write(check.stderr)
        return 1
    broken = {name: [] for name in names}
    for line in check.stdout.splitlines():
        if not line.startswith("ERROR\t"):
            continue
        _, p, msg = line.split("\t", 2)
        p = Path(p)
        for name in names:
            if p in kept[name]:
                p.unlink(missing_ok=True)
                del kept[name][p]
                broken[name].append((p.name, msg))

    for name in names:
        for file, reason in PACKS[name].get("skip", {}).items():
            p = SHADERS / name / file
            if p in kept[name]:
                p.unlink(missing_ok=True)
                del kept[name][p]
                broken[name].append((file, reason))

    for name in names:
        pack = PACKS[name]
        src, commit = sources[name]
        out = SHADERS / name
        for vs in out.glob("*.vs"):
            if not vs.with_suffix(".fs").exists():
                vs.unlink()
        shutil.copy(src / "LICENSE", out / "LICENSE")
        lines = [
            f"# {pack['title']}",
            "",
            f"These shaders come from [{pack['title']}]({pack['url']})",
            f"(commit `{commit}`), {pack['holder']}.",
            pack.get("licence", "They are under the MIT licence (see LICENSE in this folder).")
            + " openVJ loads them at",
            "runtime as data files.",
            "",
            "Imported with `scripts/import-isf-packs.py`. Files are unchanged.",
            "",
            f"## Included ({len(kept[name])} files)",
            "",
            "| File | Credit |",
            "| --- | --- |",
        ]
        for p in sorted(kept[name], key=lambda p: p.name.lower()):
            credit = str(kept[name][p].get("CREDIT", "")).replace("|", "/").strip() or pack["credit"]
            lines.append(f"| {p.name} | {credit} |")
        lines += ["", f"## Left out: don't load in openVJ yet ({len(broken[name])} files)", ""]
        lines += [f"- `{p}`: {m}" for p, m in sorted(broken[name])]
        (out / "NOTICE.md").write_text("\n".join(lines) + "\n")
        print(f"{name}: {len(kept[name])} shaders in {out}, {len(broken[name])} left out")

    shutil.rmtree(tmp, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
