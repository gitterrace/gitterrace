#!/usr/bin/env python3
"""base_configs.py [--repo DIR] [--check] [--effective FILE]
    The shared bases for the prose, secret and format tools, and the check that a product keeps to
    them. configs/drift.py runs the same check. Exit 0 when the product's effective config carries
    every base value, 1 with one line per problem.
    - .vale.ini: vale cannot extend a file, so the product repeats the base lines (StylesPath,
      MinAlertLevel, the proselint pin, the rule switches of [*.md]). Extra packages, styles and
      sections are the product's own.
    - .markdownlint-cli2.jsonc: config.extends names the kit's markdownlint-base.jsonc, and the
      product's own keys must not change a base rule. markdownlint-cli2 extends the `config`
      object only, so customRules and ignores stay in the product.
    - .gitleaks.toml: carries gitleaks-base.toml (not extended: gitleaks 8.30.1 drops a targetRules
      allowlist from an extended file). No allowlist hides the kit manifest from every rule.
    - .prettierrc.json, .editorconfig: carry prettierrc-base.json and editorconfig-base.ini.
    --effective FILE prints today's FILE alone, parsed and not merged with any base: the old side of
    a neutrality proof, for vale, markdownlint and gitleaks alike. --proposed FILE --overlay PATH
    prints the base with the overlay merged in, the full new side. --neutral FILE --overlay PATH
    diffs the two, one line per key that differs, exit 1 when any does. The base merged into the old
    file could not prove neutrality.
Python 3.11 or newer, standard library only. A file the product does not have is not checked."""
import argparse
import json
import re
import sys
from pathlib import Path

import tomllib

HERE = Path(__file__).resolve().parent.parent
KITS = ('vendor/schwarzwald/kit', 'schwarzwald/kit')
MARKDOWNLINT = '.markdownlint-cli2.jsonc'
# The kit's manifest, in each place a copy has sat. An allowlist that names it must name a rule.
MANIFESTS = [f'{k}/manifest.json' for k in KITS] + ['shared/schwarzwald/manifest.json', 'theme/schwarzwald/manifest.json']


def merge(base, over):
    """The base with over on top: tables merge by key, lists gain the items they lack, a scalar of
    over wins."""
    if isinstance(base, dict) and isinstance(over, dict):
        return {k: merge(base[k], over[k]) if k in base and k in over else over.get(k, base.get(k)) for k in {*base, *over}}
    if isinstance(base, list) and isinstance(over, list):
        return base + [x for x in over if x not in base]
    return over


def missing(base, have, path=''):
    """One line per base key the config drops or changes, and per base list item it drops."""
    out = []
    for k, v in base.items():
        here = f'{path}{k}'
        if k not in have:
            out.append(f'{here}: dropped')
        elif isinstance(v, dict):
            out += missing(v, have[k], here + '.') if isinstance(have[k], dict) else [f'{here}: not a table']
        elif isinstance(v, list):
            out += [f'{here}: drops {item!r}' for item in v if not isinstance(have[k], list) or item not in have[k]]
        elif have[k] != v:
            out.append(f'{here}: is {have[k]!r}, base has {v!r}')
    return out


def jsonc(text):
    """JSON with // and /* */ comments and trailing commas, which markdownlint-cli2 reads."""
    out, i, n, string = [], 0, len(text), False
    while i < n:
        c = text[i]
        if string:
            out.append(c)
            if c == '\\' and i + 1 < n:
                out.append(text[i + 1])
                i += 1
            elif c == '"':
                string = False
        elif c == '"':
            string = True
            out.append(c)
        elif text.startswith('//', i):
            i = text.find('\n', i) if text.find('\n', i) >= 0 else n
            continue
        elif text.startswith('/*', i):
            i = text.find('*/', i) + 2 if text.find('*/', i) >= 0 else n
            continue
        else:
            out.append(c)
        i += 1
    return json.loads(re.sub(r',(\s*[}\]])', r'\1', ''.join(out)))


def ini(text):
    """key = value lines of an ini file as {section: {key: value}}, with the lines before any
    section under ''. A section named twice is one section, as Vale and EditorConfig read it."""
    out, here = {'': {}}, ''
    for line in text.splitlines():
        line = line.strip()
        if not line or line[0] in '#;':
            continue
        if line.startswith('[') and line.endswith(']'):
            here = line[1:-1]
            out.setdefault(here, {})
        elif '=' in line:
            k, v = line.split('=', 1)
            out[here][k.strip()] = v.strip()
    return out


