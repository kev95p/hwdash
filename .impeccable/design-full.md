---
name: hwdash
description: Torre de cronometraje para el homelab, a pantalla completa en 1024 × 600.
colors:
  bg: "#0a0c11"
  tower: "#11141b"
  raise: "#1a1f29"
  rule: "#262c39"
  rule-soft: "#1b202a"
  text: "#f1f3f6"
  muted: "#9aa3b4"
  faint: "#626b7d"
  sel: "#f1f3f6"
  on-sel: "#0a0c11"
  sel-muted: "#4a5162"
  ok: "#3ad17c"
  warn: "#ffb21e"
  crit: "#ff5148"
  warn-on-sel: "#8a5300"
  crit-on-sel: "#b8231a"
  neutral-sector: "#2c3342"
  cpu: "#5fa8ff"
  gpu: "#c08bff"
  host-1: "#2dd4bf"
  host-2: "#f472b6"
  host-3: "#a3e635"
  host-4: "#818cf8"
typography:
  display:
    fontFamily: "'Barlow Condensed', 'DejaVu Sans', sans-serif"
    fontSize: "148px"
    fontWeight: 800
    lineHeight: 0.86
    letterSpacing: "-0.02em"
    fontFeature: "tnum"
  figure:
    fontFamily: "'Barlow Condensed', 'DejaVu Sans', sans-serif"
    fontSize: "46px"
    fontWeight: 800
    lineHeight: 1.05
    fontFeature: "tnum"
  headline:
    fontFamily: "'Barlow Condensed', 'DejaVu Sans', sans-serif"
    fontSize: "38px"
    fontWeight: 800
    letterSpacing: "0.01em"
  title:
    fontFamily: "'Barlow Condensed', 'DejaVu Sans', sans-serif"
    fontSize: "23px"
    fontWeight: 700
    letterSpacing: "0.01em"
    fontFeature: "tnum"
  body:
    fontFamily: "'Barlow', 'DejaVu Sans', sans-serif"
    fontSize: "18px"
    fontWeight: 500
    fontFeature: "tnum"
  label:
    fontFamily: "'Barlow', 'DejaVu Sans', sans-serif"
    fontSize: "14px"
    fontWeight: 700
    letterSpacing: "0.07em"
rounded:
  mark: "1px"
  tag: "4px"
  control: "8px"
  dot: "50%"
spacing:
  xs: "6px"
  sm: "8px"
  md: "12px"
  lg: "18px"
  xl: "22px"
components:
  standing-row:
    backgroundColor: "{colors.tower}"
    textColor: "{colors.text}"
    typography: "{typography.title}"
    height: "60px"
    padding: "0 18px 0 14px"
  standing-row-pressed:
    backgroundColor: "{colors.raise}"
  standing-row-selected:
    backgroundColor: "{colors.sel}"
    textColor: "{colors.on-sel}"
  notice-row:
    backgroundColor: "{colors.tower}"
    textColor: "{colors.warn}"
    typography: "{typography.title}"
    height: "50px"
    padding: "0 18px"
  notice-row-crit:
    textColor: "{colors.crit}"
  button-power:
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    height: "42px"
    padding: "0 14px"
  button-power-pressed:
    backgroundColor: "{colors.raise}"
    textColor: "{colors.text}"
  button-close:
    backgroundColor: "{colors.raise}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    height: "48px"
    width: "128px"
    padding: "0 18px"
  button-close-pressed:
    backgroundColor: "{colors.rule}"
  segmented-option:
    textColor: "{colors.muted}"
    height: "40px"
    width: "64px"
    padding: "0 10px"
  segmented-option-on:
    backgroundColor: "{colors.sel}"
    textColor: "{colors.on-sel}"
  tab:
    textColor: "{colors.muted}"
    height: "46px"
    padding: "0 16px"
  tab-on:
    textColor: "{colors.text}"
  tag:
    textColor: "{colors.muted}"
    rounded: "{rounded.tag}"
    padding: "2px 8px"
  sector-bar:
    backgroundColor: "{colors.neutral-sector}"
    rounded: "{rounded.mark}"
    height: "8px"
  sector-bar-warn:
    backgroundColor: "{colors.warn}"
  sector-bar-crit:
    backgroundColor: "{colors.crit}"
  readout-figure:
    textColor: "{colors.text}"
    typography: "{typography.display}"
  meter:
    backgroundColor: "{colors.raise}"
    height: "6px"
    rounded: "3px"
