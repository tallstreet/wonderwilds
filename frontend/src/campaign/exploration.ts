import pack from '../../../content/campaign/chapter-play.v1.json';
export const chapterPlay = pack.chapters;
export const chapterStarts: Record<string, { title: string; chapter: string }> = {
  bridge_bank: { title: 'Repair the crossing with Hazel', chapter: 'bridge' },
  flower_garden: { title: 'Bring water to Fern’s garden', chapter: 'bloom' },
  echo_hollow: { title: 'Follow the warning with Orla', chapter: 'echo' },
  old_mill: { title: 'Restore Cleo’s deliveries', chapter: 'harvest' },
  courier_pond: { title: 'Navigate the river with Patter', chapter: 'current' },
  shell_beach: { title: 'Protect Marina’s refuge', chapter: 'tide' },
  harbour_lookout: { title: 'Aim the lighthouse with Sail', chapter: 'beacon' },
  observatory: { title: 'Share the reserve with Vell', chapter: 'accord' },
};
export function discoveryTarget(chapter: string | undefined, flags: string[]) {
  const plan = chapterPlay.find((item) => item.key === chapter);
  if (!plan || flags.includes(`${plan.gate}_done`) || flags.includes(`${plan.key}_seal`))
    return undefined;
  const found = plan.finds.find((item) => !flags.includes(`explore_find_${item.id}`));
  if (found)
    return {
      location: found.location,
      label: found.label,
      reason: `Bring what you find to ${plan.person}.`,
    };
  if (!flags.includes(plan.ready)) {
    if (chapter === 'harvest' && flags.includes('harvest_clue_complete'))
      return {
        location: 'garland_ridge',
        label: 'Find the missing gear on Garland Ridge',
        reason: 'You can also take the canal route at Courier Pond.',
      };
    if (chapter === 'beacon' && flags.includes('beacon_clue_complete'))
      return {
        location: 'shell_beach',
        label: 'Recover the lens along the beach ridge',
        reason: 'You can also explore the tunnel in Hidden Tide Garden.',
      };
    return undefined;
  }
  if (!flags.includes(`explore_study_${chapter}`))
    return {
      location: plan.home,
      label: plan.practice,
      reason: 'Use the clues in a learning activity, then continue the local project.',
    };
  return undefined;
}