def ini_problems(base, have, name, lists=()):
    """One line per base ini key the product drops or changes. A key in `lists` is a comma list the
    product may extend: every base item must be in it."""
    out = []
    for section, keys in base.items():
        for k, v in keys.items():
            got = have.get(section, {}).get(k)
            where = f'{name}: [{section}] {k}' if section else f'{name}: {k}'
            if got is None:
                out.append(f'{where}: dropped, base has {v!r}')
            elif k in lists:
                out += [f'{where}: drops {item!r}' for item in v.split(',') if item.strip() not in (x.strip() for x in got.split(','))]
            elif got != v:
                out.append(f'{where}: is {got!r}, base has {v!r}')
    return out


def kit_paths(name):
    return [f'{kit}/configs/{name}' for kit in KITS]


def raw(repo, name):
    """Today's product file alone, parsed, with no base merged in."""
    path = repo / name
    if name in ('.vale.ini', '.editorconfig'):
        return ini(path.read_text())
    if name == MARKDOWNLINT:
        return jsonc(path.read_text())
    if name == '.prettierrc.json':
        return json.loads(path.read_text())
    return tomllib.loads(path.read_text())


BASES = {'.vale.ini': 'vale-base.ini', '.editorconfig': 'editorconfig-base.ini', MARKDOWNLINT: 'markdownlint-base.jsonc',
         '.prettierrc.json': 'prettierrc-base.json', '.gitleaks.toml': 'gitleaks-base.toml'}


def proposed(name, overlay_text):
    """The full config a product reads once it holds the base plus the overlay text (the lines it
    keeps of its own). markdownlint: the overlay's config is merged over the base config."""
    base_text = (HERE / BASES[name]).read_text()
    if name in ('.vale.ini', '.editorconfig'):
        return merge(ini(base_text), ini(overlay_text))
    if name == MARKDOWNLINT:
        over = jsonc(overlay_text)
        cfg = {k: v for k, v in over.get('config', {}).items() if k != 'extends'}
        return {**{k: v for k, v in over.items() if k != 'config'}, 'config': merge(jsonc(base_text), cfg)}
    if name == '.prettierrc.json':
        return merge(json.loads(base_text), json.loads(overlay_text))
    return merge(tomllib.loads(base_text), tomllib.loads(overlay_text))


def old_view(name, old):
    """The old file as the tool reads it, so it compares with proposed(): for markdownlint,
    `extends` is not a rule."""
    if name == MARKDOWNLINT:
        old = dict(old)
        old['config'] = {k: v for k, v in old.get('config', {}).items() if k != 'extends'}
    return old


def diff(old, new, path=''):
    """One line per key whose value differs, per key only one side has, and per list item only one
    side has."""
    out = []
    for k in sorted({*old, *new}):
        here = f'{path}{k}'
        if k not in new:
            out.append(f'{here}: only in old')
        elif k not in old:
            out.append(f'{here}: only in new')
        elif isinstance(old[k], dict) and isinstance(new[k], dict):
            out += diff(old[k], new[k], here + '.')
        elif isinstance(old[k], list) and isinstance(new[k], list):
            out += [f'{here}: only in old: {x!r}' for x in old[k] if x not in new[k]]
            out += [f'{here}: only in new: {x!r}' for x in new[k] if x not in old[k]]
        elif old[k] != new[k]:
            out.append(f'{here}: old {old[k]!r}, new {new[k]!r}')
    return out


def neutral(repo, name, overlay):
    """The diff between today's file alone and the base plus the overlay. Empty means neutral."""
    return diff(old_view(name, raw(repo, name)), proposed(name, Path(overlay).read_text()))


def markdownlint_problems(repo):
    data = jsonc((repo / MARKDOWNLINT).read_text())
    ext = data.get('config', {}).get('extends')
    want = [f'./{p}' for p in kit_paths('markdownlint-base.jsonc')]
    out = []
    if ext is None or ext.removeprefix('./') not in (p.removeprefix('./') for p in want):
        out.append(f'config.extends is {ext!r}, want {want[0]!r}')
    cfg = {k: v for k, v in data.get('config', {}).items() if k != 'extends'}
    base = jsonc((HERE / 'markdownlint-base.jsonc').read_text())
    return out + missing(base, merge(base, cfg))


def hides_manifest(allow):
    """An allowlist table that skips the kit manifest for every rule."""
    paths = allow.get('paths', [])
    return not allow.get('targetRules') and any(re.search(p, m) for p in paths for m in MANIFESTS)


# Paths and values an allowlist that hides everything would match.
PROBE_PATHS = ('src/main.py', 'README.md', 'a/b/c.txt', 'docs/guide.md')
PROBE_VALUES = ('AKIAIOSFODNN7EXAMPLE', 'ghp_0123456789abcdefghijklmnopqrstuvwxyz', 'secret', 'x')


