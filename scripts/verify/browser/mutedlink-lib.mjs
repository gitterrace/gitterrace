// The muted-link check: a commit subject link (a.subj) is not underlined at rest, on the tree
// and the log page, while a bare link in muted running text still is, so a link never differs
// from its text by colour alone (WCAG 1.4.1). Component links carry their own hover style.
// Imported by scripts/verify/browser/browser-check.mjs, not run on its own.

/** @param {any} env what browser-check.mjs set up (srv, r, browsers, context, ...) */
export function checks(env) {
  const { srv, r, browsers, context } = env;
  async function mutedLink() {
    for (const name of browsers) {
      const { b, ctx } = await context(name);
      const p = await ctx.newPage();
      for (const path of ['/tree/HEAD/src', '/log/HEAD']) {
        await p.goto(`${srv.base}${path}`, { waitUntil: 'load' });
        await p.waitForSelector('a.subj');
        const rest = await p.evaluate(() => {
          const line = (s) => getComputedStyle(document.querySelector(s)).textDecorationLine;
          document.body.insertAdjacentHTML('beforeend',
            '<p class="muted" id="probe-muted"><a href="#x" id="probe-bare">bare</a></p>');
          return {
            subj: line('a.subj'),
            who: document.querySelector('a.who') ? line('a.who') : 'none',
            bare: line('#probe-bare'),
          };
        });
        rest.subj === 'none'
          ? r.ok(`${name} ${path}: a.subj is not underlined at rest`)
          : r.fail(`${name} ${path}: a.subj text-decoration is ${rest.subj}`);
        rest.who === 'none'
          ? r.ok(`${name} ${path}: a.who is not underlined at rest`)
          : r.fail(`${name} ${path}: a.who text-decoration is ${rest.who}`);
        rest.bare.includes('underline')
          ? r.ok(`${name} ${path}: a bare link in muted text is underlined`)
          : r.fail(`${name} ${path}: bare muted link text-decoration is ${rest.bare}`);
      }
      await b.close();
    }
  }
  return { mutedLink };
}
