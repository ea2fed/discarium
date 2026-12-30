#!/usr/bin/env python3
"""Generador de la identidad gráfica de Discarium.

Produce los SVG originales, los logotipos horizontales, los símbolos, las
versiones monocromas, los iconos PNG (16–512 px) y la imagen de presentación
para GitHub de las dos propuestas.

Requisitos:
  - Python 3 con fontTools (paquete del sistema python-fonttools).
  - rsvg-convert (paquete librsvg).
  - Tipografía Noto Sans (OFL) del sistema, convertida a contornos: el SVG
    resultante no depende de que la fuente esté instalada.

Uso:
    /usr/bin/python3 assets/brand/generar_activos.py
"""

from __future__ import annotations

import pathlib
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

BC = "assets/brand"  # se recalcula respecto a este archivo
PNG_SIZES = (16, 32, 48, 64, 128, 256, 512)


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

    def text_path(self, text: str, size: float, x0: float, baseline: float,
                  tracking_em: float = 0.0) -> tuple[str, float]:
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
        # El tracking no debe contar tras la última letra.
        advance = x - x0 - tracking_em * size
        return " ".join(parts), advance

    def cap_height_px(self, size: float) -> float:
        return self.cap_height * size / self.upm


# --------------------------------------------------------------------------
# Geometría del símbolo (rejilla 512 × 512)
# --------------------------------------------------------------------------
# Propuesta A: D sólida de grosor uniforme con el cubo de un disco en el
# contador. La D ocupa x 144–368, y 96–416; el arco exterior tiene radio 160
# con centro (208, 256) y el contador radio 96 (grosor constante 64).
D_PATH_A = (
    "M 144 96 H 208 A 160 160 0 0 1 208 416 H 144 Z "
    "M 208 160 A 96 96 0 0 1 208 352 Z"
)
HUB_CX, HUB_CY, HUB_R, HUB_HOLE, HUB_GROOVE = 260.0, 256.0, 40.0, 16.0, 23.0

# Propuesta B: D en contorno de trazo grueso sobre degradado azul, con el cubo
# del disco en el contador.
D_PATH_B = "M 150 126 H 204 A 130 130 0 0 1 204 386 H 150 Z"


def annulus(cx: float, cy: float, outer: float, inner: float, fill: str,
            extra: str = "") -> str:
    """Anillo relleno con regla evenodd (agujero transparente)."""
    return (
        f'  <path fill="{fill}" fill-rule="evenodd"{extra} d="'
        f"M {cx - outer:g} {cy:g} A {outer:g} {outer:g} 0 1 0 {cx + outer:g} {cy:g} "
        f"A {outer:g} {outer:g} 0 1 0 {cx - outer:g} {cy:g} Z "
        f"M {cx - inner:g} {cy:g} A {inner:g} {inner:g} 0 1 1 {cx + inner:g} {cy:g} "
        f"A {inner:g} {inner:g} 0 1 1 {cx - inner:g} {cy:g} Z\"/>"
    )


def defs(prefix: str = "") -> str:
    return f"""  <defs>
    <linearGradient id="{prefix}gradA" x1="0.2" y1="0" x2="0.8" y2="1">
      <stop offset="0" stop-color="{SKY}"/>
      <stop offset="1" stop-color="{BLUE}"/>
    </linearGradient>
    <linearGradient id="{prefix}gradTileB" x1="0.1" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="{BLUE}"/>
      <stop offset="1" stop-color="{NAVY}"/>
    </linearGradient>
  </defs>"""


def tile(rx: int = 112, fill: str = NAVY, idprefix: str = "") -> str:
    return (
        f'  <rect width="512" height="512" rx="{rx}" fill="{fill}"/>\n'
        f'  <rect x="1" y="1" width="510" height="510" rx="{rx - 1}" fill="none" '
        f'stroke="{WHITE}" stroke-opacity="0.10" stroke-width="2"/>'
    )


