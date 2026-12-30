# Identidad visual de Discarium

Logotipo original de Discarium: una **D en contorno** sobre una **baldosa
degradada azul** con el **cubo de un disco óptico** en su contador. Combina la
inicial del nombre con la geometría de un disco (cubo y agujero) sin
iconografía genérica de discos ni adornos.

## Propuestas

- [`propuesta-b/`](propuesta-b/) — **elegida**. D en contorno sobre baldosa
  degradada azul, con el cubo del disco en el contador. Es la identidad
  integrada en la aplicación, la documentación y los paquetes.
- [`propuesta-a/`](propuesta-a/) — alternativa. D sólida de grosor uniforme con
  el mismo cubo.

La lámina [`comparativa-logotipos.png`](comparativa-logotipos.png) compara
ambas propuestas en fondos claros y oscuros y a tamaños reales (16–128 px).

## Construcción (rejilla 512 × 512)

- **Baldosa**: cuadrado de 512 con radio de esquina 112; degradado lineal de
  `#2563EB` en el punto (0.1, 0) a `#0F172A` en (0.9, 1); borde interior de 2
  unidades al 10 % de blanco.
- **D**: trazo blanco de grosor 54, uniones redondeadas, centrado en la
  polilínea (150, 126) → (204, 126), arco de radio 130 centrado en (204, 256)
  hasta (204, 386) y vuelta a (150, 126) por (150, 386).
- **Cubo del disco**: centro (258, 256), radio 34, color `#38BDF8`; agujero
  radio 14, color `#0F172A`.

## Paleta

| Color | Hex | Uso |
|---|---|---|
| Azul noche | `#0F172A` | Final del degradado de la baldosa, agujero y texto sobre fondos claros |
| Azul principal | `#2563EB` | Inicio del degradado de la baldosa |
| Azul claro | `#38BDF8` | Cubo del disco y acentos |
| Gris técnico | `#64748B` | Texto secundario |
| Blanco | `#F8FAFC` | Contorno de la D y texto sobre fondos oscuros |

## Tipografía

El logotipo horizontal usa **Noto Sans Bold** (SIL Open Font License 1.1, sin
Reserved Font Names), convertida a contornos: los SVG no dependen de que la
fuente esté instalada en el equipo. El texto completo de la licencia está en
[`LICENCIA_NOTO_SANS_OFL.txt`](LICENCIA_NOTO_SANS_OFL.txt). Los textos de la
interfaz usan la tipografía integrada de egui.

## Archivos

- `discarium-icono.svg` — icono original (512 × 512, baldosa incluida).
- `discarium-horizontal-claro.svg` / `@2x.png` — logotipo para fondos claros.
- `discarium-horizontal-oscuro.svg` / `@2x.png` — logotipo para fondos oscuros.
- `discarium-horizontal-monocromo.svg` / `@2x.png` — versión de un solo color
  (`currentColor` en el SVG; oscuro en el PNG).
- `discarium-simbolo-claro.svg`, `-oscuro.svg`, `-monocromo.svg` — símbolo sin
  baldosa para usos externos.
- `github-1280x640.svg` / `.png` — portada general de Discarium (sin versión).
- `github-1280x640-v0.1.0.svg` / `.png` — portada específica de la versión
  0.1.0 para la publicación inicial.
- `propuesta-a/` y `propuesta-b/` — las dos propuestas completas, con sus
  iconos PNG de 16, 32, 48, 64, 128, 256 y 512 píxeles y sus portadas.
- `generar_activos.py` — generador reproducible de todos los activos
  (requiere `python-fonttools`, `librsvg` y Noto Sans del sistema).

Los iconos de la aplicación en `assets/` (`discarium-16.png` … `discarium-512.png`
y `discarium.svg`) son los de la propuesta elegida; `src/ui/icon.rs` dibuja la
misma geometría en la interfaz y en el icono de ventana.

## Licencia

Los activos de identidad forman parte del proyecto y se distribuyen bajo
GPL-3.0-only (`../../LICENSE`). La tipografía Noto Sans se utiliza conforme a
la SIL Open Font License 1.1.
