// No item in the site's top bar moves (brand, Docs, Demo, search, source link). Imported by
// scripts/verify/browser/browser-check.mjs.
import { serve, pages } from './sitebar-lib.mjs';
import { eachLaunch } from '../../lib/browser-lib.mjs';

const WIDTHS = [390, 600, 768, 1024, 1280];
const SLACK = 0.5;
const fix = (v) => Math.round(v * 10) / 10;
const ITEMS = ['brand', 'Docs', 'Demo', 'GitHub', 'search', 'brand text', 'Docs text', 'Demo text'];

/** The box of each bar item now, by name, in viewport coordinates: the bar is sticky. */
function boxes() {
  const bar = document.querySelector('header.top');
  const seen = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
  const text = (t) => [...bar.querySelectorAll('.bar > a')]
    .find((e) => seen(e) && e.textContent.trim() === t);
  // The product name: the brand link, or the menu's summary where the bar folds into it.
  const name = [...bar.querySelectorAll('.brand, .docsmenu>summary')].find(seen);
  const found = { brand: name, Docs: text('Docs'), Demo: text('Demo'),
    GitHub: bar.querySelector('.gh'), search: bar.querySelector('.find input') };
  const out = {};
  for (const [k, e] of Object.entries(found)) {
    if (!e) continue;
    const b = e.getBoundingClientRect();
    out[k] = [b.x, b.y, b.width, b.height];
    const range = document.createRange();
    range.selectNodeContents(e);
    const t = range.getBoundingClientRect();
    out[k + ' text'] = [t.x, t.y, t.width, t.height];
  }
  return out;
}

/** @param {any} env what browser-check.mjs set up (pw, r, browsers, ...) */
export function checks(env) {
  const { pw, r, browsers } = env;

  // At 390, 600, 768, 1024 and 1280 px, light and dark, on the landing page and every docs
  // page: each bar item has the same box on every page of its kind (landing, docs), with the Docs
  // menu open or closed,
  // under hover, under keyboard focus, with a search typed and after each pick of a footer theme.
  async function barSteady() {
    const { server, url } = await serve();
    const all = pages().filter((p) => p === '/' || (p.startsWith('/docs/') && p !== '/docs/'));
    try {
      await eachLaunch(pw, browsers, async (b, name) => {
        for (const scheme of ['light', 'dark']) {
          for (const width of WIDTHS) {
            const viewport = { width, height: 900 };
            const ctx = await b.newContext({ colorScheme: scheme, viewport });
            const p = await ctx.newPage();
            const bad = [];
            // The bar folds into its menu on a doc page below 1280 px and on every page below
            // 641, so a docs page is held to the docs pages and the landing to itself.
            const refs = {};
            let taken = 0;
            const take = async (page, state) => {
              const got = await p.evaluate(boxes);
              taken++;
              const kind = await p.evaluate(() => document.body.dataset.kind === 'doc');
              const ref = (refs[kind] ??= got);
              for (const k of ITEMS) {
                const a = ref[k];
                const c = got[k];
                if (!a !== !c) bad.push(`${page} ${state}: ${k} ${c ? 'appears' : 'is gone'}`);
                else if (a && a.some((v, i) => Math.abs(v - c[i]) > SLACK)) {
                  bad.push(`${page} ${state}: ${k} ${a.map(fix)} -> ${c.map(fix)}`);
                }
              }
            };
            for (const path of all) {
              await p.goto(url + path, { waitUntil: 'load' });
              await take(path, 'closed');
              const menu = await p.$('header.top details.docsmenu > summary');
              const open = menu && await menu.isVisible();
              if (open) {
                await menu.click();
                await take(path, 'menu open');
                await menu.click();
                await take(path, 'menu closed again');
              }
              for (const sel of ['.brand', 'header.top > .bar > a:not(.brand):not(.gh)', '.gh',
                '.find input']) {
                const e = await p.$(sel);
                if (e && await e.isVisible()) { await e.hover(); await take(path, `hover ${sel}`); }
              }
              await p.mouse.move(width - 1, 800);
              await p.evaluate(() => /** @type {any} */ (document.activeElement)?.blur());
              for (let i = 0; i < 6; i++) {
                await p.keyboard.press('Tab');
                const inBar = await p.evaluate(
                  () => !!document.activeElement?.closest('header.top'));
                if (inBar) await take(path, `focus ${i}`);
              }
              // A typed search opens its hits panel over the page: the bar stays as it was.
              const find = await p.$('.find input');
              if (find && await find.isVisible()) {
                await find.fill('docs');
                await p.waitForSelector('.find .hits:not([hidden])');
                await take(path, 'search typed');
                await find.fill('');
                await p.keyboard.press('Escape');
              }
              // Each footer theme pick recolors, and moves nothing in the bar.
              for (const t of ['elz', 'hochburg', 'schauinsland', 'kandel']) {
                if (!await p.$eval('footer details.theme', (d) => d.open)) {
                  await p.click('footer details.theme > summary');
                }
                await p.click(`footer .theme [data-pick=${t}]`);
                await take(path, `theme pick ${t}`);
              }
            }
            const where = `bar-steady ${name} ${scheme} ${width}`;
            if (bad.length) r.fail(`${where}: ${bad.length} moved: ${bad.slice(0, 4).join('; ')}`);
            else r.ok(`${where}: bar items stay put on ${all.length} pages, ${taken} states`);
            await ctx.close();
          }
        }
      });
    } finally { server.close(); }
  }

  return { barSteady };
}
