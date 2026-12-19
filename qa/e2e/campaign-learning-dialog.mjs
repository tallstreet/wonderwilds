import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright';
import { campaignUrl } from './campaign-ui.mjs';

const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const fixtures = JSON.parse(readFileSync(new URL('../../contracts/fixtures/cases.json', import.meta.url), 'utf8'));
const runtime = JSON.parse(readFileSync(new URL('../../content/campaign/runtime.v1.json', import.meta.url), 'utf8'));
const campaign = fixtures.find(item => item.contract === 'CampaignSnapshot' && item.valid && item.value.adopted).value;
campaign.campaign.state.flags.push('met_starters');
campaign.campaign.legal_actions = [{
  encounter: null,
  recruit: null,
  choices: [],
  puzzle: null,
  recipient: null,
  milestone: null,
  field_ability: null,
  field_method: null,
  discovery_for: null,
  ...runtime.actions.find(action => action.id === 'welcome_supplies'),
}];
const learning = fixtures.find(item => item.contract === 'MissionLearningSnapshot' && item.valid && item.value.activeActivity).value;
const { activeActivity, ...idleLearning } = { ...learning, learnerAge: 8 };
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
  await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
    authenticated: true,
    workosEnabled: true,
    profileId: '00000000-0000-4000-8000-000000000001',
    csrf: 'synthetic-token-for-browser-testing-only',
  } }));
  await page.route('**/api/v1/household/profiles', route => route.fulfill({ json: { schemaVersion: '1.0', profiles: [] } }));
  await page.route('**/api/v1/campaign', route => route.fulfill({ json: campaign }));
  await page.route('**/api/v1/mission-learning', route => route.fulfill({ json: idleLearning }));
  await page.route('**/api/v1/mission-learning/commands', route => {
    assert.equal(route.request().postDataJSON().payload.actionId, 'welcome_supplies');
    return route.fulfill({ json: { ...idleLearning, activeActivity, revision: learning.revision + 1 } });
  });

  await page.goto(campaignUrl(origin));
  await page.getByRole('button', { name: 'Pack together with Hazel', exact: true }).click();
  await page.getByRole('button', { name: 'Next', exact: true }).click();
  await page.getByRole('button', { name: 'Practise together', exact: true }).click();
  const dialog = page.locator('#dialog');
  await dialog.locator('#mission-practice').waitFor();
  const banner = dialog.getByText('A little practice, a big adventure', { exact: true });
  const close = dialog.getByRole('button', { name: 'Close dialog', exact: true });
  await banner.waitFor();
  await page.evaluate(() => document.fonts.ready);
  const closeBounds = await close.boundingBox();
  assert.ok(closeBounds, 'The learning dialog shows its close button');
  const bannerLines = await banner.evaluate(element => {
    const range = document.createRange();
    range.selectNodeContents(element);
    return Array.from(range.getClientRects(), rect => rect.toJSON());
  });
  assert.ok(bannerLines.length > 0, 'The learning banner renders text');
  assert.ok(bannerLines.every(line =>
    line.right <= closeBounds.x || line.left >= closeBounds.x + closeBounds.width ||
    line.bottom <= closeBounds.y || line.top >= closeBounds.y + closeBounds.height
  ), 'The campaign learning banner does not overlap the close button at 390×844');
  await close.click();
  await dialog.waitFor({ state: 'hidden' });
  console.log('PASS: Campaign learning banner clears the close button at 390×844, and the button closes the dialog.');
} finally {
  await browser.close();
}
