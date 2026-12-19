import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const screenshotPrefix = process.env.WW_HEADER_SCREENSHOT_PREFIX;
const profileId = '00000000-0000-4000-8000-000000000001';
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  for (const [width, height, mobile] of [[390, 844, true], [320, 568, true], [1280, 844, false]]) {
    const page = await browser.newPage({ viewport: { width, height }, isMobile: mobile, hasTouch: mobile });
    const size = `${width}×${height}`;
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
      if (payload.type === 'adopt') {
        assert.equal(payload.starter_friend, 'pip');
        adopted = true;
      } else assert.equal(payload.type, 'set_position');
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
    const header = page.getByRole('banner');
    const drawer = header.locator('#header-drawer');
    const toggle = header.locator('button[aria-controls="header-drawer"]');
    const openMenu = async () => {
      await header.getByRole('button', { name: 'Open menu', exact: true }).tap();
      await drawer.waitFor();
      assert.equal(await toggle.getAttribute('aria-expanded'), 'true');
    };
    if (mobile) {
      assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
      await drawer.waitFor({ state: 'hidden' });
      if (screenshotPrefix) {
        await page.locator('.tiny-portrait img').evaluate(image => image.decode());
        await page.screenshot({ path: `${screenshotPrefix}-${width}-closed.png` });
      }
      await openMenu();
      if (screenshotPrefix) await page.screenshot({ path: `${screenshotPrefix}-${width}-open.png` });
    } else {
      assert.equal(await toggle.isVisible(), false, `${size}: desktop does not need a menu toggle`);
    }

    const save = drawer.getByRole('button', { name: 'Save progress with email', exact: true });
    const player = header.getByRole('button', { name: 'Switch player (Player 1)', exact: true });
    const sound = drawer.getByRole('button', { name: /game sounds$/ });
    const help = drawer.getByRole('button', { name: 'How to play', exact: true });
    const fullscreen = drawer.getByRole('button', { name: 'Enter fullscreen', exact: true });
    const signOut = drawer.getByRole('button', { name: 'Sign out', exact: true });
    for (const control of [save, player, sound, help, fullscreen, signOut]) {
      assert.equal(await control.isVisible(), true, `${size}: expected visible ${control}`);
    }

    const issues = await header.locator('a, button').evaluateAll(elements => {
      const visible = elements.filter(el => el.getClientRects().length);
      const issues = [];
      const label = el => el.getAttribute('aria-label') ?? el.textContent;
      for (const [index, el] of visible.entries()) {
        const rect = el.getBoundingClientRect();
        if (rect.left < 0 || rect.right > innerWidth || rect.top < 0 || rect.bottom > innerHeight) {
          issues.push(`${label(el)} extends outside the viewport`);
        }
        const hit = document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2);
        if (!el.contains(hit)) issues.push(`${label(el)} is not reachable by pointer`);
        if (el.scrollWidth > el.clientWidth) {
          issues.push(`${label(el)} content does not fit its control`);
        }
        for (const other of visible.slice(index + 1)) {
          const next = other.getBoundingClientRect();
          if (rect.left < next.right && rect.right > next.left &&
              rect.top < next.bottom && rect.bottom > next.top) {
            issues.push(`${label(el)} overlaps ${label(other)}`);
          }
        }
      }
      return issues;
    });
    assert.deepEqual(issues, [], `${size}: ${issues.join('; ')}`);

    if (mobile) {
      await page.keyboard.press('Escape');
      await drawer.waitFor({ state: 'hidden' });
      assert.equal(await toggle.evaluate(el => el === document.activeElement), true);
      await page.keyboard.press('Shift+Tab');
      assert.equal(await player.evaluate(el => el === document.activeElement), true);
      await page.keyboard.press('Tab');
      await page.keyboard.press('Enter');
      assert.equal(await toggle.getAttribute('aria-expanded'), 'true');
      for (const button of await drawer.getByRole('button').all()) {
        await page.keyboard.press('Tab');
        assert.equal(await button.evaluate(el => el === document.activeElement), true,
          `${size}: keyboard focus did not reach ${await button.getAttribute('aria-label')}`);
      }
      await page.keyboard.press('Escape');
      await drawer.waitFor({ state: 'hidden' });

      await openMenu();
      await help.tap();
      const helpPanel = page.getByRole('dialog', { name: 'How to play' });
      await helpPanel.getByRole('button', { name: 'Close panel' }).tap();
      await drawer.waitFor({ state: 'hidden' });

      await player.tap();
      await page.getByRole('dialog', { name: 'Players' }).getByRole('button', { name: 'Close panel' }).tap();

      await openMenu();
      await save.tap();
      const saveDialog = page.getByRole('dialog').filter({ has: page.getByRole('heading', { name: 'Save your progress' }) });
      await saveDialog.getByRole('button', { name: 'Close dialog' }).tap();

      await openMenu();
      const wasSoundOn = await sound.getAttribute('aria-pressed');
      await sound.tap();
      await openMenu();
      assert.equal(await sound.getAttribute('aria-pressed'), String(wasSoundOn === 'false'));

      await fullscreen.tap();
      await page.waitForFunction(() => document.fullscreenElement || document.querySelector('.club.focus-view'));
      if (await page.evaluate(() => Boolean(document.fullscreenElement))) {
        await page.evaluate(() => document.exitFullscreen());
      } else {
        await page.getByRole('button', { name: 'Restore game controls' }).tap();
      }

      await page.route('**/api/v1/auth/logout', route => route.fulfill({ status: 204 }));
      await openMenu();
      const logout = page.waitForResponse(response => new URL(response.url()).pathname === '/api/v1/auth/logout');
      await signOut.tap();
      assert.equal((await logout).status(), 204);
    }
    await page.close();
    console.log(`PASS: ${size} ${mobile ? 'guest menu layout, keyboard and touch controls' : 'guest desktop header layout'}`);
  }
} finally {
  await browser.close();
}
