# Discarium 0.1.0 — Primera versión pública

![Portada de Discarium 0.1.0](https://raw.githubusercontent.com/ea2fed/discarium/95baf465fa57939bebee1577955ce69ee55fe9dd/assets/brand/github-1280x640-v0.1.0.png)

Discarium es una herramienta libre, escrita en Rust, para la preservación
digital local de CD-ROM y DVD-ROM originales desde GNU/Linux. Lee en modo de
solo lectura, documenta con precisión los sectores que no puede recuperar,
genera imágenes crudas y lógicas y entrega un expediente verificable. No
modifica ejecutables ni elude protecciones.

## Qué incluye

- **Aplicación gráfica** (egui/eframe) y **línea de órdenes**
  (`discarium-cli`). La interfaz gráfica está en español e inglés, con modo
  claro y oscuro; la CLI está en español.
- **Lectura óptica real** mediante `SG_IO`: `READ CD (0xBE)` para CD con
  sectores crudos de 2352 bytes y `READ(10)` para DVD; transferencias divididas
  según `max_sectors_kb` y diagnóstico detallado de estados y errores SCSI.
- **Formatos**: CD-ROM de datos Mode 1 y DVD-ROM de datos (ISO 9660 y Joliet).
  Se rechazan de forma explícita audio CD-DA, modo mixto, multisesión, CD-ROM
  Mode 2 / CD-XA, Blu-ray y HD DVD, y los discos cuyo número de sesiones no se
  puede determinar.
- **Expediente verificable**: `disco.bin`, `disco.iso`, `disco.cue`,
  `disco.toc`, `sectores.csv`, `metadata.json`, `SHA256SUMS` (seis entradas,
  incluido `metadata.json`) e `INFORME_PRESERVACION.md`. Nunca sobrescribe
  carpetas existentes y rechaza destinos del sistema.
- **Mapa de sectores**: `recuperado`, `ilegible` (fallo confirmado sector a
  sector), `ilegible_bloque` (no recuperado en bloque en una zona extensa),
  `no_verificable` y `no_examinado`, con modo bloque y retención de bordes.
- **Perfiles**: convencional, anillo FX, SafeDisc y genérico. Las
  clasificaciones de protección son siempre probables; solo el convencional
  (sin anomalías) es «identificado».
- **Verificación posterior**: tamaños, SHA-256 recalculados, EDC de cada sector
  Mode 1 y manifiesto; detecta alteraciones y ausencias de la entrada de
  `metadata.json` en los manifiestos nuevos y acepta los históricos de cinco
  entradas.

## Descarga

- `discarium-0.1.0-linux-x86_64.tar.gz`: paquete para GNU/Linux x86-64 (sin
  AVX2).
- `discarium-0.1.0-linux-x86_64.tar.gz.sha256`: suma SHA-256 externa.

Comprueba la suma antes de extraer el paquete:

```bash
sha256sum -c discarium-0.1.0-linux-x86_64.tar.gz.sha256
tar -xzf discarium-0.1.0-linux-x86_64.tar.gz
cd discarium-0.1.0-linux-x86_64
sha256sum -c SHA256SUMS
```

La instalación completa, las dependencias y la compilación desde el código
fuente están en el [README](https://github.com/ea2fed/discarium#instalación).

## Compatibilidad

- Binarios para **GNU/Linux x86-64** compilados en Ubuntu 22.04 LTS con Rust
  1.101.0. La aplicación gráfica requiere glibc 2.35 o posterior y la CLI glibc
  2.34 o posterior.
- Comprobado en contenedores limpios de Ubuntu 22.04, Ubuntu 24.04 y Debian 12
  (arranque de la interfaz y CLI), y en CachyOS (Arch) durante el desarrollo.
- No se declara compatibilidad con Windows ni macOS.
- Validación física: lector TSSTcorp CDDVDW SE-208GB por USB. DVD-ROM, CD-ROM
  prensados sin errores y otros lectores se han probado mediante simulación, no
  con hardware físico.

## Limitaciones conocidas

- No se comprueba ECC (solo EDC en sectores Mode 1).
- No se leen audio CD-DA, modo mixto, multisesión, CD-XA, Blu-ray ni HD DVD.
- Los sectores que no pueden leerse no se recuperan: el resultado queda como
  preservación parcial con errores documentados y relleno sintético a cero.
- Los perfiles de protección son clasificaciones probables.
- Las imágenes obtenidas no garantizan el funcionamiento de juegos ni sustituyen
  mecanismos originales de autenticación; Discarium no genera parches ni
  modifica ejecutables.

## Documentación y errores

- [README](https://github.com/ea2fed/discarium/blob/main/README.md)
- [Guía de uso](https://github.com/ea2fed/discarium/blob/main/docs/USO.md)
- [Limitaciones conocidas](https://github.com/ea2fed/discarium/blob/main/docs/LIMITACIONES.md)
- [Pruebas](https://github.com/ea2fed/discarium/blob/main/docs/PRUEBAS.md)

Para informar de errores o de experiencias con otros formatos y lectores, usa
las [plantillas de incidencias](https://github.com/ea2fed/discarium/issues). No
adjuntes contenido protegido, fotografías personales, números de serie ni rutas
privadas. Para vulnerabilidades, consulta
[SECURITY.md](https://github.com/ea2fed/discarium/blob/main/SECURITY.md).
