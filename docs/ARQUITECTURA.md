# Arquitectura de Discarium

## Visión general

Un único paquete Cargo con dos binarios y una biblioteca interna:

```
src/
├── main.rs            binario gráfico «discarium» (declara mod ui)
├── bin/
│   └── discarium-cli.rs   interfaz de línea de órdenes
├── lib.rs             biblioteca «discarium»
├── core/              independiente del sistema operativo
│   ├── model.rs       tipos de dominio (unidad, medio, mapa, trabajo, perfiles)
│   ├── sector.rs      sectores CD/DVD: sincronismo, MSF, datos de usuario
│   ├── edc.rs         CRC EDC de Mode 1 (polinomio 0x8001801B)
│   ├── iso9660.rs     lectura mínima de PVD y directorio raíz
│   └── profile.rs     diagnóstico de perfiles (anillo FX, SafeDisc, ...)
├── backend/
│   ├── mod.rs         rasgo SectorSource, Backend, errores, SenseInfo
│   ├── linux.rs       ÚNICO módulo con código unsafe (SG_IO, ioctls, statvfs)
│   └── simulated.rs   fuente simulada y generador de imágenes sintéticas
├── engine.rs          motor de preservación y flujo del trabajo
├── output/            carpeta de salida, CUE/TOC, CSV, metadatos, informe
├── verify.rs          verificación posterior desde disco
├── i18n.rs            textos español/inglés de la interfaz gráfica
└── ui/
    ├── app.rs         estado de la aplicación y dibujado egui
    ├── theme.rs       paletas clara/oscura y estilo
    └── icon.rs        icono de la aplicación (vectorial en egui y RGBA)
```

## Separación de responsabilidades

1. **Interfaz (`ui/`)**: solo presenta estado y lanza trabajos en segundo plano.
   No toca dispositivos ni archivos de salida; recibe eventos por canales
   (`std::sync::mpsc`). El hilo gráfico no se bloquea durante una lectura.
2. **Backend (`backend/`)**: detecta unidades, abre el dispositivo en solo
   lectura y lee sectores. Expone el rasgo `SectorSource`, de modo que el motor
   no conoce ninguna API del sistema operativo. `backend::linux` concentra todo
   el código `unsafe` (ioctl `SG_IO`, `CDROM_DRIVE_STATUS`, `statvfs`).
3. **Núcleo (`core/`)**: modelo, EDC, ISO 9660 y perfiles; Rust puro y
   comprobable sin hardware.
4. **Motor (`engine.rs`)**: bucle de lectura con reintentos, cancelación,
   clasificación de sectores, derivación de la ISO, generación de artefactos y
   verificación. No sabe si la fuente es real o simulada.
5. **Salida (`output/`)**: nombres seguros, validación del destino, CUE/TOC,
   `sectores.csv`, `metadata.json`, `SHA256SUMS` e informe.
6. **Verificación (`verify.rs`)**: recalcula hashes y EDC desde los archivos
   cerrados, contrasta tamaños, cobertura y manifiesto.

## Flujo de una digitalización

```
UI/CLI ──► Backend::open_source ──► SectorSource (LinuxSource | SimulatedSource)
                                          │
                        engine::run_job ◄─┘
                          │
     ┌────────────────────┼─────────────────────────┐
     ▼                    ▼                         ▼
 lectura por bloques   disco.bin / disco.iso     estados por sector
 (reintentos, fallback  (hash SHA-256 al vuelo)  (Vec<SectorState>,
  sector a sector)                                intentos, sense)
     │                    │                         │
     ▼                    ▼                         ▼
 disco.cue/toc     verify::verify_outputs ──► perfiles + cobertura
 sectores.csv      (hashes, EDC, manifiesto)
     │
     ▼
 metadata.json ──► INFORME_PRESERVACION.md
```

## Decisiones de diseño

- **Diagnóstico SCSI completo**: `backend::linux` conserva todos los campos de
  `sg_io_hdr_t` (`status`, `host_status`, `driver_status`, `sb_len_wr`, `resid`,
  `duration`) y clasifica los fallos en cuatro categorías: sin medio (NOT READY
  con ASC 0x3A), unidad aún no preparada (NOT READY / UNIT ATTENTION), medio
  desconocido (la unidad responde pero no lo determina) y error de comunicación
  (host, driver o estado SCSI sin sentido). Un residuo positivo es normal en
  órdenes de respuesta variable (`READ TOC`) y no se considera error; la
  longitud útil del TOC es `2 + longitud declarada`, acotada a los bytes
  transferidos. `CDROM_DRIVE_STATUS` devuelve el estado como valor de retorno
  del ioctl.
- **Zonas dañadas extensas**: el motor lee por bloques de `chunk_sectors` (16
  por defecto) con reintentos y baja a sector a sector si un bloque falla. Si un
  bloque completo tiene al menos 3/4 de sectores ilegibles, entra en «modo
  bloque» (48 sectores, un intento). Cada bloque fallido en ese modo se sondea
  por su último sector y, si también falla, se retiene en una cola de tres
  bloques; al reanudarse la lectura se sondean los retenidos de más nuevo a más
  antiguo: los que ahora se leen se refinan sector a sector y el resto se marcan
  como ilegibles sin individualizar. Así los bordes quedan exactos y un fallo
  transitorio del lector junto a la banda no se convierte en ilegible falso. Las
  peticiones que superan `max_sectors_kb` (sysfs) se dividen en varias órdenes
  `SG_IO`.
