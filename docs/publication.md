# Publicar una versión

El repositorio público comenzó con un historial nuevo y configuración de ejemplo.
Los inventarios, credenciales y notas operativas deben permanecer fuera de Git.

## Antes de publicar

- Ejecuta la CI nativa Linux, Windows y macOS, el escáner de secretos y el
  workflow manual **Paquetes** sobre el commit que se va a etiquetar.
- Comprueba `python3 scripts/check-licenses.py`: los lockfiles deben seguir
  cubiertos por el inventario y los textos de licencia de terceros.
- Revisa cambios de protocolo, documentación, capturas y configuración.
  No añadas muestras reales con datos personales, tokens ni claves privadas.
- Descarga los artefactos y verifica sus hashes y contenido. Incluye licencia,
  avisos de terceros y checksums en cada publicación.
- Etiqueta el commit revisado y publica los paquetes asociados a ese commit.
  No mezcles artefactos de diferentes ejecuciones o arquitecturas.

## Seguridad del repositorio

Mantén habilitados los reportes privados de vulnerabilidades, la detección de
secretos y la protección de `main`. Los cambios deben pasar los checks de CI;
no permitas force push ni borrado de la rama principal. Las actualizaciones de
Dependabot se agrupan por ecosistema y requieren revisar de nuevo las licencias
cuando cambian las versiones resueltas.

## Firmas y confianza

Los paquetes iniciales de GitHub son compilaciones sin firma para instalación
manual: no incluyen firma Authenticode ni habilitan actualizaciones privilegiadas
por `hwdash-update`. Los checksums comprueban integridad y no sustituyen una
firma del publicador. Para tu instalación, usa [el flujo de firma](releases.md)
y conserva las verificaciones del actualizador.

No subas la clave privada de publicación a GitHub ni la incluyas en artefactos.
Antes de cambiar la visibilidad de otro repositorio existente, revisa también
su historial completo y los logs, artefactos, issues y PRs que se harían públicos.
