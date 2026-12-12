#!/usr/bin/env python3
"""pin-table: the one source of tool versions, its reader, and two checks.

The table is doctor-tools.table next to this file. One row per tool:

    name  level  package  pin  what it is for

`level` is required or better, `pin` is an exact version or `-` for no pin. A product may add
rows for tools only it uses (its own table, `--extra FILE`), but it may never redefine a row the
kit table has: one pin has one home.

  pin-table.py get <tool>             the pin, or - when the tool has none (exit 1 when unknown)
  pin-table.py list                   name level pin, one tool per line
  pin-table.py check [--strict]       installed tools against the table (what doctor.sh shows)
  pin-table.py drift FILE...          version strings in CI or scripts that differ from the table

Tools mise installs are not in the table: mise.toml (next to the kit or the product, or --mise FILE,
or SCHWARZWALD_MISE_TOML) is their one pin home, and the reader merges those pins in as `better`
rows. A table row for a tool mise.toml pins is an error. The table keeps only tools mise cannot
install (git, bash, brew-only guards) and tools not yet pinned in mise.toml.

Options before the command: --table FILE (default: the kit table), --mise FILE, --extra FILE (repeatable, or
the SCHWARZWALD_PINS_EXTRA environment variable, a colon separated list).

`check` exits 1 only when a required tool is missing; --strict also exits 1 on drift. `drift`
exits 1 on any difference. Runs under python 3.9 and needs nothing outside the standard library.
"""

import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
LEVELS = ("required", "better")
PIN = re.compile(r"^\d+(\.\d+)+$")
VERSION = re.compile(r"\d+(?:\.\d+)+")


class Row:
    def __init__(self, name, level, pkg, pin, note, origin):
        self.name, self.level, self.pkg, self.pin, self.note, self.origin = name, level, pkg, pin, note, origin


class Result:
    def __init__(self, row, status, have, fix):
        self.row, self.status, self.have, self.fix = row, status, have, fix

    @property
    def name(self):
        return self.row.name


def parse(text, origin):
    """The rows of one table. A bad row raises ValueError naming the origin and the line."""
    rows, seen = [], set()
    for n, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        f = line.split(None, 4)
        where = "%s:%d" % (origin, n)
        if len(f) < 4:
            raise ValueError("%s: a row has at least 4 fields (name level package pin)" % where)
        name, level, pkg, pin = f[:4]
        if level not in LEVELS:
            raise ValueError("%s: unknown level '%s' for %s, use required or better" % (where, level, name))
        if pin != "-" and not PIN.match(pin):
            raise ValueError("%s: pin '%s' for %s is not an exact version or -" % (where, pin, name))
        if name in seen:
            raise ValueError("%s: %s is listed twice" % (where, name))
        seen.add(name)
        rows.append(Row(name, level, pkg, pin, f[4] if len(f) > 4 else "", origin))
    return rows


MISE_PKG = {"typos": "typos-cli"}
MISE_SKIP = {"python", "node", "go", "rust"}  # runtimes the table lists as python3 or not at all


def mise_rows(text, origin):
    """Rows for the tools pinned in the [tools] table of a mise.toml, runtimes left out."""
    rows, inside = [], False
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if line.startswith("["):
            inside = line == "[tools]"
            continue
        m = re.match(r"^([\w.-]+)\s*=\s*[\"']v?(\d+(?:\.\d+)+)[\"']$", line)
        if inside and m and m.group(1) not in MISE_SKIP:
            rows.append(Row(m.group(1), "better", MISE_PKG.get(m.group(1), m.group(1)), m.group(2), "pinned in mise.toml", origin))
    return rows


def find_mise(table):
    env = os.environ.get("SCHWARZWALD_MISE_TOML")
    if env:
        return env
    d = os.path.dirname(os.path.abspath(table))
    # Up to the checkout root (a dir with .git) or 6 levels: <product>/vendor/schwarzwald/kit/tools is 4 deep.
    for _ in range(6):
        if os.path.isfile(os.path.join(d, "mise.toml")):
            return os.path.join(d, "mise.toml")
        if os.path.exists(os.path.join(d, ".git")) or d == os.path.dirname(d):
            break
        d = os.path.dirname(d)
    return None


def merge(base, extra):
    """The kit rows plus a product's own. Redefining a kit row is an error."""
    have = {r.name for r in base}
    for r in extra:
        if r.name in have and r.origin.endswith("mise.toml"):
            raise ValueError("%s: %s is pinned in mise.toml, mise.toml owns it, drop the table row" % (r.origin, r.name))
        if r.name in have:
            raise ValueError("%s: %s is already in the kit table, the kit table owns every shared pin" % (r.origin, r.name))
        have.add(r.name)
    return list(base) + list(extra)


