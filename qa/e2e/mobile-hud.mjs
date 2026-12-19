import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { chromium } from 'playwright';

const fixtures = JSON.parse(await readFile(new URL('../../contracts/fixtures/cases.json', import.meta.url), 'utf8'));
const story = fixtures.find(item => item.contract === 'StorySnapshot' && item.valid && item.value.locationId === 'bridge_bank' && item.value.scene).value;
const campaign = fixtures.find(item => item.contract === 'CampaignSnapshot' && item.valid && item.value.adopted).value;
const learning = fixtures.find(item => item.contract === 'MissionLearningSnapshot' && item.valid && !item.value.activeActivity).value;
const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const screenshotDir = process.env.WW_HUD_SCREENSHOT_DIR;
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const failures = [];
  for (const [mode, query] of [['earlier', 'adventure=earlier'], ['campaign', 'campaign=1']]) {
    for (const [width, height] of [[390, 844], [320, 568]]) {
      const label = `${mode}-${width}x${height}`;
      const page = await browser.newPage({ viewport: { width, height }, isMobile: true, hasTouch: true });
      await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
        authenticated: true,
        workosEnabled: true,
        profileId: '00000000-0000-4000-8000-000000000001',
        csrf: 'synthetic-token-for-browser-testing-only',
      } }));
      await page.route('**/api/v1/household/profiles', route => route.fulfill({ json: { profiles: [] } }));
      await page.route('**/api/v1/mission-learning', route => route.fulfill({ json: { ...learning, learnerAge: 8 } }));
      await page.route('**/api/v1/story', route => route.fulfill({ json: { ...story, sceneSource: 'authored' } }));
      await page.route('**/api/v1/campaign', route => route.fulfill({ json: campaign }));
      await page.goto(`${origin}/?${query}`);
      await page.locator('#game canvas').waitFor();
      if (mode === 'campaign') await page.getByRole('button', { name: 'Close dialog' }).click();
      await page.waitForFunction(() => {
        const toast = document.querySelector('#toast');
        return toast.matches('.show') && toast.textContent.startsWith('Open Missions to continue') &&
          Number(getComputedStyle(toast).opacity) >= 0.99;
      });
      if (mode === 'earlier') {
        await page.getByRole('heading', { name: 'Pip’s bridge · near bank' }).waitFor();
        await page.getByRole('button', { name: 'Return to The Missing Moonlight' }).waitFor();
      }
      if (screenshotDir) await page.screenshot({ path: join(screenshotDir, `${label}.png`) });

      const issues = await page.evaluate(mode => {
        const issues = [];
        const bounds = selector => document.querySelector(selector).getBoundingClientRect();
        const overlap = (a, b) => a.top < b.bottom && b.top < a.bottom && a.left < b.right && b.left < a.right;
        const bag = bounds('#bag');
        const neighbor = bounds(mode === 'earlier' ? '#campaign-return' : '.hud-stars');
        const navY = bag.top + bag.height / 2;
        const gapTarget = document.elementFromPoint((neighbor.right + bag.left) / 2, navY);
        if (!gapTarget?.matches('#game canvas')) issues.push(`toolbar gap hits ${gapTarget?.tagName ?? 'nothing'} instead of the world canvas`);
        if (!document.elementFromPoint(bag.left + bag.width / 2, navY)?.closest('#bag')) issues.push('bag button does not receive taps');
        const toast = bounds('#toast');
        if (toast.bottom >= bounds('.game-dock').top) issues.push('startup toast is not clear above the bottom dock');
        if (mode === 'earlier') {
          if (overlap(bounds('.location-badge'), bounds('#campaign-return'))) issues.push('trail button overlaps location badge');
          const hints = [...document.querySelectorAll('.game-guidance > span')]
            .filter(hint => hint.getClientRects().length && getComputedStyle(hint).visibility === 'visible')
            .flatMap(hint => [hint.innerText, getComputedStyle(hint, '::after').content])
            .join(' ');
          if ((hints.match(/Tap to explore/g) ?? []).length !== 1) issues.push('movement guidance must be rendered once');
        }
        return issues;
      }, mode);
      failures.push(...issues.map(issue => `${label}: ${issue}`));
      await page.close();
    }
  }
  assert.deepEqual(failures, []);
  console.log('PASS: Earlier Adventure and Campaign HUDs at 390×844 and 320×568');
} finally {
  await browser.close();
}
