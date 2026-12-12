"""The one way kit Python runs a lint or format tool: the version mise.toml pins, never whatever is
first on PATH. tool(name, root) gives the binary's path or raises PinError with the reason.

A tool root/mise.toml pins is taken from `mise which` when mise exists, else from PATH, and its
--version must name the pin. A repo with a mise.toml that does not pin the tool fails. A repo
without mise.toml (a product that pins tools elsewhere) gets PATH's tool unchecked. The same rules
in shell: lint/lib/pinned.sh. A fuzzy pin ("3", "latest") names no --version line and fails closed.
"""

from __future__ import annotations

import re
import shutil
import subprocess
from pathlib import Path


class PinError(Exception):
    pass


def pin(name: str, root: Path) -> str:
    """The version root/mise.toml [tools] pins for name, '' when none (a stdlib read, no tomllib)."""
    f = Path(root) / 'mise.toml'
    if not f.is_file():
        return ''
    on = False
    for line in f.read_text(encoding='utf-8').splitlines():
        line = re.sub(r'\s*#.*', '', line).strip()
        if line.startswith('['):
            on = line == '[tools]'
        elif on and '=' in line:
            k, v = (s.strip().strip('"') for s in line.split('=', 1))
            if k == name:
                return v
    return ''


def version_text(binary: str, name: str) -> str:
    args = [binary, 'version'] if name == 'gitleaks' else [binary, '--version']
    r = subprocess.run(args, capture_output=True, text=True, check=False)
    return '\n'.join((r.stdout + r.stderr).splitlines()[:3])


def tool(name: str, root: Path) -> str:
    root = Path(root)
    if not (root / 'mise.toml').is_file():
        found = shutil.which(name)
        if not found:
            raise PinError(f'{name} is not installed: mise install {name}, or your package manager')
        return found
    want = pin(name, root)
    if not want:
        raise PinError(f"{name} is not pinned in {root / 'mise.toml'} [tools]: pin it, PATH's version must not decide")
    found = ''
    if shutil.which('mise'):
        r = subprocess.run(['mise', 'which', name], cwd=root, capture_output=True, text=True, check=False)
        found = r.stdout.strip() if r.returncode == 0 else ''
    found = found or shutil.which(name) or ''
    if not found:
        raise PinError(f'{name} {want} is not installed: mise install {name}')
    got = version_text(found, name)
    if not re.search(rf'(^|[^0-9.]){re.escape(want)}([^0-9.]|$)', got):
        first = got.splitlines()[0] if got else 'no version'
        raise PinError(f'{name} at {found} is {first}, mise.toml pins {want}: mise install {name}, run through mise exec --')
    return found
