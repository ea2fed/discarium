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
  <img alt="Plataforma: GNU/Linux x86-64" src="https://img.shields.io/badge/plataforma-GNU%2FLinux%20x86--64-0F172A">
  <a href="https://github.com/ea2fed/discarium/releases"><img alt="Última versión" src="https://img.shields.io/github/v/release/ea2fed/discarium?label=versi%C3%B3n&amp;color=38BDF8"></a>
  <a href="https://github.com/ea2fed/discarium/actions/workflows/ci.yml"><img alt="Integración continua" src="https://github.com/ea2fed/discarium/actions/workflows/ci.yml/badge.svg?branch=main"></a>
</p>

## Descripción

Discarium es una aplicación libre, escrita en Rust, para documentar y
digitalizar CD-ROM y DVD-ROM originales desde GNU/Linux. Lee en modo de solo
lectura, registra con precisión los sectores que no puede recuperar, genera una
imagen cruda (BIN/CUE) y una imagen lógica (ISO) cuando procede, y entrega un
expediente verificable con hashes SHA-256, mapa de sectores, metadatos e
informe.

No modifica ejecutables ni elude protecciones: conserva el soporte tal como se
lee. Cuando quedan sectores sin datos, el resultado es una **preservación
parcial con errores documentados**, nunca una copia completa.

## Descarga

