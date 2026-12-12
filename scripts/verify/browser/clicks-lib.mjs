// The click-inventory check. Imported by browser-check.mjs, not run on its own.
//
// Every clickable element on the pages of one family must be pressed by a behaviour case or be
// listed with a reason. scripts/verify/browser/clicks-table-lib.mjs holds the table: one entry per
// clickable shape (its key), either {case, selector} for the case that presses it or {reason}
// for why nothing does. In each browser, on every page of the diff family (a commit, a compare,
// the worktree, each also after Open all):
// - every clickable's key is in the table, so a new button or link nobody tested fails here
// - every table entry of the family is seen on some page, so a stale entry fails too
// scripts/lint/browser-all-check.py holds the table to ALL and to the libs that press.
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import TABLE from './clicks-table-lib.mjs';
import { tmpdir } from 'node:os';
import { eachBrowser, serve, sh, commitAll } from '../../lib/browser-lib.mjs';


/** Everything a pointer can press, as the page sees it. Links to a skip anchor are left out. */
const CLICKABLE = 'a[href], button, summary, input:not([type=hidden]), select, textarea, '
  + '[role=button], [role=tab], [role=menuitem], [role=link], [data-act]';

/**
 * Runs in the page: the key of each clickable element. A key is the shape of a control, not the
 * element: tag, role, data-* names (not data-tip), and for a link the path with ids, file names
 * and query values made generic, so two commits or two files are one key.
 */
