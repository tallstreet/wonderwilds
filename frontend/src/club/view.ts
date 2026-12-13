import type { ClubSnapshot } from '../../../contracts/generated/contracts.ts';
import { CLUB, SCENES, journalIcon, firstTrail, type ClubScene } from './content.ts';

type ClubState = NonNullable<ClubSnapshot['club']>;
export type ClubFriend = ClubState['friends'][number];
export type ClubItem = ClubState['items'][number];
export type ClubQuest = ClubState['journal'][number];
export type JournalEntry = ClubQuest & { iconItem: string };

export interface ClubView {
  area: ClubScene;
  activeFriend: ClubFriend;
  friends: ClubFriend[];
  items: (ClubItem & { area?: string })[];
  journal: JournalEntry[];
  quest: JournalEntry & { iconItem: string };
  patches: number;
  patchTotal: number;
  bagCount: number;
  harvested: Record<string, string[]>;
  adopted: boolean;
}

/** The wire projection minus rendering data the server intentionally omits. */
export function viewFor(snapshot: ClubSnapshot): ClubView {
  const club = snapshot.club;
  const scene = SCENES[club?.scene ?? ''] ?? SCENES[CLUB.startScene]!;
  const friends = club?.friends ?? [];
  const activeFriend =
    friends.find((friend) => friend.id === club?.activeFriend) ??
    friends[0] ??
    ({
      ...CLUB.companions[CLUB.starterFriend]!,
      joined: true,
      active: true,
      level: 1,
      stage: CLUB.stages[0]!.name,
      totalXp: 0,
      xp: 0,
      xpNeeded: CLUB.levelXp[0] ?? 10,
      maxLevel: false,
    } as ClubFriend);
  const items = (club?.items ?? []).map((item) => ({ ...item, area: CLUB.items[item.id]?.area }));
  const journal = (club?.journal ?? []).map((entry) => ({
    ...entry,
    iconItem: journalIcon(entry.id, entry.patch),
  }));
  const questEntry =
    club?.quest ?? journal.find((entry) => entry.status === 'active') ?? journal[0];
  const quest: JournalEntry = questEntry
    ? { ...questEntry, iconItem: journalIcon(questEntry.id, questEntry.patch) }
    : {
        id: '',
        kind: 'errand',
        title: '',
        area: scene.id,
        resident: '',
        description: '',
        status: 'locked',
        objective: '',
        current: 0,
        total: 0,
        steps: [],
        targetIds: [],
        gathering: false,
        iconItem: CLUB.patchItem,
      };
  return {
    area: scene,
    activeFriend,
    friends,
    items,
    journal,
    quest,
    patches: club?.patches ?? 0,
    patchTotal: club?.patchTotal ?? 0,
    bagCount: items.reduce((total, item) => total + item.count, 0),
    harvested: club?.harvested ?? {},
    adopted: snapshot.adopted,
  };
}

/** Entity the quest card should walk toward next (target entity or exit sign). */
export function targetForQuest(view: ClubView): string[] | null {
  const { quest, area } = view;
  if (!quest.id || quest.status === 'complete' || quest.status === 'locked') return null;
  if (quest.gathering && quest.targetIds.length === 0) return null;
  if (quest.area === area.id) return quest.targetIds;
  const sign = firstTrail(area.id, quest.area);
  return sign ? [sign] : null;
}
