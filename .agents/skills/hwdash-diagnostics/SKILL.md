---
name: hwdash-diagnostics
description: Diagnosticar métricas ausentes, desconexiones o problemas del kiosco de hwdash mediante lecturas de API, servicios, logs y capturas de la Orange Pi y Windows.
---

# Diagnosticar hwdash

Lee `AGENTS.md` para comandos de diagnóstico y límites de
autorización; los destinos SSH están en `deploy/hosts.local.conf`. Usa `docs/guide.md`, sección 8, como referencia de resultados
previos. No incrustes credenciales en comandos, informes ni archivos del repo.

## Elegir el tramo que falla

1. Consulta `/api/health` y `/api/state` en la Pi por loopback. Usa timeouts
   finitos (por ejemplo `curl --connect-timeout 3 --max-time 5`) y resume estado,
   antigüedad de muestras y presencia de métricas, evitando volcar configuración.
2. Para desconexiones, consulta estado y logs recientes de `hwdash-server`.
   Para errores de imagen o arranque, consulta también `hwdash-kiosk` y solicita
   una captura con el procedimiento `grim` de AGENTS.md si el acceso lo permite.
3. En Windows consulta el servicio mediante PowerShell/WMI, sin depender de
   palabras en inglés en la salida. Distingue agente caído de sensores ausentes:
   CPU/RAM pueden llegar aunque falle LHM o NVML.
4. Si un host no responde, verifica SSH con timeout y los hosts conocidos de
   la LAN antes de concluir que cambió de IP. Usa SSH con `BatchMode=yes` y
   `ConnectTimeout=5` para evitar prompts bloqueantes.

Usa CodeGraph para seguir `source`, `collector`, `sampler`, `lhm`, `nvml` y
`helper` según la evidencia. Compara el dato que falta con sus fuentes y el
tratamiento de `None`; no interpretes cero como lectura válida automáticamente.

## Límites y resultado

El diagnóstico es de lectura. Activar mocks en la Pi, instalar dependencias,
desplegar, reiniciar servicios o equipos y cambiar firewall requiere autorización
según AGENTS.md. Si sudo pide contraseña, pídela al usuario; no la adivines ni
guardes. No muestres tokens: una consulta autenticada debe mantener el secreto
en una tubería sin imprimirlo, con trazas del shell desactivadas.

Reporta evidencia por tramo (agente → servidor → SSE → kiosco), causa confirmada
o hipótesis, y la corrección propuesta. Marca lo que no pudo comprobarse.
