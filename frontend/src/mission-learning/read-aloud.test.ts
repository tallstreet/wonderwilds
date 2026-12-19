import test from 'node:test';
import assert from 'node:assert/strict';
import type { MissionActivity } from '../../../contracts/generated/contracts.ts';
import {
  buildReadAloudText,
  createReadAloudController,
  isReadingSkill,
  warmupTipForActivity,
  type ReadAloudState,
} from './read-aloud.ts';

function makeActivity(overrides: Partial<MissionActivity> = {}): MissionActivity {
  return {
    schemaVersion: '1.0',
    id: 'act-1',
    skillId: 'M-K-001',
    contentVersion: 'v1',
    variantId: 'v-1',
    contextId: 'ctx-1',
    representation: 'number_entry',
    presentation: {
      title: 'Count the dots',
      objective: 'Subitise small collections',
      lessonText: 'Help is optional.',
      prompt: 'How many dots do you see?',
      context: 'Pip has a quick picture for you.',
      representation: 'number_entry',
    },
    support: { hintCount: 0, workedExample: false, readAloud: false },
    task: {
      kind: 'question',
      exerciseId: 'M-K-001.P01',
      interaction: {
        kind: 'number_entry',
        fields: [{ id: 'value', label: 'Your answer', format: 'integer' }],
      },
      stimuli: [],
    },
    ...overrides,
  };
}

test('isReadingSkill distinguishes English reading skills from Maths skills', () => {
  assert.equal(isReadingSkill('E-K-001'), true);
  assert.equal(isReadingSkill('E04'), true);
  assert.equal(isReadingSkill('EY101'), true);
  assert.equal(isReadingSkill('M-K-001'), false);
  assert.equal(isReadingSkill('M05'), false);
  assert.equal(isReadingSkill('MY304'), false);
});

test('buildReadAloudText combines context, prompt, and workshop scaffold without duplication', () => {
  const maths = makeActivity();
  assert.equal(
    buildReadAloudText(maths),
    'Pip has a quick picture for you. How many dots do you see?',
  );

  const duplicate = makeActivity({
    presentation: {
      ...makeActivity().presentation,
      context: 'How many dots do you see?',
      prompt: 'How many dots do you see?',
    },
  });
  assert.equal(buildReadAloudText(duplicate), 'How many dots do you see?');

  const workshop = makeActivity({
    task: {
      kind: 'question',
      exerciseId: 'E13.observed',
      interaction: {
        kind: 'workshop',
        scaffold: 'Talk through your idea with a grown-up.',
        rubric: ['Share one idea'],
      },
      stimuli: [],
    },
  });
  assert.match(buildReadAloudText(workshop), /Talk through your idea with a grown-up\./);
});

test('warmupTipForActivity adapts framing to timed diagrams, number entry, and workshop', () => {
  const timed = makeActivity({
    task: {
      kind: 'question',
      exerciseId: 'M-K-001.P01',
      interaction: {
        kind: 'number_entry',
        fields: [{ id: 'value', label: 'Your answer', format: 'fraction' }],
      },
      stimuli: [
        {
          kind: 'diagram',
          assetId: 'abc',
          description: 'Dots',
          exposureMs: 1500,
        },
      ],
    },
  });
  assert.equal(warmupTipForActivity(timed).label, 'How to play');
  assert.match(warmupTipForActivity(timed).text, /quick peek/);

  const numberEntry = makeActivity();
  assert.match(warmupTipForActivity(numberEntry).text, /number buttons/);

  const workshop = makeActivity({
    task: {
      kind: 'question',
      exerciseId: 'M-K-011.P01',
      interaction: {
        kind: 'workshop',
        scaffold: 'Explore together.',
        rubric: ['Try together'],
      },
      stimuli: [],
    },
  });
  assert.equal(warmupTipForActivity(workshop).label, 'Together time');
});

test('createReadAloudController handles speechSynthesis lifecycle, cancellation, and honest reading-support notices', () => {
  const spoken: FakeUtterance[] = [];
  let cancels = 0;

  class FakeUtterance {
    rate = 1;
    lang = '';
    onend: (() => void) | null = null;
    onerror: (() => void) | null = null;
    constructor(public text: string) {}
  }

  const fakeDoc = {
    documentElement: { lang: 'en-AU' },
    defaultView: {
      speechSynthesis: {
        speak(u: FakeUtterance) {
          spoken.push(u);
        },
        cancel() {
          cancels++;
        },
      },
      SpeechSynthesisUtterance: FakeUtterance,
    },
  } as unknown as Document;

  const states: ReadAloudState[] = [];
  const controller = createReadAloudController(fakeDoc, {
    text: 'Read the story and answer.',
    readingSkill: true,
    onStateChange: (state) => states.push(state),
  });

  assert.equal(controller.available, true);
  controller.toggle();
  assert.equal(spoken.length, 1);
  assert.equal(spoken[0]!.text, 'Read the story and answer.');
  assert.equal(spoken[0]!.rate, 0.88);
  assert.equal(spoken[0]!.lang, 'en-AU');
  assert.equal(controller.isSpeaking(), true);
  assert.equal(controller.wasUsed(), true);
  assert.match(states.at(-1)!.statusText, /not independent reading/);

  spoken[0]!.onend?.();
  assert.equal(controller.isSpeaking(), false);
  assert.match(states.at(-1)!.statusText, /Read-aloud support used/);

  controller.toggle();
  assert.equal(controller.isSpeaking(), true);
  controller.destroy();
  assert.equal(controller.isSpeaking(), false);
  assert.ok(cancels >= 3);
});

test('createReadAloudController degrades gracefully when speechSynthesis is unavailable', () => {
  const fakeDoc = {
    documentElement: { lang: 'en' },
    defaultView: {},
  } as unknown as Document;

  const states: ReadAloudState[] = [];
  const controller = createReadAloudController(fakeDoc, {
    text: 'How many shells?',
    readingSkill: false,
    onStateChange: (state) => states.push(state),
  });

  assert.equal(controller.available, false);
  controller.toggle();
  assert.equal(controller.isSpeaking(), false);
  assert.equal(controller.wasUsed(), false);
  assert.equal(states.length, 0);
});

test('createReadAloudController reverts used state if synthesis fails before playback starts', () => {
  const spoken: FakeUtterance[] = [];

  class FakeUtterance {
    rate = 1;
    lang = '';
    onstart: (() => void) | null = null;
    onend: (() => void) | null = null;
    onerror: (() => void) | null = null;
    constructor(public text: string) {}
  }

  const fakeDoc = {
    documentElement: { lang: 'en-AU' },
    defaultView: {
      speechSynthesis: {
        speak(u: FakeUtterance) {
          spoken.push(u);
        },
        cancel() {},
      },
      SpeechSynthesisUtterance: FakeUtterance,
    },
  } as unknown as Document;

  const states: ReadAloudState[] = [];
  const controller = createReadAloudController(fakeDoc, {
    text: 'Read the story.',
    readingSkill: true,
    onStateChange: (state) => states.push(state),
  });

  controller.toggle();
  assert.equal(controller.wasUsed(), true);
  spoken[0]!.onerror?.();
  assert.equal(controller.isSpeaking(), false);
  assert.equal(controller.wasUsed(), false);
  assert.equal(states.at(-1)!.used, false);
  assert.match(states.at(-1)!.statusText, /could not play/);

  controller.toggle();
  spoken[1]!.onstart?.();
  spoken[1]!.onerror?.();
  assert.equal(controller.wasUsed(), true);
  assert.equal(states.at(-1)!.used, true);
});
