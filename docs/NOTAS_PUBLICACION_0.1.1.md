# Discarium 0.1.1 — Versión de mantenimiento

![Portada de Discarium 0.1.1](https://raw.githubusercontent.com/ea2fed/discarium/v0.1.1/assets/brand/github-1280x640-v0.1.1.png)

Discarium 0.1.1 es una versión de mantenimiento. No añade funciones nuevas ni
cambia el formato de los expedientes de preservación: reúne correcciones de
presentación y de documentación, un arreglo de seguridad en la CLI y mejoras en
el procedimiento de publicación.

## Cambios principales

- `discarium-cli fixture` **rechaza** ahora una imagen de destino existente en
  lugar de sobrescribirla, con una prueba de regresión incluida.
- Documentación revisada y unificada: README más breve con enlace de descarga
  visible, guía de uso con ejemplos comprobados (creación previa de la carpeta
  de destino, verificación de la suma externa antes de extraer y separación
  entre paquete binario y compilación), y límites e idiomas descritos con
  precisión (interfaz gráfica en español e inglés; CLI e informe en español).
- Recursos gráficos públicos reducidos a la identidad oficial, con generador de
  recursos y portadas de versión; galería de capturas organizada en
  `docs/capturas/`.
- Requisito mínimo de Rust actualizado a 1.95, de acuerdo con las dependencias
  fijadas de `egui`/`eframe` 0.38.
- `AVISOS_TERCEROS.md` incluido en el repositorio y en el paquete con las
  licencias de las dependencias.
- Flujo de publicación automatizado que comprueba la etiqueta frente a
  `Cargo.toml`, valida el paquete antes de publicarlo y no sobrescribe
  versiones ni activos existentes.

## Descarga

- `discarium-0.1.1-linux-x86_64.tar.gz`: paquete para GNU/Linux x86-64 (sin
  AVX2).
- `discarium-0.1.1-linux-x86_64.tar.gz.sha256`: suma SHA-256 externa.

Comprueba la suma antes de extraerlo:

```bash
sha256sum -c discarium-0.1.1-linux-x86_64.tar.gz.sha256
tar -xzf discarium-0.1.1-linux-x86_64.tar.gz
cd discarium-0.1.1-linux-x86_64
sha256sum -c SHA256SUMS
```

La instalación completa, las dependencias y la compilación desde el código
fuente están en el [README](https://github.com/ea2fed/discarium#instalación).
La versión 0.1.0 y sus archivos siguen disponibles en
[su publicación](https://github.com/ea2fed/discarium/releases/tag/v0.1.0).

## Compatibilidad

- Binarios para **GNU/Linux x86-64** compilados en Ubuntu 22.04 LTS con Rust
  1.101.0. La aplicación gráfica requiere glibc 2.35 o posterior y la CLI glibc
  2.34 o posterior.
- Comprobado en contenedores limpios de Ubuntu 22.04, Ubuntu 24.04 y Debian 12
  (arranque de la interfaz y CLI), y en CachyOS (Arch) durante el desarrollo.
- No se declara compatibilidad con Windows ni macOS.

## Limitaciones conocidas

Las mismas que en 0.1.0: no se comprueba ECC (solo EDC en sectores Mode 1); no
se leen audio CD-DA, modo mixto, multisesión, CD-XA, Blu-ray ni HD DVD; los
sectores que no pueden leerse no se recuperan y quedan documentados como
preservación parcial con relleno sintético a cero; los perfiles de protección
son clasificaciones probables; y las imágenes no garantizan el funcionamiento de
juegos ni sustituyen mecanismos originales de autenticación. La validación
física con DVD-ROM de datos, CD-ROM prensados sin errores y otros modelos de
lector continúa pendiente.

## Documentación y errores

- [README](https://github.com/ea2fed/discarium/blob/main/README.md)
- [Guía de uso](https://github.com/ea2fed/discarium/blob/main/docs/USO.md)
- [Limitaciones conocidas](https://github.com/ea2fed/discarium/blob/main/docs/LIMITACIONES.md)
- [Pruebas](https://github.com/ea2fed/discarium/blob/main/docs/PRUEBAS.md)
- [Registro de cambios](https://github.com/ea2fed/discarium/blob/main/CHANGELOG.md)

Para informar de errores o de experiencias con otros formatos y lectores, usa
las [plantillas de incidencias](https://github.com/ea2fed/discarium/issues). No
adjuntes contenido protegido, fotografías personales, números de serie ni rutas
privadas. Para vulnerabilidades, consulta
[SECURITY.md](https://github.com/ea2fed/discarium/blob/main/SECURITY.md).
