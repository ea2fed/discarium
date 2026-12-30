# Seguridad

Discarium es una herramienta local de preservación de soportes ópticos. No
utiliza servicios en red, no envía datos a terceros y no dispone de telemetría.

## Principios de seguridad del diseño

- La unidad óptica se abre en modo de solo lectura; nunca se envían órdenes de
  escritura al medio.
- Las carpetas de preservación se crean siempre nuevas (`create_new` / `O_EXCL`):
  la aplicación nunca sobrescribe archivos existentes.
- Los destinos en `/dev`, `/proc`, `/sys` y `/run` se rechazan.
- Las etiquetas de disco se sanean antes de usarse como nombre de carpeta.
- No se ejecuta contenido del disco ni se descargan archivos.
- No se necesita privilegio de root; el usuario solo requiere permiso de lectura
  sobre el dispositivo `/dev/sr*`.

## Cómo informar de una vulnerabilidad

Si detecta un problema de seguridad (por ejemplo, una escritura no prevista, un
recorrido de rutas en etiquetas de disco o un fallo de validación de destino),
no abra una incidencia pública con los detalles. Utilice el aviso privado de
seguridad del repositorio de GitHub («Report a vulnerability» en la pestaña
Security) indicando:

- Versión afectada y forma de reproducirlo.
- Impacto observado o potencial.
- Propuesta de corrección, si la tiene.

Los informes se revisarán antes de publicar la corrección. Las versiones
publicadas son la 0.1.0 y posteriores; no se mantienen versiones anteriores a
la 0.1.0.
