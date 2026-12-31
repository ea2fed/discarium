#!/usr/bin/env python3
"""Generador de los recursos gráficos oficiales de Discarium.

Produce los SVG originales, los logotipos horizontales, los símbolos, las
versiones monocromas, los iconos PNG (16–512 px) de la aplicación y las
portadas para GitHub. También genera las portadas de versión que se indiquen.

Requisitos:
  - Python 3 con fontTools (paquete del sistema python-fonttools).
  - rsvg-convert (paquete librsvg).
  - Tipografía Noto Sans (OFL) del sistema, convertida a contornos: los SVG
    resultantes no dependen de que la fuente esté instalada.

Uso:
    /usr/bin/python3 assets/brand/generar_activos.py [--version X.Y.Z ...]

Ejemplos:
    # Recursos generales (incluye la portada general sin versión)
    /usr/bin/python3 assets/brand/generar_activos.py

    # Recursos generales más las portadas de las versiones publicadas
    /usr/bin/python3 assets/brand/generar_activos.py \
        --version 0.1.0 --version 0.1.1
"""

from __future__ import annotations

import math
import pathlib
import re
import subprocess
import sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

# Paleta de la identidad
NAVY = "#0F172A"
BLUE = "#2563EB"
SKY = "#38BDF8"
SLATE = "#64748B"
WHITE = "#F8FAFC"

FONT_BOLD = "/usr/share/fonts/noto/NotoSans-Bold.ttf"
FONT_REGULAR = "/usr/share/fonts/noto/NotoSans-Regular.ttf"

PNG_SIZES = (16, 32, 48, 64, 128, 256, 512)

# Geometría del símbolo (rejilla 512 × 512): D en contorno con el cubo del
# disco en el contador.
D_PATH = "M 150 126 H 204 A 130 130 0 0 1 204 386 H 150 Z"


# --------------------------------------------------------------------------
# Tipografía a contornos
# --------------------------------------------------------------------------
class OutlineFont:
    def __init__(self, path: str):
        self.font = TTFont(path)
        self.gs = self.font.getGlyphSet()
        self.cmap = self.font.getBestCmap()
        self.upm = self.font["head"].unitsPerEm
        os2 = self.font["OS/2"]
        self.cap_height = getattr(os2, "sCapHeight", int(self.upm * 0.714)) or int(
            self.upm * 0.714
        )

    def text_path(
        self,
        text: str,
        size: float,
        x0: float,
        baseline: float,
        tracking_em: float = 0.0,
    ) -> tuple[str, float]:
        """Devuelve (d, ancho) del texto con origen en x0 y línea base `baseline`."""
        s = size / self.upm
        x = x0
        parts = []
        for ch in text:
            gname = self.cmap[ord(ch)]
            glyph = self.gs[gname]
            pen = SVGPathPen(self.gs, ntos=lambda v: f"{v:.2f}")
            glyph.draw(TransformPen(pen, (s, 0, 0, -s, x, baseline)))
            d = pen.getCommands()
            if d:
                parts.append(d)
            x += glyph.width * s + tracking_em * size
        advance = x - x0 - tracking_em * size
        return " ".join(parts), advance

    def cap_height_px(self, size: float) -> float:
        return self.cap_height * size / self.upm


# --------------------------------------------------------------------------
# Piezas del icono
# --------------------------------------------------------------------------
def annulus(cx: float, cy: float, outer: float, inner: float, fill: str) -> str:
    """Anillo relleno con regla evenodd (agujero transparente)."""
    return (
        f'  <path fill="{fill}" fill-rule="evenodd" d="'
        f"M {cx - outer:g} {cy:g} A {outer:g} {outer:g} 0 1 0 {cx + outer:g} {cy:g} "
        f"A {outer:g} {outer:g} 0 1 0 {cx - outer:g} {cy:g} Z "
        f"M {cx - inner:g} {cy:g} A {inner:g} {inner:g} 0 1 1 {cx + inner:g} {cy:g} "
        f'A {inner:g} {inner:g} 0 1 1 {cx - inner:g} {cy:g} Z"/>'
    )


