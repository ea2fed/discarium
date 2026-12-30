# Limitaciones conocidas de Discarium 0.1.0

## Formatos

- **Solo datos**: CD-ROM Mode 1 y DVD-ROM (imagen lógica de 2048 B/sector).
- **No soportados** (la interfaz lo indica y el botón de inicio se desactiva):
  CD de audio (CD-DA), modo mixto, discos multisesión, CD-ROM Mode 2 / CD-XA,
  Blu-ray y HD DVD. Un número de sesiones desconocido tampoco se acepta: no se
  asume que el disco sea de una sola sesión.
- Un CD-ROM con pistas de datos en **Mode 2 Form 1** no se convierte a ISO
  (se rechaza en la detección).
- Para DVD se genera únicamente la imagen lógica de 2048 bytes por sector: no
  se conservan cabeceras, EDC ni ECC del DVD.
- No se leen subcanales (Q/R-W), ni pistas de audio, ni datos ATIP/PMA.

## Verificación

- **EDC sí, ECC no**: se comprueba el CRC EDC de cada sector Mode 1 (cubre
  sincronismo, cabecera y 2048 bytes de datos). Los bytes de ECC (2076–2351) no
  se comprueban; un byte de ECC alterado no se detectaría por EDC. En los
  proyectos anteriores se observó ese fenómeno en 7 de 337.795 sectores de un
  lector concreto, lo que confirma que hace falta una segunda lectura o una
  verificación ECC completa.
- **Una sola pasada**: no hay segunda lectura de contraste ni arbitraje por
  mayoría. Está previsto para versiones posteriores.
- No se implementa la **reanudación** de trabajos interrumpidos: una
  cancelación o un fallo dejan una carpeta parcial identificada como tal, que
  no se puede continuar.
- La comprobación de coherencia de la ISO se limita a tamaño y a que los
  archivos esperados existan; no se valida el árbol ISO 9660 completo.

## Lectura y hardware

- El backend GNU/Linux está validado con un lector físico real (TSSTcorp
  CDDVDW SE-208GB por USB): detección, `READ TOC`, `READ CD` crudo, `MEDIUM
  ERROR` y una banda dañada extensa. No se ha probado con otros modelos de
  lector ni con un DVD físico.
- El comportamiento con **errores recuperados con datos transferidos** (sectores
  débiles que el lector entrega con LEC incorrecto) se marca como «no
  verificable»; no se intenta reconstruir su contenido con ECC.
- No se cambia la velocidad de lectura ni se envían órdenes de recuperación
  específicas (`READ CD` con reintentos propios).
- Los reintentos por bloque y por sector son fijos en la interfaz (2 y 3
  intentos, 40 ms de pausa; ajustables en la CLI). El coste real depende del
  firmware del lector: en el TSSTcorp SE-208GB cada orden `READ CD` que choca
  con un sector de la banda dañada tarda entre 7 y 10 s, de modo que reintentar
  cada sector cinco veces llevaría decenas de horas en una banda de miles de
  sectores.
- **Perfiles de protección siempre «probables»**: la detección de anillo FX o
  SafeDisc se basa en la geometría del mapa y en nombres de archivo; describe
  compatibilidad con esa familia, pero no demuestra el mecanismo ni su origen.
  Solo el perfil convencional (sin anomalías) es «identificada».
- **Modo bloque para zonas dañadas extensas**: cuando un bloque refinado tiene
  al menos 3/4 de sectores ilegibles, Discarium pasa a leer en bloques de 48
  sectores con un intento. Si el bloque falla y su último sector también, el
  bloque se **retiene** (hasta tres bloques) sin escribirlo todavía; cuando la
  lectura vuelve a funcionar se sondean los retenidos de más nuevo a más antiguo
  y los que ahora se leen se refinan sector a sector (así se corrige el borde
  aunque el lector haya dado un fallo transitorio). Los que siguen fallando son
  interior y se marcan como ilegibles sin individualizar: ambos extremos quedan
  comprobados y así se indica en `sectores.csv` y en el informe. Un sector
  legible aislado dentro de uno de esos bloques interiores no se detectaría.
- El límite de transferencia por orden (`max_sectors_kb`) se consulta en sysfs
  y las peticiones mayores se dividen en varias órdenes `SG_IO`; por encima de
  ese límite el núcleo rechaza la orden con `EIO` (en el SE-208GB, 120 KiB: 52
  sectores crudos como máximo).
- Solo hay backend para Linux. Windows y macOS no están implementados; la
  arquitectura los permite (el motor depende de `SectorSource`), pero no se ha
  compilado ni probado nada fuera de GNU/Linux.

## Interfaz

- El informe y los textos de evidencia se generan siempre en español; la
  interfaz gráfica y la CLI están también en inglés.
- Los metadatos JSON usan claves en español; se mantiene un campo de esquema
  (`discarium.metadata/1`).
- La lista de entradas de la raíz en `metadata.json` se limita a 64 nombres.
- No hay diálogo de preferencias: tema, idioma y última carpeta se guardan de
  forma automática.
- El selectores de carpeta usan GTK 3 (`rfd` con feature `gtk3`) porque el
  portal XDG de KDE no estaba activo en el equipo de pruebas.
- El icono y la interfaz son propios; no se ha tomado ningún recurso de terceros.

## Alcance

- No hay plugins, base de datos, servidor, red ni telemetría.
- No se ejecuta ni instala nada del disco.
- No se promete que un juego protegido funcione sin su disco original: las
  imágenes documentan el soporte y no reproducen las firmas físicas de
  protección.
