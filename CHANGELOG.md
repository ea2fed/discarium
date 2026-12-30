# Changelog

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y
el proyecto usa [Versionado Semántico](https://semver.org/lang/es/).

## [0.1.0] — 2026-12-30

Primera versión funcional.

### Añadido

- Aplicación gráfica en Rust con egui/eframe: selector de unidad con
  actualización, información del medio, selección de carpeta de destino,
  botón de inicio, barra de progreso con velocidad y tiempo restante,
  cancelación, resultado final, apertura de carpeta e informe, y sección
  desplegable de detalles técnicos.
- Modo claro y oscuro, interfaz en español de España e inglés, e icono propio.
- Backend GNU/Linux aislado: detección de unidades ópticas por sysfs (solo
  unidades `srN` de tipo óptico) y lectura con `SG_IO` (`READ CD` y `READ(10)`).
- Detección de medio: CD-ROM/DVD-ROM, etiqueta ISO 9660, capacidad, pistas,
  sesiones, modo de sector y aviso explícito de formatos no soportados.
- Motor de preservación en solo lectura con bloques de lectura, reintentos
  acotados, lectura sector a sector de respaldo, registro de errores del
  dispositivo (sense), cancelación segura y tratamiento de retirada de soporte.
- Salida BIN/CUE/TOC para CD (imagen cruda de 2352 B/sector) e ISO derivada, o
  ISO para DVD, con relleno a cero documentado como sintético.
- Mapa de sectores `sectores.csv` por intervalos y `metadata.json` con
  cobertura, perfil, política de lectura, relleno y verificación.
- Perfiles de diagnóstico iniciales: convencional, anillo FX, SafeDisc y
  genérico, con confianza identificada/probable/desconocida.
- Verificación posterior: SHA-256 recalculado desde disco, manifiesto
  `SHA256SUMS`, coherencia de tamaños y EDC de cada sector Mode 1.
- Informe `INFORME_PRESERVACION.md` con los estados oficiales y sin promesas
  de «copia perfecta».
- Interfaz de línea de órdenes `discarium-cli` (`list`, `probe`, `image`,
  `verify`, `fixture`).
- Fuente simulada y generador de imágenes sintéticas para pruebas y para probar
  la interfaz sin hardware.
- Documentación, licencia GPL v3, CI de GitHub Actions y pruebas unitarias y de
  integración.

### Corregido tras la validación con lector físico real (30/12/2026)

- `CDROM_DRIVE_STATUS` devuelve el estado como valor de retorno del ioctl; el
  backend lo leía de un puntero que el núcleo no rellena, por lo que el lector
  aparecía siempre como «No preparada» y se intentaba `READ TOC` como respaldo.
- `SG_IO` consideraba fallo cualquier residuo positivo (normal en respuestas de
  longitud variable como `READ TOC`) y `driver_status` con el bit
  `DRIVER_SENSE` como error de comunicación. Ahora el éxito se decide por
  `status`, `host_status` y `driver_status & ~DRIVER_SENSE`, y el residuo solo
  indica cuántos bytes son válidos.
- El análisis del TOC truncaba la lista de pistas al no tener en cuenta que
  «TOC Data Length» cuenta los bytes posteriores a los dos primeros; las
  sesiones del formato 1 se cuentan por descriptores.
- Las peticiones de lectura que superan `max_sectors_kb` del dispositivo se
  dividen en varias órdenes `SG_IO` (el núcleo rechaza las mayores con `EIO`).

### Añadido tras la validación con lector físico real (30/12/2026)

- Estado de unidad «Medio desconocido» y clasificación de fallos en cuatro
  categorías (lector vacío, aún no preparado, medio desconocido, error de
  comunicación) con mensajes que incluyen `status`, `host_status`,
  `driver_status`, `resid`, duración y sentido SCSI.
- Sonda por SCSI con `TEST UNIT READY` y `READ TOC` cuando
  `CDROM_DRIVE_STATUS` no está disponible o devuelve un valor no estándar.
- «Modo bloque» para zonas dañadas extensas: bloques de 48 sectores con un
  intento; si fallan también por su último sector se retienen (hasta tres
  bloques) hasta saber si la lectura vuelve a funcionar. Al recuperarse se
  sondean los retenidos de más nuevo a más antiguo y los que ahora se leen se
  refinan sector a sector; el resto se marcan sin individualizar. Evita
  campañas de reintentos de decenas de horas con lectores cuyo firmware tarda
  ~7-10 s por orden fallida y evita marcar como ilegibles sectores legibles del
  borde cuando el lector da fallos transitorios.
- `probe` de la CLI muestra bloque lógico y modo de sector; las sesiones se
  imprimen sin `Option`.

### Identidad visual y preparación editorial (30/12/2026)

- Logotipo original: letra D con el cubo de un disco óptico en el contador;
  dos propuestas documentadas en `assets/brand/` (B elegida, A alternativa)
  con SVG originales, logotipos horizontal claro/oscuro/monocromo, símbolo,
  iconos PNG 16–512, imagen de presentación 1280×640 y lámina comparativa.
- Iconos de la aplicación y de ventana actualizados (`assets/` y
  `src/ui/icon.rs`), con pruebas de color y transparencia.
- Capturas regeneradas con la nueva identidad y datos exclusivamente
  sintéticos; README reescrito con logotipo, capturas, formatos, compatibilidad,
  instalación, guía rápida, ejemplos de CLI, validación y hoja de ruta.
- Licencia unificada en `GPL-3.0-only` (Cargo.toml, metadatos del informe y
  documentación); texto oficial de GPL v3 sin cambios en `LICENSE`.
- Sesiones desconocidas: se rechazan en lugar de asumir monosesión.
- Manifiestos: los metadatos nuevos exigen la entrada `metadata.json` en
  `SHA256SUMS`; los manifiestos históricos de cinco entradas siguen
  verificando.
- Notas de publicación de la versión 0.1.0 y paquete local de distribución
  para GNU/Linux x86-64 con manifiesto SHA-256.

### Revisión previa a la publicación (30/12/2026)

- `disco.toc`: pista `MODE1_RAW` (la imagen tiene 2352 B/sector; en cdrdao
  `MODE1` son 2048 B) y longitud de `DATAFILE` en bloques `MM:SS:FF` sin el
  desplazamiento de 150 del MSF absoluto (antes se sumaban 150 sectores).
  Validado con `cdrdao toc-info`, `cdrdao toc-size` y `cue2toc`.
- Multisesión: el número de sesiones se toma de los campos First/Last Complete
  Session del encabezado de READ TOC formato 1 (con respaldo en los
  descriptores); pruebas con respuestas sintéticas de 2 y 3 sesiones.
- Mapa de sectores: nuevo estado `ilegible_bloque` para los sectores no
  recuperados mediante lecturas por bloques, distinto de `ilegible` (fallo
  confirmado individualmente); `cobertura.unreadable_in_block` en los metadatos
  y desglose en el informe.
- Perfiles: las clasificaciones de protección (anillo FX, SafeDisc) pasan a
  confianza «probable»; solo el perfil convencional puede ser «identificada».
- `SHA256SUMS` cubre ahora también `metadata.json` (seis entradas, las mismas
  seis sumas que enumera el informe) y la comprobación del manifiesto exige
  cobertura completa de los archivos esenciales.

### Preparación de la publicación oficial (30/12/2026)

- Identidad visual definitiva: propuesta B (D en contorno sobre baldosa
  degradada azul, con el cubo del disco) integrada en cabecera, icono de
  ventana, iconos de escritorio, lanzador `.desktop`, README, portadas y
  paquetes. Dos portadas: general sin versión (`github-1280x640.png`) y de la
  versión 0.1.0 (`github-1280x640-v0.1.0.png`). Lámina comparativa actualizada
  con la propuesta B como elegida.
- Icono de ventana verificado en la decoración real de KDE Plasma 6 con
  Wayland, donde el icono procede del lanzador y del tema de iconos.
- Retoques de interfaz: márgenes exteriores de 18 px, más aire entre tarjetas,
  panel interior de 16 px, etiquetas del selector de tema traducidas, nota
  explícita de relleno sintético en las preservaciones parciales y desglose de
  ilegibles en el resultado (total, comprobados individualmente y marcados por
  bloques).
- La cancelación durante la lectura pasa a una barra inferior fija con el
  botón siempre accesible, también en ventana mínima (680×520) y al 150 %.
- Capturas definitivas regeneradas con el binario de publicación: seis
  sintéticas a 1000×860, formato no soportado, ejecución real en KDE Plasma
  Wayland y escalado del 150 %.
- Guía de construcción y prueba de paquetes en Ubuntu 22.04 LTS (Rust 1.101.0,
  glibc 2.35 para la GUI y 2.34 para la CLI); `packaging/build-package.sh`
  genera el paquete, `SHA256SUMS` y la suma externa `.sha256`.
- Integración continua con permisos mínimos: comprobación en Ubuntu 24.04 y
  publicación del paquete en cada etiqueta `v*` desde Ubuntu 22.04.
- Documentación: README con estructura pública y distintivos reales,
  `CONTRIBUTING.md`, `SECURITY.md` y plantillas de incidencia en español para
  errores, mejoras, y nuevos formatos o lectores.
- Notas de publicación definitivas en `docs/NOTAS_PUBLICACION_0.1.0.md`.
