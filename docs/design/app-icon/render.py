#!/usr/bin/env python3
"""Draws the icon drafts as SVG and renders every sheet.

Run from any folder: python3 docs/design/app-icon/render.py
It needs rsvg-convert, and iconutil for --icns.
With --icns it builds each .icns in a temporary folder, as a check.
With --icns-dir DIR it writes them to DIR, and --icns-draft NAME keeps one draft.
It writes svg/*.svg and renders/*.png next to this file.
"""
import math, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
SVG_DIR = os.path.join(HERE, "svg")
OUT = os.path.join(HERE, "renders")
RSVG = "rsvg-convert"
SIZES = [16, 32, 64, 128, 256, 512, 1024]
# sizes up to this value use the simple drawing
SMALL_MAX = {"a-signal": 32, "b-panes": 64, "c-monogram": 32}

# Apple's macOS icon template: 1024 canvas, 824 body, centered.
BODY = 824
LO = (1024 - BODY) // 2
HI = LO + BODY


def squircle(n=5.0, steps=360):
    """Superellipse |x|^n + |y|^n = 1 over the body, as an SVG path."""
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        x = math.copysign(abs(c) ** (2 / n), c)
        y = math.copysign(abs(s) ** (2 / n), s)
        pts.append((512 + x * BODY / 2, 512 + y * BODY / 2))
    return "M" + " L".join(f"{x:.2f},{y:.2f}" for x, y in pts) + " Z"


TILE = squircle()


