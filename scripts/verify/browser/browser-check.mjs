#!/usr/bin/env node
// Browser checks for the served pages, one harness. Serves a temp repository with a given binary
// on a free port and runs the checks below in real browsers. Not in `make check`: it needs
// browsers. Run it with `make browser-check BIN=target/debug/git-terrace`.
//
//   node scripts/verify/browser/browser-check.mjs [--bin PATH] [--checks a,b]
//        [--browsers webkit,chromium,firefox] [--tabs 8,12] [--from-disk]
//        [--tier behavior|pixel|all] [--pixel-ref] [--list]
//
// Every check is an export of a scripts/verify/browser/*-lib.mjs `checks(env)`, described where it
// is defined. `--checks` names them in kebab-case; an unknown name prints the list.
//
// --from-disk serves crates/gitterrace-web/static/*.js and *.css from the working tree over the
// (possibly older) binary's copies, to test edits before a rebuild. Playwright comes from
// $PLAYWRIGHT_CORE or the repo's node_modules, installed by `make browser-deps` (see
// lib/browser-lib.mjs).
import {
  readFileSync,
  readdirSync,
  writeFileSync,
  mkdirSync,
  mkdtempSync,
  existsSync,
} from 'node:fs';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
import {
  root,
  RESCAN_SECS,
  loadPlaywright,
  launch,
  guard,
  routeFromDisk,
  makeRepo,
  fixtureState,
  fixtureDrift,
  serve,
  openPage,
  reporter,
  sh,
  removeAll,
} from '../../lib/browser-lib.mjs';
import { holdDisplay } from './display-lib.mjs';

