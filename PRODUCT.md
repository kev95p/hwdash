# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Una sola persona: el dueño de un homelab (un PC Windows de juego/trabajo con
Ryzen 5 9600X y RTX 5070 Ti, un mini PC Ubuntu con contenedores Docker y
Frigate, y un Mac mini que hace de servidor sin monitor). Mira el panel de
reojo desde su escritorio, a ~1 m, mientras usa el PC, con luz de día o de
noche. Lo usa por igual para seguir el PC mientras trabaja o juega y para
comprobar que los servidores siguen sanos.

## Product Purpose

hwdash convierte una Orange Pi Zero 3 con una pantalla táctil de 1024 × 600
en un panel siempre encendido con el estado de cada equipo de la casa: uso,
temperatura y potencia de CPU y GPU, memoria, disco, contenedores y cámaras.
El éxito es saber de un vistazo, sin tocar nada ni abrir otra app, si algo
necesita atención: sobre todo **temperatura alta**, **un contenedor con
problemas** o **un disco casi lleno**.

## Positioning

Es un instrumento físico dedicado, no otra pestaña: arranca solo, no depende
de iniciar sesión en ningún equipo y lee los sensores directamente (LHM con
PawnIO en Windows, sysfs/RAPL en Linux, sensores HID y powermetrics en macOS,
cgroups y un proxy de sólo lectura para Docker), con un formato común para
los tres sistemas operativos.

## Operating Context

- Pantalla HDMI de 7" (JRP7006H) a 1024 × 600, táctil USB de un solo dedo que
  llega como ratón absoluto: tocar y deslizar, sin multitáctil.
- Chromium en modo kiosco sobre Cage, en una Orange Pi Zero 3 (4 GB, Mali‑G31
  con panfrost). Sin teclado ni ratón.
- Fuente instalada en la Pi: DejaVu Sans (más ancha que las del Mac).
- Datos cada segundo por SSE; historial de 15 min en memoria.
- Equipos de referencia: PC Windows, servidor Linux con contenedores/Frigate
  y Mac con Apple Silicon. Los destinos reales se configuran localmente.
- Se puede apagar la pantalla con un botón y encenderla al tocarla.

## Capabilities and Constraints

- Vista de PC: uso, temperatura y potencia de CPU y GPU, RAM, VRAM (o
  «memoria unificada») y gráfico de 1/5/15 min.
- Vista de servidor (agente con Docker): resumen del equipo, contenedores
  ordenados por gravedad, detalle de un contenedor y panel de Frigate con
  imagen de cada cámara.
- Navegación: tocar el nombre de un equipo o deslizar; rotación automática
  opcional (desactivada).
- Estados que deben verse: conectando, en vivo, equipo desconectado (con la
  última lectura atenuada y un hueco en el gráfico), servicio sin respuesta,
  dato no disponible («—»), agente desactualizado.
- Sin scroll; todo cabe en 1024 × 600. Sin dependencias de red externas en
  tiempo de ejecución (todo se sirve desde la Pi).
- Recursos de la Pi limitados: nada de animaciones continuas costosas.
- Interfaz en español.

## Evidence on Hand

Datos reales de los cuatro equipos en tiempo real, y escenarios simulados
(`--mock full|partial|unified|flaky|cycle|server`) para diseñar sin hardware.
No hay logotipo ni marca establecida.

## Product Principles

1. Lo que necesita atención se ve primero; lo que está bien no compite por la
   mirada.
2. Legible a ~1 m de un vistazo: cifras grandes y pocas, etiquetas claras.
3. Honesto con los datos: «—» cuando falta un dato, nunca un cero inventado;
   lo desactualizado se ve desactualizado.
4. Un instrumento que no molesta: oscuro, sereno, sin parpadeos ni brillos,
   válido de día y de noche.
5. Tocar es opcional: todo lo esencial se ve sin interactuar.

## Accessibility & Inclusion

Contraste suficiente a distancia y con luz de día (WCAG AA como mínimo); el
estado nunca depende sólo del color (texto o forma además del color);
objetivos táctiles de al menos 64 × 40 px.
