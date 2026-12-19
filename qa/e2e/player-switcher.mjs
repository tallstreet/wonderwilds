import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const primary = { id: '00000000-0000-4000-8000-000000000001', adopted: true };
const extra = {
  id: '00000000-0000-4000-8000-000000000002',
  adopted: false,
  displayName: 'QA-LongPlayerNicknameForMobileLayout123',
  learnerAge: 8,
};

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  for (const [width, height] of [[390, 844], [320, 568]]) {
    const page = await browser.newPage({ viewport: { width, height }, hasTouch: true });
    await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
      authenticated: true,
      provider: 'workos',
      workosEnabled: true,
      profileId: primary.id,
      csrf: 'synthetic-token-for-browser-testing-only',
    } }));
    await page.route('**/api/v1/auth/profiles', route => route.fulfill({ json: {
      profiles: [primary, extra],
      defaultProfileId: primary.id,
    } }));
    await page.route(`**/api/v1/auth/profiles/${primary.id}`, route => route.fulfill({ json: {
      profiles: [{ ...primary, displayName: route.request().postDataJSON().displayName }, extra],
    } }));
    await page.route('**/api/v1/club', route => route.fulfill({ json: {
      schemaVersion: '1.0', revision: 0, adopted: true,
    } }));
    await page.route('**/api/v1/mission-learning', route => route.fulfill({ status: 503, json: {} }));

    await page.goto(origin);
    await page.locator('#world canvas').waitFor();
    const switcher = page.getByRole('button', { name: 'Switch player (Player 1)', exact: true });
    await switcher.locator('.player-button-icon').waitFor();
    assert.equal(await switcher.textContent(), '');
    const menu = page.locator('.menu-toggle');
    const [switcherBox, menuBox] = await Promise.all([switcher.boundingBox(), menu.boundingBox()]);
    assert.ok(switcherBox && menuBox && switcherBox.x >= 0 &&
      switcherBox.x + switcherBox.width <= menuBox.x && menuBox.x + menuBox.width <= width,
    `Switcher and menu should fit without overlapping at ${width}px`);
    await menu.tap();
    await page.getByRole('button', { name: 'Sign out', exact: true }).waitFor();
    assert.equal(await switcher.count(), 1, 'The open drawer does not duplicate the compact switcher');
    await menu.tap();

    await switcher.tap();
    const dialog = page.getByRole('dialog', { name: 'Players' });
    const nickname = dialog.getByText(extra.displayName, { exact: true });
    const card = dialog.locator('.player-card').filter({
      has: page.getByText(extra.displayName, { exact: true }),
    });
    await nickname.waitFor();
    const bounds = await nickname.evaluate(element => {
      const name = element.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(element);
      const lines = Array.from(range.getClientRects());
      return {
        wraps: new Set(lines.map(line => line.top)).size > 1,
        fits: lines.every(line => line.left >= name.left && line.right <= name.right &&
          line.top >= name.top && line.bottom <= name.bottom),
      };
    });
    assert.deepEqual(bounds, { wraps: true, fits: true }, `Full nickname should wrap at ${width}px`);
    for (const action of ['Rename', 'Switch']) {
      const box = await card.getByRole('button', { name: action, exact: true }).boundingBox();
      assert.ok(box && box.x >= 0 && box.x + box.width <= width, `${action} should fit at ${width}px`);
    }

    await dialog.locator('.player-card.active').getByRole('button', { name: 'Rename' }).click();
    await dialog.getByRole('textbox', { name: 'Player name' }).fill('Renamed player');
    await dialog.getByRole('button', { name: 'Save', exact: true }).click();
    await dialog.getByText('Renamed player', { exact: true }).waitFor();
    await dialog.getByRole('button', { name: 'Close panel' }).click();
    const renamedSwitcher = page.getByRole('button', { name: 'Switch player (Renamed player)', exact: true });
    await renamedSwitcher.locator('.player-button-icon').waitFor();
    assert.equal(await renamedSwitcher.evaluate(button => button === document.activeElement), true);
    await page.close();
  }
  console.log('PASS: compact player switcher and fully wrapped nicknames at 390×844 and 320×568');
} finally {
  await browser.close();
}