def defs() -> str:
    return f"""  <defs>
    <linearGradient id="gradTile" x1="0.1" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="{BLUE}"/>
      <stop offset="1" stop-color="{NAVY}"/>
    </linearGradient>
  </defs>"""


def tile() -> str:
    return (
        f'  <rect width="512" height="512" rx="112" fill="url(#gradTile)"/>\n'
        f'  <rect x="1" y="1" width="510" height="510" rx="111" fill="none" '
        f'stroke="{WHITE}" stroke-opacity="0.10" stroke-width="2"/>'
    )


def glyph(tile_bg: bool = True, mono: bool = False) -> str:
    d_stroke = "currentColor" if mono else WHITE
    hub = "currentColor" if mono else SKY
    parts = [
        f'  <path fill="none" stroke="{d_stroke}" stroke-width="54" '
        f'stroke-linejoin="round" d="{D_PATH}"/>'
    ]
    if mono or not tile_bg:
        parts.append(annulus(258, 256, 34, 14, hub))
    else:
        parts.append(f'  <circle cx="258" cy="256" r="34" fill="{hub}"/>')
        parts.append(f'  <circle cx="258" cy="256" r="14" fill="{NAVY}"/>')
    return "\n".join(parts)


def svg_doc(
    w: float,
    h: float,
    body: str,
    title: str,
    desc: str,
    defs_block: str | None = None,
) -> str:
    block = defs_block if defs_block is not None else ""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" '
        f'width="{w:g}" height="{h:g}" role="img">\n'
        f"  <title>{title}</title>\n  <desc>{desc}</desc>\n"
        f"{block}\n{body}\n</svg>\n"
    )


def icon_svg() -> str:
    body = tile() + "\n" + glyph(True)
    return svg_doc(
        512,
        512,
        body,
        "Discarium",
        "Icono de Discarium: letra D en contorno con el cubo de un disco óptico",
        defs(),
    )


def symbol_svg(variant: str) -> str:
    """Símbolo sin baldosa. variant: 'light', 'dark' o 'mono'."""
    if variant == "light":
        body = glyph(False).replace(f'stroke="{WHITE}"', f'stroke="{NAVY}"')
    elif variant == "dark":
        body = glyph(False)
    else:
        body = glyph(False, mono=True)
    desc = {
        "light": "Símbolo de Discarium para fondos claros",
        "dark": "Símbolo de Discarium para fondos oscuros",
        "mono": "Símbolo monocromo de Discarium (currentColor)",
    }[variant]
    return svg_doc(512, 512, body, "Discarium", desc, defs())


def horizontal_svg(variant: str) -> str:
    """Logotipo horizontal. variant: 'light', 'dark' o 'mono'."""
    bold = OutlineFont(FONT_BOLD)
    text_color = {"light": NAVY, "dark": WHITE, "mono": "currentColor"}[variant]
    font_size = 84.0
    pad = 16.0
    tile_size = 132.0
    gap = 30.0
    cap = bold.cap_height_px(font_size)

    total_h = tile_size + 2 * pad
    baseline = total_h / 2 + cap / 2
    d, width = bold.text_path(
        "Discarium",
        font_size,
        tile_size + pad + gap,
        baseline,
        tracking_em=-0.005,
    )
    total_w = tile_size + pad + gap + width + pad + 14

    s = tile_size / 512.0
    if variant == "mono":
        icon_group = (
            f'  <g transform="translate({pad:g},{pad:g}) scale({s:.6f})" '
            f'color="{NAVY}">\n' + glyph(False, mono=True) + "\n  </g>"
        )
    else:
        inner = tile() + "\n" + glyph(True)
        icon_group = (
            f'  <g transform="translate({pad:g},{pad:g}) scale({s:.6f})">\n'
            + inner.replace("  ", "    ", 1)
            + "\n  </g>"
        )
    text_fill = "currentColor" if variant == "mono" else text_color
    body = icon_group + f'\n  <path fill="{text_fill}" d="{d}"/>'
    svg = svg_doc(
        total_w,
        total_h,
        body,
        "Discarium",
        "Logotipo horizontal de Discarium",
        defs(),
    )
    if variant == "mono":
        svg = svg.replace('role="img">', f'role="img" color="{NAVY}">', 1)
    return svg