const arg = (k, d) => { const i = process.argv.indexOf(k); return i < 0 ? d : process.argv[i + 1]; };
const bin = resolve(arg('--bin', join(root, 'target/debug/git-terrace')));
const fromDisk = process.argv.includes('--from-disk');
const tabCounts = arg('--tabs', '8,12').split(',').map(Number);
const browsers = arg('--browsers', 'webkit,chromium,firefox').split(',');
holdDisplay(browsers);
const ALL = ['truncation', 'live-tabs', 'mermaid', 'csp-style', 'chip', 'doctabs', 'chords', 'header', 'marked', 'menu-same', 'menu-keys', 'gutter', 'overlays', 'overlay-native', 'paned-nojs', 'tips', 'date-tips', 'repo-switch', 'outline', 'mark-seam', 'about-place', 'site-theme', 'landing-no-sideways', 'landing-tabs', 'install-tabs', 'site-bar', 'site-rail', 'site-tables', 'doc-menus', 'bar-steady', 'side-width', 'calm-header', 'header-theme', 'tabs-one-line', 'tab-levels', 'huge-diff', 'diff-find', 'diff-open-all', 'file-rail', 'rail-name-dir', 'rail-more', 'sticky-heads', 'md-anchor', 'live-scroll', 'live-read', 'worktree-scroll', 'sticky-line', 'seg-one-row', 'period-steady', 'period-click', 'range-graph', 'coupling-toggle', 'ownership-person-drill', 'export-from-disk', 'export-switch', 'inline-controls', 'section-gaps', 'path-cells', 'view-file', 'code-rows', 'mark-flat', 'tab-stops', 'help-keys', 'side-order', 'settings', 'lone-rows', 'page-heads', 'crumb-flow', 'compare-head', 'commit-head', 'scope-switch', 'search-head', 'small-layout', 'send-dialog', 'send-copy-failure', 'keyboard-walk', 'reflow', 'text-spacing', 'targets', 'keys-off', 'axe-all', 'forced-colors', 'reduced-motion', 'outline-menu', 'avatar-fit', 'graph-view', 'layout-shift', 'head-align', 'symbols', 'outline-current', 'no-sideways-scroll', 'head-fits', 'repos-filter', 'log-filter', 'log-filter-help', 'home-live', 'row-overlap', 'blame-fit', 'inset-balance', 'anatomy', 'popup-place', 'buttons', 'line-hover', 'font-sample', 'file-card-fragment', 'phone-layout', 'repos-page', 'not-found-states', 'failed-repo', 'checkpoint-since-tab', 'checkpoint-between', 'basket-send-all', 'basket-send-subset', 'blob-finding-marker', 'blame-diff-finding-marker', 'review-order-walk', 'review-chapters', 'viewed-migrate-rejected', 'viewed-migrate-saved', 'viewed-migrate-kept', 'viewed-migrate-two-tabs', 'viewed-migrate-later-click-wins', 'viewed-migrate-other-tab-unmark', 'date-wrap', 'agent-trailers', 'muted-link', 'menu-entry-keys', 'click-swap', 'control-overlap', 'viewed-migrate-queue-self', 'menus-one-way', 'owner-sign-in', 'click-inventory', 'click-controls', 'click-more'];
// Every case's tier, a classification only: both tiers assert on every engine wherever they run.
// pixel cases (widths, offsets, metrics that move with the font set and the scrollbar) are named
// apart so a pinned reference can be wired for them (--pixel-ref marks that run). --tier selects.
// scripts/lint/browser-all-check.py holds this table to ALL.
const TIER = {
  'truncation': 'behavior', 'live-tabs': 'behavior', 'mermaid': 'behavior',
  'csp-style': 'behavior', 'chip': 'behavior', 'doctabs': 'behavior', 'chords': 'behavior',
  'header': 'behavior', 'marked': 'behavior', 'menu-same': 'behavior', 'menu-keys': 'behavior',
  'gutter': 'behavior', 'overlays': 'behavior', 'overlay-native': 'behavior',
  'paned-nojs': 'behavior', 'tips': 'behavior', 'date-tips': 'behavior',
  'repo-switch': 'behavior', 'outline': 'behavior', 'mark-seam': 'pixel',
  'about-place': 'behavior', 'site-theme': 'behavior', 'landing-no-sideways': 'pixel',
  'landing-tabs': 'behavior',
  'install-tabs': 'behavior', 'site-bar': 'pixel', 'site-rail': 'behavior',
  'site-tables': 'behavior', 'doc-menus': 'behavior', 'bar-steady': 'pixel',
  'side-width': 'pixel', 'calm-header': 'pixel', 'header-theme': 'pixel', 'tabs-one-line': 'pixel',
  'tab-levels': 'behavior', 'huge-diff': 'behavior', 'diff-find': 'behavior',
  'diff-open-all': 'behavior', 'file-rail': 'behavior', 'sticky-heads': 'behavior',
  'md-anchor': 'behavior', 'live-scroll': 'behavior', 'live-read': 'behavior',
  'worktree-scroll': 'behavior', 'sticky-line': 'behavior', 'seg-one-row': 'pixel',
  'period-steady': 'behavior', 'period-click': 'behavior', 'range-graph': 'behavior',
  'coupling-toggle': 'behavior', 'ownership-person-drill': 'behavior',
  'export-from-disk': 'behavior', 'export-switch': 'behavior', 'inline-controls': 'behavior',
  'section-gaps': 'pixel', 'path-cells': 'behavior', 'view-file': 'behavior',
  'code-rows': 'behavior', 'mark-flat': 'behavior', 'tab-stops': 'behavior',
  'help-keys': 'behavior', 'side-order': 'behavior', 'settings': 'behavior',
  'lone-rows': 'behavior', 'page-heads': 'behavior', 'crumb-flow': 'pixel',
  'compare-head': 'behavior', 'commit-head': 'behavior', 'scope-switch': 'behavior',
  'search-head': 'behavior', 'small-layout': 'pixel', 'send-dialog': 'behavior',
  'send-copy-failure': 'behavior', 'keyboard-walk': 'behavior', 'reflow': 'pixel',
  'text-spacing': 'pixel', 'targets': 'behavior', 'keys-off': 'behavior', 'axe-all': 'behavior',
  'forced-colors': 'behavior', 'reduced-motion': 'behavior', 'outline-menu': 'behavior',
  'avatar-fit': 'pixel', 'graph-view': 'behavior', 'layout-shift': 'pixel', 'head-align': 'pixel',
  'symbols': 'behavior', 'outline-current': 'behavior', 'no-sideways-scroll': 'pixel',
  'head-fits': 'pixel', 'repos-filter': 'behavior', 'log-filter': 'behavior',
  'log-filter-help': 'pixel', 'home-live': 'behavior', 'row-overlap': 'pixel',
  'blame-fit': 'pixel', 'inset-balance': 'pixel', 'anatomy': 'pixel', 'popup-place': 'pixel',
  'buttons': 'pixel', 'line-hover': 'behavior', 'font-sample': 'pixel',
  'file-card-fragment': 'behavior', 'phone-layout': 'pixel', 'repos-page': 'behavior',
  'not-found-states': 'behavior', 'failed-repo': 'behavior', 'checkpoint-since-tab': 'behavior',
  'checkpoint-between': 'behavior', 'basket-send-all': 'behavior', 'owner-sign-in': 'behavior',
  'basket-send-subset': 'behavior', 'blob-finding-marker': 'behavior',
  'blame-diff-finding-marker': 'behavior', 'review-order-walk': 'behavior',
  'review-chapters': 'behavior', 'viewed-migrate-rejected': 'behavior',
  'viewed-migrate-saved': 'behavior', 'viewed-migrate-kept': 'behavior',
  'viewed-migrate-two-tabs': 'behavior', 'viewed-migrate-later-click-wins': 'behavior',
  'viewed-migrate-other-tab-unmark': 'behavior', 'date-wrap': 'pixel',
  'agent-trailers': 'behavior', 'rail-name-dir': 'behavior',
  'rail-more': 'behavior', 'muted-link': 'behavior',
  'menu-entry-keys': 'behavior', 'click-swap': 'behavior',
  'control-overlap': 'pixel', 'viewed-migrate-queue-self': 'behavior',
  'menus-one-way': 'behavior', 'click-inventory': 'behavior',
  'click-controls': 'behavior', 'click-more': 'behavior',
};
const tier = arg('--tier', 'all');
if (!['all', 'behavior', 'pixel'].includes(tier)) {
  console.error(`unknown --tier ${tier}; use behavior, pixel or all`);
  process.exit(2);
}
// Marks the pinned reference run. It selects nothing and demotes nothing yet.
const pixelRef = process.argv.includes('--pixel-ref');
const named = arg('--checks', ALL.join(',')).split(',');
for (const c of named) {
  if (ALL.includes(c)) continue;
  console.error(`unknown check ${c}; known: ${ALL.join(', ')}`);
  process.exit(2);
}
const wanted = named.filter((c) => tier === 'all' || TIER[c] === tier);
// --list prints the selected cases with their tier and exits, so a selection can be diffed.
if (process.argv.includes('--list')) {
  for (const c of wanted) console.log(`${c} ${TIER[c]}${pixelRef ? ' pixel-ref' : ''}`);
  process.exit(0);
}