La última versión publicada está en
[GitHub Releases](https://github.com/ea2fed/discarium/releases/latest).

Descarga el paquete `discarium-<versión>-linux-x86_64.tar.gz` y su archivo
`discarium-<versión>-linux-x86_64.tar.gz.sha256`, y comprueba la suma antes de
instalar.

## Captura principal

![Pantalla principal de Discarium en modo claro](docs/capturas/01_inicio_claro.png)

| Preservación completada | Preservación parcial con errores documentados |
|---|---|
| ![Preservación completada](docs/capturas/04_completada.png) | ![Preservación parcial con errores documentados](docs/capturas/05_parcial.png) |

El resto de capturas (modo oscuro, progreso, detalles técnicos, formato no
soportado, KDE Plasma con Wayland y escalado al 150 %) está en la
[galería de capturas](docs/capturas/README.md).

## Características

- **Solo lectura y funcionamiento local**: no abre la unidad en escritura, no
  descarga nada, no tiene telemetría ni usa la red.
- **Lectura óptica directa por `SG_IO`**: `READ CD (0xBE)` para CD con sectores
  crudos de 2352 bytes y `READ(10)` para DVD; las transferencias se ajustan al
  límite del núcleo (`max_sectors_kb`).
- **Detección y diagnóstico del lector**: tipo de medio, etiqueta, capacidad,
  pistas, sesiones, modo de sector e ISO 9660/Joliet; distingue lector vacío,
  bandeja abierta, unidad no preparada, medio desconocido y error de
  comunicación.
- **Rechazo explícito de formatos no soportados**: audio CD-DA, modo mixto,
  multisesión, CD-ROM Mode 2 / CD-XA, Blu-ray y HD DVD.
- **Mapa de sectores preciso**: `recuperado`, `ilegible` (fallo confirmado
  individualmente), `ilegible_bloque` (sin individualizar dentro de una zona
  extensa), `no_verificable` y `no_examinado`; modo bloque con retención de
  bordes y reintentos acotados.
- **Perfiles de diagnóstico**: convencional, anillo FX, SafeDisc y genérico. Las
  clasificaciones de protección son siempre probables; solo el perfil
  convencional sin anomalías es «identificado».
- **Expediente verificable**: `disco.bin`, `disco.iso`, `disco.cue`,
  `disco.toc`, `sectores.csv`, `metadata.json`, `SHA256SUMS` e
  `INFORME_PRESERVACION.md`. Nunca sobrescribe carpetas ni archivos de
  preservación.
- **Verificación posterior**: `discarium-cli verify` recalcula tamaños, SHA-256
  y EDC, y comprueba el manifiesto.
- **Interfaz gráfica** (egui/eframe) en español e inglés, con modo claro y
  oscuro, barra de cancelación fija y adaptación a ventanas pequeñas, Wayland y
  escalado al 150 %. La interfaz de línea de órdenes está disponible en español.

## Compatibilidad y formatos soportados

| Soporte | Estado |
|---|---|
| CD-ROM de datos Mode 1 (2352 B/sector crudos; 2048 B lógicos) | Sí |
| DVD-ROM de datos (2048 B lógicos) | Sí; ruta `READ(10)` probada mediante simulación, sin validación física todavía |
| ISO 9660 e ISO 9660 con Joliet | Sí |
| CD-DA, modo mixto, multisesión, CD-ROM Mode 2 / CD-XA, Blu-ray y HD DVD | No; se rechazan con un mensaje explícito |
| Discos con número de sesiones desconocido | No; se rechazan |

**Plataformas**

- Binarios publicados para **GNU/Linux x86-64**, compilados en Ubuntu 22.04 LTS
  con Rust 1.101.0. La aplicación gráfica requiere glibc 2.35 o posterior y la
  CLI glibc 2.34 o posterior.
- **Comprobado** en contenedores limpios de Ubuntu 22.04 LTS, Ubuntu 24.04 LTS
  y Debian 12, y en CachyOS (Arch) durante el desarrollo. Se ha verificado el
  arranque de la interfaz y el funcionamiento de la CLI.
- **Previsiblemente compatible** con otras distribuciones que dispongan de
  glibc 2.35 o posterior y de las bibliotecas gráficas indicadas (por ejemplo,
  Fedora reciente o derivadas de Arch), aunque no se han probado una a una.
- No hay versiones para Windows ni macOS. La arquitectura mantiene separado el
  backend para facilitar su incorporación futura.
- Requisito mínimo declarado de Rust para compilar: **1.95** (dependencias de
  `egui`/`eframe` 0.38); versión comprobada: **1.101.0**.

## Instalación

### Desde el paquete binario

1. Descarga el paquete y su suma SHA-256 desde
   [GitHub Releases](https://github.com/ea2fed/discarium/releases/latest) y
   comprueba la suma **antes** de extraerlo:

```bash
sha256sum -c discarium-<versión>-linux-x86_64.tar.gz.sha256
```

2. Extrae el paquete, entra en la carpeta y verifica su contenido:

```bash
tar -xzf discarium-<versión>-linux-x86_64.tar.gz
cd discarium-<versión>-linux-x86_64
sha256sum -c SHA256SUMS
```

3. Instala los binarios y, si quieres, el lanzador y los iconos en tu perfil:

```bash
install -Dm755 discarium ~/.local/bin/discarium
install -Dm755 discarium-cli ~/.local/bin/discarium-cli
install -Dm644 LICENSE ~/.local/share/doc/discarium/LICENSE
install -Dm644 AVISOS_TERCEROS.md ~/.local/share/doc/discarium/AVISOS_TERCEROS.md
install -Dm644 share/applications/discarium.desktop ~/.local/share/applications/discarium.desktop
for s in 16 32 48 64 128 256 512; do
  install -Dm644 "share/icons/hicolor/${s}x${s}/apps/discarium.png" \
    "$HOME/.local/share/icons/hicolor/${s}x${s}/apps/discarium.png"
done
```

Asegúrate de que `~/.local/bin` está en tu `PATH`. En KDE Plasma puede ser
necesario ejecutar `kbuildsycoca6` si el lanzador no aparece de inmediato.

**Dependencias de ejecución** (paquetes habituales):

- **Arch/CachyOS**: `gtk3` (solo para el selector de carpetas), `libxkbcommon`,
  `libxkbcommon-x11`, `wayland`, `libx11`, `libxcursor`, `libxi`, `libxrandr`,
  `mesa`, `fontconfig`, `freetype2`, `glib2`, `pango`, `cairo`, `dbus`.
- **Debian/Ubuntu**: `libgtk-3-0`, `libxkbcommon0`, `libxkbcommon-x11-0`,
  `libwayland-client0`, `libwayland-cursor0`, `libwayland-egl1`, `libx11-6`,
  `libxcursor1`, `libxi6`, `libxrandr2`, `libgl1`, `libegl1`,
  `libfontconfig1`, `libfreetype6`, `libglib2.0-0`, `libpango-1.0-0`,
  `libcairo2`, `libdbus-1-3`.

`discarium-cli` solo necesita la biblioteca C y `libgcc_s`. Para acceder a la
unidad óptica, tu usuario debe tener permiso de lectura sobre `/dev/sr*`
(habitualmente el grupo `cdrom` u `optical`); no hace falta ejecutar como root.

El paquete incluye `LEEME.txt` con estas instrucciones y `AVISOS_TERCEROS.md`
con las licencias de las dependencias.

### Desde el código fuente

Requisitos: Rust 1.95 o posterior (probado con 1.101.0), `pkg-config`,
cabeceras de GTK 3 y bibliotecas de desarrollo de X11, Wayland y OpenGL.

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

Los binarios quedan en `target/release/discarium` y
`target/release/discarium-cli`. Para ejecutar las mismas comprobaciones que la
integración continua:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

## Guía rápida

1. Conecta el lector e introduce un disco. Pulsa **Actualizar** si conectas el
   lector con la aplicación abierta.
2. Elige la unidad óptica y revisa la información detectada: etiqueta,
   capacidad, pistas, sesiones y sistema de archivos.
3. Elige la carpeta de destino. Discarium crea dentro una carpeta nueva con la
   etiqueta del disco (y un sufijo si ya existe) y nunca sobrescribe nada.
4. Pulsa **Iniciar digitalización**. La barra inferior mantiene **Cancelar**
   accesible durante la lectura; al terminar, abre la carpeta o el informe.
5. Verifica el expediente cuando quieras con `discarium-cli verify`.

### Línea de órdenes

Crea primero la carpeta de destino: `image --out` exige que exista.

```bash
mkdir -p ~/Discarium
discarium-cli list                                  # unidades detectadas
discarium-cli probe --device /dev/sr0               # información del medio
discarium-cli image --device /dev/sr0 --out ~/Discarium
discarium-cli verify ~/Discarium/ETIQUETA           # verificar un expediente
```

Códigos de salida de `image`: `0` completada, `2` parcial con errores, `3`
cancelada, `4` error de preservación y `5` formato no soportado. La CLI muestra
sus mensajes en español.

### Prueba con datos sintéticos

El comando `fixture` crea una imagen de CD de prueba y **rechaza** un archivo de
destino que ya exista. Después puedes abrir la aplicación con esa unidad
simulada:

```bash
discarium-cli fixture --out /tmp/demo.bin --sectors 2500 --label "DEMO PRUEBA"
mkdir -p /tmp/salida

# Si instalaste el paquete binario:
DISCARIUM_SIMULATE_IMAGE=/tmp/demo.bin DISCARIUM_DESTINATION=/tmp/salida discarium

# Si compilaste desde el código fuente:
DISCARIUM_SIMULATE_IMAGE=/tmp/demo.bin DISCARIUM_DESTINATION=/tmp/salida \
  ./target/release/discarium
```

Variables de apoyo: `DISCARIUM_SIMULATE_IMAGE`, `DISCARIUM_SIMULATE_ERRORS`
(LSN sueltos o intervalos, por ejemplo `12,40-45`) y `DISCARIUM_DESTINATION`.

## Documentación técnica

- [`docs/USO.md`](docs/USO.md): guía de uso, archivos generados y estados.
- [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md): módulos y decisiones de diseño.
- [`docs/PERFILES.md`](docs/PERFILES.md): criterios de diagnóstico de perfiles.
- [`docs/LIMITACIONES.md`](docs/LIMITACIONES.md): alcance y limitaciones conocidas.
- [`docs/PRUEBAS.md`](docs/PRUEBAS.md): pruebas automatizadas y verificaciones.
- [`docs/capturas/README.md`](docs/capturas/README.md): galería de capturas.
- [`docs/NOTAS_PUBLICACION_0.1.1.md`](docs/NOTAS_PUBLICACION_0.1.1.md): notas de
  la última versión.
- [`AVISOS_TERCEROS.md`](AVISOS_TERCEROS.md): licencias de las dependencias.
- [`assets/brand/LEEME.md`](assets/brand/LEEME.md): uso y generación de los
  recursos gráficos.

## Hoja de ruta

Previsiones para versiones futuras; no forman parte de la versión actual:

- Validación física con DVD-ROM de datos, CD-ROM prensados sin errores y más
  modelos de lector.
- Lectura de CD-ROM Mode 2 / CD-XA, modo mixto y discos multisesión.
- Comprobación de ECC además de EDC en sectores Mode 1.
- Reanudación de preservaciones parciales manteniendo la integridad del
  manifiesto.
- Versiones para Windows y macOS.
- Empaquetado en Flatpak, AppImage, DEB, RPM y AUR.

## Participación

Las incidencias y propuestas se atienden en
[GitHub Issues](https://github.com/ea2fed/discarium/issues) con plantillas en
español para errores, mejoras y experiencias con nuevos formatos o lectores. No
adjuntes contenido protegido, fotografías personales, números de serie ni rutas
privadas.

Consulta [`CONTRIBUTING.md`](CONTRIBUTING.md) para el flujo de contribución y
[`SECURITY.md`](SECURITY.md) para comunicar vulnerabilidades de forma privada.

## Licencia

GPL-3.0-only. El texto oficial de la GNU General Public License v3 está en
[`LICENSE`](LICENSE). Los recursos gráficos forman parte del proyecto bajo la
misma licencia; la tipografía Noto Sans se usa conforme a la SIL Open Font
License 1.1. Las licencias de las dependencias de terceros se detallan en
[`AVISOS_TERCEROS.md`](AVISOS_TERCEROS.md).
