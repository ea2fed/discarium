<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/discarium-horizontal-oscuro@2x.png">
    <img alt="Discarium" src="assets/brand/discarium-horizontal-claro@2x.png" width="560">
  </picture>
</p>

<p align="center">
  <strong>Preservación digital local de soportes ópticos originales.</strong><br>
  Herramienta libre para la preservación digital y la recuperación de datos de<br>
  soportes ópticos, desarrollada en Rust.
</p>

<p align="center">
  <a href="LICENSE"><img alt="Licencia: GPL-3.0-only" src="https://img.shields.io/badge/licencia-GPL--3.0--only-2563EB"></a>
  <a href="https://github.com/ea2fed/discarium/releases"><img alt="Última versión" src="https://img.shields.io/github/v/release/ea2fed/discarium?label=versi%C3%B3n&amp;color=38BDF8"></a>
  <a href="https://github.com/ea2fed/discarium/actions/workflows/ci.yml"><img alt="Integración continua" src="https://github.com/ea2fed/discarium/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <img alt="Plataforma: GNU/Linux x86-64" src="https://img.shields.io/badge/plataforma-GNU%2FLinux%20x86--64-0F172A">
</p>

## Identidad gráfica

El logotipo de Discarium combina una **D en contorno** con el **cubo de un disco
óptico** sobre una baldosa degradada azul. Es un diseño vectorial propio; los
SVG originales, las variantes clara, oscura y monocromática, los iconos de 16 a
512 píxeles y el generador reproducible están en [`assets/brand/`](assets/brand/),
junto con la composición y licencias ([`LEEME.md`](assets/brand/LEEME.md)).

![Icono de Discarium](assets/discarium-128.png)

## Descripción

Discarium es una aplicación de código abierto escrita en Rust para documentar y
digitalizar CD-ROM y DVD-ROM originales desde GNU/Linux. Lee en modo de solo
lectura, registra con precisión los sectores que no puede recuperar, genera una
imagen cruda (BIN/CUE) y una imagen lógica (ISO) cuando procede, y entrega un
expediente verificable: hashes SHA-256, mapa de sectores, metadatos e informe.

No modifica, parchea ni elude protecciones: es una herramienta de preservación
y documentación, pensada para conservar el soporte tal como se lee. Tampoco
promete recuperar sectores cuyos datos no han podido leerse: cuando quedan
sectores sin datos, el resultado es una **preservación parcial con errores
documentados**, nunca una copia completa ni «100 % preservada».

## Capturas de la aplicación

![Pantalla principal de Discarium en modo claro](docs/capturas/01_inicio_claro.png)

| | |
|---|---|
| ![Pantalla principal en modo oscuro](docs/capturas/02_inicio_oscuro.png) | ![Digitalización en progreso](docs/capturas/03_progreso.png) |
| Pantalla principal en modo oscuro | Digitalización en progreso con la barra de cancelación fija |
| ![Preservación completada](docs/capturas/04_completada.png) | ![Preservación parcial con errores documentados](docs/capturas/05_parcial.png) |
| Preservación completada | Preservación parcial con errores documentados |
| ![Detalles técnicos](docs/capturas/06_detalles_tecnicos.png) | ![Formato no soportado](docs/capturas/07_no_soportado.png) |
| Detalles técnicos | Formato no soportado |

Todas las capturas usan datos sintéticos de demostración (`DEMO PRUEBA`) y
rutas neutras, salvo las comprobaciones de lector vacío. La galería completa,
incluidas la ejecución real en KDE Plasma con Wayland y el escalado al 150 %,
está en [`docs/capturas/`](docs/capturas/).

## Características principales

- **Solo lectura y funcionamiento local**: no abre la unidad en escritura, no
  descarga nada y no tiene telemetría ni conexión de red.
- **Lectura directa por SCSI genérico** (`SG_IO`): `READ CD (0xBE)` para CD
  crudos de 2352 bytes y `READ(10)` para DVD; divide las transferencias según
  el límite del núcleo (`max_sectors_kb`).
- **Diagnóstico del lector**: distingue unidad ausente, bandeja abierta, lector
  vacío, lector aún no preparado, error de comunicación y medio desconocido.
- **Detección del medio**: tipo, etiqueta de volumen, capacidad, pistas,
  sesiones, modo de sector y volumen ISO 9660 (+ Joliet).
- **Rechazo explícito de formatos no soportados**: audio CD-DA, modo mixto,
  multisesión, CD-ROM Mode 2 / CD-XA, Blu-ray y HD DVD; un número de sesiones
  desconocido tampoco se acepta como disco de una sola sesión.
- **Reintentos acotados y cancelación segura**: tiempo de espera por orden,
  política de intentos configurable, modo bloque para zonas dañadas extensas y
  botón de cancelación siempre accesible durante la lectura.
