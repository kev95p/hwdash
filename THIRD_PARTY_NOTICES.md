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

El [inventario revisado](third-party/inventory.json) identifica las versiones
resueltas de Cargo, NuGet y el frontend; [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt)
conserva los textos de licencia, avisos y enlaces al código fuente de terceros.
Las dependencias MPL se usan sin modificar y el índice enlaza el commit de origen.
Los crates generados de objc2 conservan también la aclaración de upstream sobre
su derivación de SDK de Apple. Los controladores externos no se redistribuyen.

El helper fija el runtime .NET 10.0.15 y `sensors/packages.lock.json` fija NuGet.
La CI comprueba que todas las versiones de los lockfiles están cubiertas por el
inventario. Si actualizas dependencias, revisa sus licencias, conserva los textos
y avisos correspondientes y actualiza el inventario antes de publicar paquetes.
Los avisos se recopilaron de los paquetes resueltos, sus repositorios oficiales y
la distribución de Rust; pueden cubrir más componentes que un binario concreto.

Los paquetes generados incluyen `LICENSE`, este resumen y `THIRD_PARTY_LICENSES.txt`.
OpenWrt sólo admite los archivos expresamente previstos por su verificador;
si añades archivos al paquete, actualiza su lista y su manifiesto firmado.
