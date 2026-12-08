// A live refresh that swaps <main> at the press of a click loses the click, and the click helpers
// (scripts/lib/click-lib.mjs) land it anyway: clickSaving for a write, clickOpening for a link.
// The swap is forced at mousedown, the moment refreshes hit Mark all viewed and the Since
// checkpoint tab in checkpoint-since-tab, so the case is the same on every run.

import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { serve, sh, commitAll, ready } from '../../lib/browser-lib.mjs';
import { clickSaving, clickOpening } from '../../lib/click-lib.mjs';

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
  const TAB = '.tabs a:text-is("Since checkpoint")';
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
          // Each red half: a plain click under the swap does nothing. A plain click that works
          // means the forced swap reproduces nothing, and then its green half proves nothing.
          await swapAtPress(p);
          const plain = p.waitForResponse((x) => x.request().method() === 'POST'
            && ALL.test(x.url()), { timeout: 3000 }).then(() => 'sent', () => 'lost');
          await p.click('[data-mark-all]'); // plain-click: the red half of this case
          if (await plain === 'lost') r.ok(`${w}: a swap at the press loses a plain write click`);
          else r.fail(`${w}: a plain write click survived the forced swap, it reproduces nothing`);
          await swapAtPress(p);
          const got = await clickSaving(p, '[data-mark-all]', ALL)
            .then((x) => x.status(), (e) => e.message);
          if (got === 200) r.ok(`${w}: clickSaving sends the click a swap ate`);
          else r.fail(`${w}: clickSaving under a swap: ${got}`);
          // A checkpoint gives the page its Since checkpoint tab.
          await clickSaving(p, '[data-checkpoint]', /\/_checkpoint$/);
          await p.goto(`${srv.base}/worktree`, { waitUntil: 'load' });
          await swapAtPress(p);
          await p.locator(TAB).click(); // plain-click: the red half of this case
          // raw-wait: the red half, a lost click is what it counts
          const opened = await p.waitForSelector('[data-cp-since]', { timeout: 3000 })
            .then(() => 'opened', () => 'lost');
          if (opened === 'lost') r.ok(`${w}: a swap at the press loses a plain link click`);
          else r.fail(`${w}: a plain link click survived the forced swap, it reproduces nothing`);
          await swapAtPress(p);
          const went = await clickOpening(p, TAB, '[data-cp-since]')
            .then(() => 'ok', (e) => e.message);
          if (went === 'ok') r.ok(`${w}: clickOpening follows the link a swap ate`);
          else r.fail(`${w}: clickOpening under a swap: ${went}`);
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
