import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const profileId = '00000000-0000-4000-8000-000000000001';
const title = 'Read and write three-digit numbers';
const exerciseId = 'M-2-001.P01';
const club = { schemaVersion: '1.0', revision: 1, adopted: true };
const learning = {
  schemaVersion: '1.0',
  contentVersion: 'test',
  policyVersion: 'test',
  policyExplanation: 'Synthetic practice fixture.',
  revision: 1,
  learnerAge: 8,
  available: true,
  skills: [],
};
const target = { kind: 'practice', scene: 'village', entity_id: 'practice-village' };
const activeActivity = {
  schemaVersion: '1.0',
  id: 'practice-village',
  skillId: 'M-2-001',
  contentVersion: 'test',
  variantId: 'synthetic',
  contextId: 'practice-village',
  representation: 'number_entry',
  presentation: {
    title,
    objective: title,
    lessonText: 'Help is optional.',
    prompt: 'Write one hundred and five.',
    context: 'Train together at the practice post.',
    representation: 'number_entry',
  },
  task: {
    kind: 'question',
    exerciseId,
    interaction: {
      kind: 'number_entry',
      fields: [{ id: 'value', label: 'Your answer', format: 'fraction' }],
    },
    stimuli: [],
  },
  support: { hintCount: 0, workedExample: false, readAloud: false },
};

try {
  for (const viewport of [{ width: 1280, height: 800 }, { width: 390, height: 844 }]) {
    const page = await browser.newPage({ viewport });
    await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
      authenticated: true, workosEnabled: true, provider: 'workos', profileId,
      csrf: 'synthetic-token-for-browser-testing-only',
    } }));
    await page.route('**/api/v1/auth/profiles', route => route.fulfill({ json: {
      defaultProfileId: profileId,
      profiles: [{ id: profileId, adopted: true, learnerAge: 8 }],
      maxProfiles: 12,
    } }));
    await page.route('**/api/v1/club', route => route.fulfill({ json: club }));
    await page.route('**/api/v1/club/commands', route => {
      const { payload } = route.request().postDataJSON();
      return route.fulfill({ json: {
        ...club,
        revision: 2,
        ...(payload.type === 'interact' && { effect: {
          type: 'learning', target, label: 'Train together', introduction: activeActivity.presentation.context,
        } }),
      } });
    });
    await page.route('**/api/v1/mission-learning', route => route.fulfill({ json: learning }));
    await page.route('**/api/v1/mission-learning/commands', route => route.fulfill({
      json: { ...learning, revision: 2, activeActivity },
    }));

    await page.goto(origin);
    await page.locator('#world canvas').waitFor();
    await page.locator('#world-loading').waitFor({ state: 'hidden' });
    await page.getByRole('button', { name: /^Train together\b/ }).and(page.locator('.train-button')).click();
    const dialog = page.getByRole('dialog', { name: title, exact: true });
    const pad = dialog.getByRole('group', { name: 'Number pad', exact: true });
    const check = dialog.getByRole('button', { name: 'Check answer', exact: true });
    await pad.waitFor();
    await page.evaluate(() => document.fonts.ready);

    const heading = dialog.getByRole('heading', { name: title, exact: true });
    assert.equal(await heading.count(), 1, 'The activity title appears once');
    assert.equal(await heading.evaluate(element => element === document.activeElement), true);
    const labelLines = await dialog.getByText('How to play:', { exact: true }).evaluate(label => {
      const range = document.createRange();
      range.selectNodeContents(label);
      return range.getClientRects().length;
    });
    assert.equal(labelLines, 1, 'The instruction label fits on one line');

    const key = pad.getByRole('button', { name: '1', exact: true });
    const keyBox = await key.boundingBox();
    assert.ok(keyBox.width >= 44 && keyBox.height >= 44, 'Keypad keys remain touch-friendly');
    if (viewport.width === 1280) {
      const body = dialog.locator('.panel-body');
      const bodyBox = await body.boundingBox();
      assert.equal(await body.evaluate(element => element.scrollTop), 0);
      const fieldBox = await dialog.getByRole('textbox', { name: 'Your answer' }).boundingBox();
      assert.ok((await pad.boundingBox()).x >= fieldBox.x + fieldBox.width,
        'The keypad uses the space beside the answer field');
      for (const control of [dialog.getByText(activeActivity.presentation.prompt), pad, check]) {
        const box = await control.boundingBox();
        assert.ok(box && box.y >= bodyBox.y && box.y + box.height <= bodyBox.y + bodyBox.height,
          'Prompt, full keypad and Check answer fit in the dialog without scrolling');
      }
    }
    await key.focus();
    await page.keyboard.press('Space');
    assert.equal(await dialog.getByRole('textbox', { name: 'Your answer' }).inputValue(), '1');
    assert.equal(await check.isEnabled(), true);
    await page.close();
  }
  console.log('PASS: Rescue Club number-pad layout at 1280×800 and 390×844; keyboard entry works');
} finally {
  await browser.close();
}
