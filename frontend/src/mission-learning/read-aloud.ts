import type { MissionActivity } from '../../../contracts/generated/contracts.ts';

export type ReadAloudState = {
  available: boolean;
  speaking: boolean;
  used: boolean;
  statusText: string;
};

/**
 * English/literacy skills where hearing the prompt/text read aloud is reading support
 * rather than independent reading comprehension or decoding.
 */
export function isReadingSkill(skillId: string): boolean {
  return /^E(?:[0-9]|Y|-)/.test(skillId);
}

/** Build the spoken prompt and context text for browser speech synthesis. */
export function buildReadAloudText(activity: MissionActivity): string {
  const parts: string[] = [];
  const context = (activity.storyStep?.introduction ?? activity.presentation.context).trim();
  const prompt = activity.presentation.prompt.trim();
  if (context) parts.push(context);
  if (prompt && prompt !== context) parts.push(prompt);
  if (activity.task.kind === 'question' && activity.task.interaction.kind === 'workshop') {
    const scaffold = activity.task.interaction.scaffold.trim();
    if (scaffold && !parts.includes(scaffold)) parts.push(scaffold);
  }
  return parts.join(' ');
}

const genericLessonText = new Set([
  'help is optional.',
  'try it.',
  'try your best.',
  'give it a try.',
]);

/** Non-intrusive warm-up / strategy tip shown before the child answers. */
export function warmupTipForActivity(activity: MissionActivity): { label: string; text: string } {
  const authoredLesson = activity.presentation.lessonText.trim();
  if (
    activity.task.kind !== 'question' &&
    authoredLesson &&
    !genericLessonText.has(authoredLesson.toLowerCase())
  ) {
    return { label: 'Strategy tip', text: authoredLesson };
  }
  if (activity.task.kind === 'question') {
    const hasTimedDiagram = activity.task.stimuli.some(
      (stimulus) => stimulus.kind === 'diagram' && Boolean(stimulus.exposureMs),
    );
    if (hasTimedDiagram) {
      return {
        label: 'How to play',
        text: 'Tap “I’m ready” for a quick peek, then tap your answer below. You can look again anytime.',
      };
    }
    switch (activity.task.interaction.kind) {
      case 'number_entry':
        return {
          label: 'How to play',
          text: 'Take your time! Tap the number buttons below, or type your answer on the keyboard.',
        };
      case 'single_choice':
        return {
          label: 'How to play',
          text: 'Look closely and tap the card that fits best. You can ask for a hint anytime.',
        };
      case 'multi_choice':
        return {
          label: 'How to play',
          text: 'More than one card can fit — tap every answer that matches.',
        };
      case 'text_entry':
        return {
          label: 'How to play',
          text: 'Sound it out and type your answer below. Take your time.',
        };
      case 'order':
        return {
          label: 'How to play',
          text: 'Tap a piece, then tap where it goes — or drag pieces into order.',
        };
      case 'assign':
        return {
          label: 'How to play',
          text: 'Match each piece to its place by tapping or dragging.',
        };
      case 'workshop':
        return {
          label: 'Together time',
          text: 'Explore this activity with a grown-up — check off ideas as you go.',
        };
    }
  }
  return {
    label: 'How to play',
    text: 'Take your time and try your idea. You can ask for a hint anytime.',
  };
}

type SpeechHost = {
  speechSynthesis?: Pick<SpeechSynthesis, 'speak' | 'cancel'>;
  SpeechSynthesisUtterance?: typeof SpeechSynthesisUtterance;
};

/** Accessible browser speechSynthesis controller with clean cancellation and honest support notices. */
export function createReadAloudController(
  doc: Document,
  options: {
    text: string;
    readingSkill: boolean;
    onStateChange: (state: ReadAloudState) => void;
  },
) {
  const host = (doc.defaultView ?? globalThis) as unknown as SpeechHost;
  const available = Boolean(
    options.text.trim() &&
    typeof host.speechSynthesis?.speak === 'function' &&
    typeof host.speechSynthesis?.cancel === 'function' &&
    typeof host.SpeechSynthesisUtterance === 'function',
  );
  let speaking = false;
  let used = false;
  let destroyed = false;
  let activeUtterance: SpeechSynthesisUtterance | undefined;

  const notify = (statusText: string) => {
    if (destroyed) return;
    options.onStateChange({ available, speaking, used, statusText });
  };

  const stop = (silent = false) => {
    activeUtterance = undefined;
    if (available) {
      try {
        host.speechSynthesis!.cancel();
      } catch {
        // Ignore browser synthesis cancellation errors during teardown.
      }
    }
    const wasSpeaking = speaking;
    speaking = false;
    if (!silent && wasSpeaking) {
      notify(
        options.readingSkill
          ? 'Stopped reading. Read-aloud support was used (listening does not measure independent reading).'
          : 'Stopped reading aloud.',
      );
    }
  };

  const start = () => {
    if (destroyed || !available) return;
    stop(true);
    const usedBeforeAttempt = used;
    let playbackStarted = false;
    try {
      const utterance = new host.SpeechSynthesisUtterance!(options.text);
      utterance.rate = 0.88;
      if (doc.documentElement.lang) utterance.lang = doc.documentElement.lang;
      activeUtterance = utterance;
      speaking = true;
      used = true;
      notify(
        options.readingSkill
          ? 'Reading aloud with support. Listening helps access the question and is not independent reading.'
          : 'Reading the prompt aloud…',
      );
      utterance.onstart = () => {
        if (destroyed || activeUtterance !== utterance) return;
        playbackStarted = true;
      };
      utterance.onend = () => {
        if (destroyed || activeUtterance !== utterance) return;
        activeUtterance = undefined;
        speaking = false;
        notify(
          options.readingSkill
            ? 'Read-aloud support used — listening helps access the question and is not independent reading.'
            : 'Finished reading aloud. Tap Read aloud to hear it again.',
        );
      };
      utterance.onerror = () => {
        if (destroyed || activeUtterance !== utterance) return;
        activeUtterance = undefined;
        speaking = false;
        if (!playbackStarted) used = usedBeforeAttempt;
        notify('Read aloud could not play in this browser. The question text is shown above.');
      };
      host.speechSynthesis!.speak(utterance);
    } catch {
      activeUtterance = undefined;
      speaking = false;
      used = usedBeforeAttempt;
      notify('Read aloud is unavailable in this browser. The question text is shown above.');
    }
  };

  return {
    available,
    isSpeaking: () => speaking,
    wasUsed: () => used,
    start,
    stop,
    toggle() {
      if (speaking) stop();
      else start();
    },
    destroy() {
      destroyed = true;
      stop(true);
    },
  };
}