def wrap(tile_top, tile_bot, art, rim=0.22, shadow=True):
    sh = (
        '<filter id="sh" x="-20%" y="-20%" width="140%" height="150%">'
        '<feGaussianBlur stdDeviation="14"/></filter>'
        f'<path d="{TILE}" transform="translate(0 14)" fill="#000" opacity="0.30" filter="url(#sh)"/>'
        if shadow
        else ""
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
<defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{tile_top}"/><stop offset="1" stop-color="{tile_bot}"/></linearGradient>
<clipPath id="tile"><path d="{TILE}"/></clipPath>
</defs>
{sh}
<path d="{TILE}" fill="url(#bg)"/>
<g clip-path="url(#tile)">
{art}
<path d="{TILE}" fill="none" stroke="#fff" stroke-opacity="{rim}" stroke-width="4"/>
</g>
</svg>
"""


# Colors that the contrast table uses: (main shape, tile top, tile bottom).
COLORS = {
    "a-signal": ("#FFFFFF", "#F2672A", "#C93C0E"),
    "b-panes": ("#FFFFFF", "#2F86F5", "#0B57C9"),
    "c-monogram": ("#FFFFFF", "#475169", "#2A3144"),
    "d-r-feed": ("#FFFFFF", "#475169", "#2A3144"),
}
NAMES = {
    "a-signal": "A, Signal",
    "b-panes": "B, Panes",
    "c-monogram": "C, Monogram",
    "d-r-feed": "D, R and feed",
}


def arcs(cx, cy, radii, sw, dot, col="#fff"):
    out = f'<circle cx="{cx}" cy="{cy}" r="{dot}" fill="{col}"/>'
    for r in radii:
        out += (
            f'<path d="M{cx},{cy - r} A{r},{r} 0 0 1 {cx + r},{cy}" fill="none" '
            f'stroke="{col}" stroke-width="{sw}" stroke-linecap="round"/>'
        )
    return out


def design_a(small):
    t, b = COLORS["a-signal"][1:]
    if small:
        # bolder, two arcs, bigger dot
        # box: dot r100 to arc R430 + 60
        cx = 512 - (100 + 430 + 60) / 2 + 100
        cy = 512 + (100 + 430 + 60) / 2 - 100
        art = arcs(round(cx), round(cy), [225, 430], 120, 100)
    else:
        cx, cy = 335, 688
        art = arcs(cx, cy, [210, 380], 86, 70)
    return wrap(t, b, art, shadow=not small)


def design_b(small):
    t, b = COLORS["b-panes"][1:]
    if small:
        art = (
            '<rect x="172" y="262" width="680" height="500" rx="70" fill="#fff"/>'
            '<path d="M242,262 H382 V762 H242 A70,70 0 0 1 172,692 V332 A70,70 0 0 1 242,262 Z" fill="#B9D3F7"/>'
            '<rect x="402" y="322" width="210" height="190" rx="30" fill="#0B57C9"/>'
            '<rect x="652" y="330" width="160" height="80" rx="28" fill="#2B3447"/>'
            '<rect x="652" y="450" width="160" height="56" rx="24" fill="#8995A8"/>'
            '<rect x="652" y="546" width="160" height="56" rx="24" fill="#8995A8"/>'
            '<rect x="402" y="560" width="210" height="56" rx="24" fill="#8995A8"/>'
        )
    else:
        art = (
            '<rect x="192" y="252" width="640" height="520" rx="64" fill="#fff"/>'
            # sidebar
            '<path d="M256,252 H386 V772 H256 A64,64 0 0 1 192,708 V316 A64,64 0 0 1 256,252 Z" fill="#D5E4FA"/>'
            '<rect x="224" y="320" width="130" height="30" rx="15" fill="#7FA6E6"/>'
            '<rect x="224" y="384" width="100" height="30" rx="15" fill="#A9C3EF"/>'
            '<rect x="224" y="448" width="116" height="30" rx="15" fill="#A9C3EF"/>'
            '<rect x="224" y="512" width="90" height="30" rx="15" fill="#A9C3EF"/>'
            # divider
            '<rect x="386" y="252" width="3" height="520" fill="#C9D3E3"/>'
            # list: selected row
            '<rect x="404" y="296" width="206" height="150" rx="26" fill="#0B57C9"/>'
            '<circle cx="432" cy="324" r="11" fill="#fff"/>'
            '<rect x="452" y="318" width="124" height="16" rx="8" fill="#fff" opacity="0.9"/>'
            '<rect x="428" y="362" width="156" height="20" rx="10" fill="#fff"/>'
            '<rect x="428" y="398" width="116" height="16" rx="8" fill="#fff" opacity="0.7"/>'
            # list: other rows
            '<rect x="428" y="486" width="156" height="20" rx="10" fill="#6B7A92"/>'
            '<rect x="428" y="522" width="116" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="428" y="602" width="156" height="20" rx="10" fill="#6B7A92"/>'
            '<rect x="428" y="638" width="116" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="428" y="702" width="156" height="16" rx="8" fill="#B4BECE"/>'
            # divider
            '<rect x="622" y="252" width="3" height="520" fill="#C9D3E3"/>'
            # article
            '<rect x="648" y="298" width="150" height="36" rx="18" fill="#2B3447"/>'
            '<rect x="648" y="350" width="104" height="36" rx="18" fill="#2B3447"/>'
            '<rect x="648" y="420" width="150" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="648" y="454" width="150" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="648" y="488" width="150" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="648" y="522" width="110" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="648" y="572" width="150" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="648" y="606" width="150" height="16" rx="8" fill="#B4BECE"/>'
            '<rect x="648" y="640" width="80" height="16" rx="8" fill="#B4BECE"/>'
        )
    return wrap(t, b, art, shadow=not small)


def design_c(small):
    t, b = COLORS["c-monogram"][1:]
    # an R of strokes, then a period that is also the unread dot
    if small:
        sw, r, left, top, bot, dot_r, dot_x = 130, 118, 300, 270, 754, 82, 732
    else:
        sw, r, left, top, bot, dot_r, dot_x = 112, 108, 296, 290, 734, 64, 712
    right = left + 130
    mid = top + 2 * r
    bottom_edge = bot + sw // 2
    R = (
        f'<path d="M{left},{bot} V{top} H{right} A{r},{r} 0 0 1 {right},{mid} H{left}" '
        f'fill="none" stroke="#fff" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="M{right - 10},{mid} L{right + 135},{bot}" fill="none" stroke="#fff" stroke-width="{sw}" stroke-linecap="round"/>'
    )
    dot = f'<circle cx="{dot_x}" cy="{bottom_edge - dot_r}" r="{dot_r}" fill="#FF8A3D"/>'
    return wrap(t, b, R + dot, shadow=not small)


ORANGE = "#FF8A3D"

# Parameters of D by drawing: R stroke, bowl radius, stem width, R height,
# dot radius, arc radii, arc stroke, gap between the leg and the symbol.
D_LEVELS = {
    "full": dict(sw=100, r=90, bw=106, h=400, dot=36, arcs=[108, 196], asw=42, gap=44),
    "32": dict(sw=130, r=106, bw=120, h=420, dot=62, arcs=[150], asw=74, gap=52),
    "16": dict(sw=130, r=118, bw=130, h=484, dot=84, arcs=[], asw=0, gap=46),
}


def design_d(level):
    """C's R, with a small feed symbol at its foot. The mark is centered by its bounds."""
    p = D_LEVELS[level]
    t, b = COLORS["d-r-feed"][1:]
    sw, r, bw, h = p["sw"], p["r"], p["bw"], p["h"]
    left, top = 0, 0
    right, bot = left + bw, top + h
    mid = top + 2 * r
    leg_x = right + 120
    cx = leg_x + sw // 2 + p["gap"] + p["dot"]
    cy = bot + sw // 2 - p["dot"]
    maxx = cx + max([p["dot"]] + [a + p["asw"] // 2 for a in p["arcs"]])
    minx, maxy, miny = left - sw // 2, bot + sw // 2, top - sw // 2
    tx = 512 - (minx + maxx) / 2
    ty = 512 - (miny + maxy) / 2
    R = (
        f'<path d="M{left},{bot} V{top} H{right} A{r},{r} 0 0 1 {right},{mid} H{left}" '
        f'fill="none" stroke="#fff" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round"/>'
        f'<path d="M{right - 10},{mid} L{leg_x},{bot}" fill="none" stroke="#fff" stroke-width="{sw}" stroke-linecap="round"/>'
    )
    sym = arcs(cx, cy, p["arcs"], p["asw"], p["dot"], ORANGE)
    art = f'<g transform="translate({tx:.1f} {ty:.1f})">{R}{sym}</g>'
    return wrap(t, b, art, shadow=(level == "full"))


DESIGNS = {"a-signal": design_a, "b-panes": design_b, "c-monogram": design_c}
D = "d-r-feed"
DRAFTS = list(DESIGNS) + [D]


def src_for(srcs, name, z):
    if name == D:
        full, s32, s16 = srcs[name]
        return s16 if z <= 16 else s32 if z <= 32 else full
    full, small = srcs[name]
    return small if z <= SMALL_MAX.get(name, 32) else full


def rsvg(src, dst, size):
    subprocess.run([RSVG, "-w", str(size), "-h", str(size), "-o", dst, src], check=True)


def neutral(kind, small=False):
    """A plain neighbor tile: no glyph that could be mistaken for art."""
    if kind == 0:
        top, bot, art = "#F4F4F6", "#D4D4D9", f'<rect x="352" y="352" width="320" height="320" rx="40" fill="#8E8E96"/>'
    else:
        top, bot, art = "#9A9AA4", "#6C6C76", '<circle cx="512" cy="512" r="170" fill="#F4F4F6"/>'
    return wrap(top, bot, art, rim=0.3, shadow=True)


def lum(h):
    h = h.lstrip("#")
    c = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    c = [x / 12.92 if x <= 0.03928 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def ratio(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


LIGHT_BG = "#EDEDEF"
DARK_BG = "#26262A"
SVG_HEAD = '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
FONT = 'font-family="Helvetica Neue, Helvetica, Arial, sans-serif"'


def img(path, x, y, w, h, pixel=False):
    style = ' style="image-rendering:pixelated"' if pixel else ""
    return f'<image xlink:href="{os.path.basename(path)}" x="{x}" y="{y}" width="{w}" height="{h}"{style}/>'


def emit(lines, dst):
    svg = os.path.join(TMP, os.path.basename(dst) + ".svg")
    open(svg, "w").write("\n".join(lines))
    subprocess.run([RSVG, "-o", dst, svg], check=True)


TMP = ""


def sheet_sizes(name, png, bg, fg, dst):
    pad, gap = 40, 48
    width = pad * 2 + sum(SIZES) + gap * (len(SIZES) - 1)
    height = 1024 + 2 * pad + 60
    s = [SVG_HEAD.format(w=width, h=height), f'<rect width="{width}" height="{height}" fill="{bg}"/>']
    s.append(f'<text x="{pad}" y="{pad + 8}" font-size="26" fill="{fg}" {FONT}>{NAMES[name]}, true pixel size</text>')
    x = pad
    base = height - pad - 30
    for z in SIZES:
        s.append(img(png[z], x, base - z, z, z))
        s.append(f'<text x="{x}" y="{base + 28}" font-size="20" fill="{fg}" {FONT}>{z}</text>')
        x += z + gap
    s.append("</svg>")
    emit(s, dst)


def sheet_zoom(name, png, dst):
    items = [(16, 10), (32, 8)] + ([(64, 6)] if name == D else [])
    cw, pad, gap = 32 * 8, 40, 30
    cw = max(cw, *(z * k for z, k in items))
    pw = len(items) * cw + (len(items) - 1) * gap + 2 * pad
    height = pad * 2 + cw + 90
    s = [SVG_HEAD.format(w=2 * pw, h=height)]
    note = ", ".join(f"{z} px at {k}x" for z, k in items) + ", no smoothing"
    for k, (bg, fg, label) in enumerate(((LIGHT_BG, "#222", "light"), (DARK_BG, "#eee", "dark"))):
        x0 = k * pw
        s.append(f'<rect x="{x0}" y="0" width="{pw}" height="{height}" fill="{bg}"/>')
        s.append(f'<text x="{x0 + pad}" y="{pad - 8}" font-size="22" fill="{fg}" {FONT}>{NAMES[name]}, {label}</text>')
        s.append(f'<text x="{x0 + pad}" y="{pad + 18}" font-size="16" fill="{fg}" {FONT}>{note}</text>')
        for i, (z, m) in enumerate(items):
            x = x0 + pad + i * (cw + gap)
            s.append(img(png[z], x, pad + 40, z * m, z * m, pixel=True))
            s.append(f'<text x="{x}" y="{pad + cw + 80}" font-size="20" fill="{fg}" {FONT}>{z} px</text>')
    s.append("</svg>")
    emit(s, dst)


def sheet_compare(pngs, neutrals, bg, fg, label, dst):
    order = [neutrals[0], "a-signal", neutrals[1], "b-panes", neutrals[0], "c-monogram", neutrals[1], D, neutrals[0]]
    rows = [128, 64, 32]
    pad, gap = 40, 20
    width = pad * 2 + len(order) * 128 + (len(order) - 1) * gap
    height = pad * 2 + 30 + sum(rows) + gap * len(rows) + 40
    s = [SVG_HEAD.format(w=width, h=height), f'<rect width="{width}" height="{height}" fill="{bg}"/>']
    s.append(f'<text x="{pad}" y="{pad}" font-size="22" fill="{fg}" {FONT}>Drafts A, B, C and D between neutral tiles, {label}, at 128, 64 and 32 px</text>')
    y = pad + 30
    for z in rows:
        x = pad
        for k in order:
            s.append(img(pngs[k][z], x + (128 - z) // 2, y, z, z))
            x += 128 + gap
        y += z + gap
    x = pad
    for k in order:
        lab = {"a-signal": "A", "b-panes": "B", "c-monogram": "C", D: "D"}.get(k, "")
        s.append(f'<text x="{x + 60}" y="{y + 16}" font-size="20" fill="{fg}" {FONT}>{lab}</text>')
        x += 128 + gap
    s.append("</svg>")
    emit(s, dst)


def arg_value(flag):
    return sys.argv[sys.argv.index(flag) + 1] if flag in sys.argv else None


def main():
    os.makedirs(SVG_DIR, exist_ok=True)
    os.makedirs(OUT, exist_ok=True)
    tmp = tempfile.mkdtemp(prefix="r2s2-icon-")
    global TMP
    TMP = tmp
    pngs = {}
    srcs = {}
    for name, fn in DESIGNS.items():
        full, small = os.path.join(SVG_DIR, name + ".svg"), os.path.join(SVG_DIR, name + "-small.svg")
        open(full, "w").write(fn(False))
        open(small, "w").write(fn(True))
        srcs[name] = (full, small)
    d_paths = [os.path.join(SVG_DIR, f) for f in (D + ".svg", D + "-32.svg", D + "-16.svg")]
    for path, level in zip(d_paths, ("full", "32", "16")):
        open(path, "w").write(design_d(level))
    srcs[D] = tuple(d_paths)
    for i, k in enumerate(("neutral-0", "neutral-1")):
        p = os.path.join(tmp, k + ".svg")
        open(p, "w").write(neutral(i))
        srcs[k] = (p, p)
    for name in srcs:
        pngs[name] = {}
        for z in SIZES:
            d = os.path.join(tmp, f"{name}-{z}.png")
            rsvg(src_for(srcs, name, z), d, z)
            pngs[name][z] = d
    for name in DRAFTS:
        rsvg(srcs[name][0], os.path.join(OUT, f"{name}-1024.png"), 1024)
        sheet_sizes(name, pngs[name], LIGHT_BG, "#222", os.path.join(OUT, f"{name}-sizes-light.png"))
        sheet_sizes(name, pngs[name], DARK_BG, "#eee", os.path.join(OUT, f"{name}-sizes-dark.png"))
        sheet_zoom(name, pngs[name], os.path.join(OUT, f"{name}-small-zoom.png"))
    n = ("neutral-0", "neutral-1")
    sheet_compare(pngs, n, LIGHT_BG, "#222", "light", os.path.join(OUT, "compare-light.png"))
    sheet_compare(pngs, n, DARK_BG, "#eee", "dark", os.path.join(OUT, "compare-dark.png"))
    out_dir = arg_value("--icns-dir")
    if "--icns" in sys.argv or out_dir:
        only = arg_value("--icns-draft")
        if out_dir:
            os.makedirs(out_dir, exist_ok=True)
        for name in DRAFTS:
            if only and name != only:
                continue
            iset = os.path.join(tmp, name + ".iconset")
            os.makedirs(iset, exist_ok=True)
            for z in (16, 32, 128, 256, 512):
                subprocess.run(["cp", pngs[name][z], f"{iset}/icon_{z}x{z}.png"], check=True)
                subprocess.run(["cp", pngs[name][z * 2], f"{iset}/icon_{z}x{z}@2x.png"], check=True)
            dst = os.path.join(out_dir or tmp, name + ".icns")
            subprocess.run(["iconutil", "-c", "icns", iset, "-o", dst], check=True)
            print("icns", dst, os.path.getsize(dst))
    print("contrast of the main shape against the tile (WCAG ratio, needs 3 for a graphic):")
    for name, (fg, top, bot) in COLORS.items():
        print(f"{NAMES[name]}: top {ratio(fg, top):.2f}, bottom {ratio(fg, bot):.2f}")
    for bg, label in ((LIGHT_BG, "light"), (DARK_BG, "dark")):
        for name, (fg, top, bot) in COLORS.items():
            print(f"tile against {label} background, {NAMES[name]}: top {ratio(top, bg):.2f}, bottom {ratio(bot, bg):.2f}")
    print("extra: B card vs tile", f"{ratio('#FFFFFF', COLORS['b-panes'][2]):.2f}", "; B selected row vs card", f"{ratio('#0B57C9', '#FFFFFF'):.2f}",
          "; C and D orange vs tile", f"{ratio(ORANGE, COLORS['c-monogram'][1]):.2f}/{ratio(ORANGE, COLORS['c-monogram'][2]):.2f}")


if __name__ == "__main__":
    main()
