---
version: 1
slug: "web-src-app-tsx"
primary_target: "web/src/app.tsx"
related_targets: ["web/src/components/ServerView.tsx","web/src/styles.css"]
---

## Scope

Pantalla única del kiosco hwdash (1024 × 600, táctil de un dedo, Chromium en
una Orange Pi). Modo Operate: el visitante vigila y, a veces, toca para
cambiar de equipo o ver un detalle. Vistas: PC (CPU/GPU), servidor
(contenedores y Frigate), detalle de contenedor, imagen de cámara.

## Audience and job

El dueño del homelab, desde su escritorio a ~1 m, de día y de noche: saber
de un vistazo si algo pide atención (temperatura alta, contenedor con
problemas, disco casi lleno) y cómo va el equipo que está usando.

## Constraints

Sin scroll; DejaVu Sans es la única fuente del sistema en la Pi (la
interfaz sirve sus propias fuentes); objetivos táctiles ≥ 64 × 40 px; nada
de animaciones continuas; «—» para datos que faltan.

## Direction contract

THESIS: El panel como torre de cronometraje: equipos y avisos se ordenan
como una clasificación y el orden es el estado (lo que pide atención sube a
P1). Rechaza la rejilla de tarjetas iguales del panel de monitorización.

OWN-WORLD: Fondo de retransmisión casi negro tintado de azul; la torre en un
segundo neutro más claro. Barlow Condensed para cifras y nombres en
mayúsculas, Barlow para etiquetas. Fila seleccionada invertida en blanco.
Marca de color del equipo junto al nombre. Barra de sectores por equipo en
colores de estado (neutro, ámbar, rojo) y con texto, nunca sólo color.
Filetes de 1 px; sin tarjetas flotantes, sombras ni brillos.

STORY: A 1 m se ve si algo pide atención (sube a la torre con su valor en
ámbar o rojo) y cómo va el equipo seleccionado. Tocar una fila de equipo lo
selecciona; tocar un contenedor o una cámara abre su detalle; un botón apaga
la pantalla y tocarla la enciende.

FIRST VIEWPORT: Izquierda, 300 px: cabecera de la torre (hora y botón de
pantalla), filas de equipos ordenadas por gravedad (posición, marca, nombre,
valor clave; «FUERA» si está desconectado) y debajo las filas de atención o
«Todo en orden». Derecha, 724 px: cabecera del equipo seleccionado con su
estado, barra de sectores y dos cifras de ~130 px (CPU y GPU) con
temperatura y potencia; franja de memoria y gráfico con 1/5/15 min. En un
servidor: resumen y pestañas Contenedores / Frigate.

FORM: tarjeta «Torre de cronometraje» (IMPECCABLE’S PICK), posición 1 de mi
lista ordenada; seed:3272ff937e3f4a05

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
