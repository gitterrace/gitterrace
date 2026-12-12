// The click-controls check: the diff-bar step buttons and the files card summary are pressed with
// the pointer, and each does its work. Next and previous move the current match of a find by one
// and back, and the summary folds and opens the changed-files card. The click inventory
// (scripts/verify/browser/clicks-table-lib.mjs) points at these selectors.
// Imported by scripts/verify/browser/browser-check.mjs, not run on its own.
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { eachBrowser, serve, sh, commitAll } from '../../lib/browser-lib.mjs';

function makeRepo() {
  const dir = mkdtempSync(join(tmpdir(), 'gt-press-'));
  sh(dir, 'git', 'init', '-q', '-b', 'main');
  for (let i = 0; i < 3; i++) writeFileSync(join(dir, `f${i}.txt`), 'alpha\n');
  commitAll(dir, 'init');
  for (let i = 0; i < 3; i++) writeFileSync(join(dir, `f${i}.txt`), `alpha\nneedle ${i}\nneedle\n`);
  commitAll(dir, 'add needles');
  return dir;
}

/** @param {any} env what browser-check.mjs set up (r, browsers, bin, cfg, context) */
export function checks(env) {
  const { r, browsers, bin, cfg, context } = env;
  const say = (ok, good, bad) => (ok ? r.ok(good) : r.fail(bad));

  async function clickControls() {
    const dir = makeRepo();
    const srv = await serve(bin, dir, cfg);
    try {
      await eachBrowser(browsers, context, async (ctx, name) => {
        const where = `click-controls ${name}`;
        const p = await ctx.newPage({ viewport: { width: 1440, height: 900 } });
        await p.goto(`${srv.base}/commit/${sh(dir, 'git', 'rev-parse', 'HEAD')}`,
          { waitUntil: 'load' });
        const status = () => p.$eval('.find-status', (e) => e.textContent.trim());
        const at = async () => Number(/^(\d+) of/.exec(await status())?.[1] ?? 0);
        // A step is done when the find status names another match.
        const stepOf = async (sel) => {
          const was = await status();
          await p.click(sel);
          await p.waitForFunction((w) => document.querySelector('.find-status')
            .textContent.trim() !== w, was, { timeout: 10000 });
        };

        say(await p.$eval('.dt-next', (e) => e.disabled), `${where}: next starts disabled`,
          `${where}: next is enabled before a find`);
        await p.click('.difftools input[type=search]');
        await p.keyboard.type('needle');
        await p.waitForFunction(() => /lines? in/.test(
          document.querySelector('.find-status').textContent), null, { timeout: 10000 });
        say(!(await p.$eval('.dt-next', (e) => e.disabled)), `${where}: a find enables next`,
          `${where}: next stays disabled with matches`);
        await stepOf('.dt-next');
        const one = await at();
        await stepOf('.dt-next');
        const two = await at();
        say(one > 0 && two === one + 1, `${where}: next moves ${one} to ${two}`,
          `${where}: next gave "${one}" then "${two}"`);
        await stepOf('.dt-prev');
        const back = await at();
        say(back === one, `${where}: previous goes back to ${back}`,
          `${where}: previous gave ${back}, wanted ${one}`);

        const card = 'details.card.files > summary';
        const open = () => p.$eval('details.card.files', (e) => e.open);
        await p.click(card);
        say(!(await open()), `${where}: the summary folds the files card`,
          `${where}: the files card is still open after its summary`);
        await p.click(card);
        say(await open(), `${where}: the summary opens the files card again`,
          `${where}: the files card stayed folded`);
        await p.close();
      });
    } catch (e) {
      r.fail(`click-controls: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }
  return { clickControls };
}
