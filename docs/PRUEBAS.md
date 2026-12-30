# Pruebas de Discarium 0.1.0

Todas las pruebas automatizadas usan imágenes sintéticas generadas en tiempo de
ejecución. El repositorio no contiene ningún medio propietario.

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
| `core::edc` | EDC contra valores calculados de forma independiente con el verificador histórico `edc_check.c`; detección de corrupción y de MSF incoherente |
| `core::iso9660` | Ida y vuelta del PVD, entradas de directorio, terminador de volumen |
| `core::profile` | Disco limpio → convencional (identificada); banda continua → anillo FX probable; dispersión + firmas → SafeDisc probable; dispersión sin firmas → probable; errores agrupados raros → genérico; firmas sin errores → probable; nada examinado → genérico/desconocida; trabajo incompleto → confianza rebajada; sectores `ilegible_bloque` cuentan como ilegibles para la banda |
| `backend::linux` | Tamaño de `sg_io_hdr_t` (88 bytes); nombres `srN`; análisis de sense fijo y descriptor; clasificación de medios (CD-ROM, DVD-ROM, CD-DA, mixto); escaneo sysfs que solo acepta `sr` de tipo 5 y descarta `sda`/`nvme`; unidad ausente → no disponible; TOC real de una pista y de sesiones (bytes capturados del TSSTcorp SE-208GB); READ TOC formato 1 sintético con 2 y 3 sesiones y rechazo de multisesión; una sesión confirmada se acepta y un número desconocido o sin sentido se rechaza; TOC vacío/truncado; éxito de `SG_IO` con residuo positivo; clasificación de fallos en sin medio / no preparada / medio desconocido / error de comunicación; división de transferencias según `max_sectors_kb` |
| `core::model` | Códigos de estado (`ilegible` / `ilegible_bloque`), cobertura con subconjunto en bloque y lectura de `metadata.json` antiguos sin el campo nuevo |
| `verify` | SHA-256 de vectores conocidos; `check_manifest` exige cobertura completa de los archivos esperados y coincidencia de todas las entradas (incluidas las adicionales) con el disco |
| `backend::simulated` | Imagen sintética con volumen válido, inyección de errores por bloque, corrupción que invalida el EDC, desconexión simulada, especificación de errores, fuente desde archivo, imagen sin PVD no soportada, tamaños inválidos |
| `output` | Saneado de etiquetas (rutas, tildes, longitudes), validación de destino (archivo, inexistente, `/dev`, `..`), reserva sin sobrescritura, espacio insuficiente, CUE/TOC, agrupación de filas del CSV |
| `verify` | SHA-256 de vectores conocidos (cadena vacía y «abc») |
| `engine` | Clasificación de sectores leídos (válido, EDC inválido, ceros, DVD) |
| `i18n` | Todas las cadenas existen en ambos idiomas; códigos de idioma |
| `ui` | Formato de duraciones; ida y vuelta de la configuración |
| `ui::icon` | Colores del logotipo en puntos de muestra (baldosa, D, cubo y agujero) e icono de ventana RGBA con transparencia |

## Pruebas de integración

### `tests/preservation.rs` (11) — motor completo sobre fuente simulada

1. Disco limpio: estado completado, 8 archivos esperados, ISO contiene los datos,
   verificación y manifiesto correctos (6 entradas, incluido `metadata.json`),
   sin avisos de discrepancias, metadatos coherentes, informe sin expresiones
   prohibidas.
2. Anillo continuo de 800 sectores: parcial con errores, perfil anillo FX
   probable, relleno sintético documentado, CSV e informe coherentes; la banda
   entra en «modo bloque» (estado `ilegible_bloque`, bloques sin individualizar)
   y la suma de sus intervalos en el CSV coincide con la banda completa y con
   `cobertura.unreadable_in_block`.
3. Dispersión inicial con firmas SafeDisc: perfil SafeDisc probable.
4. Datos corruptos: no verificables, perfil genérico desconocido, EDC inválido = 1.
5. Cancelación: estado cancelado, sectores recuperados y no examinados, CSV con
   `no_examinado`, informe parcial.
