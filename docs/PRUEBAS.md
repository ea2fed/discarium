# Pruebas

Todas las pruebas automatizadas usan imágenes sintéticas generadas en tiempo de
ejecución. El repositorio no contiene discos reales ni material de terceros.

## Cómo ejecutarlas

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

## Pruebas unitarias (58)

| Módulo | Qué comprueba |
|---|---|
| `core::sector` | Conversión LSN ↔ MSF BCD, patrón de sincronismo, sector Mode 1 válido y extracción del bloque ISO |
| `core::edc` | EDC frente a valores calculados de forma independiente; detección de corrupción y de MSF incoherente |
| `core::iso9660` | Ida y vuelta del PVD, entradas de directorio y terminador de volumen |
| `core::profile` | Disco limpio → convencional (identificada); banda continua → anillo FX probable; dispersión con firmas → SafeDisc probable; dispersión sin firmas → probable; errores agrupados raros → genérico; firmas sin errores → probable; nada examinado → genérico/desconocida; trabajo incompleto → confianza rebajada; sectores `ilegible_bloque` cuentan como ilegibles para la banda |
| `backend::linux` | Tamaño de `sg_io_hdr_t` (88 bytes); nombres `srN`; análisis de sense fijo y descriptor; clasificación de medios (CD-ROM, DVD-ROM, CD-DA, mixto); escaneo sysfs que solo acepta `sr` de tipo 5 y descarta `sda`/`nvme`; unidad ausente → no disponible; TOC real de una pista y de sesiones; `READ TOC` formato 1 sintético con 2 y 3 sesiones y rechazo de multisesión; una sesión confirmada se acepta y un número desconocido o sin sentido se rechaza; TOC vacío o truncado; éxito de `SG_IO` con residuo positivo; clasificación de fallos (sin medio, no preparada, medio desconocido, error de comunicación); división de transferencias según `max_sectors_kb` |
| `core::model` | Códigos de estado (`ilegible` / `ilegible_bloque`), cobertura con subconjunto en bloque y carga de `metadata.json` antiguos sin el campo nuevo |
| `verify` | SHA-256 de vectores conocidos; `check_manifest` exige cobertura completa de los archivos esperados y coincidencia de todas las entradas (incluidas las adicionales) con el disco |
| `backend::simulated` | Imagen sintética con volumen válido, inyección de errores por bloque, corrupción que invalida el EDC, desconexión simulada, especificación de errores, fuente desde archivo, imagen sin PVD no soportada y tamaños inválidos |
| `output` | Saneado de etiquetas (rutas, tildes, longitudes), validación de destino (archivo, inexistente, `/dev`, `..`), reserva sin sobrescritura, espacio insuficiente, CUE/TOC y agrupación de filas del CSV |
| `engine` | Clasificación de sectores leídos (válido, EDC inválido, ceros, DVD) |
| `i18n` | Todas las cadenas de la interfaz existen en ambos idiomas y los códigos de idioma son coherentes |
| `ui` | Formato de duraciones; ida y vuelta de la configuración |
| `ui::icon` | Colores del icono en puntos de muestra (baldosa, D, cubo y agujero) e icono de ventana RGBA con transparencia |

## Pruebas de integración

### `tests/preservation.rs` (11) — motor completo sobre fuente simulada

1. Disco limpio: estado completado, 8 archivos esperados, ISO contiene los
   datos, verificación y manifiesto correctos (6 entradas, incluido
   `metadata.json`), sin avisos de discrepancias, metadatos coherentes e
   informe sin expresiones prohibidas.
2. Anillo continuo de 800 sectores: parcial con errores, perfil anillo FX
   probable, relleno sintético documentado, CSV e informe coherentes; la banda
   entra en «modo bloque» (estado `ilegible_bloque`, bloques sin individualizar)
   y la suma de sus intervalos en el CSV coincide con la banda completa y con
   `cobertura.unreadable_in_block`.
3. Dispersión inicial con firmas SafeDisc: perfil SafeDisc probable.
4. Datos corruptos: no verificables, perfil genérico desconocido, EDC inválido
   igual a 1.
5. Cancelación: estado cancelado, sectores recuperados y no examinados, CSV con
   `no_examinado`, informe parcial.
6. Retirada de soporte simulada: estado error de preservación y mensaje en el
   informe.
7. CD Mode 2: formato no soportado y sin carpeta de salida.
8. Destino inexistente: error de salida.
9. Carpeta y archivo existentes: no se sobrescriben (se crea `ETIQUETA-2`).
10. Secuencia de eventos y fases coherente y monótona.
11. Fallos transitorios junto al borde de una banda (la fuente devuelve
    `MEDIUM ERROR` en las dos primeras peticiones sobre sectores legibles tras
    la banda): el mapa no los degrada, los sectores del borde se recuperan con
    sus datos originales y la banda queda exactamente en 700 ilegibles.

### `tests/cli.rs` (9) — línea de órdenes

- Ciclo `fixture → probe → image → verify` y segunda pasada sin sobrescritura.
- `fixture` rechaza un archivo de destino existente y conserva su contenido.
- Errores simulados → código de salida 2 y carpeta parcial verificable.
- Formato no soportado → código 5 y sin carpeta.
- Alteración de un byte de la ISO → `verify` detecta la discrepancia (código 2).
- Alteración de `metadata.json` → `verify` detecta que el manifiesto
  `SHA256SUMS` ya no coincide (código 2).