// Build artifacts a case reads but does not make. A missing one fails the run here with one
// message, not as an ENOENT inside every case. scripts/lint/browser-gate-check.py holds each
// key to a producer step in the hosted job.
const NEEDS = {
  'target/site/_headers': [
    'site-theme', 'landing-tabs', 'install-tabs', 'site-bar', 'site-rail', 'site-tables',
    'doc-menus', 'bar-steady', 'header-theme', 'head-fits', 'no-sideways-scroll',
  ],
};
for (const [f, cs] of Object.entries(NEEDS)) {
  const readers = cs.filter((c) => wanted.includes(c));
  if (!readers.length || existsSync(join(root, f))) continue;
  console.error(`missing ${f}, which ${readers.join(', ')} read. Build it first: cargo xtask site`);
  process.exit(2);
}

const pw = await loadPlaywright(browsers);
const dir = makeRepo();
// The chords check needs one action, key "x", that touches a marker file. It has to exist
// before the server starts (read at load) and outside the repository (refused inside one).
const cfg = mkdtempSync(join(tmpdir(), 'gt-cfg-'));
const marker = join(cfg, 'chord-ran');
writeFileSync(join(cfg, 'actions.toml'), `version = 1\n[[action]]\nid = "mark"\nlabel = "Mark"\nkinds = ["page"]\ncommand = ["/usr/bin/touch", ${JSON.stringify(marker)}]\nkey = "x"\n[[action]]\nid = "lines"\nlabel = "Lines only"\nkinds = ["line"]\ncommand = ["/usr/bin/true"]\n`, { mode: 0o600 });
writeFileSync(join(cfg, 'config.toml'), `[watch]\nrescan_secs = ${RESCAN_SECS}\n`);
const srv = await serve(bin, dir, cfg);
const r = reporter();
console.log('serving', srv.base, 'with', bin);

