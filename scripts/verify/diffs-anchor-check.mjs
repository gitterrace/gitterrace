#!/usr/bin/env node
// An #fN jump must hold its file at the top when content above it shrinks as well as when it
// grows: Firefox scroll anchoring can leave the pin off by a few px after a skipped chunk is
// drawn at a different height than reserved. diffs.js is run against a stub page: a size change
// of the page must put the target back until the reader scrolls or keys.
//
//   node scripts/verify/diffs-anchor-check.mjs
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInNewContext } from 'node:vm';
import { root } from '../lib/browser-lib.mjs';

let bad = 0;
const fail = (msg) => { bad++; console.error(`FAIL ${msg}`); };

function page(hash) {
  const log = { jumps: 0, resize: null, on: {} };
  const section = { scrollIntoView: () => { log.jumps++; }, querySelector: () => null };
  const target = { closest: () => section };
  const listen = (t, f) => { (log.on[t] ||= []).push(f); };
  const sandbox = {
    document: { getElementById: (id) => (id === 'f3' ? target : null), querySelectorAll: () => [],
      addEventListener: listen, documentElement: {}, body: {} },
    location: { hash },
    addEventListener: listen,
    ResizeObserver: class { constructor(f) { log.resize = f; } observe() {} },
  };
  sandbox.window = sandbox;
  const src = join(root, 'crates/gitterrace-web/static/diffs.js');
  runInNewContext(readFileSync(src, 'utf8'), sandbox);
  return log;
}

const held = page('#f3');
held.jumps = 0;
if (!held.resize) fail('no size observer: a shrink above the target is never corrected');
else {
  held.resize();
  if (held.jumps !== 1) fail(`a size change put the target back ${held.jumps} times, want 1`);
  for (const f of held.on.wheel || []) f();
  held.resize();
  if (held.jumps !== 1) fail('the target was held after the reader scrolled');
}
const none = page('');
if (none.resize) { none.resize(); if (none.jumps) fail('a page without #fN was moved'); }

// The toolbar height reaches the pin only after the first layout: --dt-h starts at the CSS
// default (49px) and diffs-find.js sets the measured height (85px) from a ResizeObserver. The
// jump to #fN may have run before that, and a new --dt-h changes no page height, so the height
// observer cannot see it. Setting it must put the held target back, after the new value is in.
function both(hash) {
  const log = { order: [], on: {}, ro: [] };
  const listen = (t, f) => { (log.on[t] ||= []).push(f); };
  const el = () => ({ addEventListener() {}, appendChild() {}, querySelector: () => el() });
  const form = Object.assign(el(), { offsetHeight: 85 });
  const jump = () => { log.order.push('jump'); };
  const section = { scrollIntoView: jump, querySelector: () => null };
  const target = { closest: () => section };
  const html = { style: { setProperty: (k, v) => { log.order.push(`${k}=${v}`); } } };
  const sandbox = {
    document: { getElementById: (id) => (id === 'f3' ? target : null), querySelectorAll: () => [],
      querySelector: (q) => (q === 'form.difftools' ? form : null), addEventListener: listen,
      dispatchEvent: (e) => { for (const f of log.on[e.type] || []) f(e); return true; },
      documentElement: html, body: {} },
    location: { hash, pathname: '/commit/abc', search: '' },
    addEventListener: listen,
    gtNav: { B: '' },
    Event: class { constructor(type) { this.type = type; } },
    CustomEvent: class { constructor(type) { this.type = type; } },
    ResizeObserver: class {
      constructor(f) { this.f = f; }
      observe(t) { log.ro.push({ t, f: this.f }); }
    },
  };
  sandbox.window = sandbox;
  for (const f of ['diffs.js', 'diffs-find.js']) {
    const src = join(root, 'crates/gitterrace-web/static', f);
    runInNewContext(readFileSync(src, 'utf8'), sandbox);
  }
  return { log, form };
}
const dt = both('#f3');
const bar = dt.log.ro.find((o) => o.t === dt.form);
if (!bar) fail('diffs-find.js does not watch the toolbar height');
else {
  dt.log.order.length = 0;
  bar.f();
  const want = '--dt-h=85px,jump';
  if (dt.log.order.join() !== want) fail(`a new --dt-h gave [${dt.log.order}], want [${want}]`);
}

// A live refresh hands the reader's place to live.js, which holds the file in view. An #fN
// target still held from the first load must not pull the page back after it: the new toolbar
// reports its height (gt:dt-h) and the fresh main changes the page size, and neither may jump.
const live = page('#f3');
live.jumps = 0;
for (const f of live.on['gt:live-refreshed'] || []) f();
for (const f of live.on['gt:dt-h'] || []) f();
if (live.resize) live.resize();
if (live.jumps) fail(`a live refresh left #f3 held: ${live.jumps} jumps after it, want 0`);
const hashed = page('#f3');
hashed.jumps = 0;
for (const f of hashed.on.hashchange || []) f();
hashed.resize();
if (hashed.jumps !== 1) fail(`a new hash did not hold its target: ${hashed.jumps} jumps, want 1`);

if (bad) process.exit(1);
console.log('ok   diffs.js holds an #fN target through shrink, growth and a new --dt-h');
