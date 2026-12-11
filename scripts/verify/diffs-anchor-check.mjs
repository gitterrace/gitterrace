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

if (bad) process.exit(1);
console.log('ok   diffs.js holds an #fN target through shrink and growth until the reader moves');
