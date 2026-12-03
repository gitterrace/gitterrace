// The click helpers for pages a live refresh swaps (scripts/verify/browser). Not run on its
// own. scripts/lint/browser-click-check.py refuses a plain click where these are needed.
import { domQuiet } from './browser-lib.mjs';

/** Live refreshes per page, counted here so a count survives the navigation a click starts. */
const SWAPS = new WeakMap();

async function swapCount(p) {
  let c = SWAPS.get(p);
  if (!c) {
    const counter = { n: 0 };
    SWAPS.set(p, counter);
    await p.exposeFunction('__gtSwapped', () => { counter.n++; });
    const listen = () => document.addEventListener('gt:live-refreshed',
      () => /** @type {any} */ (window).__gtSwapped());
    await p.addInitScript(listen);
    await p.evaluate(listen);
    c = counter;
  }
  return c;
}

/**
 * Clicks `target` (a selector or a locator) on a page a live refresh may swap, and waits for
 * `effect(p)`, the result the click is for (a request answered, a page loaded). The refresh
 * replaces <main> while a click is in flight: the press lands on the old node, the release on
 * the new one, no click event fires and nothing happens. Then the fresh node is clicked again;
 * an effect missing with no refresh still fails. A click that fired is never repeated, so a box
 * is not toggled back. Every click on the live page goes through here or clickSaving
 * (scripts/lint/browser-click-check.py). Returns what `effect` resolved to.
 */
export async function clickThrough(p, target, effect, what, timeout = 15000) {
  const el = typeof target === 'string' ? p.locator(target) : target;
  const swaps = await swapCount(p);
  for (let tries = 0; ; tries++) {
    await domQuiet(p);
    const before = swaps.n;
    const done = effect(p, timeout);
    await el.click();
    const got = await done.then((v) => ({ v }), () => null);
    if (got) return got.v;
    const swapped = swaps.n !== before;
    if (!swapped || tries === 3) {
      throw new Error(`a click on ${el} never ${what}` +
        (swapped ? ` (${tries + 1} tries, each lost to a live refresh)` : ' and no refresh ran'));
    }
  }
}

/**
 * clickThrough for a write: waits for the POST to a URL matching `url` that the click sends.
 * With `{ check: true }` a box already ticked is left alone and nothing is awaited, as
 * locator.check() does. Returns the response, or null for that no-op.
 */
export async function clickSaving(p, target, url, { timeout = 15000, check = false } = {}) {
  const el = typeof target === 'string' ? p.locator(target) : target;
  if (check && await el.isChecked()) return null;
  return clickThrough(p, el, (q, t) => q.waitForResponse(
    (x) => x.request().method() === 'POST' && url.test(x.url()), { timeout: t }),
  `sent a POST ${url}`, timeout);
}

/**
 * clickThrough for a link: waits until the page shows `selector`, the page the link opens.
 */
export const clickOpening = (p, target, selector, timeout = 15000) => clickThrough(p, target,
  (q, t) => q.waitForSelector(selector, { timeout: t }), `opened ${selector}`, timeout);
