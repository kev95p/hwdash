#!/usr/bin/env python3
"""Comprueba contratos de distribución en temporales, sin Docker ni SSH reales."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class DistributionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="hwdash-distribution-")
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        for directory in ("scripts", "deploy"):
            shutil.copytree(ROOT / directory, self.repo / directory,
                            ignore=shutil.ignore_patterns("hosts.local.conf", "hosts.conf", "__pycache__"))
        for name in ("LICENSE", "THIRD_PARTY_NOTICES.md", "THIRD_PARTY_LICENSES.txt"):
            shutil.copy2(ROOT / name, self.repo / name)
        self.bin = self.repo / "fake-bin"
        self.bin.mkdir()
        self.env = dict(os.environ, PATH=f"{self.bin}:{os.environ['PATH']}")
        for name in ("HWDASH_HOSTS_FILE", "HWDASH_SIGNING_KEY", "HWDASH_RELEASE_SIGNERS", "HWDASH_BUILD"):
            self.env.pop(name, None)
        self.env["HWDASH_SIGNING_KEY"] = str(self.repo / "missing-key")
        self.fake("ssh", "echo 'SSH real prohibido en estas pruebas' >&2; exit 99")
        self.fake("docker", "exit 98")
        self.fake("npm", "mkdir -p web/dist; echo simulador > web/dist/index.html")

    def fake(self, name, body):
        p = self.bin / name
        p.write_text("#!/bin/sh\nset -eu\n" + body + "\n")
        p.chmod(0o755)

    def run_script(self, name, *args, success=True):
        result = subprocess.run(["bash", str(self.repo / "scripts" / name), *args],
                                cwd=self.repo, env=self.env, text=True, capture_output=True)
        if success:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def fake_build(self):
        # La ruta depende de los parámetros realmente enviados a Docker.
        self.fake("docker", '''
for arg in "$@"; do
  case "$arg" in
    TARGET=*) target=${arg#TARGET=} ;;
    CRATE=*) crate=${arg#CRATE=} ;;
  esac
done
if [ -n "${target:-}" ]; then
  mkdir -p "target/docker/$target/release"
  suffix=
  [ "$target" != x86_64-pc-windows-gnu ] || suffix=.exe
  echo binario > "target/docker/$target/release/$crate$suffix"
else
  mkdir -p sensors/bin/publish
  echo helper > sensors/bin/publish/hwdash-sensors.exe
fi''')

    def test_missing_or_invalid_inventory_fails_before_network_and_build(self):
        result = self.run_script("update-agents.sh", success=False)
        self.assertIn("Falta el inventario", result.stderr)
        hosts = self.repo / "bad.conf"
        for content in ("equipo -oProxyCommand=mal linux-arm64 staging\n",
                        "equipo host linux-arm64 ../otra\n", "# vacío\n",
                        "a host linux-arm64 staging\na host linux-arm64 staging\n"):
            hosts.write_text(content)
            result = self.run_script("update-agents.sh", "--hosts", str(hosts), success=False)
            self.assertNotIn("==> comprobaciones", result.stdout)
            self.assertNotIn("SSH real", result.stderr)

    def test_custom_inventory_and_missing_arguments(self):
        hosts = self.repo / "custom.conf"
        hosts.write_text("equipo usuario@host linux-arm64 hwdash-agent-install\n")
        result = self.run_script("update-agents.sh", "--hosts", str(hosts), "--no-build",
                                 "--only", "otro", success=False)
        self.assertIn("Ningún equipo seleccionado", result.stderr)
        for option in ("--hosts", "--only"):
            self.assertIn("Falta el valor", self.run_script("update-agents.sh", option, success=False).stderr)

    def test_invalid_platform_and_missing_key_fail_before_docker(self):
        self.run_script("build-release.sh", "--platforms", "desconocida", success=False)
        self.run_script("build-release.sh", "--platforms", success=False)
        self.run_script("build-release.sh", "--platforms", "pi,", success=False)
        result = self.run_script("build-release.sh", "--platforms", "linux-arm64", "--sign", success=False)
        self.assertIn("Falta la clave privada", result.stderr)
        self.run_script("sign-package.sh", ".", "linux-arm64", "LICENSE", "/bin/a", "a", success=False)

    def test_unsigned_selected_platform_preserves_other_packages(self):
        self.fake_build()
        keep = self.repo / "dist" / "otro" / "keep"
        keep.parent.mkdir(parents=True)
        keep.write_text("conservar")
        stale = self.repo / "dist" / "linux-arm64" / "manifest.sig"
        stale.parent.mkdir(parents=True)
        stale.write_text("firma antigua")
        self.run_script("build-release.sh", "--platforms", "linux-arm64", "--no-sign")
        package = stale.parent
        self.assertTrue((package / "hwdash-agent").is_file())
        self.assertTrue((package / "LICENSE").is_file())
        self.assertFalse(stale.exists())
        self.assertEqual(keep.read_text(), "conservar")
        self.assertFalse((self.repo / "dist/pi").exists())

    def test_windows_and_pi_package_layout(self):
        self.fake_build()
        self.run_script("build-release.sh", "--platforms", "pi,windows", "--no-sign")
        for path in ("dist/pi/hwdash-server", "dist/pi/web/index.html", "dist/pi/deploy/release_signers",
                     "dist/windows/hwdash-agent.exe", "dist/windows/hwdash-sensors.exe",
                     "dist/hwdash-agent-windows.zip"):
            self.assertTrue((self.repo / path).is_file(), path)

    def test_signed_openwrt_notice_files_and_tamper_rejection(self):
        self.fake_build()
        key = self.repo / "test-key"
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(key)], check=True)
        signers = self.repo / "custom-signers"
        signers.write_text("hwdash-release " + key.with_suffix(".pub").read_text())
        self.env.update(HWDASH_SIGNING_KEY=str(key), HWDASH_RELEASE_SIGNERS=str(signers))
        self.run_script("build-release.sh", "--platforms", "openwrt-arm64,linux-arm64", "--sign")
        self.assertEqual((self.repo / "dist/linux-arm64/release_signers").read_text(), signers.read_text())
        # La firma y la lista exacta de archivos pasan antes de intentar SSH.
        result = self.run_script("deploy-openwrt.sh", "router-ejemplo", success=False)
        self.assertIn("SSH real prohibido", result.stderr)
        (self.repo / "dist/openwrt-arm64/hwdash-agent").write_text("alterado")
        result = self.run_script("deploy-openwrt.sh", "router-ejemplo", success=False)
        self.assertNotIn("SSH real prohibido", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
