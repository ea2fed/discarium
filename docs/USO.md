# Guía de uso

## Interfaz gráfica

Al abrir Discarium se detectan las unidades ópticas del sistema. La ventana se
organiza en tarjetas y la información técnica queda en una sección desplegable.

### 1. Unidad óptica

- El selector muestra «Modelo — dispositivo». Solo aparecen unidades ópticas
  (`/dev/srN` con tipo SCSI 5); nunca discos duros, NVMe ni memorias USB.
- **Actualizar** vuelve a enumerar las unidades (útil tras conectar un lector
  USB).
- Las etiquetas de estado son **Lista**, **Sin disco**, **Bandeja abierta**,
  **No preparada**, **Medio desconocido**, **Sin permisos** y **No disponible**.
  Bajo la etiqueta se muestra, cuando existe, el detalle técnico: por ejemplo,
  «la unidad está arrancando o asimilando un cambio de medio» o «error de
  comunicación con la unidad: …» con los campos `status`, `host_status`,
  `driver_status`, `resid` y la información sense.
- La detección usa primero `CDROM_DRIVE_STATUS` (sin tráfico SCSI) y, si el
  núcleo no lo admite o devuelve un valor no estándar, pregunta a la unidad con
  `TEST UNIT READY` y `READ TOC`. Así distingue lector vacío, lector aún no
  preparado, medio desconocido y error de comunicación.

### 2. Disco detectado

Muestra la etiqueta de volumen y el tipo (CD-ROM o DVD-ROM), la capacidad y el
número de sectores, las pistas y sesiones, el formato de sectores y el sistema
de archivos. Si el medio no se puede preservar en esta versión, aparece un aviso
ámbar **Formato no soportado** con el motivo y el botón de inicio se desactiva.

### 3. Carpeta de destino

Escribe una ruta o usa **Elegir carpeta…**. La interfaz valida la carpeta,
muestra el espacio necesario y disponible y qué carpeta se va a crear
(`ETIQUETA` o `ETIQUETA-2`, `ETIQUETA-3`… si ya existen). Nunca sobrescribe
nada.

### 4. Iniciar digitalización

- La barra de progreso solo muestra porcentaje cuando se conoce el total de
  sectores; la velocidad y el tiempo restante aparecen cuando hay medición
  suficiente (más de 1,5 s de lectura).
- **Cancelar** está en la barra inferior fija, siempre visible durante la
  lectura, y detiene el trabajo de forma segura. El resultado queda marcado
  como «Operación cancelada» y los sectores no leídos como «no examinados».

### 5. Resultado

La etiqueta de estado indica uno de los estados oficiales:

| Estado | Significado |
|---|---|
| Preservación completada | Todos los sectores se leyeron y verificaron |
| Preservación parcial con errores documentados | La imagen ocupa el tamaño completo, con huecos o sectores no verificables documentados |
| Operación cancelada | Resultado parcial por cancelación del usuario |
| Error de preservación | Interrupción técnica (por ejemplo, retirada del soporte) |
| Formato no soportado | El medio no se puede preservar en esta versión |

Los botones **Abrir carpeta** y **Abrir informe** lanzan el gestor de archivos
y el visor de Markdown del escritorio (`xdg-open`).

### 6. Detalles técnicos y registro

Sección desplegable con las evidencias del perfil, la clasificación de
anomalías y el registro del trabajo. Puedes revisarla en cualquier momento.

## Archivos generados

| Archivo | Contenido |
|---|---|
| `disco.bin` | Imagen cruda de 2352 B/sector (solo CD). Los sectores ilegibles se rellenan con ceros |
| `disco.iso` | Imagen lógica ISO 9660 de 2048 B/sector (datos de usuario de cada Mode 1, hasta el espacio declarado en el PVD) |
| `disco.cue` | Descriptor CUE de una pista `MODE1/2352` |
| `disco.toc` | Descriptor TOC para cdrdao: pista `MODE1_RAW` (2352 B/sector) con la longitud en bloques (`MM:SS:FF`, sin el desplazamiento de 150 del MSF absoluto) |
| `sectores.csv` | Intervalos con estado homogéneo: `lsn_inicio,lsn_fin,sectores,msf_inicio,estado,edc,intentos,error` |
| `SHA256SUMS` | Hashes de las imágenes, descriptores, mapa de sectores y `metadata.json` (`sha256sum -c SHA256SUMS`) |
| `metadata.json` | Esquema `discarium.metadata/1`: aplicación, trabajo, unidad, medio, perfil, cobertura, política, relleno sintético, archivos, verificación y limitaciones |
| `INFORME_PRESERVACION.md` | Informe legible con los resultados y las evidencias del trabajo |

Estados del mapa de sectores (`sectores.csv`):

- `recuperado`: leído y verificado (EDC válido en CD).
- `ilegible`: el lector no entregó datos al leer ese sector individualmente
  (fallo confirmado); se rellena con ceros sintéticos.
- `ilegible_bloque`: no recuperado al leer por bloques dentro de una zona
  dañada extensa; el sector no se individualizó (los dos extremos del bloque de
  48 sectores sí se comprobaron) y se rellena con ceros sintéticos. En una banda
  dañada extensa el motor pasa a «modo bloque» (bloques de 48 sectores con un
  único intento): si falla el bloque y su último sector, se marcan todos sus
  sectores como «ilegible sin individualizar (extremos comprobados)». Los
  bordes de la banda se siguen refinando sector a sector.
- `no_verificable`: se obtuvieron bytes, pero el control de integridad no es
  válido (EDC inválido, sincronismo ausente o MSF incoherente).
- `no_examinado`: no se llegó a leer (cancelación o interrupción).

## Línea de órdenes

La CLI muestra sus mensajes en español. El comando `image --out CARPETA` exige
que la carpeta de destino ya exista; el comando crea dentro una carpeta nueva
por disco y nunca sobrescribe.

```bash
mkdir -p ~/Discarium
discarium-cli list
discarium-cli probe  --device /dev/sr0
discarium-cli image  --device /dev/sr0 --out ~/Discarium [--chunk 16] [--retries 2] [--sector-retries 3]
discarium-cli verify ~/Discarium/ETIQUETA
discarium-cli fixture --out /tmp/demo.bin --sectors 3000 --label DEMO [--mode2]
```

`fixture` crea una imagen de CD sintética y rechaza un archivo de destino que
ya exista. Las opciones de simulación son `--simulate-image IMAGEN` y
`--simulate-errors "12,40-45"`. Por variables de entorno, la aplicación gráfica
acepta `DISCARIUM_SIMULATE_IMAGE`, `DISCARIUM_SIMULATE_ERRORS` y
`DISCARIUM_DESTINATION`; la carpeta indicada en `DISCARIUM_DESTINATION` debe
existir.

## Verificación manual rápida

```bash
cd ~/Discarium/ETIQUETA
sha256sum -c SHA256SUMS
discarium-cli verify .
```

`verify` recalcula los hashes desde disco, comprueba el manifiesto y vuelve a
pasar el EDC por la imagen cruda contrastándolo con el mapa de sectores.
