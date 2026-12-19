import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright';
import { campaignUrl } from './campaign-ui.mjs';

const fixtures = JSON.parse(readFileSync(new URL('../../contracts/fixtures/cases.json', import.meta.url), 'utf8'));
const runtime = JSON.parse(readFileSync(new URL('../../content/campaign/runtime.v1.json', import.meta.url), 'utf8'));
const campaign = {
  ...fixtures.find(item => item.name === 'Campaign adopted canonical projection').value,
  locations: runtime.locations.map(({ id, name, camp }) => ({ id, name, camp })),
};
const learning = fixtures.find(item => item.name === 'activity completion is separate from readiness').value;
const origin = process.env.WW_DEMO_TEST_URL ?? 'http://127.0.0.1:5173';
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  for (const [width, height] of [[390, 844], [320, 568], [1280, 800]]) {
    const hasTouch = width < 600;
    const page = await browser.newPage({ viewport: { width, height }, hasTouch });
    await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
      authenticated: true,
      workosEnabled: true,
      profileId: '00000000-0000-4000-8000-000000000001',
      csrf: 'synthetic-token-for-browser-testing-only',
    } }));
    await page.route('**/api/v1/paired/profiles', route => route.fulfill({ json: { profiles: [] } }));
    await page.route('**/api/v1/campaign', route => route.fulfill({ json: campaign }));
    await page.route('**/api/v1/mission-learning', route => route.fulfill({ json: { ...learning, learnerAge: 8 } }));

    await page.goto(campaignUrl(origin));
    const dialog = page.getByRole('dialog');
    const launcher = page.locator('#missions');
    const close = dialog.getByRole('button', { name: 'Close dialog', exact: true });
    const tabs = dialog.getByRole('navigation', { name: 'Adventure pages' }).getByRole('button');
    const map = dialog.getByRole('button', { name: 'Map & missions', exact: true });
    const missions = dialog.getByRole('button', { name: 'Your mission', exact: true });
    await close.click();
    await launcher.click();
    await map.click();
    assert.equal(await map.getAttribute('aria-current'), 'page');

    const firstCard = dialog.locator('.campaign-map article').first();
    const start = await firstCard.boundingBox();
    const bounds = await dialog.boundingBox();
    const lastCard = dialog.locator('.campaign-map article').last();
    await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height * 0.75);
    await page.mouse.wheel(0, 10000);
    await page.waitForFunction(() => {
      const cards = document.querySelectorAll('.campaign-map article');
      const last = cards[cards.length - 1].getBoundingClientRect();
      return last.top >= 0 && last.bottom <= innerHeight;
    });
    assert.ok((await firstCard.boundingBox()).y < start.y - 100, 'Map cards must actually scroll');
    assert.equal(await lastCard.getByRole('button').evaluate(button => {
      const { x, y, width, height } = button.getBoundingClientRect();
      return button.contains(document.elementFromPoint(x + width / 2, y + height / 2));
    }), true, 'The final destination remains reachable');

    for (const control of [close, ...await tabs.all()]) {
      assert.equal(await control.evaluate(button => {
        const rect = button.getBoundingClientRect();
        return rect.left >= 0 && rect.right <= innerWidth && rect.top >= 0 && rect.bottom <= innerHeight
          && button.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
      }), true, `${await control.getAttribute('aria-label') ?? await control.innerText()} must remain reachable after scrolling at ${width}×${height}`);
    }

    if (hasTouch) await missions.tap();
    else {
      await missions.focus();
      await page.keyboard.press('Enter');
    }
    assert.equal(await missions.getAttribute('aria-current'), 'page');
    await map.click();
    assert.equal(await map.getAttribute('aria-current'), 'page');
    if (hasTouch) await close.tap();
    else {
      await close.focus();
      await page.keyboard.press('Enter');
    }
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(await launcher.evaluate(button => button === document.activeElement), true, 'Close restores focus to Missions');
    console.log(`Campaign Map dialog: scroll, tabs, and Close passed at ${width}×${height}.`);
    await page.close();
  }
} finally {
  await browser.close();
}