def hides_everything(allow):
    """Why an allowlist table hides every finding, or None: a path or regex matching every probe or
    the empty string, a stopword that is empty or a stub."""
    for p in allow.get('paths', []):
        if all(re.search(p, x) for x in PROBE_PATHS) or re.search(p, ''):
            return f'path {p!r} matches every path'
    for r in allow.get('regexes', []):
        if re.search(r, '') or all(re.search(r, x) for x in PROBE_VALUES):
            return f'regex {r!r} matches every value'
    for w in allow.get('stopwords', []):
        if len(w.strip()) < 3:
            return f'stopword {w!r} hides every value that holds it'
    return None


def gitleaks_allow_problems(a):
    """One line per way an allowlist table, global or rule scoped, hides too much."""
    out = []
    name = f'allowlist {a.get("description", "")!r}'
    if 'targetRules' in a and not a['targetRules']:
        out.append(f'{name}: targetRules is empty, so it is global')
    why = hides_everything(a)
    if why:
        out.append(f'{name}: hides everything, {why}')
    if not a.get('targetRules') and (a.get('regexes') or a.get('stopwords')):
        out.append(f'{name}: regexes or stopwords without targetRules hide values from every rule, give it targetRules')
    return out


def gitleaks_problems(repo):
    prod = tomllib.loads((repo / '.gitleaks.toml').read_text())
    base = tomllib.loads((HERE / 'gitleaks-base.toml').read_text())
    out = []
    if 'path' in prod.get('extend', {}):
        out.append('extend.path: not allowed, carry the base (an extended targetRules allowlist is lost on 8.30.1)')
    out += missing(base, prod)
    allows = [*prod.get('allowlists', []), *([prod['allowlist']] if 'allowlist' in prod else [])]
    out += [f'allowlist {a.get("description", "")!r}: hides the kit manifest from every rule, give it targetRules'
            for a in allows if hides_manifest(a)]
    for a in allows:
        out += gitleaks_allow_problems(a)
    for where, table in (('extend.', prod.get('extend', {})), ('', prod)):
        if table.get('disabledRules'):
            out.append(f'{where}disabledRules: switches off {table["disabledRules"]!r}')
    for r in prod.get('rules', []):
        for a in r.get('allowlists', []) + ([r['allowlist']] if 'allowlist' in r else []):
            out += [p for p in gitleaks_allow_problems(a) if 'hides everything' in p]
    return out


def problems(repo):
    out = []
    checks = [
        ('.vale.ini', lambda: ini_problems(ini((HERE / 'vale-base.ini').read_text()), ini((repo / '.vale.ini').read_text()), '.vale.ini', {'Packages'})),
        ('.editorconfig', lambda: ini_problems(ini((HERE / 'editorconfig-base.ini').read_text()), ini((repo / '.editorconfig').read_text()), '.editorconfig')),
        (MARKDOWNLINT, lambda: markdownlint_problems(repo)),
        ('.gitleaks.toml', lambda: gitleaks_problems(repo)),
        ('.prettierrc.json', lambda: missing(json.loads((HERE / 'prettierrc-base.json').read_text()), json.loads((repo / '.prettierrc.json').read_text()))),
    ]
    for name, check in checks:
        if (repo / name).is_file():
            out += [p if p.startswith(name) else f'{name}: {p}' for p in check()]
    return out


if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--repo', type=Path, default=Path.cwd())
    ap.add_argument('--check', action='store_true', help='the default')
    ap.add_argument('--effective', metavar='FILE', help="print today's FILE alone as JSON, no base merged")
    ap.add_argument('--proposed', metavar='FILE', help='print the base plus --overlay for FILE as JSON')
    ap.add_argument('--neutral', metavar='FILE', help="diff today's FILE against the base plus --overlay")
    ap.add_argument('--overlay', metavar='PATH', help='the file a product would keep beside the base')
    args = ap.parse_args()
    repo = args.repo.resolve()
    if args.effective:
        print(json.dumps(raw(repo, args.effective), indent=2, sort_keys=True))
        sys.exit(0)
    if (args.proposed or args.neutral) and not args.overlay:
        ap.error('--proposed and --neutral need --overlay')
    if args.proposed:
        print(json.dumps(proposed(args.proposed, Path(args.overlay).read_text()), indent=2, sort_keys=True))
        sys.exit(0)
    if args.neutral:
        found = neutral(repo, args.neutral, args.overlay)
        print('\n'.join(found) or 'neutral')
        sys.exit(1 if found else 0)
    found = problems(repo)
    print('\n'.join(found) or 'ok')
    sys.exit(1 if found else 0)
