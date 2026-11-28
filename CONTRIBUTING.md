# Contribuir a hwdash

Gracias por contribuir. Para errores, incluye plataforma, versión o commit,
comportamiento esperado y pasos para reproducir. Elimina tokens, direcciones
personales, nombres de cámaras y datos de red de logs y capturas.

## Preparar el entorno

Usa Rust estable actual y Node.js 24 LTS. Ejecuta `npm --prefix web ci` y
`./scripts/verify.sh`. La [guía de desarrollo](docs/development.md) explica los
checks por plataforma y el simulador. Las herramientas de agentes son opcionales.

## Proponer cambios

- Abre un issue para acordar cambios grandes de protocolo o arquitectura.
- Mantén interfaz, comentarios y documentación en español.
- Una métrica ausente es `null`, nunca un cero inventado. Los campos incluyen
  su unidad; los cambios incompatibles del protocolo requieren nueva versión.
- Sigue [DESIGN.md](DESIGN.md) para la UI y comprueba 1024 × 600 sin scroll.
- Añade pruebas cuando cubran un comportamiento o regresión relevante.
- Describe qué cambió, por qué y qué verificaste. Distingue pruebas locales
  de pruebas en hardware y señala checks pendientes.

No incluyas inventarios reales, tokens, claves privadas ni logs sin revisar.
No ejecutes despliegues para validar un cambio de código. Conserva los avisos
y licencias de terceros cuando modifiques o distribuyas sus archivos.
