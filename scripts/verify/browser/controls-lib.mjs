// Controls never overlap: on every page with a form toolbar (the diff toolbar of a commit and
// compare, the log filter, search, the settings rows), no two
// visible controls share a pixel, at 1280, 800, 601 and 360 px. A control is an input, select,
// button, label, link or status a toolbar row holds. An input whose flex box keeps its intrinsic
// width (size=20) runs past its label onto the buttons beside it: the commit page's Find in diff
// field did that from 601 to 800 px. Imported by browser-check.mjs, not run on its own.

import { eachBrowser } from '../../lib/browser-lib.mjs';

/** Pairs of overlapping controls in every form toolbar, read in the page. One control's own
 * parts never count against each other (a label and the input inside it). */
function overlaps() {
  const out = [];
  const bars = document.querySelectorAll('.difftools, form, .setrow, [role=search]');
  const label = (e) => e.className && typeof e.className === 'string'
    ? `${e.tagName.toLowerCase()}.${e.className.split(' ')[0]}` : e.tagName.toLowerCase();
  const shown = (e) => e.getClientRects().length > 0
    && getComputedStyle(e).visibility !== 'hidden' && !e.closest('.vh,[hidden],dialog:not([open])');
  let controls = 0;
  for (const bar of bars) {
    const parts = [...bar.querySelectorAll(
      'input:not([type=hidden]),select,textarea,button,label,a,[role=status],output',
    )].filter(shown);
    controls += parts.length;
    for (let i = 0; i < parts.length; i++) for (let j = i + 1; j < parts.length; j++) {
      const a = parts[i], b = parts[j];
      if (a.contains(b) || b.contains(a)) continue;
      const p = a.getBoundingClientRect(), q = b.getBoundingClientRect();
      if (p.width < 1 || q.width < 1) continue;
      if (p.left < q.right - 0.5 && q.left < p.right - 0.5
        && p.top < q.bottom - 0.5 && q.top < p.bottom - 0.5) {
        out.push(`${label(a)} over ${label(b)} by ${Math.round(Math.min(p.right, q.right)
          - Math.max(p.left, q.left))} px`);
      }
    }
  }
  return { controls, out: [...new Set(out)] };
}

/** @param {any} env what browser-check.mjs set up (srv, r, browsers, context, ...) */
export function checks(env) {
  const { srv, r, browsers, context } = env;
  async function controlOverlap() {
    // Every page here always draws its toolbar on the shared fixture: a clean working tree or
    // a lone repository draws none, so those are left to the cases that set them up.
    const pages = {
      commit: '/commit/HEAD', compare: '/compare?base=HEAD~1&head=HEAD',
      log: '/log/HEAD', search: '/search?q=one', settings: '/_settings',
    };
    await eachBrowser(browsers, context, async (ctx, name) => {
      const p = await ctx.newPage();
      for (const width of [1280, 800, 601, 360]) {
        await p.setViewportSize({ width, height: 900 });
        for (const [key, path] of Object.entries(pages)) {
          const at = (path === '/_settings' ? srv.origin : srv.base) + path;
          await p.goto(at, { waitUntil: 'load' });
          await p.evaluate(() => document.fonts.ready);
          const m = await p.evaluate(overlaps);
          const where = `control-overlap ${name} ${width} ${key}`;
          if (!m.controls) r.fail(`${where}: no toolbar control found at ${path}`);
          else if (m.out.length) r.fail(`${where}: ${m.out.slice(0, 3).join('; ')}`);
          else r.ok(`${where}: no two of ${m.controls} controls overlap`);
        }
      }
    });
  }
  return { controlOverlap };
}
