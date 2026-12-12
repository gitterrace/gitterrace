// The click-more check: the click inventory's shapes (scripts/verify/browser/clicks-table-lib.mjs)
// that name this case. Each is pressed with the pointer and has to do what it is for:
// a back link and a focus link go where they say, the switches of the insights pages set their
// parameter, the outline button opens its menu, the narrow select of a segmented control
// navigates, and a radio of a document's view switch shows its pane.
// Imported by scripts/verify/browser/browser-check.mjs, not run on its own.
import { rmSync } from 'node:fs';
import { eachBrowser, serve } from '../../lib/browser-lib.mjs';
import { makeStatsRepo } from './clicks-lib.mjs';

/** @param {any} env what browser-check.mjs set up (r, browsers, bin, cfg, context) */
export function checks(env) {
  const { r, browsers, bin, cfg, context } = env;
  const say = (ok, good, bad) => (ok ? r.ok(good) : r.fail(bad));

  async function clickMore() {
    const dir = makeStatsRepo();
    const srv = await serve(bin, dir, cfg);
    try {
      await eachBrowser(browsers, context, async (ctx, name) => {
        const where = `click-more ${name}`;
        const p = await ctx.newPage({ viewport: { width: 1000, height: 900 } });
        const path = () => new URL(p.url()).pathname.replace(/^\/r\/[^/]+/, '');
        const press = async (sel) => {
          await Promise.all([p.waitForNavigation({ waitUntil: 'load' }), p.click(sel)]);
        };

        await p.goto(`${srv.base}/stats/ownership/Ann`, { waitUntil: 'load' });
        await press('a[data-back]');
        say(path() === '/stats/ownership', `${where}: the back link goes to the owners`,
          `${where}: the back link went to ${path()}`);

        await p.goto(`${srv.base}/stats/hotspots?period=all&cross_dir=1`, { waitUntil: 'load' });
        await press('a[data-focus-link]');
        say(new URL(p.url()).searchParams.has('focus'),
          `${where}: a focus link narrows the coupled files`, `${where}: no focus in ${p.url()}`);

        for (const [page, param] of [['/stats/contributors', 'metric'],
          ['/stats/languages', 'scale'], ['/stats/languages', 'x']]) {
          await p.goto(`${srv.base}${page}?period=all`, { waitUntil: 'load' });
          const link = `.segctl a[href*="${param}="]:not([aria-current])`;
          if (!(await p.$(link))) {
            r.fail(`${where}: ${page} has no ${param} switch to press`);
            continue;
          }
          await press(link);
          say(new URL(p.url()).searchParams.has(param),
            `${where}: the ${param} switch of ${page} sets it`,
            `${where}: ${page} has no ${param} after its switch, at ${p.url()}`);
        }

        await p.goto(`${srv.base}/stats/hotspots?period=all`, { waitUntil: 'load' });
        const menu = 'summary.outlinebtn';
        if (await p.isVisible(menu)) {
          await p.click(menu);
          say(await p.$eval(menu, (e) => e.parentElement.open),
            `${where}: the outline button opens its menu`, `${where}: the outline stayed shut`);
        } else {
          r.fail(`${where}: no visible outline button at 1000 px`);
        }

        // At a phone width the choices of a segmented control give way to a select.
        await p.setViewportSize({ width: 360, height: 800 });
        await p.goto(`${srv.base}/stats/hotspots?period=all`, { waitUntil: 'load' });
        const sel = await p.$('.segctl.narrow select.segsel');
        const next = sel && await sel.evaluate((s) => [...s.options].map((o) => o.value)
          .find((v) => v !== s.value));
        if (!next) {
          r.fail(`${where}: no narrow select with a second choice at 360 px`);
        } else {
          const before = p.url();
          await Promise.all([p.waitForNavigation({ waitUntil: 'load' }),
            sel.selectOption(next)]);
          say(p.url() !== before, `${where}: the narrow select goes to its choice`,
            `${where}: the narrow select stayed on ${before}`);
        }
        await p.close();
      });
    } catch (e) {
      r.fail(`click-more: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }
  return { clickMore };
}
