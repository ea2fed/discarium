# Seguridad

Discarium es una herramienta local de preservación de soportes ópticos. No
utiliza servicios en red, no envía datos a terceros y no dispone de telemetría.

## Principios de seguridad del diseño

- La unidad óptica se abre en modo de solo lectura; nunca se envían órdenes de
  escritura al medio.
- Las carpetas y archivos de preservación se crean siempre nuevos
  (`create_new` / `O_EXCL`): la aplicación nunca sobrescribe datos existentes.
  El comando `discarium-cli fixture` también rechaza un archivo de destino que
  ya exista.
- Los destinos en `/dev`, `/proc`, `/sys` y `/run` se rechazan.
- Las etiquetas de disco se sanean antes de usarse como nombre de carpeta.
- No se ejecuta contenido del disco ni se descargan archivos.
- No se necesita privilegio de root; el usuario solo requiere permiso de lectura
  sobre el dispositivo `/dev/sr*`.

## Comunicar una vulnerabilidad

Si detectas un problema de seguridad (por ejemplo, una escritura no prevista, un
recorrido de rutas en etiquetas de disco o un fallo de validación de destino),
no abras una incidencia pública con los detalles. Usa el aviso privado de
GitHub:

https://github.com/ea2fed/discarium/security/advisories/new

Indica la versión afectada, la forma de reproducirlo, el impacto observado o
potencial y, si la tienes, una propuesta de corrección. Los informes se revisan
antes de publicar la corrección.

## Versiones asistidas

Las versiones 0.1.x reciben correcciones de seguridad. Las versiones anteriores
no están soportadas.