- **Lectura cruda con `SG_IO`**: la lectura normal del dispositivo entrega
  sectores lógicos de 2048 bytes. Con `SG_IO` y `READ CD (0xBE, flags 0xF8)` se
  obtienen los 2352 bytes crudos, incluidos sincronismo, cabecera, EDC y ECC.
  Discarium evita así una dependencia nativa adicional como libcdio.
- **Solo lectura por construcción**: el backend abre siempre con `O_RDONLY`;
  no existe ninguna ruta de código que escriba en la unidad ni que envíe
  órdenes de escritura.
- **Relleno sintético explícito**: los sectores ilegibles se rellenan con ceros
  para conservar los offsets, pero se cuentan, se listan en `sectores.csv`, en
  `metadata.json` (`relleno_sintetico`) y en el informe.
- **Verificación de lo escrito**: los hashes se calculan durante la escritura y
  se vuelven a recalcular desde disco antes de cerrar el expediente. El EDC se
  comprueba sobre la imagen final, no sobre memoria. `SHA256SUMS` cubre los
  archivos de datos (imágenes, `disco.cue`, `disco.toc`, `sectores.csv`) y
  `metadata.json`; se comprueba desde disco que todas las entradas coinciden y
  que no falta ningún archivo esencial. Como `metadata.json` guarda el resultado
  de esa comprobación, la finalización se hace en dos pasadas estables
  (metadatos, manifiesto y comprobación) hasta que ambos coinciden.
- **Descriptores**: `disco.cue` usa `TRACK 01 MODE1/2352`; `disco.toc` usa
  `TRACK MODE1_RAW` (en cdrdao `MODE1` son 2048 bytes sin cabecera) y la
  longitud de `DATAFILE` en bloques (`MM:SS:FF`), sin el desplazamiento de 150
  del MSF absoluto. Se validan con `cue2toc`, `cdrdao toc-info` y
  `cdrdao toc-size`.
- **Mapa de sectores**: distingue `ilegible` (fallo confirmado leyendo el
  sector individualmente) de `ilegible_bloque` (no recuperado en bloque dentro
  de una zona dañada extensa, sin individualizar); `cobertura.unreadable` es el
  total y `cobertura.unreadable_in_block` su subconjunto en bloque.
- **Confianza de perfiles**: las clasificaciones de protección (anillo FX,
  SafeDisc) son siempre «probable»; solo el perfil convencional puede ser
  «identificada».
- **Sesiones**: solo se acepta un disco cuando `READ TOC` formato 1 confirma
  exactamente una sesión; más de una se rechaza como multisesión y un número
  desconocido se rechaza también (no se asume monosesión).
- **Recursos gráficos e icono**: los SVG, PNG y portadas oficiales viven en
  `assets/brand/` y se generan con `assets/brand/generar_activos.py`;
  `src/ui/icon.rs` dibuja el icono en la cabecera de egui y como RGBA para la
  ventana. Los recursos se distribuyen bajo GPL-3.0-only; la tipografía Noto
  Sans (OFL 1.1) se convirtió a contornos.
- **Sin sobrescritura**: la carpeta de salida se reserva con `create_dir` y los
  archivos con `OpenOptions::create_new` (`O_CREAT|O_EXCL`), que falla ante
  cualquier nombre existente, incluso enlaces simbólicos. El comando
  `discarium-cli fixture` también usa `create_new` para sus imágenes.
- **Fuente simulada**: `backend::simulated` permite probar lectura correcta,
  errores, corrupción, cancelación y retirada de soporte sin hardware, y
  generar imágenes sintéticas para pruebas. Nunca se usa en una digitalización
  real salvo que se active `DISCARIUM_SIMULATE_IMAGE` a propósito.
- **Hilos**: la lectura, el sondeo del medio y la apertura de fuente se hacen en
  hilos hijos; al terminar o cancelar, el hilo cae y el descriptor se cierra
  (`OwnedFd`). No se lanzan procesos externos para leer (solo `xdg-open` a
  petición del usuario para abrir la carpeta o el informe).
- **Compilación x86-64 base**: sin `target-cpu=native`, de modo que los
  binarios publicados no exigen AVX2.
- **Configuración mínima**: `~/.config/discarium/config.json` guarda solo tema,
  idioma y última carpeta.
- **Idiomas**: la interfaz gráfica usa `i18n.rs` (español e inglés); la CLI,
  los mensajes de error y el informe se generan en español.

## Dependencias directas

| Crate | Uso | Licencia |
|---|---|---|
| `eframe` / `egui` 0.38 | interfaz gráfica y render con glow | MIT OR Apache-2.0 |
| `rfd` 0.18 (feature `gtk3`) | selección de carpeta | MIT |
| `serde` / `serde_json` | metadatos y configuración | MIT OR Apache-2.0 |
| `sha2` 0.10 | SHA-256 | MIT OR Apache-2.0 |
| `chrono` 0.4 | fechas locales del informe | MIT OR Apache-2.0 |
| `libc` 0.2 | ioctls y `statvfs` en el backend Linux | MIT OR Apache-2.0 |

Todas son compatibles con GPL-3.0-only. La relación completa de dependencias
indirectas, sus licencias y los textos aplicables está en
[`AVISOS_TERCEROS.md`](../AVISOS_TERCEROS.md). No hay runtimes de JavaScript ni
dependencia de Python en tiempo de ejecución.
