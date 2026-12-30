# Perfiles de diagnóstico

Los perfiles no modifican ni neutralizan nada: sirven para **describir** el
soporte, orientar la adquisición de los datos legibles y documentar las
anomalías con su geometría. El diagnóstico se calcula sobre el mapa de sectores
obtenido en la lectura (y sobre el volumen ISO 9660 detectado).

## Reglas y umbrales

Los criterios son de **familia** (forma del patrón), nunca posiciones fijas ni
cantidades de sectores de un juego concreto. Los umbrales viven como constantes
en `src/core/profile.rs`.

### Disco convencional — `convencional`

- Sin sectores ilegibles ni no verificables.
- Confianza: **identificada** (describe la ausencia de anomalías; no es una
  afirmación sobre protecciones).

### Confianza: nunca se identifica una protección de forma definitiva

Cualquier clasificación de una **protección** (anillo FX, SafeDisc) se emite
con confianza **probable**, incluso cuando la evidencia es fuerte (banda
continua y limpia, o patrón disperso junto a archivos de firma). La evidencia es
geométrica y de nombres de archivo: describe la compatibilidad con esa familia,
pero no demuestra el mecanismo ni su origen. Solo el perfil convencional
(ausencia de anomalías) puede alcanzar confianza «identificada».

### Anillo FX — `anillo_fx`

Evidencia: una **banda continua** de sectores ilegibles con bordes nítidos y el
resto del disco limpio.

- Evidencia fuerte («compatible con anillo FX de fabricación»): el intervalo
  continuo más largo concentra ≥ 95 % de los sectores ilegibles, no hay otro
  intervalo de más de 16 sectores, no hay sectores con EDC inválido y la banda
  tiene **≥ 700 sectores**. (Los anillos documentados rondan los 2.000
  sectores; los tres ejemplares del laboratorio midieron 2.115, 3.703 y 4.649;
  Real War midió 6.521.)
- Evidencia débil: banda ≥ 128 sectores que cumple la forma pero no la limpieza
  o la extensión.
- En ambos casos la confianza es **probable**. La detección **no** depende de la
  etiqueta, del editor ni del contenido: un anillo de otro fabricante con la
  misma firma geométrica se clasificará igual, y se indica siempre como
  «compatible con», no como certeza absoluta.

### SafeDisc — `safedisc`

Evidencia: **dispersión uniforme** de sectores ilegibles sueltos al principio
del disco, típica de los sectores débiles deliberados de SafeDisc.

- Ventana: primeros 12.000 sectores (10.000 documentados + margen).
- Forma: ≥ 50 sectores ilegibles dentro de la ventana, ningún intervalo de más
  de 2 sectores, ningún error fuera de la ventana, al menos 10 intervalos,
  presencia en al menos la mitad de los bloques de 1.000 sectores de la ventana
  y densidad entre el 1 % y el 25 % de la ventana.
- Evidencia fuerte: se cumple la forma **y** además hay firmas en la raíz del
  volumen (`00000001.TMP`, `00000002.TMP`, `00000809.16`, `00000809.256`,
  `E.DLL`, `DRVMGT.DLL`, `SECDRV.SYS`) o datos no nulos en las zonas reservadas
  del PVD. Confianza **probable**.
- Evidencia débil: se cumple la forma sin firmas, o hay firmas sin errores (por
  ejemplo, una imagen ya sin sectores débiles). Confianza **probable**.

### Perfil genérico — `generico`

- Cualquier otro caso con errores: se documentan los intervalos sin atribuir
  causa (puede ser deterioro accidental, suciedad o una variante no conocida).
- Confianza: **desconocida**.

## Clasificación de anomalías

El informe añade una frase de clasificación:

- Anillo FX → «Probablemente de fabricación (protección física tipo anillo FX)».
- SafeDisc → «Probablemente deliberada (protección SafeDisc)».
- Genérico con errores → «Indeterminada (posible deterioro accidental o
  anomalía no clasificada)».

## Ejemplos reales que motivaron las reglas

| Disco | Patrón observado | Perfil resultante |
|---|---|---|
| Imperivm II CD01 (FX) | banda continua de 2.685 sectores | anillo FX (probable) |
| Imperivm II CD02 (FX) | banda continua de 3.703 sectores | anillo FX (probable) |
| Port Royale CD01 (FX) | banda de 2.115 sectores + defecto puntual de 281 sectores aislados cada ~14,6 sectores | anillo FX (probable; la banda es mayoritaria —88 % de los ilegibles— pero el defecto accidental no encaja con la forma limpia) |
| Black & White CD01 (SafeDisc 2.x) | 579 sectores sueltos en LSN 828–10.020 + archivos de firma | SafeDisc (probable) |
| Real War: Tierra, Mar y Aire (FX, edición española) | banda continua de 6.521 sectores ilegibles confirmados (LSN 29.044–35.564) en la preservación final, `MEDIUM ERROR 3/11/05`, sin EDC inválidos | anillo FX (probable). El informe de la preservación original, generado antes de la revisión, dice «identificada»; no se ha modificado la carpeta original |

Estos datos provienen de los informes de preservación de los proyectos
anteriores del laboratorio; no se ha copiado código de ellos.
