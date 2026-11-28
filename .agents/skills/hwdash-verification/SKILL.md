---
name: hwdash-verification
description: Verificar cambios de hwdash con checks de Rust y Preact, escenarios simulados y capturas a 1024 × 600. Usar al validar una implementación o revisar cambios del dashboard.
---

# Verificar hwdash

Trabaja desde la raíz del checkout actual. Lee `AGENTS.md` para las reglas y
`docs/guide.md`, sección 8, para distinguir evidencia previa de comprobaciones nuevas.
Explora código con CodeGraph y sincronízalo después de editar.

## Checks locales

Si faltan dependencias web, ejecuta `npm --prefix web ci`. Ejecuta
`./scripts/verify.sh`; agrega `--windows` cuando se modifique `crates/agent`.
El script se detiene en el primer fallo: informa también los checks que quedaron
sin ejecutar. Si falta el target o SDK de Windows, repórtalo como pendiente;
una compilación nativa no valida las ramas `cfg(windows)`.

## Cambios visuales y streaming

Usa la skill hermana `../webapp-testing/SKILL.md` para Playwright cuando sea el
navegador elegido por el usuario. Si el entorno exige otro navegador, conserva
los mismos criterios y usa la herramienta correspondiente.

Compila el frontend y ejecuta un servidor local explícitamente simulado:

```sh
cargo run -p hwdash-server -- --mock cycle --static-dir web/dist
```

- Viewport 1024 × 600, fuente DejaVu Sans realmente instalada y aplicada.
  Si falta, no declares validada la tipografía de la Pi.
- Recorre `full`, `partial`, `unified` y la desconexión/reconexión con `flaky`
  o `cycle`. `cycle` cambia cada 15 s y vuelve al inicio a los 60 s;
  espera el estado visible, con un timeout finito, antes de capturar.
- Prueba extremos de 100 %, 300 W o más, nombres largos y valores «—» mediante
  fixtures o interceptación local de respuestas/eventos. Los mocks normales no
  garantizan esos extremos. No cambies datos ni servicios del hardware real.
- Comprueba scroll horizontal/vertical, elementos fuera del viewport, textos
  cortados, errores de consola y continuidad del gráfico tras reconectar.
- SSE mantiene conexiones abiertas: usa `domcontentloaded` y esperas por DOM o
  estado; no dependas de `networkidle` para considerar lista la página.

Guarda capturas y resultados fuera de los archivos versionados (por ejemplo
en `/tmp/hwdash-verification/`). Cierra solo los procesos que hayas iniciado.

## Evidencia

Reporta comandos y resultados, estados capturados, fuente/navegador y limitaciones.
Separa pruebas locales de hardware real. Actualiza la sección 8 del README si
cambian procedimientos o resultados medidos, sin sobrescribir la evidencia
histórica con comprobaciones que no se ejecutaron en esta sesión.
