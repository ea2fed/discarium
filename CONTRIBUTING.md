# Participación en Discarium

Gracias por su interés en mejorar Discarium. El proyecto se desarrolla en
español de España y se distribuye bajo GPL-3.0-only.

## Cómo informar de problemas o proponer mejoras

Utilice las plantillas de la pestaña **Issues** del repositorio:

- **Error en la aplicación**: fallos reproducibles de lectura, interfaz,
  generación del expediente o verificación.
- **Nuevo formato o lector**: experiencias con modelos de lector, DVD-ROM,
  formatos ópticos no soportados todavía o comportamientos de firmware.

Antes de abrir una incidencia, compruebe que no exista una ya abierta. Incluya
siempre que sea posible:

- Versión de Discarium (`discarium-cli --help` muestra la versión) y
  distribución de GNU/Linux, versión del núcleo y modelo exacto del lector.
- Pasos para reproducir el problema y resultado esperado frente al obtenido.
- Mensajes de error o del registro del sistema relativos al lector
  (`journalctl -k`, `dmesg`).
- Si es un problema con un disco concreto: tipo de soporte, número de sectores,
  modo de sector y zona afectada. **No adjunte contenido protegido ni datos
  personales del disco**; basta con el mapa de sectores y los mensajes de error.

No publique números de serie del lector, rutas personales ni imágenes de
contenido con derechos de autor.

## Cómo contribuir con cambios

1. Abra una incidencia para comentar el cambio antes de dedicar tiempo a un
   parche grande.
2. Cree una rama desde `main` y mantenga los cambios centrados en un asunto.
3. Respete el estilo del código: `cargo fmt --all -- --check`, Clippy con
   `cargo clippy --all-targets --locked -- -D warnings` y todas las pruebas con
   `cargo test --locked`.
4. Añada o actualice pruebas para los cambios de comportamiento. Las pruebas
   públicas deben usar fixtures sintéticos: no incluyan imágenes de discos
   reales ni datos personales.
5. Escriba documentación y mensajes en español de España; la interfaz mantiene
   también inglés.
6. Envíe una solicitud de fusión (pull request) describiendo el cambio y cómo
   se ha comprobado.

## Licencia de las contribuciones

Al enviar una contribución, acepta que se publique bajo los términos de
GPL-3.0-only, la misma licencia del proyecto.