---

# Design System: hwdash

## Overview

**Creative North Star: "La torre de cronometraje"**

hwdash se lee como los gráficos de una retransmisión de carreras: un fondo casi negro tintado de azul, una torre a la izquierda con la clasificación de los equipos y, a la derecha, el equipo seleccionado con cifras enormes en una tipografía condensada. El gesto que define el mundo es que **el orden es el estado**: lo que pide atención sube a P1, lo que está bien baja, y lo desconectado cae al fondo como «FUERA». La pantalla no se organiza en una rejilla de tarjetas iguales; se organiza como una clasificación.

Es un instrumento sereno, pensado para mirarse de reojo a ~1 m, de día o de noche. La densidad es la de una torre: filas de altura fija, filetes de 1 px, pocas cifras y muy grandes. El color está reservado al estado (ámbar, rojo) y a la identidad (la marca de color de cada equipo, las series de CPU y GPU); todo lo demás es neutro. No hay tarjetas flotantes, sombras ni brillos, y el único movimiento es la reordenación de la torre.

El mundo vive en una pantalla fija de 1024 × 600 sin scroll, táctil de un dedo y en Chromium sobre una Orange Pi. Las fuentes (Barlow y Barlow Condensed) se sirven desde la propia Pi; DejaVu Sans, más ancha, es sólo el último recurso y todo debe seguir cabiendo si llega a usarse.

**Key Characteristics:**
- Torre de 300 px a la izquierda, ordenada por gravedad; panel del equipo de 724 px a la derecha.
- Fila seleccionada invertida en blanco, como el piloto destacado en una retransmisión.
- Cifras en Barlow Condensed de hasta 148 px; etiquetas en Barlow, mayúsculas y espaciadas.
- Estado en ámbar y rojo, siempre acompañado de texto y de una marca con forma propia.
- Plano: dos superficies neutras y filetes de 1 px, sin sombras.
- Un solo movimiento: la fila que cambia de puesto se desliza una vez (240 ms).

## Colors

Un neutro de retransmisión frío y casi negro, con el color reservado para el estado, la selección y la identidad de cada equipo.

### Primary
- **Blanco de cronometraje** (`sel`): la inversión de la fila seleccionada en la torre y de la opción activa del selector de 1/5/15 min. Es el único «acento» del sistema y su fuerza viene de que sólo hay una cosa seleccionada a la vez. Sobre él, el texto pasa a **Tinta de retransmisión** (`on-sel`).

### Secondary
- **Ámbar de bandera** (`warn`): atención. Valor de la fila en la torre, aviso, sector de la barra, estado de un contenedor. Sobre la fila seleccionada se oscurece a **Ámbar tostado** (`warn-on-sel`) para mantener el contraste (≈5.7:1).
- **Rojo de bandera** (`crit`): crítico. Mismo reparto que el ámbar; sobre la selección pasa a **Rojo ladrillo** (`crit-on-sel`). También es el fondo de la etiqueta «imagen sin actualizar» de una cámara.
- **Verde de pista libre** (`ok`): sólo el punto de «EN VIVO» y la marca redonda de un contenedor o cámara sanos. Nunca colorea cifras: lo que está bien no compite por la mirada.

### Tertiary
- **Azul serie CPU** (`cpu`) y **Violeta serie GPU** (`gpu`): las dos series del gráfico de uso y sus claves junto a cada cabecera. En el detalle de un contenedor, las mismas dos tintas marcan la red de bajada (azul) y de subida (violeta).
- **Colores de escudería** (`host-1` a `host-4`: turquesa, rosa, lima, índigo): la marca vertical de 5 px junto al nombre de cada equipo, por su posición en la configuración. Identifican, no informan de estado.

