# Perfiles de diagnóstico

Los perfiles no modifican ni neutralizan nada: sirven para **describir** el
soporte, orientar la adquisición de los datos legibles y documentar las
anomalías con su geometría. El diagnóstico se calcula sobre el mapa de sectores
obtenido en la lectura y sobre el volumen ISO 9660 detectado.

## Reglas y umbrales

Los criterios son de **familia** (forma del patrón), nunca posiciones fijas ni
cantidades de sectores de un disco concreto. Los umbrales viven como constantes
en `src/core/profile.rs`.

### Disco convencional — `convencional`

- Sin sectores ilegibles ni no verificables.
- Confianza **identificada** (describe la ausencia de anomalías; no afirma nada
  sobre protecciones).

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
  continuo más largo concentra al menos el 95 % de los sectores ilegibles, no
  hay otro intervalo de más de 16 sectores, no hay sectores con EDC inválido y
  la banda tiene **700 sectores o más**.
- Evidencia débil: banda de 128 sectores o más que cumple la forma, pero no la
  limpieza o la extensión.
- En ambos casos la confianza es **probable**. La detección no depende de la
  etiqueta, del editor ni del contenido: un anillo de otro fabricante con la
  misma firma geométrica se clasificará igual, y se indica siempre como
  «compatible con», no como certeza absoluta.

### SafeDisc — `safedisc`

Evidencia: **dispersión uniforme** de sectores ilegibles sueltos al principio
del disco, típica de los sectores débiles deliberados de SafeDisc.

- Ventana: primeros 12.000 sectores (10.000 documentados más margen).
- Forma: 50 o más sectores ilegibles dentro de la ventana, ningún intervalo de
  más de 2 sectores, ningún error fuera de la ventana, al menos 10 intervalos,
  presencia en al menos la mitad de los bloques de 1.000 sectores de la ventana
  y densidad entre el 1 % y el 25 % de la ventana.
- Evidencia fuerte: se cumple la forma y además hay firmas en la raíz del
  volumen (`00000001.TMP`, `00000002.TMP`, `00000809.16`, `00000809.256`,
  `E.DLL`, `DRVMGT.DLL`, `SECDRV.SYS`) o datos no nulos en las zonas reservadas
  del PVD. Confianza **probable**.
- Evidencia débil: se cumple la forma sin firmas, o hay firmas sin errores (por
  ejemplo, una imagen ya sin sectores débiles). Confianza **probable**.

### Perfil genérico — `generico`

- Cualquier otro caso con errores: se documentan los intervalos sin atribuir
  causa (puede ser deterioro accidental, suciedad o una variante no conocida).
- Confianza **desconocida**.

## Clasificación de anomalías

El informe añade una frase de clasificación:

- Anillo FX: «Probablemente de fabricación (protección física tipo anillo FX)».
- SafeDisc: «Probablemente deliberada (protección SafeDisc)».
- Genérico con errores: «Indeterminada (posible deterioro accidental o anomalía
  no clasificada)».

## Ejemplos con datos sintéticos

Las pruebas de integración cubren estos casos con imágenes generadas por la
propia aplicación:

| Caso de prueba | Patrón | Perfil resultante |
|---|---|---|
| Disco limpio (`DEMO PRUEBA`) | Ningún sector ilegible ni no verificable | convencional (identificada) |
| Banda continua de 800 sectores | Banda lisa con bordes nítidos y resto limpio | anillo FX (probable) |
| Dispersión con firmas SafeDisc | Sectores sueltos en la ventana inicial y firmas en la raíz | SafeDisc (probable) |
| Datos corruptos | EDC inválido sin geometría de banda ni dispersión | genérico (desconocida) |

Los umbrales se eligieron para describir familias de patrones sin depender de
medidas de un disco concreto. La evidencia geométrica no permite afirmar la
causa de una anomalía ni neutralizar protección alguna.
