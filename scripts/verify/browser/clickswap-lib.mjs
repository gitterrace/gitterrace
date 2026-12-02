// A live refresh that swaps <main> at the press of a click loses the click, and clickSaving
// (scripts/lib/browser-lib.mjs) sends it anyway. The swap is forced at mousedown, the moment a
// refresh hit Mark all viewed in checkpoint-since-tab, so the case is the same on every run.

import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { serve, sh, commitAll, ready, clickSaving } from '../../lib/browser-lib.mjs';

/** Swaps <main> for a copy at the next press, as live.js does, and says so. */
const swapAtPress = (p) => p.evaluate(() => {
  document.addEventListener('mousedown', () => {
    const cur = document.getElementById('gt-main');
    if (cur) cur.replaceWith(cur.cloneNode(true));
    document.dispatchEvent(new CustomEvent('gt:live-refreshed'));
  }, { capture: true, once: true });
});

/** @param {any} env what browser-check.mjs set up (r, browsers, bin, cfg, context) */
export function checks({ r, browsers, bin, cfg, context }) {
  const ALL = /\/_viewed\/all$/;
  async function clickSwap() {
    const dir = mkdtempSync(join(tmpdir(), 'gt-clickswap-'));
    sh(dir, 'git', 'init', '-q', '-b', 'main');
    for (const n of ['a', 'b']) writeFileSync(join(dir, `${n}.txt`), 'one\n');
    commitAll(dir, 'init');
    writeFileSync(join(dir, 'a.txt'), 'one\ntwo\n');
    const srv = await serve(bin, dir, cfg);
    try {
      for (const name of browsers) {
        const w = `click-swap ${name}`;
        const { b, ctx } = await context(name);
        try {
          await ctx.addCookies([await srv.owner()]);
          const p = await ctx.newPage({ viewport: { width: 1200, height: 900 } });
          await p.goto(`${srv.base}/worktree`, { waitUntil: 'load' });
          await ready(p, 'checkpoints', 15000);
          // The red half: a plain click under the swap sends nothing. A plain click that sends
          // means the forced swap reproduces nothing, and then the green half proves nothing.
          await swapAtPress(p);
          const plain = p.waitForResponse((x) => x.request().method() === 'POST'
            && ALL.test(x.url()), { timeout: 3000 }).then(() => 'sent', () => 'lost');
          await p.click('[data-mark-all]'); // plain-click: the red half of this case
          const lost = await plain;
          if (lost === 'lost') r.ok(`${w}: a swap at the press loses a plain click`);
          else r.fail(`${w}: a plain click survived the forced swap, so it reproduces nothing`);
          await swapAtPress(p);
          const got = await clickSaving(p, '[data-mark-all]', ALL)
            .then((x) => x.status(), (e) => e.message);
          if (got === 200) r.ok(`${w}: clickSaving sends the click a swap ate`);
          else r.fail(`${w}: clickSaving under a swap: ${got}`);
          await p.close();
        } finally { await b.close(); }
      }
    } catch (e) {
      r.fail(`click-swap: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }
  return { clickSwap };
}
