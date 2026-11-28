# Preparación para publicación

## Código y configuración

- [x] Licencia MIT del código propio y resumen de terceros.
- [x] Inventario de ejemplo; configuración real en archivos locales ignorados.
- [x] README de inicio, instalación, desarrollo y distribución.
- [x] Parámetros de compilación, firma e inventario sin destinos personales.
- [x] OpenWrt sin dirección de red personal predeterminada.
- [x] CI nativa y workflow manual de paquetes sin despliegue.

## Antes de cambiar la visibilidad

- [x] Escanear los 17 commits locales con Gitleaks y comprobar que incluyen
      los heads de ramas y etiquetas remotas consultadas (2026-11-27).
- [x] Identificar datos de instalación en el historial: sigue conservando
      usuarios, direcciones y topología anteriores. Los ejemplos nuevos no los eliminan.
- [x] Revisar los logs de las cuatro ejecuciones de Actions disponibles;
      sin hallazgos de Gitleaks ni referencias conocidas a la instalación privada.
      No había artefactos remotos guardados en la consulta.
- [ ] Revisar metadatos, issues y PRs que deban conservarse al publicar.
- [ ] Rotar/revocar cualquier credencial real detectada y resolver su historial.
- [ ] Elegir entre sanear el historial existente o crear un repositorio público
      nuevo desde una copia revisada. No subir el historial privado por accidente.
- [ ] Revisar inventario transitivo y textos/avisos de licencia antes de ofrecer
      binarios redistribuidos, especialmente el helper autocontenido de Windows.
- [ ] Ejecutar y revisar la nueva CI y el workflow de paquetes en GitHub.
- [ ] Habilitar el reporte privado de vulnerabilidades y protecciones de rama;
      configurar la revisión de dependencias y secretos disponible en la cuenta.

Las copias privadas anteriores a la limpieza de documentación se conservaron
localmente en `.local/`; no deben añadirse a Git. El inventario real se conservó
en `deploy/hosts.local.conf`. La clave privada no se movió ni se leyó.

Un análisis local sólo cubre las referencias disponibles en este clon; no puede
certificar el contenido de GitHub Actions ni referencias remotas no descargadas.
La auditoría y sus resultados locales se registran en la sección 8 de la guía.