6. Retirada de soporte simulada: estado error de preservación, mensaje en el informe.
7. CD Mode 2: formato no soportado, sin carpeta de salida.
8. Destino inexistente: error de salida.
9. Carpeta y archivo existentes: no se sobrescriben (se crea `ETIQUETA-2`).
10. Secuencia de eventos y fases coherente y monótona.
11. Fallos transitorios junto al borde de una banda (fuente que devuelve
    `MEDIUM ERROR` en las dos primeras peticiones sobre sectores legibles tras
    la banda): el mapa no los degrada, los sectores del borde se recuperan con
    sus datos originales y la banda queda exactamente en 700 ilegibles.

### `tests/cli.rs` (8) — línea de órdenes

- Ciclo `fixture → probe → image → verify` y segunda pasada sin sobrescritura.
- Errores simulados → código de salida 2 y carpeta parcial verificable.
- Formato no soportado → código 5 y sin carpeta.
- Alteración de un byte de la ISO → `verify` detecta la discrepancia (código 2).
- Alteración de `metadata.json` → `verify` detecta que el manifiesto SHA256SUMS
  ya no coincide (código 2).
- Ausencia de la entrada de `metadata.json` en un manifiesto nuevo → `verify`
  lo detecta (código 2).
- Manifiesto histórico de cinco entradas con metadatos sin el campo
  `manifiesto_con_metadata` → `verify` sigue aceptándolo (compatibilidad).
- Opciones inválidas y `--help`.

### `tests/regression_historical.rs` (ignorada por defecto)

Prueba de regresión contra las imágenes maestras reales del laboratorio, en
modo de solo lectura. Se activa con variables de entorno (véase el encabezado
del archivo). Comprueba el número de sectores, los recuentos de sincronismo,
MSF y EDC de todo el disco y el SHA-256 de la ISO derivada frente a la ISO
histórica.

Resultados con las imágenes maestras del laboratorio (30-12-2026):

| Imagen | Sectores | Sync mal | MSF mal | EDC mal | Válidos | ISO derivada | Coincide con el informe histórico |
|---|---|---|---|---|---|---|---|
| Port Royale CD01 (FX) | 341.401 | 2.396 | 0 | 1 | 339.004 | 341.101 sectores, `a7aa56a1…` | **sí** |
| Imperivm II CD01 (FX) | 343.028 | 2.685 | 0 | 0 | 340.343 | 342.878 sectores, `c35f7044…` | **sí** |
| Imperivm II CD02 (FX) | 338.656 | 2.182 | 0 | 0 | 336.474 | 338.356 sectores, `a9ca86eb…` | **sí** |
| Black & White CD01 (SafeDisc) | 322.939 | 579 | 0 | 0 | 322.360 | 322.789 sectores, `f986f606…` | **sí** |

## Herramientas independientes usadas como contraste

- **`edc_check`** (verificador C de los proyectos anteriores, compilado con el
  archivo `edc_check.c`): sobre una imagen generada por Discarium informó
  `sync incorrecto 0 · MSF incorrecto 0 · EDC incorrecto 0 · sectores OK 2470`
  (disco sintético limpio) y, sobre una con anillo simulado de 801 sectores,
  `sync incorrecto 801 · EDC incorrecto 0 · sectores OK 1669`, exactamente los
  mismos números que el mapa de Discarium.
- **`sha256sum -c SHA256SUMS`**: validación externa del manifiesto de una
  carpeta generada (6 entradas, todas coincidentes: cinco archivos de datos y
  `metadata.json`; la carpeta original de Real War, anterior a la revisión,
  conserva su manifiesto de 5 entradas y sigue verificando).
- **lectores ISO independientes**: sobre una ISO generada por Discarium a partir
  de la imagen sintética `ISO PRUEBA`, `7z l`, `bsdtar -tvf` e `iso-info -l`
  listan `LEEME.TXT` (40 B) y `DATOS.BIN` (1.228.800 B) con los tamaños y LSN
  correctos.

## Pruebas de interfaz gráfica

