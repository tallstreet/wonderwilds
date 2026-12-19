// Current seven controls and semantic diagrams, using private synthetic fixtures only in the test runner.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
const require = createRequire(new URL('../../../qa/e2e/package.json', import.meta.url));
const { chromium } = require('playwright');
const bank = JSON.parse(
  await readFile(new URL('../../../content/activities/skill-exercises-v1.json', import.meta.url)),
);
const nsw = JSON.parse(
  await readFile(new URL('../../../content/curriculum/nsw/exercises-v1.json', import.meta.url)),
);
const findTimedDiagram = (value) => {
  if (!value || typeof value !== 'object') return undefined;
  if (value.kind === 'diagram' && value.exposureMs) return value;
  return Object.values(value).map(findTimedDiagram).find(Boolean);
};
const timedDiagram = findTimedDiagram(nsw);
assert.ok(timedDiagram, 'Real timed dot stimulus exists');
const examples = [
  ['M05', 'one_more'],
  ['M10', 'features'],
  ['MY304', 'remainder'],
  ['EY106', 'cvc'],
  ['M13', 'order_events'],
  ['M01', 'one_for_each'],
  ['E13', 'observed'],
];
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
const origin = process.env.WW_ACTIVITY_TEST_URL ?? 'http://127.0.0.1:5173';
try {
  for (const width of [1280, 390, 320]) {
    const context = await browser.newContext({ viewport: { width, height: 1000 }, hasTouch: true });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await page.route('**/__questions_test', (r) =>
      r.fulfill({
        contentType: 'text/html',
        body: '<!doctype html><html lang="en"><meta name="viewport" content="width=device-width,initial-scale=1"><style>body{font:18px Trebuchet MS;margin:12px}main{max-width:680px;margin:auto}button{font:inherit}</style><main></main></html>',
      }),
    );
    await page.goto(`${origin}/__questions_test`);
    await page.evaluate(async () => {
      const { mountMissionActivity } = await import('/src/mission-learning/activity.ts');
      window.mount = (activity, replacement, recorder = false) => {
        window.control?.destroy();
        window.answers = [];
        window.help = [];
        window.finished = 0;
        window.replaced = 0;
        const snapshot = { revision: 1, activeActivity: activity, skills: [] };
        window.control = mountMissionActivity(document.querySelector('main'), activity, snapshot, {
          recorder: recorder
            ? {
                start: async () => {},
                finish: async () => window.transcript ?? 'seven',
                cancel: () => {},
              }
            : undefined,
          onAttempt: async (answer) => {
            window.answers.push(answer);
            return replacement
              ? {
                  ...snapshot,
                  activeActivity: { ...activity, variantId: 'replacement' },
                  lastFeedback: {
                    result: 'incorrect',
                    message: 'Try another.',
                    completed: false,
                    explanation: 'Count forward one step.',
                  },
                }
              : snapshot;
          },
          onSupport: async (kind) => {
            window.help.push(kind);
            return {
              ...snapshot,
              activeActivity: {
                ...activity,
                revealedSupport: { kind, text: 'Look carefully at the actual question.' },
              },
            };
          },
          onRetry: async () => snapshot,
          onRefresh: async () => snapshot,
          hasPending: () => false,
          onAbandon: async () => {},
          onContinue: () => window.finished++,
          onReplace: () => window.replaced++,
          onFinishTogether: async () => ({
            ...snapshot,
            activeActivity: undefined,
            skills: [{ skillId: activity.skillId, activityCompleted: true }],
            lastFeedback: { result: 'assisted', message: 'Shared.', completed: true },
          }),
        });
      };
    });
    for (const [skillId, suffix] of examples) {
      const exercise = bank.skills
        .find((s) => s.skillId === skillId)
        .exercises.find((e) => e.id === `${skillId}.${suffix}`);
      const item = exercise.items[0];
      const activity = {
        schemaVersion: '1.0',
        id: 'synthetic-question',
        skillId,
        exerciseId: exercise.id,
        variantId: 'question-0',
        contentVersion: 'test',
        contextId: 'test',
        representation: item.representation,
        presentation: {
          title: item.title,
          objective: 'Draft objective',
          lessonText: 'Help is optional.',
          prompt: item.prompt,
          context: 'Pip has a little challenge for you.',
        },
        support: { hintCount: 0, workedExample: false, readAloud: false },
        task: {
          kind: 'question',
          exerciseId: exercise.id,
          interaction: item.interaction,
          stimuli: item.stimuli,
        },
      };
      await page.evaluate((a) => window.mount(a), activity);
      const root = page.locator('.ww-question-shell');
      assert.equal(await root.locator('.ww-mission-warmup').isVisible(), true);
      const check = root.getByRole('button', { name: 'Check answer', exact: false });
      const interaction = item.interaction;
      if (interaction.kind === 'single_choice') {
        await root.getByRole('radio').first().focus();
        await page.keyboard.press('Space');
        await check.click();
        assert.equal(await page.evaluate(() => window.answers[0].kind), 'choice');
      }
      if (interaction.kind === 'multi_choice') {
        await root.getByRole('checkbox').first().check();
        await root.getByRole('checkbox').last().check();
        await check.click();
        assert.equal(await page.evaluate(() => window.answers[0].choiceIds.length), 2);
      }
      if (interaction.kind === 'number_entry') {
        const pad = root.locator('.ww-number-pad');
        assert.equal(await pad.isVisible(), true, 'Touch-friendly number pad is shown');
        const keyBox = await pad.getByRole('button', { name: '1', exact: true }).boundingBox();
        assert.ok(keyBox.width >= 44 && keyBox.height >= 44, 'Number pad keys are >= 44px');
        for (const value of item.answer.values)
          await root
            .getByLabel(interaction.fields.find((f) => f.id === value.fieldId).label, {
              exact: false,
            })
            .fill(value.value);
        await root.getByRole('textbox').last().press('Enter');
        assert.equal(await page.evaluate(() => window.answers[0].kind), 'numbers');
      }
      if (interaction.kind === 'text_entry') {
        await root.getByLabel(interaction.label).fill('hat');
        await check.click();
        assert.deepEqual(await page.evaluate(() => window.answers[0]), {
          kind: 'text',
          value: 'hat',
        });
      }
      if (interaction.kind === 'order' || interaction.kind === 'assign') {
        const count = interaction.items.length;
        for (let i = 0; i < count; i++) {
          await root.locator('.ww-question-piece').nth(i).tap();
          await root.locator('.ww-question-place').nth(i).tap();
        }
        await check.click();
        assert.equal(await page.evaluate(() => window.answers[0].kind), interaction.kind);
        await root.getByRole('button', { name: 'Undo', exact: false }).click();
        assert.equal(await check.isEnabled(), false);
      }
      if (interaction.kind === 'workshop') {
        assert.equal(await check.count(), 0);
        assert.equal(await root.locator('.ww-workshop-card').isVisible(), true);
        const step = root.locator('.ww-workshop-step input[type="checkbox"]').first();
        await step.check();
        assert.equal(await step.isChecked(), true);
        assert.equal(await root.locator('.ww-workshop-notes').evaluate((d) => d.open), false);
        await root.locator('.ww-workshop-notes summary').click();
        await root.getByRole('textbox').fill('Dear Pip, meet me for a picnic.');
        await root.getByRole('button', { name: 'Finish activity', exact: false }).click();
        assert.equal(await page.evaluate(() => window.finished), 1);
        assert.deepEqual(await page.evaluate(() => window.answers), []);
      } else {
        await root.getByRole('button', { name: 'Hint', exact: false }).click();
        assert.equal(await root.locator('.ww-mission-support-text').isVisible(), true);
        assert.deepEqual(await page.evaluate(() => window.help), ['hint']);
      }
      assert.equal(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
        true,
        `${exercise.id} at ${width}`,
      );
      if (interaction.kind !== 'workshop')
        await page.screenshot({
          path: `/tmp/wonderwilds-live-${interaction.kind}-${width}.png`,
          fullPage: true,
        });
      if (interaction.kind === 'single_choice') {
        await page.evaluate((a) => window.mount(a, true), activity);
        await root.getByRole('radio').first().check();
        await check.click();
        assert.match(await root.locator('.ww-mission-status').textContent(), /Count forward/);
        assert.equal(await page.evaluate(() => window.replaced), 0);
        await root.getByRole('button', { name: 'Try another', exact: true }).click();
        assert.equal(await page.evaluate(() => window.replaced), 1);
      }
    }
    // Every semantic diagram receives a responsive render check using real authored examples.
    const seen = new Set();
    for (const skill of bank.skills)
      for (const exercise of skill.exercises)
        for (const item of exercise.items) {
          for (const stimulus of item.stimuli) {
            if (seen.has(stimulus.kind)) continue;
            seen.add(stimulus.kind);
            await page.evaluate(async (stimulus) => {
              window.control?.destroy();
              const { renderStimulus } = await import('/src/mission-learning/stimulus.ts');
              document.querySelector('main').replaceChildren(renderStimulus(document, stimulus));
            }, stimulus);
            assert.equal(
              await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
              true,
              `${stimulus.kind} at ${width}`,
            );
          }
        }
    const numericItem = bank.skills
      .find((s) => s.skillId === 'M07')
      .exercises.find((e) => e.id === 'M07.join').items[0];
    const numericActivity = {
      schemaVersion: '1.0',
      id: 'voice-test',
      skillId: 'M07',
      variantId: 'M07-test-0',
      contentVersion: 'test',
      contextId: 'test',
      representation: numericItem.representation,
      presentation: {
        title: numericItem.title,
        objective: 'Add objects.',
        lessonText: 'Try it.',
        prompt: numericItem.prompt,
        context: 'Pip has a challenge.',
      },
      support: { hintCount: 0, workedExample: false, readAloud: false },
      task: {
        kind: 'question',
        exerciseId: 'M07.join',
        interaction: numericItem.interaction,
        stimuli: numericItem.stimuli,
      },
    };
    await page.evaluate((a) => window.mount(a, false, true), numericActivity);
    const numberField = page.getByLabel('Your answer', { exact: true });
    await numberField.fill('5');
    for (const transcript of ['seven', 'maybe seven or eight']) {
      await page.evaluate((value) => (window.transcript = value), transcript);
      await page.getByRole('button', { name: 'Say my answer', exact: true }).click();
      await page.getByRole('button', { name: 'Finish recording', exact: true }).click();
      await page.getByRole('button', { name: 'Use this answer', exact: true }).click();
      assert.equal(await numberField.inputValue(), '7');
      assert.deepEqual(await page.evaluate(() => window.answers), []);
    }
    await page.getByRole('button', { name: 'Check answer', exact: false }).click();
    assert.equal(await page.evaluate(() => window.answers[0].values[0].value), '7');
    // Touch keypad entry, backspace, clear, and read-aloud synthesis lifecycle.
    await page.evaluate((a) => {
      window.spoken = [];
      window.speechCancels = 0;
      window.SpeechSynthesisUtterance = class {
        constructor(text) {
          this.text = text;
          this.rate = 1;
          this.lang = '';
        }
      };
      Object.defineProperty(window, 'speechSynthesis', {
        configurable: true,
        value: {
          speak: (u) => window.spoken.push(u),
          cancel: () => {
            window.speechCancels++;
          },
        },
      });
      window.mount(a, false, true);
    }, numericActivity);
    const pad = page.locator('.ww-number-pad');
    await pad.getByRole('button', { name: '1', exact: true }).tap();
    await pad.getByRole('button', { name: '2', exact: true }).tap();
    assert.equal(await numberField.inputValue(), '12');
    await pad.getByRole('button', { name: 'Backspace', exact: true }).tap();
    assert.equal(await numberField.inputValue(), '1');
    await pad.getByRole('button', { name: 'Clear answer', exact: true }).tap();
    assert.equal(await numberField.inputValue(), '');
    await pad.getByRole('button', { name: '7', exact: true }).tap();
    assert.equal(await numberField.inputValue(), '7');
    const readBtn = page.getByRole('button', { name: 'Read aloud', exact: true });
    assert.equal(await readBtn.isVisible(), true);
    await readBtn.click();
    assert.equal(await page.evaluate(() => window.spoken.length), 1);
    await page.getByRole('button', { name: 'Stop reading', exact: true }).click();
    assert.ok(await page.evaluate(() => window.speechCancels >= 2));
    // Starting voice recording cancels active narration and resets the read-aloud button state.
    await page.getByRole('button', { name: 'Read aloud', exact: true }).click();
    await page.getByRole('button', { name: 'Say my answer', exact: true }).click();
    await page.getByRole('button', { name: 'Finish recording', exact: true }).click();
    const resetReadBtn = page.getByRole('button', { name: 'Read aloud', exact: true });
    assert.equal(await resetReadBtn.getAttribute('aria-pressed'), 'false');
    await page.evaluate(() => window.control?.destroy());
    assert.ok(await page.evaluate(() => window.speechCancels >= 4));
    await page.evaluate(async () => {
      window.control?.destroy();
      const { renderStimulus } = await import('/src/mission-learning/stimulus.ts');
      document
        .querySelector('main')
        .replaceChildren(renderStimulus(document, { kind: 'audio', assetId: 'ww-audio-missing' }));
    });
    assert.equal(await page.locator('audio').count(), 0);
    assert.match(await page.locator('main').textContent(), /grown-up/);
    await page.clock.install({ time: new Date('2026-01-01T00:00:00Z') });
    await page.clock.pauseAt(new Date('2026-01-01T00:01:00Z'));
    const mountStimulus = async (stimulus) =>
      page.evaluate(async (value) => {
        const { renderStimulus } = await import('/src/mission-learning/stimulus.ts');
        document.querySelector('main').replaceChildren(renderStimulus(document, value));
      }, stimulus);
    await mountStimulus(timedDiagram);
    await page.waitForFunction(() => !document.querySelector('.ww-picture-reveal').disabled);
    const picture = page.locator('.ww-timed-picture img');
    const visibility = () => picture.evaluate((img) => getComputedStyle(img).visibility);
    await page.clock.fastForward(5000);
    assert.equal(await visibility(), 'hidden', 'Loading and waiting never reveal timed dots');
    const ready = page.getByRole('button', { name: 'I’m ready', exact: true });
    await ready.focus();
    await page.keyboard.press('Enter');
    assert.equal(await visibility(), 'visible', 'Keyboard readiness shows the dots');
    if (width === 390)
      await page.screenshot({ path: '/tmp/wonderwilds-dots-visible-phone.png', fullPage: true });
    await page.clock.fastForward(timedDiagram.exposureMs - 1);
    assert.equal(await visibility(), 'visible', 'Full exposure begins only after readiness');
    await page.clock.fastForward(1);
    assert.equal(await visibility(), 'hidden');
    const again = page.getByRole('button', { name: 'Show again', exact: true });
    assert.equal(await again.isEnabled(), true);
    assert.equal(
      await again.evaluate((button) => button.type),
      'button',
      'Reveal never submits an answer form',
    );
    assert.match(await page.locator('.ww-picture-placeholder').innerText(), /Picture hidden/);
    if (width === 390)
      await page.screenshot({ path: '/tmp/wonderwilds-dots-show-again-phone.png', fullPage: true });
    await again.tap();
    assert.equal(await visibility(), 'visible', 'Touch replay reveals the same picture');
    await again.tap({ force: true }); // Repeated activation cannot schedule another timer.
    await page.clock.fastForward(timedDiagram.exposureMs);
    assert.equal(await visibility(), 'hidden');
    assert.equal(await again.getAttribute('aria-disabled'), null);
    const untimed = { ...timedDiagram };
    delete untimed.exposureMs;
    await mountStimulus(untimed);
    await page.locator('main img').waitFor();
    await page.clock.fastForward(10000);
    assert.equal(
      await page.locator('main img').isVisible(),
      true,
      'Ordinary counting diagrams stay visible',
    );
    assert.equal(
      await page.locator('.ww-picture-reveal').count(),
      0,
      'Untimed counting needs no readiness button',
    );
    // A timer belonging to a removed question cannot hide a replacement picture.
    await mountStimulus(timedDiagram);
    await page.waitForFunction(() => !document.querySelector('.ww-picture-reveal').disabled);
    await page.getByRole('button', { name: 'I’m ready', exact: true }).click();
    await mountStimulus(untimed);
    await page.locator('main img').waitFor({ state: 'visible' });
    await page.clock.fastForward(10000);
    assert.equal(await page.locator('main img').isVisible(), true);
    assert.deepEqual(errors, []);
    await context.close();
    console.log(`Current mission controls and ${seen.size} stimulus types passed at ${width}px`);
  }
} finally {
  await browser.close();
}
