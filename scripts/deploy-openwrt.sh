#!/usr/bin/env bash
# Despliegue OpenWrt por SSH de root. Firma verificada en el Mac antes de enviar.
# No usa ni debilita hwdash-update: OpenWrt no tiene ssh-keygen -Y ni systemd.
set -euo pipefail
cd "$(dirname "$0")/.."
HOST=${1:?Uso: scripts/deploy-openwrt.sh alias-ssh}
PKG=dist/openwrt-arm64
ssh-keygen -Y verify -f "${HWDASH_RELEASE_SIGNERS:-deploy/release_signers}" -I hwdash-release -n hwdash-release \
    -s "$PKG/manifest.sig" < "$PKG/manifest" >/dev/null
python3 - "$PKG" <<'PY'
import hashlib,pathlib,sys
p=pathlib.Path(sys.argv[1]); listed=set()
text=(p/'manifest').read_text()
assert '\nplatform=openwrt-arm64\n' in text
for line in text.splitlines():
    if line.startswith('sha256 '):
        _,expected,name=line.split()
        assert name in ('hwdash-agent','hwdash-agent.init','install-agent.sh','LICENSE','THIRD_PARTY_NOTICES.md','THIRD_PARTY_LICENSES.txt'),name
        f=p/name
        assert not f.is_symlink() and hashlib.sha256(f.read_bytes()).hexdigest()==expected,name
        listed.add(name)
assert listed=={'hwdash-agent','hwdash-agent.init','install-agent.sh','LICENSE','THIRD_PARTY_NOTICES.md','THIRD_PARTY_LICENSES.txt'}
assert {f.name for f in p.iterdir()}==listed|{'manifest','manifest.sig'}
PY
SSH=(ssh -o BatchMode=yes -o ConnectTimeout=10)
# id se evalúa en el router, no en el equipo que despliega.
# shellcheck disable=SC2016
"${SSH[@]}" "$HOST" 'test "$(id -u)" = 0 && test -f /etc/openwrt_release && mkdir -p /root/hwdash-agent-install && chmod 700 /root/hwdash-agent-install'
COPYFILE_DISABLE=1 tar --no-xattrs -C "$PKG" -cf - . | "${SSH[@]}" "$HOST" 'tar xf - -C /root/hwdash-agent-install'
# $1/$2/$3 son campos de awk; deben llegar intactos al router.
# shellcheck disable=SC2016
"${SSH[@]}" "$HOST" 'cd /root/hwdash-agent-install && awk '\''$1=="sha256" {print $2 "  " $3}'\'' manifest | sha256sum -c - && sh ./install-agent.sh'
