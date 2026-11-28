#!/usr/bin/env python3
"""Comprueba que los lockfiles siguen cubiertos por el inventario revisado."""
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
inventory = json.loads((ROOT / 'third-party/inventory.json').read_text())['packages']
known = {(p['ecosystem'], p['name'].lower(), p['version']) for p in inventory}
required = set()
for package in tomllib.loads((ROOT / 'Cargo.lock').read_text())['package']:
    if package.get('source'):
        required.add(('cargo', package['name'].lower(), package['version']))
for target in json.loads((ROOT / 'sensors/packages.lock.json').read_text())['dependencies'].values():
    for name, package in target.items():
        required.add(('nuget', name.lower(), package['resolved']))
for path, package in json.loads((ROOT / 'web/package-lock.json').read_text())['packages'].items():
    if path and not package.get('dev', False):
        required.add(('npm', path.rsplit('node_modules/', 1)[-1].lower(), package['version']))
text = (ROOT / 'THIRD_PARTY_LICENSES.txt').read_text()
sections = set(re.findall(r'^===== TEXTO ([0-9a-f]+) =====$', text, re.M))
missing = required - known
empty = [p['name'] for p in inventory if not p['texts'] or not set(p['texts']) <= sections]
if missing or empty:
    for entry in sorted(missing):
        print('Dependencia pendiente de revisión:', *entry, file=sys.stderr)
    for name in empty:
        print('Falta texto de licencia:', name, file=sys.stderr)
    sys.exit(1)
print(f'Licencias: {len(required)} versiones resueltas cubiertas; {len(sections)} textos incluidos.')
