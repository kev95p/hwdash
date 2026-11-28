# Avisos de terceros

La licencia MIT de la raíz cubre el código propio de hwdash. No sustituye las
licencias de sus dependencias ni las de herramientas, fuentes y drivers.

| Componente | Uso y licencia de referencia |
|---|---|
| LibreHardwareMonitorLib 0.9.6 | Dependencia del helper Windows; [MPL-2.0 y avisos del proyecto](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor). |
| PawnIO | Driver externo; [código y licencia del proyecto](https://github.com/namazso/PawnIO). El instalador lo descarga con hash fijado cuando se solicita. |
| .NET | Runtime incluido en el helper autocontenido; [licencia](https://github.com/dotnet/runtime/blob/main/LICENSE.TXT) y [avisos](https://github.com/dotnet/runtime/blob/main/THIRD-PARTY-NOTICES.TXT). |
| Preact | Interfaz; [MIT](https://github.com/preactjs/preact/blob/main/LICENSE). |
| Barlow y Barlow Condensed | Fuentes distribuidas en `web/public/fonts`; licencias OFL-1.1 junto a los archivos, también copiadas al build web. |
| Skills frontend-design y webapp-testing | Herramientas de desarrollo de Anthropic, Apache-2.0; texto de licencia en cada directorio de `.agents/skills/`. |
| Impeccable | Herramienta de desarrollo de Paul Bakaus, Apache-2.0; licencia, avisos y procedencia en `.claude/skills/impeccable/`. |
| NVML | Biblioteca suministrada por el controlador NVIDIA, cargada dinámicamente; hwdash no redistribuye el driver. |

Las dependencias transitivas también tienen sus propias licencias. Los archivos
`Cargo.lock`, `web/package-lock.json` y `sensors/hwdash-sensors.csproj` identifican
las dependencias de cada ecosistema; la resolución transitiva de NuGet se obtiene
tras el restore. Antes de publicar binarios, revisa el inventario resuelto e
incluye los textos y avisos exigidos por cada dependencia. Este resumen no es
un inventario exhaustivo ni certifica la revisión de redistribución.

Los paquetes generados incluyen `LICENSE` y este archivo. Los paquetes de
OpenWrt sólo aceptan los archivos expresamente previstos por su verificador;
si añades avisos al paquete, actualiza también esa lista y su manifiesto firmado.
