# Seguridad

## Reportar una vulnerabilidad

Si está disponible, usa **Security → Report a vulnerability** en GitHub para
informar de forma privada. No publiques un issue con tokens, claves, URL de
cámaras o una vulnerabilidad explotable. Si el canal privado no está habilitado,
abre un issue solicitando un canal privado sin incluir detalles técnicos sensibles.

El proyecto está en versión 0.1 y no ofrece una ventana de soporte garantizada.
Al reportar, indica el commit, las plataformas afectadas, el impacto y una
reproducción mínima sin credenciales reales.

## Modelo de despliegue

- El servidor escucha en loopback por defecto. Su API no autentica usuarios:
  publicar su puerto expone métricas y, si se configuran, imágenes de cámaras.
- Los instaladores crean tokens para los agentes. El binario ejecutado a mano
  permite omitir el token; configura `--token-file` en instalaciones reales.
- HTTP no cifra el token. Limita el acceso mediante firewall/red privada;
  utiliza un túnel seguro o HTTPS fuera de una LAN de confianza.
- El proxy Docker sólo permite listar contenedores. El agente no debe acceder
  directamente al socket de Docker ni pertenecer al grupo `docker`.
- `hwdash-update` ejecuta instaladores como root después de verificar firma y
  hashes. Conserva la copia de staging a un directorio de root, el rechazo de
  enlaces y rutas no admitidas y los argumentos fijos de sudoers.
- La clave privada de publicación permite autorizar código privilegiado:
  mantenla fuera del repositorio. Un fork debe configurar sus propios firmantes.

## Antes de hacer público el repositorio

Revisa archivos, historial, ramas, etiquetas y logs/artefactos de Actions. Una
credencial detectada debe revocarse o rotarse; borrarla en un commit no la retira
del historial. Consulta [la lista de publicación](docs/publication.md).
