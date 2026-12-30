# Notas de publicación — Discarium 0.1.0

**Título:** Discarium 0.1.0 — Primera versión pública
**Fecha:** 30 de diciembre de 2026
**Etiqueta:** `v0.1.0`
**Licencia:** GPL-3.0-only
**Repositorio:** https://github.com/ea2fed/discarium

Discarium es una herramienta libre, escrita en Rust y con interfaz en español
(además de inglés), para la preservación digital local de CD-ROM y DVD-ROM
originales desde GNU/Linux. Lee en modo de solo lectura, documenta con precisión
los sectores que no puede recuperar, genera imágenes crudas y lógicas y entrega
un expediente verificable. No modifica ejecutables ni elude protecciones.

## Funciones disponibles en la versión 0.1.0

- **Aplicación gráfica** (egui/eframe) y **línea de órdenes**
  (`discarium-cli`), con modo claro y oscuro, español e inglés, y adaptación al
  escalado de KDE Plasma 6 y Wayland.
- **Lectura óptica real** por `SG_IO`: `READ CD (0xBE)` para CD con sectores
  crudos de 2352 bytes y `READ(10)` para DVD; transferencias divididas según
  `max_sectors_kb`; diagnóstico detallado de estados y errores SCSI.
- **Formatos**: CD-ROM de datos Mode 1 y DVD-ROM de datos (ISO 9660 y Joliet).
  Se rechazan de forma explícita audio CD-DA, modo mixto, multisesión, CD-ROM
  Mode 2 / CD-XA, Blu-ray y HD DVD; un número de sesiones desconocido tampoco
  se acepta como disco de una sola sesión.
- **Expediente de preservación verificable**: `disco.bin` (CD), `disco.iso`,
  `disco.cue`, `disco.toc` (cdrdao, `TRACK MODE1_RAW` con longitud en bloques),
  `sectores.csv`, `metadata.json`, `SHA256SUMS` (seis entradas, incluido
  `metadata.json`) e `INFORME_PRESERVACION.md`. Nunca sobrescribe carpetas
  existentes y rechaza destinos del sistema.
- **Mapa de sectores**: `recuperado`, `ilegible` (fallo confirmado sector a
  sector), `ilegible_bloque` (no recuperado en bloque en una zona extensa),
  `no_verificable` y `no_examinado`; modo bloque con retención de bordes.
  La interfaz y el informe separan los ilegibles comprobados individualmente
  de los marcados por bloques.
- **Perfiles**: convencional, anillo FX, SafeDisc y genérico. Las
  clasificaciones de protección son siempre probables; solo el convencional
  (sin anomalías) es «identificado».
- **Verificación**: tamaños, SHA-256 recalculados, EDC de cada sector Mode 1 y
  manifiesto; detecta la alteración o ausencia de la entrada de `metadata.json`
  en los manifiestos nuevos y acepta los históricos de cinco entradas.
- **Interfaz cuidada**: márgenes equilibrados, barra inferior fija con
  «Cancelar» siempre accesible durante la lectura y aviso explícito cuando una
  preservación es parcial por errores documentados.
- **Identidad visual**: logotipo original (D en contorno sobre baldosa
  degradada azul, con el cubo de un disco), iconos de 16 a 512 px, logotipos
  claro, oscuro y monocromático, portadas general y de la versión 0.1.0, y
  capturas generadas con datos sintéticos.

## Descarga e instalación

Archivos de la publicación:

- `discarium-0.1.0-linux-x86_64.tar.gz` — paquete completo para GNU/Linux
  x86-64 (sin AVX2).
- `discarium-0.1.0-linux-x86_64.tar.gz.sha256` — suma SHA-256 externa del
  archivo comprimido.

El paquete se compila en Ubuntu 22.04 LTS con Rust 1.101.0. La aplicación
gráfica requiere glibc 2.35 o posterior y la CLI glibc 2.34 o posterior: es
compatible con Ubuntu 22.04 o posterior, Debian 12 o posterior y Arch/CachyOS,
entre otras distribuciones con glibc equivalente o más reciente. No se declara
compatibilidad universal ni con Windows o macOS.

```bash
sha256sum -c discarium-0.1.0-linux-x86_64.tar.gz.sha256  # si descarga ambos
tar -xzf discarium-0.1.0-linux-x86_64.tar.gz
cd discarium-0.1.0-linux-x86_64
sha256sum -c SHA256SUMS
install -Dm755 discarium ~/.local/bin/discarium
install -Dm755 discarium-cli ~/.local/bin/discarium-cli
install -Dm644 share/applications/discarium.desktop ~/.local/share/applications/discarium.desktop
for s in 16 32 48 64 128 256 512; do
  install -Dm644 "share/icons/hicolor/${s}x${s}/apps/discarium.png" \
    "$HOME/.local/share/icons/hicolor/${s}x${s}/apps/discarium.png"
done
```

Dependencias de la interfaz: GTK 3 (solo para el selector de carpetas),
Wayland/X11, xkbcommon, fontconfig, freetype, GLib, Pango, Cairo, Mesa y
D-Bus. La CLI solo depende de libc y libgcc_s. Consulte `LEEME.txt` dentro del
paquete para el detalle y para instalar el lanzador de escritorio.

## Comprobaciones realizadas

- `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D
  warnings`, `cargo test --locked` (81 pruebas) y `cargo build --release
  --locked`: correctos en Ubuntu 22.04 LTS (Rust 1.101.0) y en el equipo de
  desarrollo.
- Cuatro regresiones históricas sobre imágenes maestras: recuentos y SHA-256 de
  las ISO derivadas idénticos a los de referencia.
- Validación con hardware real (lector TSSTcorp CDDVDW SE-208GB por USB): un
  CD-ROM original con anillo dañado (336.720 sectores, 55 min 37 s) y un CD-R de
  datos (70.176 sectores); estados de bandeja abierta, sin disco, cambio de
  soporte y cancelación comprobados.
- Descriptores validados con `cdrdao 1.2.6` (`toc-info`, `toc-size`) y
  `cue2toc`; ISO verificadas con `7z`, `bsdtar` e `iso-info`; manifiestos con
  `sha256sum -c`.

## Limitaciones conocidas

- La validación física con **DVD-ROM de datos**, CD-ROM prensados sin errores y
  otros modelos de lector continúa pendiente; esas rutas están probadas mediante
  simulación y pruebas automatizadas. Consulte `docs/PRUEBAS.md`.
- No se comprueba ECC (solo EDC en sectores Mode 1).
- No se leen audio CD-DA, modo mixto, multisesión, CD-XA, Blu-ray ni HD DVD.
- Los sectores que no pueden leerse no se recuperan: el resultado queda como
  preservación parcial con errores documentados y relleno sintético a cero.
- Los perfiles de protección son clasificaciones probables.
- Las imágenes obtenidas no garantizan el funcionamiento de juegos ni sustituyen
  mecanismos originales de autenticación; Discarium no genera parches ni
  modifica ejecutables.

## Cómo informar de errores

Use las plantillas de https://github.com/ea2fed/discarium/issues para errores,
mejoras y, especialmente, experiencias con nuevos formatos ópticos y modelos de
lector. No adjunte contenido protegido, fotografías personales, números de serie
ni rutas privadas. Para vulnerabilidades, utilice el aviso privado de
`SECURITY.md`.

Consulte `README.md`, `CONTRIBUTING.md`, `SECURITY.md` y `docs/` para más
información. Licencia GPL-3.0-only.
