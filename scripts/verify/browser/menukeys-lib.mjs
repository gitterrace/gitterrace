// Every built-in entry of the action menu shows a key, no two share one, and pressing it runs
// that entry (closes the menu, or leaves the page). An entry added without a key fails here.
// Imported by browser-check.mjs, not run on its own.
import { eachBrowser } from '../../lib/browser-lib.mjs';

export function checks(env) {
  const { srv, r, browsers, context } = env;

  async function menuEntryKeys() {
    await eachBrowser(browsers, context, async (ctx, name) => {
      const p = await ctx.newPage();
      const entries = async () => {
        await p.goto(srv.base + '/blob/HEAD/README.md', { waitUntil: 'load' });
        await p.keyboard.press('.');
        await p.waitForSelector('.actmenu li[role=menuitem]');
        return p.evaluate(() => {
          let grp = '';
          const out = [];
          for (const li of document.querySelectorAll('.actmenu li')) {
            if (li.classList.contains('grp')) grp = li.textContent;
            else if (li.getAttribute('role') === 'menuitem' && grp !== 'Your actions') {
              const kbd = li.querySelector('kbd');
              const label = li.querySelector('.name').textContent;
              out.push({ label, key: kbd ? kbd.textContent : '' });
            }
          }
          return out;
        });
      };
      const all = await entries();
      const keyless = all.filter((e) => !e.key).map((e) => e.label);
      const dup = all.filter((e, i) => e.key && all.findIndex((x) => x.key === e.key) !== i)
        .map((e) => e.label);
      const dead = [];
      for (const e of all.filter((x) => x.key)) {
        await entries();
        const before = p.url();
        await p.keyboard.press(e.key);
        const gone = await p.waitForSelector('.actmenu', { state: 'detached', timeout: 3000 })
          .then(() => true, () => false);
        if (!gone && p.url() === before) dead.push(e.label);
      }
      const review = all.some((e) => e.label.startsWith('Add to review'));
      if (keyless.length || dup.length || dead.length || !review) {
        r.fail(`menu-entry-keys ${name}: without a key ${JSON.stringify(keyless)}, shared `
          + `${JSON.stringify(dup)}, run nothing ${JSON.stringify(dead)}, review entry ${review}`);
      } else {
        r.ok(`menu-entry-keys ${name}: ${all.length} entries, each shows a key that runs it`);
      }
      await p.close();
    });
  }
  return { menuEntryKeys };
}
