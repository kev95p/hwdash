# Compilar y distribuir paquetes

## Compilación local

Desde la raíz, con Docker y Node.js 24 LTS para paquetes no nativos:

```sh
./scripts/build-release.sh --platforms linux-x86_64 --no-sign
./scripts/build-release.sh --platforms pi,windows,linux-arm64,openwrt-arm64 --no-sign
# Sólo en un Mac; no requiere Docker:
./scripts/build-release.sh --platforms macos --no-sign
```

Sin `--platforms`, compila todas las plataformas disponibles en el host; macOS
sólo se incluye en un Mac. Conserva los paquetes de otras plataformas en `dist/`.
Docker ejecuta contenedores ARM64; un host x64 necesita soporte de emulación
binfmt/QEMU. El workflow de GitHub usa un runner ARM64 nativo. Los binarios glibc se construyen con `rust:1-bullseye` (glibc 2.31).
El helper fija .NET 10.0.15, restaura NuGet en modo bloqueado y el paquete macOS tiene la arquitectura del Mac que compila.

Compilar nunca despliega. Los paquetes sin firma permiten instalación manual;
`hwdash-update` los rechaza. No confundas un checksum con autenticidad del publicador.

## Firma para tu instalación o fork

La clave pública versionada en `deploy/release_signers` representa al publicador
original. No es secreta. Para autorizar tus propias compilaciones:

```sh
mkdir -p ~/.config/hwdash
chmod 700 ~/.config/hwdash
ssh-keygen -t ed25519 -f ~/.config/hwdash/release_key -C hwdash-release
mkdir -p .local
# El formato allowed_signers exige identidad + clave pública.
{ printf 'hwdash-release '; cat ~/.config/hwdash/release_key.pub; } > .local/release_signers
HWDASH_RELEASE_SIGNERS=.local/release_signers ./scripts/build-release.sh --platforms linux-x86_64 --sign
```

Usa contraseña para la clave y un agente SSH si automatizas la firma.
`HWDASH_SIGNING_KEY` permite otra ruta de clave privada. El archivo de firmantes
personalizado se copia al paquete como `release_signers`. El build verifica la
firma contra ese archivo y falla si falta la clave o la firma no está autorizada.
Windows conserva su flujo de instalación manual/SSH; `--sign` firma los manifiestos
de las plataformas Unix, no crea una firma Authenticode del ejecutable Windows.

La primera instalación manual configura los firmantes del equipo. Las siguientes
actualizaciones deben verificarse contra su confianza existente; no la reemplaces
para aceptar una descarga desconocida. Para rotar claves, distribuye primero
los nuevos firmantes mediante una actualización autorizada por la clave anterior.
Nunca omitas las verificaciones ni amplíes la regla de sudoers.

## Artefactos de GitHub Actions

El workflow manual **Paquetes** genera archivos `.tar.gz` por plataforma, el zip
Windows y `SHA256SUMS`. Son artefactos sin firma, no una release publicada.
El workflow no recibe claves ni despliega. El artefacto macOS incluye su arquitectura
en el nombre. La selección de runners puede depender de la disponibilidad de GitHub.

Para una release pública, ejecuta los checks, revisa dependencias y avisos de
redistribución, compila desde un tag limpio, firma localmente y publica los
archivos revisados junto con checksums y la clave pública del publicador.
No publiques logs, inventarios ni archivos privados. Esta preparación no crea
un tag, commit, release ni cambia la visibilidad del repositorio.