### Neutral
- **Fondo de retransmisión** (`bg`): el lienzo del panel del equipo.
- **Gris de torre** (`tower`): el segundo neutro, un escalón más claro, para la columna de la torre.
- **Gris de pulsación** (`raise`): el estado `:active` de cualquier fila o botón tocado, el fondo del botón Cerrar y el carril de los medidores.
- **Filete** (`rule`) y **Filete suave** (`rule-soft`): las líneas de 1 px que estructuran todo. El filete suave separa filas dentro de una lista (torre, tablas); el normal separa zonas.
- **Sector neutro** (`neutral-sector`): el segmento de la barra de sectores cuando esa área está bien.
- **Texto** (`text`, 17:1 sobre el fondo), **Texto atenuado** (`muted`, 7.8:1) y **Texto tenue** (`faint`, 3.6:1). El tenue sólo dibuja el anillo de un contenedor parado; nunca texto.

### Named Rules
**La regla del color con palabra.** El estado nunca depende sólo del color: cada aviso lleva su valor escrito («92 °C», «no sano», «error 1») y una marca con forma propia (crítico, cuadrado relleno; atención, cuadrado hueco; bien, punto; parado, anillo).

**La regla del blanco único.** La inversión en blanco significa «seleccionado» y nada más. En cada grupo de controles hay como mucho una cosa invertida.

**La regla de lo viejo en gris.** Un equipo desconectado conserva su última lectura, pero sus cifras pasan a `muted` por color, no por opacidad, para que se lean viejas y sigan cumpliendo AA. La desconexión es neutra (punto gris, «DESCONECTADO»), nunca roja: no es un aviso.

## Typography

**Display Font:** Barlow Condensed (con DejaVu Sans)
**Body Font:** Barlow (con DejaVu Sans)

**Character:** La condensada pone las cifras y los nombres con la voz de una torre de tiempos: alta, estrecha, en mayúsculas para los nombres. Barlow, la misma familia sin condensar, se encarga de etiquetas y frases cortas para que la pareja suene a una sola voz con dos registros.

Todo el documento usa cifras tabulares (`font-variant-numeric: tabular-nums` en la raíz) para que los valores no bailen al actualizarse cada segundo. Pesos servidos: Barlow 500/600/700 y Barlow Condensed 500/600/700/800; no se usa ningún peso que no se sirva.

### Hierarchy
- **Display** (800, 148px, 0.86): las dos cifras principales del PC (uso de CPU y GPU). La unidad va a 52px en `muted`.
- **Figure** (800, 46px, 1.05): cifras secundarias grandes: memoria, resumen del servidor. Variantes de la misma voz a 44px/700 (temperatura y potencia), 40px (detalle de contenedor) y 32px (datos de Frigate). Unidad a la mitad de tamaño, en `muted`, peso 600.
- **Headline** (800, 38px, mayúsculas): el nombre del equipo en la cabecera del panel. El detalle de contenedor usa la misma voz a 32px sin mayúsculas, porque los nombres de contenedor son identificadores.
- **Title** (700, 23px, mayúsculas): nombres de equipo en la torre y etiquetas de aviso; el valor de la fila a 22px/700. La hora de la torre es la misma voz a 30px.
- **Body** (500, 18px): texto base, celdas de tabla, frases como «Todo en orden». Sistema operativo y textos de apoyo a 16–17px en `muted`.
- **Label** (700, 14px, 0.07em, mayúsculas): nombres de campo (TEMPERATURA, POTENCIA, CPU…), cabeceras de tabla (13px) y de sección (15px, 0.08em) en `muted`. Siempre nombran el dato que tienen debajo o al lado.

### Named Rules
**La regla de las dos voces.** Lo que es un número o un nombre de equipo va en Barlow Condensed; lo que explica un número va en Barlow. No hay una tercera familia.

**La regla de la cifra tabular.** Toda cifra que se actualiza usa números tabulares; ninguna cifra cambia de ancho al pasar de 9 a 10.

## Layout

Pantalla fija de 1024 × 600, sin scroll ni breakpoints. Una rejilla de dos columnas: la torre (300 px, `tower`, filete derecho) y el panel del equipo (el resto, `bg`, relleno lateral de 22 px y 14 px abajo).