def github_svg(version: str | None = None) -> str:
    """Portada para GitHub de 1280 × 640.

    Sin `version` es la portada general del proyecto. Con `version` incluye el
    distintivo «Versión X.Y.Z» para la publicación de esa versión.
    """
    bold = OutlineFont(FONT_BOLD)
    regular = OutlineFont(FONT_REGULAR)
    W, H = 1280.0, 640.0
    d_bg = f"""  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#0B1222"/>
      <stop offset="0.55" stop-color="{NAVY}"/>
      <stop offset="1" stop-color="#12213F"/>
    </linearGradient>
    <radialGradient id="halo" cx="0.78" cy="0.35" r="0.65">
      <stop offset="0" stop-color="{BLUE}" stop-opacity="0.38"/>
      <stop offset="1" stop-color="{BLUE}" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="gradTile" x1="0.1" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="{BLUE}"/>
      <stop offset="1" stop-color="{NAVY}"/>
    </linearGradient>
  </defs>"""

    rings = []
    cx, cy = 1040.0, 320.0
    for i, r in enumerate((210, 290, 370, 450)):
        op = 0.16 - i * 0.03
        rings.append(
            f'  <circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{SKY}" '
            f'stroke-width="2" opacity="{op:.2f}"/>'
        )
    a0, a1, rr = math.radians(-58), math.radians(58), 460.0
    rings.append(
        f'  <path d="M {cx + rr * math.cos(a0):.1f} {cy + rr * math.sin(a0):.1f} '
        f'A {rr:g} {rr:g} 0 0 1 {cx + rr * math.cos(a1):.1f} {cy + rr * math.sin(a1):.1f}" '
        f'fill="none" stroke="{SKY}" stroke-width="5" opacity="0.5" stroke-linecap="round"/>'
    )

    icon_size = 168.0
    s = icon_size / 512.0
    ix, iy = 96.0, 150.0
    inner = tile() + "\n" + glyph(True)
    frame = (
        f'  <rect x="{ix - 4}" y="{iy - 4}" width="{icon_size + 8}" '
        f'height="{icon_size + 8}" rx="{116 * s + 4:.1f}" fill="none" '
        f'stroke="{WHITE}" stroke-opacity="0.14" stroke-width="2"/>'
    )
    icon_group = (
        f'  <g transform="translate({ix},{iy}) scale({s:.6f})">\n'
        + inner
        + "\n  </g>"
    )

    name_size = 96.0
    cap_name = bold.cap_height_px(name_size)
    name_d, _ = bold.text_path(
        "Discarium", name_size, 304.0, iy + 74.0 + cap_name, tracking_em=-0.012
    )
    tag = "Preservación digital de soportes ópticos"
    tag_size = 34.0
    tag_d, _ = regular.text_path(tag, tag_size, 308.0, iy + 74.0 + cap_name + 66.0)

    chip_y = 470.0
    chips = []
    x = 308.0
    labels = ((f"Versión {version}",) if version else ()) + (
        "GNU/Linux x86-64",
        "GPL-3.0-only",
    )
    for text in labels:
        f = regular
        size = 22.0
        _, w = f.text_path(text, size, 0, 0)
        chip_w = w + 44.0
        chips.append(
            f'  <rect x="{x:.1f}" y="{chip_y}" width="{chip_w:.1f}" height="46" rx="23" '
            f'fill="{WHITE}" fill-opacity="0.06" stroke="{WHITE}" stroke-opacity="0.16"/>'
        )
        cd, _ = f.text_path(text, size, x + 22.0, chip_y + 30.0)
        chips.append(f'  <path fill="{WHITE}" fill-opacity="0.86" d="{cd}"/>')
        x += chip_w + 16.0

    body = (
        f'  <rect width="{W:g}" height="{H:g}" fill="url(#bg)"/>\n'
        f'  <rect width="{W:g}" height="{H:g}" fill="url(#halo)"/>\n'
        + "\n".join(rings)
        + "\n"
        + frame
        + "\n"
        + icon_group
        + f'\n  <path fill="{WHITE}" d="{name_d}"/>'
        + f'\n  <path fill="{SKY}" d="{tag_d}"/>'
        + "\n"
        + "\n".join(chips)
    )
    desc = (
        f"Presentación de Discarium {version} para GitHub"
        if version
        else "Presentación de Discarium para GitHub"
    )
    return svg_doc(W, H, body, "Discarium", desc, d_bg)


