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

<!-- impeccable:design-map -->
Name: hwdash
Colors: primary: sel #f1f3f6; secondary: ok #3ad17c; tertiary: cpu #5fa8ff; neutral: bg #0a0c11; primary: on-sel #0a0c11; secondary: warn #ffb21e; secondary: crit #ff5148 (+15 more in the sidecar)
Fonts: Barlow Condensed (display, figure, headline, title); Barlow (body, label)
Spacing: xs 6px, sm 8px, md 12px, lg 18px, xl 22px
Radius: mark 1px, tag 4px, control 8px, dot 50%
North Star: "La torre de cronometraje"
Don't:
- Don't usar tarjetas flotantes, sombras, desenfoques ni brillos.
- Don't organizar la pantalla como una rejilla de tarjetas iguales.
- Don't comunicar un estado sólo con color, ni pintar de verde las cifras que están bien.
- Don't pintar en rojo un equipo desconectado: es neutro.
- Don't usar la inversión en blanco para otra cosa que la selección.
- Don't añadir animaciones continuas, parpadeos o pulsos; el único movimiento es la reordenación de la torre.
- Don't usar glifos de fuente como iconos ni añadir scroll.
Do:
- Do ordenar equipos y avisos por gravedad (crítico, atención, bien; «FUERA» al fondo): el orden es el estado.
- Do acompañar cada color de estado con su valor escrito y una marca con forma (cuadrado relleno, cuadrado hueco, punto, anillo).
- Do usar Barlow Condensed para cifras y nombres de equipo, Barlow para etiquetas, y cifras tabulares en todo lo que se actualiza.
- Do separar zonas con filetes de 1 px (`rule`) y filas con `rule-soft`.
- Do atenuar los datos viejos por color (`muted`), no por opacidad.
- Do mostrar «—» cuando falta un dato y probar cada cambio a 1024 × 600 con valores extremos y DejaVu Sans.
- Do mantener los objetivos táctiles en 64 × 40 px como mínimo y dar respuesta al tocar con `raise`.
Full: .impeccable/design-full.md (read a section when you need its detail)