La torre se construye con alturas fijas para que la clasificación siempre quepa: cabecera de 56 px (hora y botón Apagar), filas de equipo de 60 px, cabecera de avisos de ~54 px y filas de aviso de 50 px. Las filas de aviso que no caben se resumen en «y N más»; las tablas del servidor hacen lo mismo. Nada se desplaza.

El panel empieza siempre igual: cabecera de 64 px con la marca de escudería, el nombre, el sistema, las etiquetas y el estado alineado a la derecha; debajo, la barra de sectores (una columna por área, separadas 6 px). En un PC siguen dos lecturas a media anchura separadas por un filete vertical y un pie de 190 px con RAM, VRAM y el gráfico. En un servidor siguen cuatro cifras de resumen y pestañas Contenedores / Frigate.

Ritmo de espaciado: 6 px dentro de un grupo, 8–12 px entre elementos de una fila, 18 px de margen en la torre, 22 px en el panel. Los objetivos táctiles miden al menos 64 × 40 px.

### Named Rules
**La regla de la pantalla fija.** Si no cabe en 1024 × 600 con DejaVu Sans, no cabe. Se recorta con puntos suspensivos (primero el texto secundario, luego el nombre) o se resume en «y N más», nunca se desplaza.

## Elevation & Depth

Sistema plano. La profundidad se expresa con dos superficies neutras (`bg` para el panel, `tower` para la torre, un escalón más clara) y con filetes de 1 px. No hay sombras, desenfoques ni brillos en ningún elemento. La única respuesta táctil es el cambio de fondo a `raise` mientras se pulsa (`:active`); no hay hover porque no hay ratón.

### Named Rules
**La regla sin sombras.** Ningún elemento flota: lo que separa es un filete de 1 px o un cambio de superficie, nunca una sombra.

## Shapes

Formas casi rectas, como los rótulos de una retransmisión. Las marcas de datos (escudería, sectores) tienen esquinas de 1 px; las etiquetas pequeñas («SIMULADO», «imagen sin actualizar») 4 px; sólo los controles táctiles (Apagar, Cerrar, selector de tiempo) tienen 8 px, y eso los distingue de los datos. Los círculos se reservan para dos cosas: el punto de estado (en vivo, bien) y el anillo de parado.

Las marcas de estado son formas, no iconos: cuadrado relleno de 12 px (crítico), cuadrado hueco con borde de 2 px (atención), punto de 9 px (bien), anillo de 10 px (parado). Los iconos que hay (Apagar, flechas de red) son SVG de trazo redondeado de 2–2.2 px, nunca glifos de fuente.

## Components

### Fila de clasificación (signature)
La pieza que define el mundo.
- **Estructura:** rejilla de cuatro columnas: posición (22px, `muted`), marca de escudería (5 × 26 px), nombre en mayúsculas y valor a la derecha. 60 px de alto, filete suave debajo.
- **Valor:** el uso de CPU si todo va bien; el valor del aviso más grave si hay alguno, en ámbar o rojo; la marca de gravedad y el número de avisos si el aviso es un contenedor; «FUERA» en `muted` si está desconectado.
- **Seleccionada:** fondo `sel`, texto `on-sel`; ámbar y rojo pasan a sus variantes «on-sel».
- **Pulsada:** fondo `raise`.
- **Movimiento:** cuando la clasificación cambia, cada fila se desliza una vez desde su posición anterior (240 ms, `cubic-bezier(0.16, 1, 0.3, 1)`), y nada se mueve si el orden no cambia. Se desactiva con `prefers-reduced-motion`.

### Fila de aviso
- **Estructura:** marca de gravedad, marca de escudería del equipo (5 × 20 px), etiqueta en Title y valor a la derecha, ambos en el color del estado. 50 px de alto, sin filete.
- **Acción:** tocarla abre el detalle del contenedor o selecciona el equipo.
- **Vacío:** «Todo en orden» en `muted`, sin icono.

### Barra de sectores
- **Estilo:** una fila de segmentos de 8 px de alto, esquinas de 1 px, separados 6 px; cada uno en `neutral-sector`, `warn` o `crit`.
- **Texto:** debajo, la etiqueta en Label y el valor en Barlow Condensed 18px, coloreado con el estado. La barra sin texto no existe.

