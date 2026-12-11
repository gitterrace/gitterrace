// Sign-in to a read-only tab. Imported by browser-check.mjs, not run alone.
//
// A server opened at its plain address (no launch link), so the tab holds no owner cookie:
// - the page says "Read-only" in place with a "Sign in to this repo" control
// - the control asks for a code, which appears only in the terminal of the server
// - a wrong code is refused in words and sets no cookie
// - the right code removes the notice and a write that was refused now saves
// - with the owner cookie the notice never shows
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { serve, sh, commitAll } from '../../lib/browser-lib.mjs';

export function checks(env) {
  const { r, browsers, bin, context } = env;
  const say = (ok, good, bad) => (ok ? r.ok(good) : r.fail(bad));
  const WAIT = { timeout: 15000 };
  const CODE = /sign-in code ([0-9A-Z]{4})-([0-9A-Z]{4})-([0-9A-Z]{4})/;

  async function ownerSignIn() {
    for (const name of browsers) {
      const dir = mkdtempSync(join(tmpdir(), 'gt-signin-'));
      sh(dir, 'git', 'init', '-q', '-b', 'main');
      writeFileSync(join(dir, 'a.txt'), 'a\n');
      commitAll(dir, 'init');
      const srv = await serve(bin, dir);
      const w = `owner-sign-in ${name}`;
      const write = (p) => p.evaluate(async (base) => (await fetch(base + '/_checkpoint', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ scope: 'all' }),
      })).status, srv.base.replace(srv.origin, ''));
      try {
        const { b, ctx } = await context(name);
        try {
          const p = await ctx.newPage({ viewport: { width: 1200, height: 900 } });
          await p.goto(`${srv.base}/`, { waitUntil: 'load' });
          await p.waitForSelector('.gt-signin', WAIT);
          const said = await p.locator('.gt-signin').innerText();
          say(/Read-only/.test(said), `${w}: the page says it is read-only`, `${w}: said ${said}`);
          say((await write(p)) === 403, `${w}: a write is refused before sign-in`,
            `${w}: a write was not refused`);
          await p.locator('.gt-signin button:has-text("Sign in to this repo")').click();
          await p.waitForSelector('.gt-signin input', WAIT);
          let m = null;
          for (let i = 0; i < 50 && !m; i++) {
            m = CODE.exec(srv.terminal());
            if (!m) await new Promise((x) => setTimeout(x, 100));
          }
          say(!!m, `${w}: the code is in the terminal`, `${w}: no code in the terminal`);
          const held = (await p.content()).includes(m ? m[1] + m[2] + m[3] : '@');
          say(!held, `${w}: the page never holds it`, `${w}: the page holds the code`);
          await p.locator('.gt-signin input').fill('AAAA-AAAA-AAAA');
          await p.locator('.gt-signin button:has-text("Sign in")').last().click();
          await p.waitForSelector('.gt-signin:has-text("Wrong")', WAIT);
          r.ok(`${w}: a wrong code is refused in words`);
          await p.locator('.gt-signin input').fill(`${m[1]}-${m[2]}-${m[3]}`.toLowerCase());
          await p.locator('.gt-signin input').press('Enter');
          await p.waitForSelector('.gt-signin', { state: 'detached', ...WAIT });
          r.ok(`${w}: the notice is gone after sign-in`);
          const saved = (await write(p)) === 200;
          say(saved, `${w}: the write saves`, `${w}: the write is still refused`);
          await p.close();
        } finally { await b.close(); }
      } catch (e) {
        r.fail(`${w}: ${e && e.stack}`);
      } finally {
        srv.stop();
        rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      }
    }
  }
  return { ownerSignIn };
}