- Capturas definitivas generadas con el binario de publicación compilado en
  Ubuntu 22.04 LTS, sobre datos sintéticos (`DEMO PRUEBA` y `MODE2`, rutas
  neutras `/tmp/discarium_final`): inicio en claro (`01_inicio_claro.png`),
  inicio en oscuro (`02_inicio_oscuro.png`), progreso con la barra inferior de
  cancelación (`03_progreso.png`), preservación completada
  (`04_completada.png`), preservación parcial con errores documentados y
  desglose de ilegibles (`05_parcial.png`), detalles técnicos
  (`06_detalles_tecnicos.png`) y formato no soportado
  (`07_no_soportado.png`). Ventana de 1000×860 en Xvfb, sin datos reales.
- Ejecución real en **KDE Plasma 6 / Wayland** (captura `08_kde_wayland.png`,
  ventana activa capturada con `spectacle -a`): con el lector real en estado
  «Sin disco»; el icono de la decoración de la ventana se comprobó con el
  lanzador y el tema de iconos instalados (`~/.local/share/applications` e
  `~/.local/share/icons/hicolor`), y coincide con la propuesta B.
- Escalado al 150 % (`WINIT_X11_SCALE_FACTOR=1.5`, captura
  `09_escalado_150.png`, con el lector real en estado «Sin disco»): texto
  nítido y sin solapamientos.
- Ventana mínima (680×520): cabecera y controles sin recortes; durante la
  lectura la barra inferior mantiene el botón «Cancelar» visible y operativo
  (se comprobó que cancela y conserva la carpeta parcial).
- Pruebas negativas de la interfaz verificadas en la ventana real: con destino
  `/dev` aparece el error rojo «ubicación reservada del sistema» y el botón de
  inicio permanece desactivado; sin unidad el botón está desactivado; con Mode 2
  aparece el aviso ámbar y el botón está desactivado.

Recuento total de `cargo test --locked`: **81 pruebas** (58 unitarias de la
biblioteca, 4 de la interfaz, 8 de la CLI y 11 de integración del motor), más la
prueba de regresión histórica ignorada por defecto (1).

## Revisión previa a la publicación (30/12/2026)

- **TOC**: sobre una carpeta nueva, `cdrdao toc-info` y `cdrdao toc-size`
  informan de la pista `MODE1_RAW` con exactamente 2.972 bloques para una
  imagen de 2.972 sectores. Sobre una copia de trabajo del disco Real War
  (enlace simbólico al `disco.bin` original, sin modificarlo): el TOC corregido
  da `336720 bloques` y el TOC anterior daba `336870` (150 de más por el
  desplazamiento MSF). `cue2toc` convierte el CUE de Discarium a `MODE1_RAW`,
  coherente con el TOC corregido.
- **Multisesión**: respuestas sintéticas de READ TOC formato 1 con primera/última
  sesión 1–2 y 1–3 se interpretan como 2 y 3 sesiones y activan el rechazo
  «disco multisesión»; encabezado inválido recurre a los descriptores. Solo una
  sesión confirmada se acepta: un número de sesiones desconocido se rechaza
  para no clasificar como monosesión un disco que podría ser multisesión.
- **Mapa**: el CSV distingue `ilegible` (confirmado sector a sector) de
  `ilegible_bloque`; sumas y `cobertura.unreadable_in_block` coherentes.
- **Manifiesto**: seis entradas (datos + `metadata.json`), las mismas seis
  sumas del informe; `sha256sum -c` y `discarium-cli verify` correctos; alterar
  `metadata.json` o un byte de la ISO se detecta.
- **Compatibilidad**: la carpeta original de Real War (generada antes de esta
  revisión, sin el campo `unreadable_in_block`) sigue verificando correctamente
  con el binario nuevo, sin modificarla.

## Validación con hardware real (30/12/2026)

Lector TSSTcorp CDDVDW SE-208GB por USB (`/dev/sr0`).

### Disco original con anillo dañado: Real War (FX Interactive)