def glyph_a(tile_bg: bool = True, mono: bool = False, idprefix: str = "") -> str:
    d_fill = "currentColor" if mono else BLUE
    hub = "currentColor" if mono else SKY
    hole = NAVY if tile_bg else None
    parts = [f'  <path fill="{d_fill}" fill-rule="evenodd" d="{D_PATH_A}"/>']
    if mono or hole is None:
        parts.append(annulus(HUB_CX, HUB_CY, HUB_R, HUB_HOLE, hub))
    else:
        parts.append(f'  <circle cx="{HUB_CX:g}" cy="{HUB_CY:g}" r="{HUB_R:g}" fill="{hub}"/>')
        parts.append(f'  <circle cx="{HUB_CX:g}" cy="{HUB_CY:g}" r="{HUB_HOLE:g}" fill="{hole}"/>')
        parts.append(
            f'  <circle cx="{HUB_CX:g}" cy="{HUB_CY:g}" r="{HUB_GROOVE:g}" fill="none" '
            f'stroke="{hole}" stroke-width="5" opacity="0.5"/>'
        )
    return "\n".join(parts)


def glyph_b(tile_bg: bool = True, mono: bool = False, idprefix: str = "") -> str:
    d_stroke = "currentColor" if mono else WHITE
    hub = "currentColor" if mono else SKY
    hole = NAVY if tile_bg else None
    parts = [
        f'  <path fill="none" stroke="{d_stroke}" stroke-width="54" '
        f'stroke-linejoin="round" d="{D_PATH_B}"/>'
    ]
    if mono or hole is None:
        parts.append(annulus(258, 256, 34, 14, hub))
    else:
        parts.append(f'  <circle cx="258" cy="256" r="34" fill="{hub}"/>')
        parts.append(f'  <circle cx="258" cy="256" r="14" fill="{hole}"/>')
    return "\n".join(parts)


def svg_doc(w: float, h: float, body: str, title: str, desc: str,
            d: str | None = None) -> str:
    defs_block = d if d is not None else ""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" '
        f'width="{w:g}" height="{h:g}" role="img">\n'
        f"  <title>{title}</title>\n  <desc>{desc}</desc>\n"
        f"{defs_block}\n{body}\n</svg>\n"
    )


# --------------------------------------------------------------------------
# Composición de cada propuesta
# --------------------------------------------------------------------------
def icon_svg(prop: str) -> str:
    if prop == "a":
        body = tile() + "\n" + glyph_a(True)
        desc = "Icono de Discarium: letra D con el cubo de un disco óptico en su contador"
    else:
        body = tile(fill="url(#gradTileB)") + "\n" + glyph_b(True)
        desc = "Icono de Discarium: letra D en contorno con el cubo de un disco óptico"
    return svg_doc(512, 512, body, "Discarium", desc, defs())


def symbol_svg(prop: str, fondo: str) -> str:
    """Símbolo sin fondo. fondo='light' (fondo claro), 'dark' o 'mono'."""
    if prop == "a":
        if fondo == "light":
            body = glyph_a(False)
        elif fondo == "dark":
            body = glyph_a(False).replace(
                f'fill="{BLUE}"', 'fill="url(#gradA)"'
            )
        else:
            body = glyph_a(False, mono=True)
    else:
        if fondo == "light":
            body = glyph_b(False).replace(f'stroke="{WHITE}"', f'stroke="{NAVY}"')
        elif fondo == "dark":
            body = glyph_b(False)
        else:
            body = glyph_b(False, mono=True)
    desc = {
        "light": "Símbolo de Discarium para fondos claros",
        "dark": "Símbolo de Discarium para fondos oscuros",
        "mono": "Símbolo monocromo de Discarium (currentColor)",
    }[fondo]
    return svg_doc(512, 512, body, "Discarium", desc, defs())


