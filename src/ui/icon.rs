//! Icono original de Discarium (propuesta B): la letra D en contorno sobre una
//! baldosa degradada azul, con el cubo de un disco óptico en su contador.
//!
//! Se dibuja de dos formas equivalentes: como vector en la cabecera de la
//! interfaz (con el pintor de egui) y como mapa de bits RGBA para el icono de
//! la ventana. Los SVG y PNG originales están en
//! `assets/brand/propuesta-b/` (y los iconos de la aplicación en `assets/`).
//!
//! Geometría sobre rejilla 512 × 512:
//! - Baldosa: cuadrado de 512 con radio de esquina 112, degradado de #2563EB
//!   en (0.1, 0) a #0F172A en (0.9, 1).
//! - D en contorno: trazo de 54 centrado en la polilínea (150,126) → (204,126),
//!   arco de radio 130 centrado en (204,256) hasta (204,386) y vuelta a
//!   (150,126) por (150,386); uniones redondeadas.
//! - Cubo: centro (258,256), radio 34, color #38BDF8; agujero radio 14 color
//!   #0F172A.

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Ui, Vec2};

const BLUE_RGB: [u8; 3] = [0x25, 0x63, 0xEB];
const NAVY_RGB: [u8; 3] = [0x0F, 0x17, 0x2A];
const WHITE_RGB: [u8; 3] = [0xF8, 0xFA, 0xFC];
const SKY_RGB: [u8; 3] = [0x38, 0xBD, 0xF8];

const WHITE: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
const SKY: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
const NAVY: Color32 = Color32::from_rgb(0x0F, 0x17, 0x2A);

