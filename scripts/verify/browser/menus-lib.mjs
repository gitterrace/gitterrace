// Every menu, picker and window is built the same way. Imported by browser-check.mjs, not
// run alone.
//
// A repository served with an owner, so the basket button and the settings page exist. Each
// overlay is opened from its own trigger and must: carry the one role set (a menu is role=menu
// with role=menuitem entries, every other box is a dialog or sits in a labelled <dialog>), show a
// kbd on each entry that names a key, close on Escape, and hand focus back to its opener. The
// basket must also open from the Settings page.
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { serve, sh, commitAll, ready, frames } from '../../lib/browser-lib.mjs';

export function checks(env) {
  const { r, browsers, bin, context } = env;
  const say = (ok, good, bad) => (ok ? r.ok(good) : r.fail(bad));
  const WAIT = { timeout: 15000 };

  /** @type {[string, (p: any) => Promise<void>, string | null, string][]} */
  // [name, open(p), opener selector or null, kind of box]
  const CASES = [
    ['action menu', async (p) => { await p.click('#actpage'); }, '#actpage', 'menu'],
    ['ref picker', async (p) => { await p.click('#refbtn'); }, '#refbtn', 'box'],
    ['finder', async (p) => { await p.keyboard.press('t'); }, null, 'box'],
    ['help', async (p) => { await p.keyboard.press('?'); }, null, 'box'],
    ['send', async (p) => {
      await p.click('#actpage');
      await p.keyboard.press('s');
    }, '#actpage', 'box'],
    ['basket', async (p) => { await p.click('#basketbtn'); }, '#basketbtn', 'box'],
  ];

  async function menusOneWay() {
    for (const name of browsers) {
      const dir = mkdtempSync(join(tmpdir(), 'gt-menus-'));
      const cfg = mkdtempSync(join(tmpdir(), 'gt-menus-cfg-'));
      sh(dir, 'git', 'init', '-q', '-b', 'main');
      writeFileSync(join(dir, 'a.txt'), 'one\ntwo\n');
      commitAll(dir, 'init');
      const toml = 'version = 1\n[[action]]\nid = "k"\nlabel = "Keep"\n'
        + 'kinds = ["page", "review"]\nshell = true\ncommand = "true"\nkey = "x"\n';
      writeFileSync(join(cfg, 'actions.toml'), toml, { mode: 0o600 });
      const srv = await serve(bin, dir, cfg);
      try {
        const { b, ctx } = await context(name);
        try {
          await ctx.addCookies([await srv.owner()]);
          const p = await ctx.newPage({ viewport: { width: 1200, height: 900 } });
          await p.goto(`${srv.base}/blob/main/a.txt`, { waitUntil: 'load' });
          await p.waitForSelector('#basketbtn', WAIT);
          // A ready flag only comes from a script the page asks for: with the feature off the
          // wait would run out its timeout, so name the cause at once.
          const have = await p.evaluate(() => ({
            basket: !!document.getElementById('basketbtn'),
            actions: !!document.querySelector('meta[name="gitterrace-actions"]'),
          }));
          if (!have.basket || !have.actions) {
            const gap = [have.basket ? '' : 'the basket button',
              have.actions ? '' : 'the actions menu (actions.toml rejected or actions off)'];
            const what = gap.filter(Boolean).join(' and ');
            throw new Error(`menus-one-way ${name}: page lacks ${what}`);
          }
          await ready(p, 'basket', 15000);
          await ready(p, 'send', 15000);
          for (const [what, open, opener, kind] of CASES) {
            const w = `menus-one-way ${name} ${what}`;
            await open(p);
            await p.waitForSelector('.ov', WAIT);
            await frames(p);
            const v = await p.evaluate((kind) => {
              const box = document.querySelector('.ov');
              const dlg = box.closest('dialog');
              const top = dlg || box;
              const named = top.getAttribute('aria-label') || top.getAttribute('aria-labelledby');
              const items = [...box.querySelectorAll('[role=menuitem]')];
              return {
                role: box.getAttribute('role'), inDialog: !!dlg, named: !!named,
                items: items.length,
                // an entry that shows a letter must show it as a kbd, and every kbd is in an entry
                bareKey: items.filter((li) =>
                  /\s[a-z,]$/.test(li.textContent) && !li.querySelector('kbd')).length,
                strayKbd: [...box.querySelectorAll('kbd')].filter((k) =>
                  !k.closest('[role=menuitem], dl')).length,
                focusIn: box.contains(document.activeElement),
              };
            }, kind);
            const boxRole = v.inDialog ? v.role === null : v.role === 'dialog';
            const roleOk = kind === 'menu' ? v.role === 'menu' && v.items > 0 : boxRole;
            say(roleOk && v.named, `${w}: roles and a name`, `${w}: ${JSON.stringify(v)}`);
            const kbdOk = v.focusIn && v.bareKey === 0 && v.strayKbd === 0;
            say(kbdOk, `${w}: focus inside, every key is a kbd`, `${w}: ${JSON.stringify(v)}`);
            await p.keyboard.press('Escape');
            await frames(p);
            const closed = (await p.$('.ov')) === null;
            const back = await p.evaluate(
              (sel) => !sel || document.activeElement === document.querySelector(sel), opener);
            say(closed && back, `${w}: Escape closes, focus returns to the opener`,
              `${w}: closed=${closed} back=${back}`);
          }
          // The repository switcher shows only with several repositories: opened where it exists.
          if (await p.$('#repobtn:visible')) {
            await p.click('#repobtn');
            await p.waitForSelector('.ov', WAIT);
            await p.keyboard.press('Escape');
            const shut = (await p.$('.ov')) === null;
            say(shut, `menus-one-way ${name} repo switcher: Escape closes`,
              `menus-one-way ${name} repo switcher stays open`);
          }
          // Settings: the basket is reachable from the page too, through the same panel.
          await p.goto(`${srv.origin}/_settings`, { waitUntil: 'load' });
          await p.waitForSelector('#basketbtn', WAIT);
          await ready(p, 'basket', 15000);
          await p.click('#basketbtn');
          await p.waitForSelector('.ov.basket', WAIT);
          say(await p.evaluate(() => !!document.querySelector('.ov.basket')?.closest('dialog')),
            `menus-one-way ${name} settings: the basket opens`,
            `menus-one-way ${name} settings: no basket panel`);
          await p.keyboard.press('Escape');
          await frames(p);
          const home = await p.evaluate(
            () => document.activeElement === document.getElementById('basketbtn'));
          say(home, `menus-one-way ${name} settings: focus returns to the basket button`,
            `menus-one-way ${name} settings: focus lost`);
        } finally { await b.close(); }
      } catch (e) {
        r.fail(`menus-one-way ${name}: ${e.message.split('\n')[0]}`);
      } finally {
        await srv.stop();
        rmSync(dir, { recursive: true, force: true });
        rmSync(cfg, { recursive: true, force: true });
      }
    }
  }
  return { menusOneWay };
}