def load(table=None, extras=(), mise=None):
    table = table or os.path.join(HERE, "doctor-tools.table")
    with open(table) as f:
        rows = parse(f.read(), table)
    mise = mise or find_mise(table)
    if mise and not os.path.isfile(mise):
        raise ValueError("%s: no such mise.toml (named by --mise or SCHWARZWALD_MISE_TOML)" % mise)
    if mise:
        with open(mise) as f:
            rows = merge(rows, mise_rows(f.read(), mise))
    else:
        # Trade-off: a warning, not a failure. A product without mise.toml still has the table's own
        # pins, and failing would block doctor there. A tool only mise pins is then unknown, so say so.
        print("pin-table: warning: no mise.toml found, the pins of mise-installed tools are not in the table", file=sys.stderr)
    for e in extras:
        with open(e) as f:
            rows = merge(rows, parse(f.read(), e))
    return rows


def _which(name, dirs):
    for d in dirs:
        p = os.path.join(d, name)
        if os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    return None


def _version(path):
    try:
        p = subprocess.run([path, "--version"], capture_output=True, text=True, timeout=20)
        m = VERSION.search(p.stdout + p.stderr)
        return m.group(0) if m else ""
    except (OSError, subprocess.TimeoutExpired):
        return ""


def _mise_which(name, dirs):
    """The path `mise which NAME` gives, or None (no mise, or mise has not installed it)."""
    mise = _which("mise", dirs)
    if not mise:
        return None
    try:
        p = subprocess.run([mise, "which", name], capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return None
    path = p.stdout.strip()
    return path if p.returncode == 0 and path and os.access(path, os.X_OK) else None


def check(rows, dirs=None):
    """Installed against the table: ok, drift (another version) or missing. A tool mise installed
    at the pin is ok whether PATH reaches it through a shim or not."""
    dirs = dirs if dirs is not None else os.environ.get("PATH", "").split(os.pathsep)
    out = []
    for r in rows:
        path = _which(r.name, dirs)
        viamise = _mise_which(r.name, dirs) if r.pin != "-" else None
        if not path and not viamise:
            out.append(Result(r, "missing", "", "brew install %s" % r.pkg))
            continue
        have = ""
        if r.pin != "-":
            have = _version(path) if path else ""
            if have != r.pin and viamise:
                have = _version(viamise)
        if r.pin == "-" or have == r.pin:
            out.append(Result(r, "ok", have, "-"))
        else:
            out.append(Result(r, "drift", have, "install %s %s" % (r.pkg, r.pin)))
    return out


def drift(rows, files):
    """(file, line, tool, version) for each version string in `files` that is not the pin."""
    found = []
    for r in rows:
        if r.pin == "-":
            continue
        names = "|".join(re.escape(x) for x in sorted({r.name, r.pkg}, key=len, reverse=True))
        pat = re.compile(r"(?<![\w./-])(?:%s)(?![\w-])\s*(?:version)?\s*(?:==|[=:@ ])\s*[\"']?v?(\d+(?:\.\d+)+)" % names)
        for path in files:
            try:
                with open(path, errors="replace") as f:
                    lines = f.read().splitlines()
            except OSError:
                continue
            for n, line in enumerate(lines, 1):
                for m in pat.finditer(line):
                    if m.group(1) != r.pin:
                        found.append((path, n, r.name, m.group(1)))
    return sorted(found, key=lambda t: (t[0], t[1], t[2]))


def main(argv):
    table, extras, args = None, [e for e in os.environ.get("SCHWARZWALD_PINS_EXTRA", "").split(":") if e], list(argv)
    mise = None
    while args and args[0] in ("--table", "--extra", "--mise"):
        if len(args) < 2:
            print("pin-table: %s needs a file" % args[0], file=sys.stderr)
            return 2
        if args[0] == "--table":
            table = args[1]
        elif args[0] == "--mise":
            mise = args[1]
        else:
            extras.append(args[1])
        args = args[2:]
    if not args:
        print(__doc__.strip().split("\n\n")[0], file=sys.stderr)
        return 2
    cmd, rest = args[0], args[1:]
    try:
        rows = load(table, extras, mise)
    except (OSError, ValueError) as e:
        print("pin-table: %s" % e, file=sys.stderr)
        return 2
    if cmd == "get" and len(rest) == 1:
        for r in rows:
            if r.name == rest[0]:
                print(r.pin)
                return 0
        print("pin-table: no tool %s in the table" % rest[0], file=sys.stderr)
        return 1
    if cmd == "rows" and not rest:
        for r in rows:
            print(r.name, r.level, r.pkg, r.pin, r.note)
        return 0
    if cmd == "list" and not rest:
        for r in rows:
            print(r.name, r.level, r.pin)
        return 0
    if cmd == "check" and rest in ([], ["--strict"]):
        rc = 0
        for res in check(rows):
            detail = res.have or ("not on PATH" if res.status == "missing" else "")
            print(res.status, res.name, detail, "->", res.fix)
            if res.status == "missing" and res.row.level == "required":
                rc = 1
            if res.status == "drift" and rest:
                rc = 1
        return rc
    if cmd == "drift" and rest:
        by = {r.name: r for r in rows}
        found = drift(rows, rest)
        for path, n, tool, ver in found:
            print("%s:%d: %s %s but the table pins %s" % (path, n, tool, ver, by[tool].pin))
        return 1 if found else 0
    print("usage: pin-table.py [--table FILE] [--extra FILE] get TOOL | list | rows | check [--strict] | drift FILE...", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