function keysInPage(sel) {
  const shape = (href) => {
    const u = new URL(href, location.href);
    if (u.origin !== location.origin) return 'external';
    let path = u.pathname.replace(/^\/r\/[^/]+(?=\/|$)/, '') || '/';
    path = path.replace(/[0-9a-f]{40}/g, '<id>')
      .replace(/^(\/(?:blob|tree|blame|diff))\/[^/]+\/.+$/, '$1/*')
      .replace(/^(\/worktree\/(?:blob|diff))\/.+$/, '$1/*');
    const names = [...new Set([...u.searchParams.keys()])].sort();
    const hash = u.hash.replace(/^#p\/.+/, '#p/*').replace(/\d+/g, 'N');
    return path + (names.length ? `?${names.join('&')}` : '') + hash;
  };
  const out = new Set();
  for (const e of document.querySelectorAll(sel)) {
    if (e.matches('a[href="#gt-main"]')) continue;
    const attrs = [...e.attributes].map((a) => a.name);
    const data = attrs.filter((n) => n.startsWith('data-') && n !== 'data-tip').sort();
    let key = e.tagName.toLowerCase();
    if (e.getAttribute('role')) key += `[role=${e.getAttribute('role')}]`;
    if (e.tagName === 'INPUT') key += `[type=${e.type}]`;
    if (e.tagName === 'A') key += ` ${shape(e.getAttribute('href'))}`;
    else if (!data.length && e.classList.length) key += `.${e.classList[0]}`;
    if (data.length) key += ` ${data.map((n) => `[${n}]`).join('')}`;
    out.add(key);
  }
  return [...out];
}

/**
 * The pages of each family, one block per family so lanes append without touching each other.
 * `open` is whether the page has an Open all to press so the loaded diffs are seen too.
 */
const FAMILIES = {
  diff: {
    open: true,
    pages: ({ head, first }) => [`/commit/${head}`,
      `/compare?base=${first}&head=${head}&mode=merge-base`,
      '/worktree', '/worktree?scope=staged', '/worktree?scope=unstaged'],
  },
  browse: {
    open: false,
    pages: ({ head }) => ['/log/HEAD', '/log/HEAD?q=edit', `/tree/${head}`, `/tree/${head}/dir`,
      `/blob/${head}/small.txt`, `/blob/${head}/doc.md`, `/blame/${head}/small.txt`,
      '/history/small.txt'],
  },
};

const rows = (n) => Array.from({ length: 1200 }, (_, i) => `row ${i + n}\n`).join('');

function makeRepo() {
  const dir = mkdtempSync(join(tmpdir(), 'gt-clicks-'));
  sh(dir, 'git', 'init', '-q', '-b', 'main');
  writeFileSync(join(dir, 'small.txt'), 'one\ntwo\n');
  writeFileSync(join(dir, 'big.txt'), rows(0));
  mkdirSync(join(dir, 'dir'));
  writeFileSync(join(dir, 'dir', 'inner.txt'), 'inner\n');
  writeFileSync(join(dir, 'doc.md'), '# Doc\n\n[small](small.txt)\n\n```\ncode\n```\n');
  commitAll(dir, 'init');
  writeFileSync(join(dir, 'small.txt'), 'one\ntwo\nthree\n');
  writeFileSync(join(dir, 'big.txt'), rows(1));
  commitAll(dir, 'edit both');
  writeFileSync(join(dir, 'small.txt'), 'staged\n');
  sh(dir, 'git', 'add', 'small.txt');
  writeFileSync(join(dir, 'big.txt'), 'unstaged\n');
  return dir;
}

/** @param {any} env what browser-check.mjs set up (r, browsers, bin, cfg, context) */
export function checks(env) {
  const { r, browsers, bin, cfg, context } = env;
  const say = (ok, good, bad) => (ok ? r.ok(good) : r.fail(bad));

  async function inventory(family) {
    const { pages: pagesOf, open } = FAMILIES[family];
    const table = TABLE.filter((e) => e.family === family);
    const known = new Set(table.map((e) => e.key));
    const dir = makeRepo();
    const srv = await serve(bin, dir, cfg);
    try {
      const head = sh(dir, 'git', 'rev-parse', 'HEAD');
      const first = sh(dir, 'git', 'rev-parse', 'HEAD~1');
      const pages = pagesOf({ head, first });
      await eachBrowser(browsers, context, async (ctx, name) => {
        const where = `click-inventory ${family} ${name}`;
        const p = await ctx.newPage({ viewport: { width: 1440, height: 900 } });
        const seen = new Set();
        for (const url of pages) {
          // A tree or blob page fetches its insight card after first paint: wait for it, or a
          // slow engine sees the page without the card's links and the table looks stale.
          const card = /^\/(tree|blob)\//.test(url)
            ? p.waitForResponse((x) => x.url().includes('/api/insight/'), { timeout: 10000 })
            : null;
          await p.goto(`${srv.base}${url}`, { waitUntil: 'load' });
          if (card) {
            await card;
            await p.waitForLoadState('networkidle');
          }
          for (const k of await p.evaluate(keysInPage, CLICKABLE)) seen.add(k);
          if (open && await p.$('[data-open-all]:not([disabled])')) {
            await p.click('[data-open-all]');
            await p.waitForFunction(() => !document.querySelector('[data-load-diff]'), null,
              { timeout: 10000 });
            for (const k of await p.evaluate(keysInPage, CLICKABLE)) seen.add(k);
          }
        }
        const loose = [...seen].filter((k) => !known.has(k)).sort();
        say(!loose.length, `${where}: every clickable is in the table (${seen.size} shapes)`,
          `${where}: not in clicks-table-lib.mjs, press it or give a reason:\n`
          + `  ${loose.join('\n  ')}`);
        const stale = [...known].filter((k) => !seen.has(k)).sort();
        say(!stale.length, `${where}: every table entry is on a page`,
          `${where}: in clicks-table-lib.mjs but on no page of the family:\n`
          + `  ${stale.join('\n  ')}`);
        await p.close();
      });
    } catch (e) {
      r.fail(`click-inventory: ${e && e.stack}`);
    } finally {
      srv.stop();
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    }
  }

  async function clickInventory() {
    for (const family of Object.keys(FAMILIES)) await inventory(family);
  }
  return { clickInventory };
}
