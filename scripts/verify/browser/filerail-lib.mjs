// The file rail check. Imported by browser-check.mjs, not run on its own.
//
// A commit with three files. At 1440px wide:
// - the rail lists the three files and stays in the window after the page scrolls
// - a click on a row lands on that file's section and marks the row current
// - ticking Viewed on a file marks its rail row
// At 900px wide the rail is not shown and the files card is.
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { eachBrowser, serve, sh, commitAll, ready } from '../../lib/browser-lib.mjs';
import { clickThrough } from '../../lib/click-lib.mjs';

function makeRepo() {
  const dir = mkdtempSync(join(tmpdir(), 'gt-rail-'));
  sh(dir, 'git', 'init', '-q', '-b', 'main');
  for (const n of ['a', 'b', 'c']) {
    const rows = Array.from({ length: 120 }, (_, i) => `${n} ${i}\n`);
    writeFileSync(join(dir, `${n}.txt`), rows.join(''));
  }
  commitAll(dir, 'init');
  return dir;
}

/** @param {any} env what browser-check.mjs set up (r, browsers, bin, cfg, context) */
export function checks(env) {
  const { r, browsers, bin, cfg, context } = env;
  const say = (ok, good, bad) => (ok ? r.ok(good) : r.fail(bad));

  async function fileRail() {
    const dir = makeRepo();
    const srv = await serve(bin, dir, cfg);
    try {
      const id = sh(dir, 'git', 'rev-parse', 'HEAD');
      await eachBrowser(browsers, context, async (ctx, name) => {
        const where = `file-rail ${name}`;
        const p = await ctx.newPage({ viewport: { width: 1440, height: 900 } });
        await p.goto(`${srv.base}/commit/${id}`, { waitUntil: 'load' });
        await ready(p, 'diffs-rail');
        const n = await p.$$eval('[data-rail] li', (l) => l.length);
        say(n === 3, `${where}: one row per file`, `${where}: ${n} rows`);
        await p.evaluate(() => window.scrollTo(0, 600));
        const top = await p.$eval('[data-rail]', (e) => e.getBoundingClientRect().top);
        say(top >= 0 && top < 200, `${where}: the rail stays in view`, `${where}: rail at ${top}`);
        await p.click('[data-rail] li[data-f="f2"] a');
        const cur = await p.waitForFunction(() =>
          document.querySelector('[data-rail] li[aria-current]')
            ?.getAttribute('data-f') === 'f2', null,
        { timeout: 5000 }).then(() => true, () => false);
        say(cur, `${where}: a click marks the file current`, `${where}: no current row`);
        await p.click('#f2 input.viewed'); // plain-click: a commit page keeps marks in storage
        const seen = await p.waitForFunction(() =>
          document.querySelector('[data-rail] li[data-f="f2"]')?.hasAttribute('data-seen'),
        null, { timeout: 5000 }).then(() => true, () => false);
        say(seen, `${where}: a viewed file is marked in the rail`, `${where}: row not marked`);
        await p.setViewportSize({ width: 900, height: 900 });
        const shown = await p.$eval('[data-rail]', (e) => getComputedStyle(e).display !== 'none');
        say(!shown, `${where}: the rail is hidden when narrow`, `${where}: rail shown at 900px`);
        await p.close();
      });
    } catch (e) {
      r.fail(`file-rail: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }
  // A rail row's folder never shares a line with its file name: the two are inline in one link
  // with no separator, so on one line they read as one word ("benchmarks.mddocs/").
  async function railNameDir() {
    const dir = mkdtempSync(join(tmpdir(), 'gt-raildir-'));
    sh(dir, 'git', 'init', '-q', '-b', 'main');
    for (const parts of [['top.md'], ['docs', 'top.md'], ['a', 'b', 'c', 'deep.rs']]) {
      mkdirSync(join(dir, ...parts.slice(0, -1)), { recursive: true });
      writeFileSync(join(dir, ...parts), 'one\n');
    }
    commitAll(dir, 'init');
    const srv = await serve(bin, dir, cfg);
    try {
      const id = sh(dir, 'git', 'rev-parse', 'HEAD');
      await eachBrowser(browsers, context, async (ctx, name) => {
        const where = `rail-name-dir ${name}`;
        const p = await ctx.newPage({ viewport: { width: 1280, height: 900 } });
        await p.goto(`${srv.base}/commit/${id}`, { waitUntil: 'load' });
        await ready(p, 'diffs-rail');
        const bad = await p.$$eval('[data-rail] li', (rows) => rows.flatMap((li) => {
          const d = li.querySelector('.dir');
          const b = li.querySelector('a b');
          if (!d || !b || !d.textContent.trim()) return [];
          const db = d.getBoundingClientRect();
          const bb = b.getBoundingClientRect();
          const below = db.top >= bb.bottom - 1;
          const sep = /^[\s/]/.test(d.textContent) || /[\s]$/.test(b.textContent);
          return below || sep ? [] : [`${b.textContent}${d.textContent} shares a line`];
        }));
        const n = await p.$$eval('[data-rail] .dir', (l) =>
          l.filter((e) => e.textContent.trim()).length);
        say(n >= 2 && !bad.length, `${where}: folder below name on ${n} rows`,
          `${where}: ${n} folders, ${bad.join('; ')}`);
        await p.close();
      });
    } catch (e) {
      r.fail(`rail-name-dir: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }
  // A working tree of 60 changed files lists 50 in the rail. "and 10 more files" is a control:
  // it keeps off the rail's edge, a press adds the rest as rows, and the keyboard reaches it.
  async function railMore() {
    const dir = mkdtempSync(join(tmpdir(), 'gt-railmore-'));
    sh(dir, 'git', 'init', '-q', '-b', 'main');
    const names = Array.from({ length: 60 }, (_, i) => `d/f${String(i).padStart(2, '0')}.txt`);
    mkdirSync(join(dir, 'd'));
    for (const n of names) writeFileSync(join(dir, n), 'one\n');
    commitAll(dir, 'init');
    for (const n of names) writeFileSync(join(dir, n), 'two\n');
    const srv = await serve(bin, dir, cfg);
    try {
      await eachBrowser(browsers, context, async (ctx, name) => {
        const where = `rail-more ${name}`;
        const p = await ctx.newPage({ viewport: { width: 1440, height: 900 } });
        await p.goto(`${srv.base}/worktree`, { waitUntil: 'load' });
        await ready(p, 'diffs-rail');
        const n0 = await p.$$eval('[data-rail] li', (l) => l.length);
        say(n0 === 50, `${where}: 50 rows to begin with`, `${where}: ${n0} rows`);
        const gap = await p.$eval('[data-rail-more]', (a) => {
          const r = a.closest('[data-rail]').getBoundingClientRect();
          const b = a.getBoundingClientRect();
          return Math.min(b.left - r.left, r.right - b.right);
        });
        say(gap >= 8, `${where}: the control keeps off the rail's edge`,
          `${where}: the control is ${gap}px from the edge`);
        await p.focus('[data-rail-more]');
        await p.keyboard.press('Enter');
        const n1 = await p.waitForFunction(() =>
          document.querySelectorAll('[data-rail] li').length === 60, null,
        { timeout: 5000 }).then(() => true, () => false);
        say(n1, `${where}: the control adds the rest of the files`,
          `${where}: rows after the press: ${await p.$$eval('[data-rail] li', (l) => l.length)}`);
        const gone = await p.$('[data-rail-more]');
        say(!gone, `${where}: the control goes when none are left`, `${where}: control stays`);
        // The worktree page is live: clickThrough clicks again when a refresh ate the press.
        const cur = await clickThrough(p, '[data-rail] li[data-f="f59"] a', (q, t) =>
          q.waitForFunction(() =>
            document.querySelector('[data-rail] li[aria-current]')
              ?.getAttribute('data-f') === 'f59', null, { timeout: t }),
        'marked f59 current', 5000).then(() => true, () => false);
        say(cur, `${where}: an added row jumps to its file`, `${where}: added row not current`);
        await p.close();
      });
    } catch (e) {
      r.fail(`rail-more: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }
  return { fileRail, railNameDir, railMore };
}