def horizontal_svg(prop: str, variant: str) -> str:
    """Logotipo horizontal. variant: 'light' (texto oscuro), 'dark' (texto
    blanco), 'mono' (un solo color)."""
    bold = OutlineFont(FONT_BOLD)

    text_color = {"light": NAVY, "dark": WHITE, "mono": "currentColor"}[variant]
    font_size = 84.0
    pad = 16.0
    tile_size = 132.0
    gap = 30.0
    cap = bold.cap_height_px(font_size)

    d, width = bold.text_path("Discarium", font_size, tile_size + pad + gap, 0.0)
    total_h = tile_size + 2 * pad
    baseline = total_h / 2 + cap / 2
    d, width = bold.text_path("Discarium", font_size, tile_size + pad + gap, baseline,
                              tracking_em=-0.005)
    total_w = tile_size + pad + gap + width + pad + 14

    if variant == "mono":
        icon = glyph_a(False, mono=True) if prop == "a" else glyph_b(False, mono=True)
    elif prop == "b":
        icon = tile(fill="url(#gradTileB)") + "\n" + glyph_b(True)
    else:
        icon = tile(fill=NAVY) + "\n" + glyph_a(True)

    # El icono está en rejilla 512: se coloca como grupo reescalado.
    s = tile_size / 512.0
    icon_group = (
        f'  <g transform="translate({pad:g},{pad:g}) scale({s:.6f})">\n'
        + icon.replace("  ", "    ", 1)
        + "\n  </g>"
    ) if True else ""
    # Para el monocromo no hay baldosa: se coloca el glifo directamente.
    if variant == "mono":
        icon_group = (
            f'  <g transform="translate({pad:g},{pad:g}) scale({s:.6f})" '
            f'color="{NAVY}">\n' + (glyph_a(False, mono=True) if prop == "a" else glyph_b(False, mono=True)) + "\n  </g>"
        )
    # El glifo usa currentColor en monocromo: se fija el color en el grupo.
    text_fill = "currentColor" if variant == "mono" else text_color
    body = (
        defs()
        + "\n"
        + icon_group
        + f'\n  <path fill="{text_fill}" d="{d}"/>'
    )
    color_attr = ' color="#0F172A"' if variant == "mono" else ""
    svg = svg_doc(total_w, total_h, body, "Discarium",
                  "Logotipo horizontal de Discarium", defs())
    if variant == "mono":
        svg = svg.replace('role="img">', f'role="img"{color_attr}>', 1)
    return svg


