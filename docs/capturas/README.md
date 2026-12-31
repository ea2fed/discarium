# Galería de capturas

Capturas de Discarium obtenidas con el binario publicado para GNU/Linux
x86-64. Las pantallas de demostración usan exclusivamente datos sintéticos
(`DEMO PRUEBA` y `MODE2`) y rutas neutras; las capturas en KDE Plasma con
Wayland y al 150 % muestran el lector real sin disco. Ninguna imagen contiene
datos personales ni metadatos.

## Pantalla principal

| Modo claro | Modo oscuro |
|---|---|
| ![Pantalla principal en modo claro](01_inicio_claro.png) | ![Pantalla principal en modo oscuro](02_inicio_oscuro.png) |

## Uso

| Digitalización en progreso | Preservación completada |
|---|---|
| ![Digitalización en progreso](03_progreso.png) | ![Preservación completada](04_completada.png) |

| Preservación parcial con errores documentados | Detalles técnicos |
|---|---|
| ![Preservación parcial con errores documentados](05_parcial.png) | ![Detalles técnicos](06_detalles_tecnicos.png) |

![Formato no soportado](07_no_soportado.png)

## Integración con el escritorio

![Ejecución real en KDE Plasma 6 con Wayland](08_kde_wayland.png)

Ventana real en KDE Plasma 6 con Wayland: la decoración muestra el icono
oficial de la aplicación.

![Escalado al 150 %](09_escalado_150.png)

Escalado al 150 % en X11 (`WINIT_X11_SCALE_FACTOR=1.5`), con texto nítido y sin
recortes.

## Detalles de las capturas

- Las capturas 01–07 miden 1000 × 860 px y se tomaron en Xvfb con una ventana de
  1000 × 860.
- La captura 08 (1130 × 918 px) es una captura de la ventana activa en KDE
  Plasma 6 / Wayland con el lector en estado «Sin disco».
- La captura 09 (1280 × 1160 px) corresponde a una ventana al 150 %.
- Las imágenes se guardan sin chunks de metadatos (`tEXt`, `iTXt`, `eXIf` y
  similares).