fn c32(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

/// Color de la baldosa en un punto de la rejilla 512 × 512 (degradado lineal
/// de #2563EB en (0.1, 0) a #0F172A en (0.9, 1), como en el SVG).
fn tile_rgb(x: f32, y: f32) -> [u8; 3] {
    let fx = x / 512.0;
    let fy = y / 512.0;
    let dx = 0.8f32;
    let dy = 1.0f32;
    let t = ((fx - 0.1) * dx + fy * dy) / (dx * dx + dy * dy);
    lerp_rgb(BLUE_RGB, NAVY_RGB, t)
}

/// Dibuja el icono en la interfaz y devuelve el rectángulo ocupado.
pub fn paint_icon(ui: &mut Ui, size: f32) -> Rect {
    let (rect, _response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter();
    paint_into(painter, rect);
    rect
}

/// Baldosa con degradado dentro de un rectángulo redondeado (malla en abanico).
fn paint_tile_gradient(painter: &Painter, rect: Rect, radius_px: f32) {
    let mut perimeter: Vec<Pos2> = Vec::with_capacity(28);
    let r = radius_px.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let steps = 6u8;
    // Esquinas en sentido horario: superior derecha, inferior derecha,
    // inferior izquierda y superior izquierda.
    let corners = [
        (
            Pos2::new(rect.max.x - r, rect.min.y + r),
            -std::f32::consts::FRAC_PI_2,
        ),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0),
        (
            Pos2::new(rect.min.x + r, rect.max.y - r),
            std::f32::consts::FRAC_PI_2,
        ),
        (
            Pos2::new(rect.min.x + r, rect.min.y + r),
            std::f32::consts::PI,
        ),
    ];
    for (c, a0) in corners {
        for i in 0..=steps {
            let a = a0 + std::f32::consts::FRAC_PI_2 * f32::from(i) / f32::from(steps);
            perimeter.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    let color_at = |p: Pos2| -> Color32 {
        let u = (p.x - rect.min.x) / rect.width();
        let v = (p.y - rect.min.y) / rect.height();
        let t = ((u - 0.1) * 0.8 + v) / 1.64;
        c32(lerp_rgb(BLUE_RGB, NAVY_RGB, t))
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for p in &perimeter {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = perimeter.len();
    for i in 0..n {
        mesh.add_triangle(0, (i + 1) as u32, ((i + 1) % n + 1) as u32);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Polilínea del contorno de la D en píxeles del icono.
fn d_polyline(origin: Pos2, u: f32) -> Vec<Pos2> {
    let p = |x: f32, y: f32| Pos2::new(origin.x + x * u, origin.y + y * u);
    let mut pts = vec![p(150.0, 126.0), p(204.0, 126.0)];
    let (cx, cy, r) = (204.0f32, 256.0f32, 130.0f32);
    let steps = 28;
    for i in 1..steps {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / steps as f32;
        pts.push(p(cx + r * a.cos(), cy + r * a.sin()));
    }
    pts.push(p(204.0, 386.0));
    pts.push(p(150.0, 386.0));
    pts.push(p(150.0, 126.0));
    pts
}

/// Pinta el icono dentro de `rect` sobre el pintor indicado.
pub fn paint_into(painter: &Painter, rect: Rect) {
    let size = rect.width().min(rect.height());
    let u = size / 512.0;
    let origin = rect.min;
    let p = |x: f32, y: f32| Pos2::new(origin.x + x * u, origin.y + y * u);

    // Baldosa con degradado y borde interior sutil.
    let radius = 112.0 * u;
    paint_tile_gradient(painter, rect, radius);
    painter.rect_stroke(
        rect.shrink(1.0 * u),
        CornerRadius::same((radius - 1.0 * u).round().max(0.0) as u8),
        Stroke::new(
            (2.0 * u).max(0.5),
            Color32::from_rgba_unmultiplied(248, 250, 252, 26),
        ),
        egui::StrokeKind::Inside,
    );

    // Letra D en contorno blanco con uniones y extremos redondeados.
    let stroke_w = 54.0 * u;
    painter.add(egui::Shape::line(
        d_polyline(origin, u),
        Stroke::new(stroke_w, WHITE),
    ));
    for (x, y) in [
        (150.0, 126.0),
        (204.0, 126.0),
        (204.0, 386.0),
        (150.0, 386.0),
    ] {
        painter.circle_filled(p(x, y), stroke_w / 2.0, WHITE);
    }

    // Cubo del disco en el contador.
    let hub = p(258.0, 256.0);
    painter.circle_filled(hub, 34.0 * u, SKY);
    painter.circle_filled(hub, 14.0 * u, NAVY);
}

/// Distancia de un punto a un segmento.
fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

/// Distancia mínima a la polilínea de la D (trazo centrado en ella).
fn dist_d(x: f32, y: f32) -> f32 {
    let d_left = dist_segment(x, y, 150.0, 126.0, 150.0, 386.0);
    let d_top = dist_segment(x, y, 150.0, 126.0, 204.0, 126.0);
    let d_bottom = dist_segment(x, y, 204.0, 386.0, 150.0, 386.0);
    let d_arc = if x >= 204.0 {
        ((x - 204.0).hypot(y - 256.0) - 130.0).abs()
    } else {
        let d1 = (x - 204.0).hypot(y - 126.0);
        let d2 = (x - 204.0).hypot(y - 386.0);
        d1.min(d2)
    };
    d_left.min(d_top).min(d_bottom).min(d_arc)
}

/// Distancia con signo a un cuadrado redondeado de lado 512 y radio `r`
/// centrado en el origen (negativa dentro).
fn rounded_square_sdf(x: f32, y: f32, r: f32) -> f32 {
    let h = 256.0 - r;
    let qx = x.abs() - h;
    let qy = y.abs() - h;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Color RGBA (sin premultiplicar) de un punto de la rejilla 512 × 512.
fn sample(x: f32, y: f32) -> [u8; 4] {
    // Baldosa: cuadrado redondeado de 512 con radio 112 centrado en (256, 256).
    if rounded_square_sdf(x - 256.0, y - 256.0, 112.0) > 0.0 {
        return [0, 0, 0, 0];
    }
    let mut color = tile_rgb(x, y);
    if dist_d(x, y) <= 27.0 {
        color = WHITE_RGB;
    }
    // Cubo del disco en el contador.
    let hd = (x - 258.0).hypot(y - 256.0);
    if hd <= 34.0 {
        color = SKY_RGB;
    }
    if hd <= 14.0 {
        color = NAVY_RGB;
    }
    // Borde interior sutil de la baldosa (2 unidades al 10 % de blanco).
    if rounded_square_sdf(x - 256.0, y - 256.0, 111.0) > 0.0 {
        color = lerp_rgb(color, WHITE_RGB, 0.10);
    }
    [color[0], color[1], color[2], 255]
}

/// Genera el icono de la ventana como RGBA sin premultiplicar.
///
/// Se dibuja a 4× y se reduce por promedio (con peso alfa) para suavizar los
/// bordes sin oscurecer las zonas transparentes.
pub fn window_icon_rgba(size: u32) -> Vec<u8> {
    let ss = 4u32;
    let big = size * ss;
    let mut acc = vec![0u32; (size * size) as usize * 4];
    for py in 0..big {
        for px in 0..big {
            let x = (px as f32 + 0.5) / big as f32 * 512.0;
            let y = (py as f32 + 0.5) / big as f32 * 512.0;
            let c = sample(x, y);
            let ix = (px / ss) as usize;
            let iy = (py / ss) as usize;
            let idx = (iy * size as usize + ix) * 4;
            let a = u32::from(c[3]);
            acc[idx] += u32::from(c[0]) * a;
            acc[idx + 1] += u32::from(c[1]) * a;
            acc[idx + 2] += u32::from(c[2]) * a;
            acc[idx + 3] += a;
        }
    }
    let n = ss * ss;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for (i, chunk) in acc.chunks_exact(4).enumerate() {
        let a = chunk[3];
        out[i * 4 + 3] = (a as f32 / n as f32).round() as u8;
        if a > 0 {
            for c in 0..3 {
                out[i * 4 + c] = (chunk[c] as f32 / a as f32).round() as u8;
            }
        }
    }
    out
}

/// Icono listo para `ViewportBuilder::with_icon`.
pub fn window_icon() -> egui::IconData {
    let size = 128u32;
    egui::IconData {
        rgba: window_icon_rgba(size),
        width: size,
        height: size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muestra_colores_del_icono() {
        // Esquina exterior transparente.
        assert_eq!(sample(10.0, 10.0)[3], 0);
        // Contorno blanco de la D (tallo izquierdo y arco derecho).
        assert_eq!(&sample(150.0, 256.0)[..3], &WHITE_RGB);
        assert_eq!(&sample(334.0, 256.0)[..3], &WHITE_RGB);
        // Contador: cubo celeste con agujero azul noche.
        assert_eq!(&sample(282.0, 256.0)[..3], &SKY_RGB);
        assert_eq!(&sample(258.0, 256.0)[..3], &NAVY_RGB);
        // Interior del contador y zona exterior: color de la baldosa.
        assert_eq!(&sample(210.0, 256.0)[..3], &tile_rgb(210.0, 256.0));
        assert_eq!(&sample(30.0, 256.0)[..3], &tile_rgb(30.0, 256.0));
    }

    #[test]
    fn icono_de_ventana_tiene_alfa_y_tamano() {
        let rgba = window_icon_rgba(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert_eq!(rgba[3], 0); // esquina transparente
        let icon = window_icon();
        assert_eq!((icon.width, icon.height), (128, 128));
        assert_eq!(icon.rgba.len(), 128 * 128 * 4);
    }
}