- **Detección**: `discarium-cli list` → `/dev/sr0 state=Ready media=true`;
  `probe` → REALWAR, CdRom, 336.720 sectores, 1 pista / 1 sesión, Mode 1,
  ISO 9660 + Joliet. Coincide con `sg_inq`, `sg_readcap`, `cd-info` e `iso-info`.
- **Banda dañada**: 6.521 sectores ilegibles continuos (LSN 29.044–35.564),
  `MEDIUM ERROR key=3 ASC=0x11 ASCQ=0x05`; 8 sectores del borde
  (29.043 y 35.565–35.571) son marginales y se recuperaron con reintentos.
- **Preservación** (55 min 37 s, política por defecto): 330.199 recuperados,
  6.521 ilegibles (135 bloques de 48 sectores sin individualizar + bordes
  refinados), 0 no verificables, 0 no examinados. El informe original (anterior
  a la revisión) califica el perfil como anillo FX «identificada»; con la
  política revisada la confianza es «probable». La carpeta se conserva en el
  equipo del propietario, fuera del repositorio y sin modificar.
- **Verificaciones independientes**: `sha256sum -c SHA256SUMS` (5/5, manifiesto
  anterior a la revisión); `discarium-cli verify` (EDC 330.199, 0 inválidos;
  manifiesto correcto); `edc_check` histórico (mismos números: sincronismo
  incorrecto 6.521, MSF 0, EDC 0, OK 330.199); `disco.iso` idéntico a la
  lectura lógica del núcleo en LSN 0–28.899 y 35.700–336.569 (329.770
  bloques); 150 sectores crudos de `disco.bin` idénticos a lecturas `READ CD`
  de un programa C independiente (`rawcheck`); `7z`, `bsdtar` e `iso-info`
  listan los 93 archivos y 14 carpetas de la ISO derivada.
- **Tiempos del lector**: 7–10 s por cada orden `READ CD` que choca con la
  banda; sostenido 2,5–2,6 MB/s (≈ 2,3 MB/s de datos) leyendo 16–48 sectores
  por orden; 120 KiB de límite por orden (`max_sectors_kb`, 52 sectores crudos).

### CD-ROM convencional grabado (disco de prueba del propietario)

CD-R de datos, 70.176 sectores, 1 pista / 1 sesión, Mode 1, ISO 9660 + Joliet.
Su etiqueta y su contenido se omiten por privacidad; las copias generadas
durante la validación se eliminaron del equipo el 30/12/2026.

- **Preservación completa con el binario final** (111,7 s, 2,0 MiB/s):
  70.174 recuperados, 1 ilegible confirmado individualmente (LSN 70.175,
  `MEDIUM ERROR 3/11/05`), 1 no verificable (LSN 70.174, byte de modo 225
  inesperado), 0 no examinados; cobertura con datos 99,999 %; perfil genérico
  (desconocida); estado «Preservación parcial con errores documentados». Los
  dos fallos son los dos últimos sectores de la grabación, típicos del cierre
  de un CD-R. La carpeta de preservación se generó fuera del repositorio y se
  eliminó después (véase la nota de privacidad).
- **Verificación**: `sha256sum -c SHA256SUMS` (6/6, incluido `metadata.json`);
  `discarium-cli verify` → «Verificación correcta», EDC 70.175 comprobados,
  1 inválido, 1 sin datos, manifiesto correcto; `7z l` e `iso-info` leen la ISO
  derivada (Joliet nivel 3). El sector 70.174 no se puede verificar por EDC
  porque su byte de modo no es Mode 1; el informe lo documenta como no
  verificable y no lo da por recuperado.

### Estados del lector y cambios de soporte

- **Bandeja abierta** (tras `eject /dev/sr0`): `discarium-cli probe` → «no hay
  soporte en la unidad: bandeja abierta»; GUI «Bandeja abierta».
- **Lector sin disco** (bandeja cerrada vacía): `list` →
  `state=NoDisc media=false`; `probe` → «unidad sin soporte»; GUI «Sin disco».
  Distinto del estado «Bandeja abierta».
