// Headless webkit on macOS stalls clicks on a visible, stable element while the display sleeps
// (page.click hangs 30 s), and chromium and firefox do not. caffeinate -d holds a display
// assertion and the same case passes. browser-check.mjs re-runs itself under caffeinate -d when
// it would run webkit on darwin, and refuses when caffeinate is missing, so a sleeping display
// never shows up as a flaky click. Linux (CI) is unaffected.
//
//   node scripts/verify/browser/display-lib.mjs --self-test
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const MARK = 'GT_DISPLAY_HELD';

/** What a run needs: 'run' as is, 'wrap' in caffeinate -d, or 'refuse' (no caffeinate). */
export function displayPlan({ platform, browsers, env, hasCaffeinate }) {
  if (platform !== 'darwin' || !browsers.includes('webkit') || env[MARK]) return 'run';
  return hasCaffeinate ? 'wrap' : 'refuse';
}

/** Applies the plan for this process: re-runs under caffeinate -d, or exits 2 saying why. */
export function holdDisplay(browsers) {
  const { platform, env } = process;
  // Probe only where a plan needs caffeinate, and bounded: `caffeinate -t 0` never returns on
  // macOS, which hung every run (even chromium alone, even --list) before its first line.
  const needed = displayPlan({ platform, browsers, env, hasCaffeinate: true }) !== 'run';
  const has = needed
    && spawnSync('caffeinate', ['-t', '1'], { stdio: 'ignore', timeout: 5000 }).error === undefined;
  const plan = displayPlan({ platform, browsers, env, hasCaffeinate: has });
  if (plan === 'run') return;
  if (plan === 'refuse') {
    console.error(
      'webkit on macOS stalls clicks while the display sleeps and caffeinate is missing: '
      + 'hold the display awake yourself or pass --browsers chromium,firefox',
    );
    process.exit(2);
  }
  console.error('webkit on macOS stalls clicks while the display sleeps: using caffeinate -d');
  const r = spawnSync('caffeinate', ['-d', process.execPath, ...process.argv.slice(1)],
    { stdio: 'inherit', env: { ...process.env, [MARK]: '1' } });
  process.exit(r.status ?? 1);
}

function selfTest() {
  const browsers = ['webkit', 'chromium'];
  const mac = { platform: 'darwin', browsers, env: {}, hasCaffeinate: true };
  /** @type {Record<string, [any, string]>} */
  const cases = {
    'mac webkit wraps': [mac, 'wrap'],
    'mac webkit, no caffeinate refuses': [{ ...mac, hasCaffeinate: false }, 'refuse'],
    'already held runs': [{ ...mac, env: { [MARK]: '1' } }, 'run'],
    'mac without webkit runs': [{ ...mac, browsers: ['chromium', 'firefox'] }, 'run'],
    'linux webkit runs': [{ ...mac, platform: 'linux' }, 'run'],
  };
  const failed = Object.entries(cases)
    .filter(([, [i, want]]) => displayPlan(i) !== want)
    .map(([n]) => n);
  console.log('display-lib self-test', failed.length ? `FAILED: ${failed.join(', ')}` : 'ok');
  process.exit(failed.length ? 1 : 0);
}

const direct = process.argv[1] === fileURLToPath(import.meta.url);
if (direct && process.argv.includes('--self-test')) selfTest();