# --------------------------------------------------------------------------
# Generación y rasterizado
# --------------------------------------------------------------------------
def run_rsvg(svg: pathlib.Path, png: pathlib.Path, w: int, h: int | None = None) -> None:
    h = h if h is not None else w
    subprocess.run(
        ["rsvg-convert", "-w", str(w), "-h", str(h), str(svg), "-o", str(png)],
        check=True,
    )


def write(path: pathlib.Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def parse_versions(argv: list[str]) -> list[str]:
    versions: list[str] = []
    i = 0
    while i < len(argv):
        arg = argv[i]
        value: str | None = None
        if arg == "--version":
            if i + 1 >= len(argv):
                raise SystemExit("falta el valor de --version")
            value = argv[i + 1]
            i += 2
        elif arg.startswith("--version="):
            value = arg.split("=", 1)[1]
            i += 1
        elif arg in ("-h", "--help"):
            print(__doc__)
            raise SystemExit(0)
        else:
            raise SystemExit(f"opción desconocida: {arg}")
        if not re.fullmatch(r"\d+\.\d+\.\d+", value or ""):
            raise SystemExit(f"versión no válida: {value!r} (formato X.Y.Z)")
        if value not in versions:
            versions.append(value)
    return versions


def main(argv: list[str]) -> int:
    versions = parse_versions(argv)
    root = pathlib.Path(__file__).resolve().parents[2]
    bc = root / "assets/brand"
    assets = root / "assets"
    bc.mkdir(parents=True, exist_ok=True)
    assets.mkdir(parents=True, exist_ok=True)

    icon = icon_svg()
    write(bc / "discarium-icono.svg", icon)
    for variant, name in (
        ("light", "claro"),
        ("dark", "oscuro"),
        ("mono", "monocromo"),
    ):
        write(bc / f"discarium-simbolo-{name}.svg", symbol_svg(variant))
        svg = bc / f"discarium-horizontal-{name}.svg"
        write(svg, horizontal_svg(variant))
        m = re.search(r'width="([0-9.]+)"', svg.read_text(encoding="utf-8"))
        w = float(m.group(1)) if m else 600.0
        run_rsvg(svg, bc / f"discarium-horizontal-{name}@2x.png", int(w * 2), 320)

    general = bc / "github-1280x640.svg"
    write(general, github_svg())
    run_rsvg(general, bc / "github-1280x640.png", 1280, 640)
    for version in versions:
        svg = bc / f"github-1280x640-v{version}.svg"
        write(svg, github_svg(version))
        run_rsvg(svg, bc / f"github-1280x640-v{version}.png", 1280, 640)

    # Recursos de la aplicación (iconos de escritorio y ventana).
    write(assets / "discarium.svg", icon)
    for size in PNG_SIZES:
        run_rsvg(bc / "discarium-icono.svg", assets / f"discarium-{size}.png", size)

    print("Recursos generados en", bc, "y", assets)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