- **Cambio de soporte**: el lector cambió del disco original de Real War a otro
  CD grabado de prueba y después a bandeja vacía; `list`, `probe` y la GUI
  reflejaron cada estado sin reiniciar el programa (botón **Actualizar**).
- **Cancelación real** (disco grabado de prueba): cancelación a los 17 s,
  10.256 recuperados y 59.920 no examinados, estado «Operación cancelada»,
  perfil convencional rebajado a probable, carpeta parcial verificable.
- **Cierre de bandeja**: el lector no acepta cierre por software
  (`CDROMCLOSETRAY` devuelve éxito sin cerrar; `START STOP UNIT` load →
  ILLEGAL REQUEST); la bandeja se cierra a mano.

### No validado físicamente

- **DVD-ROM de datos**: no había ningún DVD de datos disponible el 30/12/2026.
  La lectura `READ(10)` de 2048 bytes por sector y el medio DVD-ROM están
  cubiertos solo por simulación y pruebas unitarias.
- **CD-ROM prensado sin errores**: no había ninguno a mano; el único CD
  convencional probado es un CD-R con dos sectores finales defectuosos.
- Otros modelos de lector distintos del TSSTcorp CDDVDW SE-208GB.


## Identidad visual y preparación editorial (30/12/2026)

- **Sesiones desconocidas**: `multisession_reason(None)` y `Some(0)` se
  rechazan con «no se ha podido determinar el número de sesiones»; `Some(1)` se
  acepta y `Some(n) > 1` se rechaza como multisesión. Pruebas unitarias
  actualizadas.
- **Manifiestos**: los metadatos nuevos llevan `manifiesto_con_metadata: true`
  y `verify_preservation_dir` exige la entrada `metadata.json` en `SHA256SUMS`
  con su hash real; si falta o no coincide, la verificación falla. Los
  metadatos históricos sin el campo (manifiesto de cinco entradas) siguen
  verificando; comprobado con la carpeta original de Real War y con una prueba
  de `tests/cli.rs` que convierte una carpeta nueva en histórica.
- **Licencia**: `Cargo.toml`, el informe y la documentación usan
  `GPL-3.0-only`; `LICENSE` conserva el texto oficial de GPL v3 sin cambios.
- **Identidad visual**: logotipo propio (propuesta B elegida, propuesta A
  alternativa) en `assets/brand/`; iconos 16–512, logotipos horizontal claro,
  oscuro y monocromo, símbolo, imagen de presentación 1280×640 y lámina
  comparativa; integración en `src/ui/icon.rs` y en `assets/`. Pruebas nuevas de
  `ui::icon`.
- **Capturas**: regeneradas con el binario de publicación y la identidad B;
  las seis solicitadas (inicio claro, inicio oscuro, progreso, completada,
  parcial y detalles) más formato no soportado, KDE Wayland y escalado al 150 %.
- **Interfaz**: márgenes exteriores y panel interior ampliados, etiquetas de
  tema traducidas, nota de relleno sintético en preservaciones parciales y
  desglose de ilegibles (comprobados individualmente frente a marcados por
  bloques). La cancelación se movió a una barra inferior fija.
- **Paquete y CI**: `packaging/build-package.sh` construye el paquete desde
  Ubuntu 22.04 LTS (mismo procedimiento en local y en GitHub Actions, con
  resultado byte a byte idéntico al repetirlo); los flujos de GitHub Actions
  comprueban formato, Clippy, pruebas y compilación, y publican el paquete en
  cada etiqueta `v*`.
- **Contenedores limpios**: el paquete se descomprimió y verificó
  (`sha256sum -c SHA256SUMS`) en Ubuntu 22.04, Ubuntu 24.04 y Debian 12; la CLI
  mostró versión y ayudas, y la interfaz gráfica arrancó y permaneció abierta
  en Xvfb con renderizado por software hasta el límite de tiempo. La prueba
  destapó que `libxkbcommon-x11` faltaba en la lista inicial de dependencias
  de ejecución; quedó añadida a la documentación y a `LEEME.txt`.
- **Regresiones históricas**: repetidas tras los cambios (4/4 correctas).
