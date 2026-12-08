import type { CampaignAction } from '../../../contracts/generated/contracts.ts';

const surveys = [
  {
    id: 'bridge',
    title: 'A dry crossing',
    place: 'Bridge Bank',
    goal: 'Map a dry walking route for travellers returning to the bridge.',
    clues: ['The low bank floods after rain.', 'The lantern bend has a loose railing.'],
    unlock: ['bridge_complete'],
    waiting: 'Finish helping at Bridge Bank.',
    reward: 'a berry',
  },
  {
    id: 'picnic',
    title: 'Room for the clearing',
    place: 'Picnic Clearing',
    goal: 'Find a route past the picnic without disturbing the clearing.',
    clues: [
      'New shoots are growing on the stump path.',
      'The blanket path is crowded with picnickers.',
    ],
    unlock: ['survey:bridge:reported'],
    waiting: 'Publish the Bridge Bank map first.',
    reward: 'a piece of wood',
  },
  {
    id: 'garden',
    title: 'A quiet garden walk',
    place: 'Flower Garden',
    goal: 'Find a visitor route that leaves water channels and pollinators undisturbed.',
    clues: [
      'The channel walk crosses an open water channel.',
      'Bees are feeding along the blossom walk.',
    ],
    unlock: ['survey:picnic:reported', 'bloom_complete'],
    waiting: 'Publish the Picnic Clearing map and finish helping at Flower Garden.',
    reward: 'a glow pebble',
  },
] as const;

export function surveyJournal(flags: string[], legal: CampaignAction[]) {
  return surveys.map((survey) => {
    const prefix = `survey:${survey.id}:`;
    const puzzle = `puzzle:survey_${survey.id}:`;
    const actions = legal.filter((action) => action.id.startsWith(prefix));
    return {
      ...survey,
      available: survey.unlock.every((flag) => flags.includes(flag)),
      complete: flags.includes(prefix + 'reported'),
      notes: survey.clues.map((clue, index) =>
        flags.includes(prefix + (index ? 'second' : 'first')) ? clue : null,
      ),
      visits: actions.filter((action) => action.kind === 'observe'),
      routes: actions.filter((action) => action.puzzle?.operation === 'set_first'),
      selected: flags.find((flag) => flag.startsWith(puzzle + 'first:'))?.slice(puzzle.length + 6),
      blocked: flags.includes(puzzle + 'blocked'),
      solved: flags.includes(puzzle + 'solved'),
      check: actions.find((action) => action.id === prefix + 'check'),
      report: actions.find((action) => action.id === prefix + 'report'),
    };
  });
}

export function publishedSurvey(
  survey: ReturnType<typeof surveyJournal>[number],
  escape: (text: string) => string,
): string | undefined {
  if (!survey.complete) return;
  const notes = survey.notes.filter((note) => note !== null);
  return `<p>Map published. You earned ${escape(survey.reward)}.</p>${survey.selected ? `<p><strong>Mapped route:</strong> ${escape(survey.selected)}</p>` : ''}${notes.length ? `<ul>${notes.map((note) => `<li>${escape(note)}</li>`).join('')}</ul>` : ''}`;
}