- Ausencia de la entrada de `metadata.json` en un manifiesto nuevo → `verify`
  lo detecta (código 2).
- Manifiesto histórico de cinco entradas con metadatos sin el campo
  `manifiesto_con_metadata` → `verify` sigue aceptándolo (compatibilidad).
- Opciones inválidas y `--help`.

### `tests/regression_historical.rs` (1, ignorada por defecto)

Prueba opcional de regresión contra imágenes maestras locales, en modo de solo
lectura. Se activa con variables de entorno (véase el encabezado del archivo) y
comprueba el número de sectores, los recuentos de sincronismo, MSF y EDC, y el
SHA-256 de la ISO derivada frente a los valores de referencia. Las imágenes no
se incluyen en el repositorio y no se publican datos de discos concretos. La
suite se ejecutó durante el desarrollo contra imágenes maestras locales con
resultado correcto.

## Herramientas independientes de contraste

Sobre imágenes generadas por Discarium:

- Un verificador EDC independiente coincide con el mapa de Discarium en un
  disco sintético limpio y en uno con anillo simulado.
- `sha256sum -c SHA256SUMS` valida el manifiesto de una carpeta generada (seis
  entradas: cinco archivos de datos y `metadata.json`). Los manifiestos
  históricos de cinco entradas siguen verificando.
- `7z l`, `bsdtar -tvf` e `iso-info -l` leen la ISO derivada de la imagen
  sintética `ISO PRUEBA` y muestran los archivos esperados con tamaños y LSN
  correctos.
- `cdrdao toc-info`, `cdrdao toc-size` y `cue2toc` confirman el descriptor
  `TRACK MODE1_RAW` y la longitud en bloques del TOC.

## Pruebas de interfaz gráfica

- Capturas definitivas generadas con el binario de publicación compilado en
  Ubuntu 22.04 LTS, sobre datos sintéticos (`DEMO PRUEBA` y `MODE2`) y rutas
  neutras. Están todas en [`docs/capturas/`](capturas/README.md): inicio claro y
  oscuro, progreso con barra de cancelación fija, preservación completada,
  preservación parcial con desglose de ilegibles, detalles técnicos y formato no
  soportado (1000 × 860 px).
- Ejecución real en **KDE Plasma 6 / Wayland** (captura `08_kde_wayland.png`):
  ventana activa con el lector en estado «Sin disco»; el icono de la decoración
  se comprobó con el lanzador y el tema de iconos instalados y coincide con el
  icono oficial.
- Escalado al 150 % (`WINIT_X11_SCALE_FACTOR=1.5`, captura
  `09_escalado_150.png`, lector en estado «Sin disco»): texto nítido y sin
  solapamientos.
- Ventana mínima (680 × 520): cabecera y controles sin recortes; durante la
  lectura la barra inferior mantiene **Cancelar** visible y operativo (se
  comprobó que cancela y conserva la carpeta parcial).
- Pruebas negativas en la ventana real: con destino `/dev` aparece el error rojo
  «ubicación reservada del sistema» y el botón de inicio permanece desactivado;
  sin unidad el botón está desactivado; con Mode 2 aparece el aviso ámbar y el
  botón está desactivado.

Recuento total de `cargo test --locked`: **82 pruebas** (58 unitarias de la
biblioteca, 4 de la interfaz, 9 de la CLI y 11 de integración del motor), más la
prueba de regresión opcional ignorada por defecto (1).

## Verificación con hardware real

Lector TSSTcorp CDDVDW SE-208GB por USB (`/dev/sr0`). Se comprobaron con discos
reales, sin publicar sus datos:

- Detección del lector y del medio, `READ TOC` y lectura cruda `READ CD`.
- Lectura de un disco con una banda dañada extensa: errores `MEDIUM ERROR`
  documentados, modo bloque, refinado de bordes, manifiesto y verificación
  posterior con `discarium-cli verify` y con `sha256sum -c SHA256SUMS`.
- Estados de bandeja abierta, lector sin disco, cambio de soporte con
  **Actualizar** y cancelación real con carpeta parcial verificable.

**No validado físicamente**:

- DVD-ROM de datos: la lectura `READ(10)` y el medio DVD-ROM están cubiertos por
  simulación y pruebas unitarias.
- CD-ROM prensado sin errores y otros modelos de lector distintos del TSSTcorp
  CDDVDW SE-208GB.

## Paquete e integración continua

- `packaging/build-package.sh` construye el paquete desde Ubuntu 22.04 LTS con
  Rust 1.101.0; dos ejecuciones con los mismos binarios dan el mismo SHA-256.
- El paquete se descomprimió y verificó (`sha256sum -c SHA256SUMS`) en
  contenedores limpios de Ubuntu 22.04, Ubuntu 24.04 y Debian 12; la CLI mostró
  versión y ayuda, y la interfaz gráfica arrancó y permaneció abierta en Xvfb
  con renderizado por software hasta el límite de tiempo.
- La integración continua de GitHub Actions ejecuta formato, Clippy, pruebas y
  compilación release sobre `main`.
