# Recursos gráficos de Discarium

Recursos oficiales de la identidad visual de Discarium. El logotipo combina la
letra **D** con el cubo de un disco óptico sobre una baldosa azul.

## Archivos

- `discarium-icono.svg`: icono oficial (512 × 512, con baldosa).
- `discarium-horizontal-claro.svg` y `discarium-horizontal-claro@2x.png`:
  logotipo horizontal para fondos claros.
- `discarium-horizontal-oscuro.svg` y `discarium-horizontal-oscuro@2x.png`:
  logotipo horizontal para fondos oscuros.
- `discarium-horizontal-monocromo.svg` y
  `discarium-horizontal-monocromo@2x.png`: versión de un solo color
  (`currentColor` en el SVG).
- `discarium-simbolo-claro.svg`, `discarium-simbolo-oscuro.svg` y
  `discarium-simbolo-monocromo.svg`: símbolo sin baldosa para usos externos.
- `github-1280x640.svg` y `github-1280x640.png`: portada general del proyecto,
  sin número de versión.
- `github-1280x640-v0.1.0.svg` / `.png` y `github-1280x640-v0.1.1.svg` / `.png`:
  portadas de las versiones publicadas.
- `generar_activos.py`: generador reproducible de todos los recursos.
- `LICENCIA_NOTO_SANS_OFL.txt`: licencia de la tipografía empleada en el
  logotipo horizontal.

Los iconos de la aplicación (16, 32, 48, 64, 128, 256 y 512 px y `discarium.svg`)
se encuentran en `assets/`; `src/ui/icon.rs` dibuja el mismo icono en la
cabecera de la aplicación y como icono de ventana.

## Uso

- Usa las variantes clara u oscura según el fondo, manteniendo el contraste.
- Para fondos de color o una sola tinta, emplea las variantes monocromas
  (`currentColor` permite heredar el color del texto en SVG).
- No deformes, recortes ni recolores los recursos oficiales; deja un margen
  libre alrededor equivalente al de la baldosa.
- La portada general se usa para presentar el proyecto; las portadas de versión
  se reservan para las notas de cada publicación.

## Generación

Requisitos: Python 3 con `fontTools` (`python-fonttools`), `rsvg-convert`
(`librsvg`) y la tipografía Noto Sans instalada en el sistema.

```bash
# Recursos generales y portada sin versión
/usr/bin/python3 assets/brand/generar_activos.py

# Añadir las portadas de las versiones que se indiquen
/usr/bin/python3 assets/brand/generar_activos.py --version 0.1.0 --version 0.1.1
```

El generador escribe los SVG, los PNG y los iconos de la aplicación en
`assets/brand/` y `assets/`. No edites a mano los archivos generados: modifica
el generador y vuelve a ejecutarlo.

## Colores y tipografía

| Color | Hex | Uso |
|---|---|---|
| Azul noche | `#0F172A` | Final del degradado de la baldosa, agujero del cubo y texto sobre fondos claros |
| Azul principal | `#2563EB` | Inicio del degradado de la baldosa |
| Azul claro | `#38BDF8` | Cubo del disco |
| Gris técnico | `#64748B` | Texto secundario |
| Blanco | `#F8FAFC` | Contorno de la D y texto sobre fondos oscuros |

El logotipo horizontal usa **Noto Sans Bold** convertida a contornos (SIL Open
Font License 1.1, sin Reserved Font Names), de modo que los SVG no dependen de
que la fuente esté instalada. El texto de la licencia está en
`LICENCIA_NOTO_SANS_OFL.txt`. Los textos de la interfaz usan la tipografía
integrada de egui.

## Licencia

Los recursos de identidad forman parte de Discarium y se distribuyen bajo
GPL-3.0-only (`../../LICENSE`). La tipografía Noto Sans se utiliza conforme a
la SIL Open Font License 1.1.