def github_svg(prop: str, version: bool = True) -> str:
    """Imagen de presentación para GitHub: 1280 × 640.

    Si `version` es cierto incluye el distintivo «Versión 0.1.0» (portada de la
    publicación inicial); en caso contrario es la portada general del proyecto.
    """
    bold = OutlineFont(FONT_BOLD)
    regular = OutlineFont(FONT_REGULAR)
    W, H = 1280.0, 640.0
    # Fondo con degradado azul noche.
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
    <linearGradient id="gradA" x1="0.2" y1="0" x2="0.8" y2="1">
      <stop offset="0" stop-color="{SKY}"/>
      <stop offset="1" stop-color="{BLUE}"/>
    </linearGradient>
    <linearGradient id="gradTileB" x1="0.1" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="{BLUE}"/>
      <stop offset="1" stop-color="{NAVY}"/>
    </linearGradient>
  </defs>"""

    # Motivo de fondo: arcos concéntricos sutiles (pistas ópticas).
    rings = []
    cx, cy = 1040.0, 320.0
    for i, r in enumerate((210, 290, 370, 450)):
        op = 0.16 - i * 0.03
        rings.append(
            f'  <circle cx="{cx}" cy="{cy}" r="{r}" fill="none" stroke="{SKY}" '
            f'stroke-width="2" opacity="{op:.2f}"/>'
        )
    import math

    a0, a1, rr = math.radians(-58), math.radians(58), 460.0
    rings.append(
        f'  <path d="M {cx + rr * math.cos(a0):.1f} {cy + rr * math.sin(a0):.1f} '
        f'A {rr:g} {rr:g} 0 0 1 {cx + rr * math.cos(a1):.1f} {cy + rr * math.sin(a1):.1f}" '
        f'fill="none" stroke="{SKY}" stroke-width="5" opacity="0.5" stroke-linecap="round"/>'
    )

    # Icono de la propuesta recomendada (A) a 168 px.
    icon_size = 168.0
    s = icon_size / 512.0
    ix, iy = 96.0, 150.0
    if prop == "a":
        inner = tile(fill=NAVY) + "\n" + glyph_a(True)
    else:
        inner = tile(fill="url(#gradTileB)") + "\n" + glyph_b(True)
    # marco sutil alrededor del icono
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

    # Nombre y lema.
    name_size = 96.0
    cap_name = bold.cap_height_px(name_size)
    name_d, name_w = bold.text_path("Discarium", name_size, 304.0, iy + 74.0 + cap_name,
                                    tracking_em=-0.012)
    tag = "Preservación digital de soportes ópticos"
    tag_size = 34.0
    tag_d, tag_w = regular.text_path(tag, tag_size, 308.0, iy + 74.0 + cap_name + 66.0)

    # Línea de versión y plataforma.
    chip_y = 470.0
    chips = []
    x = 308.0
    chip_labels = (("Versión 0.1.0",) if version else ()) + ("GNU/Linux x86-64", "GPL-3.0-only")
    for text in chip_labels:
        f = regular
        size = 22.0
        tmp_d, w = f.text_path(text, size, 0, 0)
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
    return svg_doc(W, H, body, "Discarium",
                   "Presentación de Discarium 0.1.0 para GitHub", d_bg)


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


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    bc = root / BC
    for prop, name in (("a", "propuesta-a"), ("b", "propuesta-b")):
        d = bc / name
        write(d / "icono.svg", icon_svg(prop))
        for variant in ("light", "dark", "mono"):
            write(d / f"simbolo-{variant}.svg", symbol_svg(prop, variant))
        for variant in ("light", "dark", "mono"):
            write(d / f"horizontal-{variant}.svg", horizontal_svg(prop, variant))
        write(d / "github-1280x640.svg", github_svg(prop, version=False))
        write(d / "github-1280x640-v0.1.0.svg", github_svg(prop, version=True))
        # PNG de iconos
        ic = d / "iconos"
        ic.mkdir(parents=True, exist_ok=True)
        for size in PNG_SIZES:
            run_rsvg(d / "icono.svg", ic / f"discarium-{size}.png", size)
        # PNG de presentación y de los logotipos horizontales
        run_rsvg(d / "github-1280x640.svg", d / "github-1280x640.png", 1280, 640)
        run_rsvg(d / "github-1280x640-v0.1.0.svg", d / "github-1280x640-v0.1.0.png", 1280, 640)
        for variant in ("light", "dark", "mono"):
            svg = d / f"horizontal-{variant}.svg"
            txt = svg.read_text(encoding="utf-8")
            # ancho del SVG para exportar a 2x
            import re

            m = re.search(r'width="([0-9.]+)"', txt)
            w = float(m.group(1)) if m else 600.0
            run_rsvg(svg, d / f"horizontal-{variant}@2x.png", int(w * 2),
                     int(160 * 2))
    # Copias de la propuesta elegida (B) en la raíz de la identidad.
    import shutil

    d = bc / "propuesta-b"
    copies = {
        "icono.svg": "discarium-icono.svg",
        "github-1280x640.svg": "github-1280x640.svg",
        "github-1280x640.png": "github-1280x640.png",
        "github-1280x640-v0.1.0.svg": "github-1280x640-v0.1.0.svg",
        "github-1280x640-v0.1.0.png": "github-1280x640-v0.1.0.png",
        "horizontal-light.svg": "discarium-horizontal-claro.svg",
        "horizontal-light@2x.png": "discarium-horizontal-claro@2x.png",
        "horizontal-dark.svg": "discarium-horizontal-oscuro.svg",
        "horizontal-dark@2x.png": "discarium-horizontal-oscuro@2x.png",
        "horizontal-mono.svg": "discarium-horizontal-monocromo.svg",
        "horizontal-mono@2x.png": "discarium-horizontal-monocromo@2x.png",
        "simbolo-light.svg": "discarium-simbolo-claro.svg",
        "simbolo-dark.svg": "discarium-simbolo-oscuro.svg",
        "simbolo-mono.svg": "discarium-simbolo-monocromo.svg",
    }
    for src, dst in copies.items():
        shutil.copyfile(d / src, bc / dst)
    print("Activos generados en", bc)
    return 0


if __name__ == "__main__":
    sys.exit(main())