async function context(name, opts = {}) {
  const b = await launch(pw, name);
  const ctx = await b.newContext(opts);
  // Every script and stylesheet in the folder, read at run time, so a new or forgotten file is
  // never served stale from the binary while the check claims to test the working tree.
  if (fromDisk) await routeFromDisk(ctx);
  return { b, ctx };
}


// The same-origin 4xx/5xx a case is meant to provoke, by case name. Any other one fails the
// case (lib/browser-lib.mjs guard). Keep each entry to the one status and path the case plants.
const gone = [{ status: 404, path: /^(\/r\/[^/]+)?\/(nothing-here|r\/nope-not-served\/x)$/ }];
const EXPECT = {
  'not-found-states': gone,
  anatomy: [{ status: 404, path: /^(\/r\/[^/]+)?\/blob\/HEAD\/no-such-file$/ }],
  'huge-diff': [{ status: 503, path: /\/(worktree\/)?diff\// }],
  'viewed-migrate-rejected': [{ status: 500, path: /^(\/r\/[^/]+)?\/_viewed\/all$/ }],
  'owner-sign-in': [{ status: 403, path: /\/(_checkpoint|_owner\/pair\/redeem)$/ }],
  'basket-send-all': [{ status: 403, path: /\/_findings$/ }],
  'basket-send-subset': [{ status: 403, path: /\/_findings$/ }],
  'checkpoint-since-tab': [{ status: 403, path: /\/_checkpoint$/ }],
  'checkpoint-between': [{ status: 403, path: /\/_checkpoint$/ }],
};

const env = { pw, dir, srv, r, browsers, tabCounts, marker, context, arg, bin, cfg };
const LIB = /^[a-z]+-lib\.mjs$/;
// Check names whose export is not the camelCase of the name.
const ALIAS = { 'csp-style': 'cspStyle', 'not-found-states': 'notFoundStates', 'failed-repo': 'failedRepo', 'paned-nojs': 'panedNoJs', 'view-file': 'viewFileColumn', 'crumb-flow': 'crumbHeads', 'compare-head': 'compareHeads', 'date-wrap': 'dateWrap', 'rail-name-dir': 'railNameDir', 'rail-more': 'railMore', 'commit-head': 'commitHeads', 'search-head': 'searchHeads' };
const exported = {};
const here = dirname(fileURLToPath(import.meta.url));
for (const f of readdirSync(here).filter((n) => LIB.test(n)).sort()) {
  Object.assign(exported, (await import(`./${f}`)).checks?.(env) ?? {});
}
const checks = Object.fromEntries(ALL.map((c) => [c, exported[ALIAS[c] ?? c.replace(/-(\w)/g, (_, x) => x.toUpperCase())]]));
for (const c of ALL) if (!checks[c]) { console.error(`no export for check ${c}`); process.exit(2); }
try {
  for (const c of wanted) {
    console.log(`-- ${c}`);
    // A case that throws (a server that will not start, a command that fails) fails that case
    // alone, so the cases behind it still report.
    guard.begin(EXPECT[c]);
    // The repository is shared: a case that leaves a file, a ref or the branch changed alters
    // the pages every later case opens, and the run passes or fails by its order.
    const was = fixtureState(dir);
    try { await checks[c](); } catch (e) { r.fail(`${c}: ${e?.stack ?? e}`); }
    const drift = fixtureDrift(was, fixtureState(dir));
    if (drift.length) {
      r.fail(`${c}: left the shared repository changed (${drift.slice(0, 5).join('; ')})`);
    }
    const unexpected = guard.take();
    if (unexpected.length) {
      r.fail(`${c}: unexpected same-origin error responses: ${unexpected.join(', ')}`);
    }
  }
} finally {
  await srv.stop();
  removeAll(dir);
  removeAll(cfg);
}
process.exit(r.result());