### Lectura principal
- **Cabecera:** clave de serie (16 × 4 px en `cpu` o `gpu`), nombre del componente en Label y el modelo en Body `muted`.
- **Cifra:** Display, con la unidad en `muted`. Debajo, pares de campo (Label) y cifra (44px/700) para temperatura y potencia; un par en aviso toma el color del estado.

### Botones
- **Forma:** esquinas de 8 px, filete de 1 px `rule`.
- **Apagar:** 42 px de alto, icono SVG y texto en `muted`; pulsado, fondo `raise` y texto `text`.
- **Cerrar:** 48 × 128 px mínimo, fondo `raise`, texto en Body 700; pulsado, fondo `rule`.
- **Foco:** contorno de 2 px en `sel`, hacia dentro.

### Selector segmentado
- **Estilo:** contenedor con filete de 1 px y esquinas de 8 px; opciones de 64 × 40 px separadas por filetes, texto 15px/700 en `muted`.
- **Activa:** invertida (`sel` / `on-sel`).

### Pestañas
- **Estilo:** 46 px de alto, texto 18px/700 en `muted` con el recuento en Barlow Condensed.
- **Activa:** texto `text` y subrayado de 3 px en `sel`. Sin fondo.

### Tablas (contenedores y cámaras)
- **Estilo:** cabeceras en Label de 13px; filas de 33 px (46 px en cámaras) con filete suave arriba; cifras alineadas a la derecha en Barlow Condensed.
- **Estado:** marca de forma en la primera columna; nombre y estado en rojo si es crítico, estado en ámbar si es atención, toda la fila en `muted` si está parado sin error.
- **Pulsada:** fondo `raise`.

### Etiqueta
- **Estilo:** 13px/700 en mayúsculas, 0.06em, `muted`, filete de 1 px y esquinas de 4 px. Para marcas del equipo como «SIMULADO» o «AGENTE DESACTUALIZADO».

### Medidor
- **Estilo:** carril de 6 px en `raise` con relleno en `text` (o `muted` si los datos son viejos), esquinas de 3 px. El porcentaje va escrito al lado. La anchura cambia en 200 ms `ease-out`, sin transición con movimiento reducido.

### Gráfico de líneas
- **Estilo:** líneas de 2.5 px en los colores de serie, rejilla de 1 px en `rule`, etiquetas del eje Y en Barlow Condensed 15px `muted`. Los huecos de desconexión se sombrean muy suavemente en lugar de unir los puntos.

## Do's and Don'ts

### Do:
- **Do** ordenar equipos y avisos por gravedad (crítico, atención, bien; «FUERA» al fondo): el orden es el estado.
- **Do** acompañar cada color de estado con su valor escrito y una marca con forma (cuadrado relleno, cuadrado hueco, punto, anillo).
- **Do** usar Barlow Condensed para cifras y nombres de equipo, Barlow para etiquetas, y cifras tabulares en todo lo que se actualiza.
- **Do** separar zonas con filetes de 1 px (`rule`) y filas con `rule-soft`.
- **Do** atenuar los datos viejos por color (`muted`), no por opacidad.
- **Do** mostrar «—» cuando falta un dato y probar cada cambio a 1024 × 600 con valores extremos y DejaVu Sans.
- **Do** mantener los objetivos táctiles en 64 × 40 px como mínimo y dar respuesta al tocar con `raise`.

### Don't:
- **Don't** usar tarjetas flotantes, sombras, desenfoques ni brillos.
- **Don't** organizar la pantalla como una rejilla de tarjetas iguales.
- **Don't** comunicar un estado sólo con color, ni pintar de verde las cifras que están bien.
- **Don't** pintar en rojo un equipo desconectado: es neutro.
- **Don't** usar la inversión en blanco para otra cosa que la selección.
- **Don't** añadir animaciones continuas, parpadeos o pulsos; el único movimiento es la reordenación de la torre.
- **Don't** usar glifos de fuente como iconos ni añadir scroll.
