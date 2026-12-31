# Changelog

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y
el proyecto usa [Versionado Semántico](https://semver.org/lang/es/).

## [0.1.1] — 2026-12-31

Versión de mantenimiento centrada en la presentación pública, la coherencia de
la documentación y la corrección de defectos menores. No añade funciones
nuevas ni cambia el comportamiento de preservación.

### Corregido

- `discarium-cli fixture` rechaza ahora una imagen de destino existente en
  lugar de sobrescribirla (`create_new` / `O_CREAT|O_EXCL`), con una prueba de
  regresión que comprueba el código de salida y que el archivo previo queda
  intacto.
- `rust-version` pasa a 1.95, el mínimo real de las dependencias fijadas
  (`egui`/`eframe` 0.38). La versión comprobada de compilación es 1.101.0.
- Documentación corregida: idiomas realmente disponibles (la CLI y el informe
  están en español; la interfaz gráfica en español e inglés), ejemplos de la
  CLI con creación previa de la carpeta de destino, verificación de la suma
  externa antes de extraer el paquete y separación entre instalación desde
  binarios y compilación desde el código fuente.
- Eliminadas de la documentación pública las cifras y nombres de discos de
  discos de pruebas internas; los ejemplos y tablas usan descripciones sintéticas.
- Corregidas erratas y el estilo de las plantillas de incidencias (tuteo,
  «prensado»).

### Cambiado

- README reorganizado desde cero, más breve, con enlace de descarga visible
  antes de las capturas, tres capturas representativas en la portada y una
  galería organizada en `docs/capturas/`.
- Recursos gráficos públicos reducidos a la identidad definitiva: se retiran la
  propuesta descartada y la lámina de comparación; el generador
  `assets/brand/generar_activos.py` produce directamente los recursos oficiales
  y las portadas de versión indicadas con `--version`.
- Notas de publicación de 0.1.0 reescritas con formato de anuncio para la
  comunidad; se añaden las notas de 0.1.1 y la portada de esta versión.
- Flujo de publicación (`.github/workflows/release.yml`): comprueba que el
  commit etiquetado coincide con la etiqueta y con la versión de `Cargo.toml`,
  exige notas de publicación en español, valida el paquete antes de publicarlo,
  rechaza Release o etiqueta ya existentes y usa como referencia temporal
  reproducible la fecha del commit etiquetado.
- `AVISOS_TERCEROS.md` con la relación de dependencias, sus licencias y los
  textos aplicables; se incluye en el paquete distribuible.

### Añadido

- Portada de la versión 0.1.1 y recurso de generación mediante
  `--version 0.1.1`.

## [0.1.0] — 2026-12-30

Primera versión pública de Discarium, herramienta local para la preservación
digital de CD-ROM y DVD-ROM originales desde GNU/Linux.

### Añadido

- Aplicación gráfica en Rust con egui/eframe: selector de unidad con
  actualización, información del medio, elección de carpeta de destino, barra
  de progreso con velocidad y tiempo restante, barra inferior fija con
  cancelación, resultado final, apertura de carpeta e informe y detalles
  técnicos desplegables. Modo claro y oscuro; interfaz en español e inglés.
- Backend GNU/Linux aislado: detección de unidades ópticas por sysfs y lectura
  mediante `SG_IO` (`READ CD` para CD crudos de 2352 bytes y `READ(10)` para
  DVD), con división de transferencias según `max_sectors_kb` y diagnóstico
  detallado de estados y errores SCSI.
- Motor de preservación en solo lectura con bloques de lectura, reintentos
  acotados, lectura sector a sector de respaldo, modo bloque para zonas dañadas
  extensas, cancelación segura y tratamiento de la retirada del soporte.
- Detección de medio y rechazo explícito de formatos no soportados (CD-DA,
  modo mixto, multisesión, CD-ROM Mode 2 / CD-XA, Blu-ray y HD DVD, y número
  de sesiones desconocido).
- Expediente verificable: `disco.bin`, `disco.iso`, `disco.cue`, `disco.toc`,
  `sectores.csv`, `metadata.json`, `SHA256SUMS` (incluido `metadata.json`) e
  `INFORME_PRESERVACION.md`, con relleno sintético documentado y sin
  sobrescritura de carpetas ni archivos.
- Mapa de sectores con estados `recuperado`, `ilegible`, `ilegible_bloque`,
  `no_verificable` y `no_examinado`.
- Perfiles de diagnóstico: convencional (identificado), anillo FX y SafeDisc
  (siempre probables) y genérico.
- Verificación posterior con `discarium-cli verify`: recálculo de tamaños,
  SHA-256 y EDC, comprobación del manifiesto y compatibilidad con manifiestos
  históricos de cinco entradas.
- Interfaz de línea de órdenes `discarium-cli` (`list`, `probe`, `image`,
  `verify`, `fixture`) y fuente simulada con generador de imágenes sintéticas.
- Integración continua en GitHub Actions, paquete reproducible para GNU/Linux
  x86-64, licencia GPL-3.0-only y documentación técnica y de uso.
