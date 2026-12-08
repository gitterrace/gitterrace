// The live-read check: the reader scrolls on while live refreshes land. Imported by
// scripts/verify/browser/browser-check.mjs, not run on its own.
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  serve,
  sh,
  commitAll,
  reloadUntil,
  domQuiet,
  scrollSettled,
  frames,
  WATCH_BOUND_MS,
  removeAll,
} from '../../lib/browser-lib.mjs';
import { clickThrough, liveWait } from '../../lib/click-lib.mjs';

/**
 * Installs window.__sectionAt(y): the file section at viewport height y, or in the gap between
 * two sections the next one below. A single elementFromPoint probe answers the page between
 * sections, so a reader who stops with a gap at the probe reads as being in no file.
 */
const sectionAt = (p) => p.evaluate(() => {
  /** @type {any} */ (window).__sectionAt = (y) =>
    [...document.querySelectorAll('section[data-path]')]
      .find((s) => s.getBoundingClientRect().bottom > y) ?? null;
});

/** @param {any} env what browser-check.mjs set up (r, browsers, context, bin, cfg, ...) */
export function checks(env) {
  const { r, browsers, context, bin, cfg } = env;
  // On the working tree page with 90 changed files, open at #f3, the reader scrolls down with the
  // wheel in small steps (a trackpad) and then with PageDown and Space, while files above and below
  // them change every 300 to 800 ms, so refreshes overlap, changed bodies fold and load again, and
  // bodies load late (each held 300 ms) with a refresh landing mid-load. Every frame the file at
  // the middle of the viewport is looked up again by its path: it must never move down the screen
  // (the page jumping up) by more than 4 px, the reader ends where their scrolling took them and
  // stays there, and #f3 stays in the URL. Then inside one file longer than the viewport, so no
  // file top is in view, a refresh keeps that file within 4 px.
  async function liveRead() {
    const FILES = 90;
    const body = (tag) =>
      Array.from({ length: 30 }, (_, k) => `line ${k} ${tag}`).join('\n') + '\n';
    const name2 = (i) => `s${String(i).padStart(2, '0')}.txt`;
    const repo = mkdtempSync(join(tmpdir(), 'gt-liveread-'));
    const state = mkdtempSync(join(tmpdir(), 'gt-state-'));
    const saved = process.env.XDG_STATE_HOME;
    process.env.XDG_STATE_HOME = state;
    let one;
    try {
      sh(repo, 'git', 'init', '-q', '-b', 'main');
      for (let i = 0; i < FILES; i++) writeFileSync(join(repo, name2(i)), body('base'));
      commitAll(repo, 'base');
      for (let i = 0; i < FILES; i++) writeFileSync(join(repo, name2(i)), body('edited'));
      writeFileSync(
        join(repo, 's45big.txt'),
        Array.from({ length: 3000 }, (_, k) => `big ${k}`).join('\n') + '\n',
      );
      one = await serve(bin, repo, cfg);
      for (const name of browsers) {
        const { b, ctx } = await context(name);
        let editing = false;
        try {
          const p = await ctx.newPage();
          await p.setViewportSize({ width: 1100, height: 800 });
          await reloadUntil(p, async () => (await p.$$('section[data-path]')).length >= FILES,
            `${one.base}/worktree#f3`, `${FILES} file sections`);
          // Bodies arrive late, so refreshes land while loads are in flight.
          const diffs = await p.$$eval(
            '[data-load-diff]',
            (l) => l.map((e) => /** @type {HTMLElement} */ (e).dataset.loadDiff),
          );
          const urls = new Set(diffs.map((u) => new URL(u, one.base).pathname));
          await ctx.route((u) => urls.has(u.pathname), async (q) => {
            await new Promise((ok) => setTimeout(ok, 300));
            await q.continue();
          });
          await domQuiet(p);
          await sectionAt(p);
          await p.evaluate(() => {
            const w = /** @type {any} */ (window);
            w.__refreshed = 0;
            w.__worst = { d: 0 };
            w.__phase = 'wait';
            document.addEventListener('gt:live-refreshed', () => {
              w.__refreshed++;
            });
            let prev = null;
            const look = () => {
              if (prev) {
                const s = document.querySelector(`section[data-path="${CSS.escape(prev.path)}"]`);
                if (s && w.__phase !== 'wait') {
                  const d = s.getBoundingClientRect().top - prev.top;
                  if (d > w.__worst.d) {
                    w.__worst = {
                      d,
                      path: prev.path,
                      phase: w.__phase,
                      y: scrollY,
                      at: performance.now(),
                    };
                  }
                }
              }
              const s = w.__sectionAt(400);
              prev = s
                ? {
                  path: /** @type {HTMLElement} */ (s).dataset.path,
                  top: s.getBoundingClientRect().top,
                }
                : null;
              requestAnimationFrame(look);
            };
            requestAnimationFrame(look);
          });
          // Edits: alternate a file near the top (above the reader), a far one and a random one.
          editing = true;
          let n = 0;
          const edits = (async () => {
            while (editing) {
              const i = [1, 2, 3, 5][n % 4], j = 10 + Math.floor(Math.random() * 80);
              writeFileSync(join(repo, name2(n % 2 ? i : j)), body(`edit ${n}`));
              n++;
              await new Promise((ok) => setTimeout(ok, 300 + Math.random() * 500));
            }
          })();
          await p.mouse.move(550, 400);
          await p.evaluate(() => {
            /** @type {any} */ (window).__phase = 'wheel';
          });
          const t0 = Date.now();
          while (Date.now() - t0 < 10000) {
            await p.mouse.wheel(0, 40);
            await frames(p, 1);
          }
          await p.evaluate(() => {
            /** @type {any} */ (window).__phase = 'keys';
          });
          await p.evaluate(() => /** @type {HTMLElement} */ (document.activeElement)?.blur());
          for (let k = 0; k < 16; k++) {
            await p.keyboard.press(k % 2 ? 'Space' : 'PageDown');
            await frames(p, 12);
          }
          editing = false;
          await edits;
          // The reader stops: one more refresh, then they must still be where they stopped.
          await scrollSettled(p);
          await p.evaluate(() => {
            /** @type {any} */ (window).__phase = 'still';
          });
          const where = () =>
            p.evaluate(() => {
              const s = /** @type {any} */ (window).__sectionAt(400);
              return s
                ? {
                  path: /** @type {HTMLElement} */ (s).dataset.path,
                  y: scrollY,
                  top: s.getBoundingClientRect().top,
                }
                : null;
            });
          const topOf = (path) =>
            p.evaluate(
              (q) =>
                document.querySelector(`section[data-path="${q}"]`)?.getBoundingClientRect().top,
              path,
            );
          // A refresh in flight swaps the sections, and for a frame there are none: wait for
          // one at or below the probe before reading where the reader stopped.
          await domQuiet(p);
          await liveWait(p, () => !!(/** @type {any} */ (window).__sectionAt(400)), null, {
            timeout: 8000, what: 'a section at the probe',
          });
          const stop = await where();
          const seen = await p.evaluate(() => /** @type {any} */ (window).__refreshed);
          writeFileSync(join(repo, name2(2)), body('last'));
          await liveWait(p, (k) => /** @type {any} */ (window).__refreshed > k, seen, {
            timeout: 8000, what: 'a live refresh',
          });
          await domQuiet(p);
          const end = await where();
          const endTop = stop ? await topOf(stop.path) : null;
          // Inside the long file: its top is above the viewport and its bottom below.
          await p.evaluate(() => {
            /** @type {any} */ (window).__phase = 'wait';
          });
          await p.evaluate(() => {
            const s = document.querySelector('section[data-path="s45big.txt"]');
            s.scrollIntoView();
          });
          // The long file folds for its size, not the page budget, so scrolling near it loads
          // nothing: open it as a reader does. Without its body there is no inside to hold.
          await clickThrough(
            p,
            'section[data-path="s45big.txt"] [data-load-diff]',
            // raw-wait: the effect of clickThrough, which re-arms on a swap
            (q, t) => q.waitForFunction(
              () => !document.querySelector('section[data-path="s45big.txt"] [data-load-diff]'),
              null,
              { timeout: t },
            ),
            'loaded the long file',
          );
          await domQuiet(p);
          await p.evaluate(() => window.scrollBy(0, 3000));
          await domQuiet(p);
          const bigTop = () =>
            p.evaluate(() =>
              document.querySelector('section[data-path="s45big.txt"]').getBoundingClientRect().top
            );
          const big0 = await bigTop();
          const seen2 = await p.evaluate(() => /** @type {any} */ (window).__refreshed);
          writeFileSync(join(repo, name2(1)), body('big'));
          await liveWait(p, (k) => /** @type {any} */ (window).__refreshed > k, seen2, {
            timeout: 8000, what: 'a live refresh',
          });
          await domQuiet(p);
          const big1 = await bigTop();
          const res = await p.evaluate(() => ({
            worst: /** @type {any} */ (window).__worst,
            refreshed: /** @type {any} */ (window).__refreshed,
            hash: location.hash,
            f3: !document.querySelector('#f3 [data-load-diff]'),
          }));
          const bad = [];
          if (res.refreshed < 3) bad.push(`only ${res.refreshed} refreshes`);
          if (res.worst.d > 4) {
            bad.push(
              `page jumped up ${
                Math.round(res.worst.d)
              } px under ${res.worst.path} while ${res.worst.phase} (scrollY ${
                Math.round(res.worst.y)
              })`,
            );
          }
          if (!stop || endTop == null || Math.abs(endTop - stop.top) > 4) {
            bad.push(
              `stopped at ${stop?.path} (top ${
                Math.round(stop?.top)
              }), after a refresh its top is ${Math.round(endTop)}`,
            );
          }
          if (!stop || parseInt(stop.path.slice(1), 10) < 10) {
            bad.push(`scrolled only to ${stop?.path}`);
          }
          if (res.hash !== '#f3') bad.push(`hash ${res.hash}`);
          if (!res.f3) bad.push('#f3 folded again');
          if (!(big0 < -2000) || Math.abs(big1 - big0) > 4) {
            bad.push(
              `inside the long file its top moved from ${Math.round(big0)} to ${Math.round(big1)}`,
            );
          }
          bad.length
            ? r.fail(`live-read ${name}: ${bad.join(', ')}`)
            : r.ok(
              `live-read ${name}: ${res.refreshed} refreshes while scrolling, never pushed back `
                + `more than 4 px, ends at ${end.path}, #f3 kept, held inside a long file`,
            );
        } finally {
          editing = false;
          await b.close();
        }
      }
    } catch (e) {
      r.fail(`live-read: ${e && e.stack}`);
    } finally {
      if (one) one.stop();
      if (saved === undefined) delete process.env.XDG_STATE_HOME;
      else process.env.XDG_STATE_HOME = saved;
      rmSync(repo, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      removeAll(state);
    }
  }
  // A reader at the top of the working tree page stays at scrollY 0 through refreshes that change
  // the height of what is above the first file (the counts, the file list grows and shrinks), and
  // a reader mid-page keeps the file at the middle of the viewport within 4 px.
  async function worktreeScroll() {
    const body = (tag) =>
      Array.from({ length: 30 }, (_, k) => `line ${k} ${tag}`).join('\n') + '\n';
    const nm = (i) => `w${String(i).padStart(2, '0')}.txt`;
    const repo = mkdtempSync(join(tmpdir(), 'gt-wtscroll-'));
    const state = mkdtempSync(join(tmpdir(), 'gt-state-'));
    const saved = process.env.XDG_STATE_HOME;
    process.env.XDG_STATE_HOME = state;
    let one;
    try {
      sh(repo, 'git', 'init', '-q', '-b', 'main');
      for (let i = 0; i < 40; i++) writeFileSync(join(repo, nm(i)), body('base'));
      commitAll(repo, 'base');
      for (let i = 0; i < 40; i++) writeFileSync(join(repo, nm(i)), body('edited'));
      one = await serve(bin, repo, cfg);
      for (const name of browsers) {
        const { b, ctx } = await context(name);
        try {
          const p = await ctx.newPage();
          await p.setViewportSize({ width: 1100, height: 800 });
          await reloadUntil(p, async () => (await p.$$('section[data-path]')).length >= 40,
            `${one.base}/worktree`, '40 file sections');
          await p.evaluate(() => {
            const w = /** @type {any} */ (window);
            w.__n = 0;
            document.addEventListener('gt:live-refreshed', () => { w.__n++; });
          });
          const refreshes = async (n, tag) => {
            const start = await p.evaluate(() => /** @type {any} */ (window).__n);
            let k = 0;
            const t0 = Date.now();
            while (Date.now() - t0 < 30000) {
              const now = await p.evaluate(() => /** @type {any} */ (window).__n);
              if (now - start >= n) return true;
              // Added and removed files change the counts and the list above the reader.
              const extra = join(repo, `new${k % 3}.txt`);
              writeFileSync(extra, body(`new ${k}`));
              writeFileSync(join(repo, nm(k % 5)), body(`${tag} ${k}`));
              if (k % 2) rmSync(extra, { force: true });
              k++;
              const more = (x) => /** @type {any} */ (window).__n > x;
              // raw-wait: the loop edits again, a swap only makes it edit once more
              // wait-may-time-out: the loop edits again and its 30 s bound reports the miss
              await p.waitForFunction(more, now, { timeout: WATCH_BOUND_MS }).catch(() => {});
            }
            return false;
          };
          const bad = [];
          // At the top.
          await p.evaluate(() => scrollTo(0, 0));
          let ys = [];
          const sample = () => p.evaluate(() => scrollY).then((y) => ys.push(y), () => {});
          const watchTop = setInterval(sample, 50);
          if (!(await refreshes(6, 'top'))) bad.push('top: refreshes did not land');
          clearInterval(watchTop);
          ys.push(await p.evaluate(() => scrollY));
          if (ys.some((y) => y !== 0)) bad.push(`top: scrollY left 0 (${Math.max(...ys)})`);
          // A gap between two sections at the probe: one point finds no file there (the red
          // half, else this reproduces nothing), __sectionAt names the next file down.
          await sectionAt(p);
          const gap = await p.evaluate(() => {
            const [a, c] = [...document.querySelectorAll('section[data-path]')].slice(20, 22);
            const mid = (a.getBoundingClientRect().bottom + c.getBoundingClientRect().top) / 2;
            scrollBy(0, mid - 400);
            return /** @type {HTMLElement} */ (c).dataset.path;
          });
          await scrollSettled(p);
          await domQuiet(p);
          const gapRead = await p.evaluate(() => ({
            // one-point: the red half of the gap case
            point: !!document.elementFromPoint(550, 400)?.closest('section[data-path]'),
            at: /** @type {any} */ (window).__sectionAt(400)?.dataset.path,
          }));
          if (gapRead.point) bad.push('gap: one point found a section, the gap case is gone');
          if (gapRead.at !== gap) bad.push(`gap: __sectionAt gave ${gapRead.at}, wanted ${gap}`);
          // Mid-page.
          await p.evaluate(() => scrollTo(0, 5000));
          await scrollSettled(p);
          const probe = () => p.evaluate(() => {
            const s = /** @type {any} */ (window).__sectionAt(400);
            if (!s) return null;
            const path = /** @type {HTMLElement} */ (s).dataset.path;
            return { path, top: s.getBoundingClientRect().top };
          });
          const at = await probe();
          const y0 = await p.evaluate(() => scrollY);
          if (!(await refreshes(6, 'mid'))) bad.push('mid: refreshes did not land');
          await domQuiet(p);
          const after = at && await p.evaluate((path) => {
            const s = document.querySelector(`section[data-path="${CSS.escape(path)}"]`);
            return s ? s.getBoundingClientRect().top : null;
          }, at.path);
          if (!at || after == null || Math.abs(after - at.top) > 4) {
            const y1 = await p.evaluate(() => scrollY);
            bad.push(`mid: ${at && at.path} moved to ${after} (scrollY ${y0} -> ${y1})`);
          }
          if (bad.length) r.fail(`worktree-scroll ${name}: ${bad.join(', ')}`);
          else {
            r.ok(`worktree-scroll ${name}: top held at 0, mid-page held within 4 px, a gap at the`
              + ' probe reads as the next file');
          }
        } finally {
          await b.close();
        }
      }
    } catch (e) {
      r.fail(`worktree-scroll: ${e && e.stack}`);
    } finally {
      if (one) one.stop();
      if (saved === undefined) delete process.env.XDG_STATE_HOME;
      else process.env.XDG_STATE_HOME = saved;
      rmSync(repo, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      removeAll(state);
    }
  }
  return { liveRead, worktreeScroll };
}
