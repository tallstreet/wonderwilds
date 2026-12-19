import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { chromium } from 'playwright';

const fixtures = JSON.parse(await readFile(new URL('../../contracts/fixtures/cases.json', import.meta.url), 'utf8'));
const fixture = (contract, predicate = () => true) =>
  fixtures.find(item => item.contract === contract && item.valid && predicate(item.value)).value;
const runtime = JSON.parse(await readFile(new URL('../../content/campaign/runtime.v1.json', import.meta.url), 'utf8'));
const welcome = {
  encounter: null, recruit: null, learning_context: null, learning: false, choices: [], puzzle: null,
  recipient: null, milestone: null, field_ability: null, field_method: null, discovery_for: null,
  ...runtime.actions.find(action => action.id === 'welcome_meet'),
};
const names = ['Pip', 'Tansy', 'Nib'];
const campaign = fixture('CampaignSnapshot', value => value.adopted);
campaign.starters = runtime.starters.map((id, index) => ({ id, name: names[index], affinity: ['gleam', 'bloom', 'stone'][index] }));
Object.assign(campaign.campaign, { legal_actions: [welcome], companions: [] });
Object.assign(campaign.campaign.state, { flags: [], team: [], energy: {}, starter: null });
const learning = { ...fixture('MissionLearningSnapshot', value => !value.activeActivity), learnerAge: 8 };
const origin = process.env.WW_DEMO_TEST_URL ?? 'http://127.0.0.1:5173';
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/api/v1/auth/session', route => route.fulfill({ json: {
    authenticated: true,
    workosEnabled: true,
    profileId: '00000000-0000-4000-8000-000000000001',
    csrf: 'synthetic-token-for-browser-testing-only',
  } }));
  await page.route('**/api/v1/paired/profiles', route => route.fulfill({ json: { schemaVersion: '1.0', profiles: [] } }));
  await page.route('**/api/v1/mission-learning', route => route.fulfill({ json: learning }));
  await page.route('**/api/v1/campaign', route => route.fulfill({ json: campaign }));
  await page.route('**/api/v1/campaign/commands', route => {
    const command = route.request().postDataJSON();
    assert.equal(command.expectedRevision, campaign.revision);
    assert.deepEqual(command.payload, { type: 'action', action_id: welcome.id });
    campaign.revision++;
    campaign.campaign.state.flags = welcome.grants_flags;
    campaign.campaign.legal_actions = [];
    return route.fulfill({ json: campaign });
  });
  await page.goto(`${origin}/?campaign=1`);
  const dialog = page.getByRole('dialog');
  const summary = dialog.getByText('Meet Hazel, then choose one friend', { exact: false });
  await summary.waitFor();
  await dialog.getByRole('button', { name: 'Meet Hazel and hear the plan' }).tap();
  const next = dialog.getByRole('button', { name: 'Next', exact: true });
  await next.tap();
  await next.tap();
  await dialog.getByRole('button', { name: welcome.label, exact: true }).tap();

  const choices = dialog.getByRole('button', { name: /^Choose (Pip|Tansy|Nib)$/ });
  await choices.last().waitFor();
  if (process.env.WW_CAMPAIGN_STARTER_SCREENSHOT) {
    await page.screenshot({ path: process.env.WW_CAMPAIGN_STARTER_SCREENSHOT });
  }
  assert.equal(await summary.count(), 0, 'Hazel’s introduction summary ends when starter selection begins');
  assert.deepEqual(await choices.allTextContents(), names.map(name => `Choose ${name}`));
  const buttons = await choices.evaluateAll(elements => elements.map(button => {
    const bounds = button.getBoundingClientRect();
    const dialogBounds = button.closest('dialog').getBoundingClientRect();
    const range = document.createRange();
    range.selectNodeContents(button);
    return {
      height: bounds.height,
      lines: range.getClientRects().length,
      inView: bounds.top >= Math.max(0, dialogBounds.top) &&
        bounds.bottom <= Math.min(innerHeight, dialogBounds.bottom) &&
        bounds.left >= Math.max(0, dialogBounds.left) &&
        bounds.right <= Math.min(innerWidth, dialogBounds.right),
    };
  }));
  assert.ok(buttons.every(button => button.inView), 'All three Choose buttons fit in the initial viewport');
  assert.ok(buttons.every(button => button.height === buttons[0].height && button.height >= 44 && button.lines === 1),
    'Choose buttons have equal touch-friendly heights and single-line labels');

  await page.setViewportSize({ width: 320, height: 568 });
  if (process.env.WW_CAMPAIGN_STARTER_NARROW_SCREENSHOT) {
    await page.screenshot({ path: process.env.WW_CAMPAIGN_STARTER_NARROW_SCREENSHOT });
  }
  const overflowingDescriptions = await dialog.locator('.campaign-starters .campaign-card').evaluateAll(cards =>
    cards.flatMap(card => {
      const description = card.querySelector('p');
      const bounds = description.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(description);
      return [...range.getClientRects()].some(line => line.left < bounds.left || line.right > bounds.right + 1)
        ? [card.querySelector('h3').textContent]
        : [];
    }),
  );
  assert.deepEqual(overflowingDescriptions, [], 'Starter descriptions stay within their columns at 320px');
  assert.deepEqual(errors, []);
  console.log('Campaign starter selection: no stale summary, all three Choose buttons fit at 390×844.');
  console.log('Campaign starter selection: no description overflow at 320×568.');
} finally {
  await browser.close();
}