- **Mapa de sectores preciso**: distingue `recuperado`, `ilegible` (fallo
  confirmado leyendo el sector), `ilegible_bloque` (no recuperado en bloque
  dentro de una zona extensa, sin individualizar), `no_verificable` y
  `no_examinado`. La interfaz y el informe separan los ilegibles comprobados
  individualmente de los marcados por bloques.
- **Perfiles de preservación**: convencional, anillo FX, patrón SafeDisc y
  genérico. Las clasificaciones de protección son siempre **probables**; solo
  el perfil convencional (sin anomalías) es «identificado».
- **Expediente verificable**: imagen cruda, ISO derivada, CUE, TOC, mapa CSV,
  `metadata.json`, `SHA256SUMS` (que cubre también `metadata.json`) e
  `INFORME_PRESERVACION.md`.
- **Verificación posterior**: `discarium-cli verify` recalcula tamaños, SHA-256
  y EDC, y comprueba el manifiesto; detecta la alteración o la ausencia de la
  entrada de `metadata.json` en los manifiestos nuevos y sigue aceptando los
  manifiestos históricos de cinco entradas.
- **Interfaz gráfica** (egui/eframe) en español e inglés, con modo claro y
  oscuro, adaptación al escalado de KDE Plasma 6 y Wayland, y márgenes y
  distribución cuidados para ventanas pequeñas.

## Formatos soportados

| Soporte | Estado en 0.1.0 |
|---|---|
| CD-ROM de datos Mode 1 (2352 B/sector crudos; 2048 B lógicos) | Sí |
| DVD-ROM de datos (2048 B lógicos) | Sí (ruta `READ(10)`; **sin validación física** en 0.1.0) |
| ISO 9660 y ISO 9660 + Joliet | Sí |
| CD de audio (CD-DA), modo mixto, multisesión | No: se rechazan con mensaje explícito |
| CD-ROM Mode 2 / CD-XA, Blu-ray, HD DVD | No: se rechazan con mensaje explícito |
| Discos con número de sesiones desconocido | No: se rechazan (no se asume monosesión) |

## Descarga e instalación

