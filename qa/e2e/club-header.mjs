import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const screenshotPrefix = process.env.WW_HEADER_SCREENSHOT_PREFIX;
const profileId = '00000000-0000-4000-8000-000000000001';
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const layoutIssues = [];
try {
  for (const [width, height] of [[390, 844], [320, 568], [1280, 844]]) {
    const mobile = width < 600;
    const page = await browser.newPage({ viewport: { width, height }, isMobile: mobile, hasTouch: mobile });
    let adopted = false;
    let revision = 0;
    const club = () => ({ schemaVersion: '1.0', revision, adopted });
    await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
      authenticated: false, workosEnabled: true,
    } }));
    await page.route('**/api/v1/auth/anonymous', route => route.fulfill({ json: {
      authenticated: true, workosEnabled: true, provider: 'anonymous',
      profileId, csrf: 'synthetic-token-for-browser-testing-only',
    } }));
    await page.route('**/api/v1/auth/profiles', route => route.fulfill({ json: {
      profiles: [{ id: profileId, adopted }],
    } }));
    await page.route('**/api/v1/mission-learning', route => route.fulfill({ json: {
      schemaVersion: '1.0', contentVersion: 'test', policyVersion: 'test',
      policyExplanation: 'Synthetic header layout fixture.', revision: 0,
      available: false, learnerAge: 7, skills: [],
    } }));
    await page.route('**/api/v1/club', route => route.fulfill({ json: club() }));
    await page.route('**/api/v1/club/commands', route => {
      const { payload } = route.request().postDataJSON();
      if (payload.type === 'adopt') adopted = true;
      else assert.equal(payload.type, 'set_position');
      revision++;
      return route.fulfill({ json: club() });
    });

    await page.goto(origin + '/?guest=1');
    await page.getByRole('button', { name: 'Adopt Pip', exact: true }).click();
    await page.getByRole('dialog').waitFor({ state: 'hidden' });
    assert.equal(adopted, true);
    await page.locator('#world-loading').waitFor({ state: 'hidden' });
    assert.equal(await page.evaluate(async () => {
      await document.fonts.ready;
      return innerWidth;
    }), width);
    if (screenshotPrefix && mobile) {
      await page.locator('.tiny-portrait img').evaluate(image => image.decode());
      await page.screenshot({ path: `${screenshotPrefix}-${width}.png` });
    }

    const header = page.getByRole('banner');
    for (const name of ['Save progress with email', /^Switch player/, /game sounds$/, 'How to play', 'Enter fullscreen', 'Sign out']) {
      if (!await header.getByRole('button', { name }).isVisible()) {
        layoutIssues.push(`${width}px: missing visible button ${name}`);
      }
    }
    const issues = await header.locator('a, button').evaluateAll(elements => {
      const bounds = elements.filter(el => el.getClientRects().length).map(el => ({
        name: el.getAttribute('aria-label') ?? el.textContent,
        rect: el.getBoundingClientRect(),
      }));
      const issues = [];
      for (const [index, { name, rect }] of bounds.entries()) {
        if (rect.left < 0 || rect.right > innerWidth || rect.top < 0 || rect.bottom > innerHeight) {
          issues.push(`${name} extends outside the viewport`);
        }
        for (const other of bounds.slice(index + 1)) {
          if (rect.left < other.rect.right && rect.right > other.rect.left &&
              rect.top < other.rect.bottom && rect.bottom > other.rect.top) {
            issues.push(`${name} overlaps ${other.name}`);
          }
        }
      }
      return issues;
    });
    const save = header.getByRole('button', { name: 'Save progress with email' });
    const player = header.getByRole('button', { name: 'Switch player (Player 1)' });
    for (const button of [save, player]) {
      if (await button.evaluate(el => el.scrollWidth > el.clientWidth)) {
        issues.push(`${await button.getAttribute('aria-label')} label does not fit its button`);
      }
    }
    layoutIssues.push(...issues.map(issue => `${width}px: ${issue}`));
    if (issues.length === 0 && mobile) {
      await save.focus();
      await page.keyboard.press('Tab');
      assert.match(await page.locator(':focus').getAttribute('aria-label'), /^Switch player/);
      await header.getByRole('button', { name: 'How to play' }).tap();
      await page.getByRole('dialog', { name: 'How to play' }).waitFor();
    }
    await page.close();
  }
  assert.deepEqual(layoutIssues, []);
  console.log('PASS: Guest Rescue Club header controls fit without overlap at 390×844, 320×568 and 1280×844; phone keyboard and touch access work');
} finally {
  await browser.close();
}
