# Participar en Discarium

Gracias por tu interés en mejorar Discarium. El proyecto se desarrolla en
español de España y se distribuye bajo GPL-3.0-only.

## Informar de problemas o proponer mejoras

Usa las plantillas de la pestaña **Issues** del repositorio:

- **Error en la aplicación**: fallos reproducibles de lectura, interfaz,
  generación del expediente o verificación.
- **Nuevo formato o lector**: experiencias con otros modelos de lector, DVD-ROM,
  formatos ópticos no soportados o comportamientos de firmware.
- **Propuesta de mejora**: cambios concretos de funcionalidad o interfaz.

Antes de abrir una incidencia, comprueba que no exista ya una abierta. Incluye:

- Versión de Discarium (`discarium-cli --help` muestra la versión), distribución
  de GNU/Linux, versión del núcleo y modelo exacto del lector.
- Pasos para reproducir el problema y diferencia entre el resultado esperado y
  el obtenido.
- Mensajes de error o del registro del sistema relativos al lector
  (`journalctl -k`, `dmesg`).
- Si el problema depende de un disco concreto: tipo de soporte, número de
  sectores, modo de sector y zona afectada. **No adjuntes contenido protegido
  ni datos personales del disco**; basta con el mapa de sectores y los mensajes
  de error.

No publiques números de serie del lector, rutas personales ni imágenes de
contenido con derechos de autor.

## Enviar cambios

1. Abre una incidencia para comentar el cambio antes de dedicar tiempo a un
   parche grande.
2. Crea una rama desde `main` y mantén cada cambio centrado en un asunto.
3. Respeta el estilo del código y ejecuta:

   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets --locked -- -D warnings
   cargo test --locked
   cargo build --release --locked
   ```

4. Añade o actualiza pruebas para los cambios de comportamiento. Las pruebas
   públicas deben usar fixtures sintéticos: no incluyas imágenes de discos
   reales ni datos personales.
5. Escribe documentación y mensajes nuevos en español de España. La interfaz
   gráfica mantiene también inglés; la línea de órdenes está en español.
6. Envía una solicitud de fusión (pull request) describiendo el cambio y cómo
   lo has comprobado.

## Licencia de las aportaciones

Al enviar una contribución aceptas que se publique bajo los términos de
GPL-3.0-only, la misma licencia del proyecto.