La versión 0.1.0 se publica como paquete binario para **GNU/Linux x86-64**
(compilado para x86-64 base: no exige AVX2). Las notas y los archivos están en
[GitHub Releases](https://github.com/ea2fed/discarium/releases):

- `discarium-0.1.0-linux-x86_64.tar.gz` — paquete completo.
- `discarium-0.1.0-linux-x86_64.tar.gz.sha256` — suma SHA-256 externa del paquete.

El paquete se compila en **Ubuntu 22.04 LTS** con Rust 1.101.0. La aplicación
gráfica requiere glibc 2.35 o posterior y la interfaz de línea de órdenes
glibc 2.34 o posterior, además de las bibliotecas gráficas habituales de
GTK 3/X11/Wayland/OpenGL. Es compatible con Ubuntu 22.04 o posterior, Debian 12
o posterior y distribuciones con glibc equivalente o más reciente, como Arch o
CachyOS. Se ha comprobado el arranque de la interfaz gráfica y de la CLI en
contenedores limpios de Ubuntu 22.04, Ubuntu 24.04 y Debian 12. No se declara
compatibilidad universal ni con Windows o macOS; en distribuciones más antiguas,
compile desde el código fuente.

1. Descomprima el paquete y compruebe el manifiesto:

```bash
tar -xzf discarium-0.1.0-linux-x86_64.tar.gz
cd discarium-0.1.0-linux-x86_64
sha256sum -c SHA256SUMS
```

2. Copie los binarios (y, si lo desea, el lanzador y los iconos) a su perfil:

```bash
install -Dm755 discarium ~/.local/bin/discarium
install -Dm755 discarium-cli ~/.local/bin/discarium-cli
install -Dm644 share/applications/discarium.desktop ~/.local/share/applications/discarium.desktop
for s in 16 32 48 64 128 256 512; do
  install -Dm644 "share/icons/hicolor/${s}x${s}/apps/discarium.png" \
    "$HOME/.local/share/icons/hicolor/${s}x${s}/apps/discarium.png"
done
```

3. Dependencias en tiempo de ejecución (paquetes habituales):

- **Arch/CachyOS**: `gtk3` (la interfaz usa GTK 3 solo para el selector de
  carpetas), `libxkbcommon`, `libxkbcommon-x11`, `wayland`, `libx11`,
  `libxcursor`, `libxi`, `libxrandr`, `mesa`, `fontconfig`, `freetype2`, `glib2`,
  `pango`, `cairo`, `dbus`.
- **Debian/Ubuntu**: `libgtk-3-0`, `libxkbcommon0`, `libxkbcommon-x11-0`,
  `libwayland-client0`, `libwayland-cursor0`, `libwayland-egl1`, `libx11-6`,
  `libxcursor1`, `libxi6`, `libxrandr2`, `libgl1`, `libegl1`,
  `libfontconfig1`, `libfreetype6`, `libglib2.0-0`, `libpango-1.0-0`,
  `libcairo2`, `libdbus-1-3`.

El binario `discarium-cli` solo depende de la biblioteca C y de `libgcc_s`.
Para el acceso a la unidad óptica, el usuario debe pertenecer al grupo con
permiso de lectura sobre `/dev/sr*` (habitualmente `cdrom` u `optical`); no
requiere ejecutarse como root. El archivo `LEEME.txt` incluido en el paquete
resume estos pasos.

## Guía rápida de utilización

1. Conecte el lector e introduzca el disco. Pulse **Actualizar** si conecta el
   lector con la aplicación abierta.
2. Elija la unidad óptica y compruebe la información detectada: etiqueta,
   capacidad, pistas, sesiones y sistema de archivos.
3. Elija la carpeta de destino: Discarium crea dentro una carpeta nueva con la
   etiqueta del disco (y un sufijo si ya existe). Nunca sobrescribe archivos.
4. Pulse **Iniciar digitalización**. El progreso, la velocidad y el tiempo
   restante se muestran cuando hay datos suficientes para calcularlos; la barra
   inferior mantiene **Cancelar** accesible en todo momento y detiene la lectura
   de forma segura conservando un resultado parcial identificado como tal.
5. Al terminar, abra la carpeta o el informe. Puede verificar el expediente con
   `discarium-cli verify`.

Significado de los estados del mapa de sectores y de los perfiles en
[`docs/USO.md`](docs/USO.md) y [`docs/PERFILES.md`](docs/PERFILES.md).

## Uso mediante la línea de órdenes

```bash
discarium-cli list                                  # unidades detectadas y estado
discarium-cli probe --device /dev/sr0               # información del medio
discarium-cli image --device /dev/sr0 --out ~/Discarium
discarium-cli verify ~/Discarium/ETIQUETA           # verificar un expediente
```

Códigos de salida de `image`: `0` completada, `2` parcial con errores, `3`
cancelada, `4` error de preservación, `5` formato no soportado.

Prueba sin hardware con una imagen sintética:

```bash
discarium-cli fixture --out /tmp/demo.bin --sectors 2500 --label "DEMO PRUEBA"
DISCARIUM_SIMULATE_IMAGE=/tmp/demo.bin DISCARIUM_SIMULATE_ERRORS=900-1700 \
  ./target/release/discarium
```

Variables de apoyo: `DISCARIUM_SIMULATE_IMAGE`, `DISCARIUM_SIMULATE_ERRORS`
(LSN sueltos o intervalos, p. ej. `12,40-45`), `DISCARIUM_DESTINATION`.

## Compilación desde el código fuente

Requisitos: Rust estable (el proyecto declara `rust-version = 1.85`; probado con
1.101.0), `pkg-config`, cabeceras de GTK 3 y las bibliotecas de desarrollo de
X11/Wayland/OpenGL.

```bash
# Arch/CachyOS
sudo pacman -S --needed rust pkg-config gtk3 libxkbcommon wayland libx11 \
  libxcursor libxi libxrandr mesa

# Debian/Ubuntu
sudo apt-get install -y --no-install-recommends pkg-config libgtk-3-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libxi-dev libxcursor-dev \
  libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev
```

```bash
cargo build --release --locked
```

Binarios resultantes:

- `target/release/discarium` — aplicación gráfica.
- `target/release/discarium-cli` — interfaz de línea de órdenes (apoyo y pruebas).

Pruebas y comprobaciones (las mismas que ejecuta la integración continua):

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

Las pruebas públicas usan exclusivamente fixtures sintéticos generados en
tiempo de ejecución; no necesitan discos reales ni acceso a datos del usuario.

## Compatibilidad comprobada y limitaciones conocidas

**Comprobado con hardware real** (lector TSSTcorp CDDVDW SE-208GB por USB):

- CD-ROM original de FX Interactive con anillo dañado: 336.720 sectores;
  330.199 recuperados, 6.521 ilegibles documentados en 135 bloques sin
  individualizar más los bordes refinados; 55 min 37 s con la política por
  defecto; perfil compatible con anillo FX (probable).
- CD-R de datos de prueba: 70.176 sectores; 70.174 recuperados, 1 sector no
  verificable y 1 ilegible (los dos últimos de la grabación); 111,7 s; perfil
  genérico; manifiesto de seis entradas verificado.
- Estados de bandeja abierta, lector sin disco, cambio de soporte y cancelación
  real comprobados en CLI y en la interfaz.

**Comprobado sin hardware físico** (simulación y pruebas unitarias o de
integración): DVD-ROM (lectura lógica y perfiles), multisesión (respuestas
sintéticas de 2 y 3 sesiones), CD Mode 2, banda de anillo, dispersión tipo
SafeDisc y datos corruptos.

**Limitaciones conocidas de la versión 0.1.0**:

- La validación física con **DVD-ROM de datos**, con CD-ROM prensados sin
  errores y con otros modelos de lector continúa pendiente; estas rutas están
  probadas mediante simulación y pruebas automatizadas, no con hardware real.
- No se comprueba ECC (solo EDC en CD Mode 1); un byte de ECC alterado no se
  detectaría, aunque sí el SHA-256 del archivo.
- Los perfiles de anillo FX y SafeDisc son clasificaciones probables basadas en
  geometría y nombres de archivo, no identificaciones definitivas.
- No lee audio, modo mixto, multisesión, CD-XA, Blu-ray ni HD DVD.
- Plataforma inicial GNU/Linux x86-64; la arquitectura está separada por
  backend para futuras plataformas, pero no hay versiones para Windows ni macOS.
- Un CD-R con defectos al final de la grabación puede quedar como preservación
  parcial con errores documentados; no se inventan datos ni se promete recuperar
  los sectores ilegibles.
- Las imágenes obtenidas sirven para preservar y documentar el soporte; no se
  garantiza que sustituyan mecanismos originales de autenticación ni que hagan
  funcionar juegos o programas. Discarium no genera parches ni modifica
  ejecutables.

Consulte [`docs/LIMITACIONES.md`](docs/LIMITACIONES.md) y
[`docs/PERFILES.md`](docs/PERFILES.md).

## Hoja de ruta

Previsiones para versiones futuras; **la versión 0.1.0 no incluye ninguna de
estas funciones**:

- Validación física con DVD-ROM de datos, CD-ROM prensados sin errores y más
  modelos de lector; ajustes de tiempos y compatibilidad de firmware.
- Lectura de CD-ROM Mode 2 / CD-XA, modo mixto y discos multisesión.
- Comprobación de ECC además de EDC en sectores Mode 1.
- Posibilidad de completar o reanudar una preservación parcial sobre una
  carpeta existente, manteniendo la verificación del manifiesto.
- Versiones para Windows y macOS.
- Empaquetado en formatos de distribución (Flatpak, paquetes nativos) con
  empaquetadores de la comunidad y publicación en AUR.

## Participación en el proyecto

Las incidencias y propuestas se gestionan en
[GitHub Issues](https://github.com/ea2fed/discarium/issues) con plantillas en
español para errores, mejoras y, especialmente, experiencias con **nuevos
formatos ópticos y modelos de lector**. No adjunte contenido protegido datos
personales ni números de serie. Para vulnerabilidades, utilice el aviso privado
descrito en [`SECURITY.md`](SECURITY.md).

Consulte [`CONTRIBUTING.md`](CONTRIBUTING.md) para el flujo de contribución,
estilo de código y licencia de las aportaciones.

Documentación técnica:

- [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md) — módulos y decisiones de diseño.
- [`docs/USO.md`](docs/USO.md) — guía de uso y significados de los estados.
- [`docs/PERFILES.md`](docs/PERFILES.md) — criterios de diagnóstico de perfiles.
- [`docs/LIMITACIONES.md`](docs/LIMITACIONES.md) — lo que esta versión no hace.
- [`docs/PRUEBAS.md`](docs/PRUEBAS.md) — pruebas automatizadas, regresiones y
  verificaciones independientes.
- [`docs/NOTAS_PUBLICACION_0.1.0.md`](docs/NOTAS_PUBLICACION_0.1.0.md) — notas de
  publicación de la versión.
- [`CHANGELOG.md`](CHANGELOG.md) — cambios de la versión.

## Seguridad y ética

- Nunca abre la unidad en escritura ni envía órdenes de escritura al medio.
- Nunca sobrescribe archivos o carpetas existentes (`create_new` / `O_EXCL`);
  rechaza destinos en `/dev`, `/proc`, `/sys` y `/run`.
- Valida rutas y nombres de archivo; las etiquetas de disco se sanean.
- No ejecuta archivos del disco, no descarga nada y no incorpora parches ni
  mecanismos de elusión de protecciones.
- No necesita ejecutarse como root. Consulte [`SECURITY.md`](SECURITY.md).

## Licencia

GPL-3.0-only. Consulte [`LICENSE`](LICENSE) para el texto oficial de la
GNU General Public License, versión 3. Los recursos de identidad gráfica están
incluidos en el proyecto bajo la misma licencia; la tipografía Noto Sans se
utilizó conforme a la SIL Open Font License 1.1 y aparece convertida a
contornos (texto de la licencia en
[`assets/brand/LICENCIA_NOTO_SANS_OFL.txt`](assets/brand/LICENCIA_NOTO_SANS_OFL.txt)).
