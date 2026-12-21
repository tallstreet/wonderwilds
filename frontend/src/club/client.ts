import type { ClubCommand, ClubSnapshot } from '../../../contracts/generated/contracts.ts';
import { ApiFailure } from '../api/client.ts';
import { isRecord } from '../types.ts';
import { isClubCommand, isClubSnapshot } from './validation.ts';

const maximumResponseBytes = 256 * 1024;
const maximumCommandBytes = 4096;

/** One selected profile's club transport. Destroy before leaving/switching. */
export class ClubClient {
  private alive = true;
  private requests = new Set<AbortController>();
  constructor(
    private readonly profileId: string,
    private readonly csrf: string,
    private readonly fetcher: typeof fetch = (...args) => fetch(...args),
  ) {}
  destroy() {
    this.alive = false;
    for (const request of this.requests) request.abort();
    this.requests.clear();
  }
  snapshot(): Promise<ClubSnapshot> {
    return this.request();
  }
  send(body: string): Promise<ClubSnapshot> {
    if (body.length > maximumCommandBytes) throw new ApiFailure('INVALID_INPUT', 400);
    let parsed: unknown;
    try {
      parsed = JSON.parse(body);
    } catch {
      throw new ApiFailure('INVALID_INPUT', 400);
    }
    if (!isClubCommand(parsed)) throw new ApiFailure('INVALID_INPUT', 400);
    return this.request(body);
  }
  private async request(body?: string): Promise<ClubSnapshot> {
    if (!this.alive) throw new ApiFailure('CONTEXT_CHANGED', 0);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 10000);
    this.requests.add(controller);
    try {
      const response = await this.fetcher(
        body === undefined ? '/api/v1/club' : '/api/v1/club/commands',
        {
          method: body === undefined ? 'GET' : 'POST',
          credentials: 'same-origin',
          redirect: 'error',
          headers: {
            Accept: 'application/json',
            'X-Wonderwilds-Profile': this.profileId,
            ...(body === undefined
              ? {}
              : { 'Content-Type': 'application/json', 'X-CSRF-Token': this.csrf }),
          },
          body,
          signal: controller.signal,
        },
      );
      const reader = response.body?.getReader();
      if (!reader) throw new ApiFailure('UNAVAILABLE', response.status);
      const decoder = new TextDecoder('utf-8', { fatal: true });
      let text = '';
      let length = 0;
      try {
        while (true) {
          const chunk = await reader.read();
          if (chunk.done) break;
          length += chunk.value.byteLength;
          if (length > maximumResponseBytes) {
            await reader.cancel();
            throw new ApiFailure('UNAVAILABLE', response.status);
          }
          text += decoder.decode(chunk.value, { stream: true });
        }
        text += decoder.decode();
      } finally {
        reader.releaseLock();
      }
      if (!this.alive) throw new ApiFailure('CONTEXT_CHANGED', 0);
      const value: unknown = JSON.parse(text);
      if (!response.ok) {
        const code = isRecord(value) ? value.code : undefined;
        if (
          code === 'INVALID_INPUT' ||
          code === 'UNAUTHENTICATED' ||
          code === 'FORBIDDEN' ||
          code === 'NOT_FOUND' ||
          code === 'REVISION_CONFLICT' ||
          code === 'RATE_LIMITED'
        )
          throw new ApiFailure(code, response.status);
        throw new ApiFailure('UNAVAILABLE', response.status);
      }
      if (!isClubSnapshot(value)) throw new ApiFailure('UNAVAILABLE', response.status);
      return value;
    } catch (error) {
      if (!this.alive) throw new ApiFailure('CONTEXT_CHANGED', 0);
      if (error instanceof ApiFailure) throw error;
      throw new ApiFailure('UNAVAILABLE', 0);
    } finally {
      clearTimeout(timer);
      this.requests.delete(controller);
    }
  }
}

export type PendingStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
export type ClubPayload = ClubCommand['payload'];
export type StarterFriend = 'pip' | 'mochi' | 'skipper';

export const clubCommands = {
  adopt: (starterFriend?: StarterFriend): ClubPayload =>
    starterFriend ? { type: 'adopt', starter_friend: starterFriend } : { type: 'adopt' },
  selectPartner: (friendId: string | null): ClubPayload => ({
    type: 'select_partner',
    friend_id: friendId,
  }),
  restAtCamp: (): ClubPayload => ({ type: 'rest_at_camp' }),
  equipTricks: (friendId: string, tricks: string[]): ClubPayload => ({
    type: 'equip_tricks',
    friend_id: friendId,
    tricks,
  }),
  equipForm: (friendId: string, form: string): ClubPayload => ({
    type: 'equip_form',
    friend_id: friendId,
    form,
  }),
  encounterAction: (
    companionId: string,
    action: string,
    options?: { itemId?: string; abilityFriendId?: string },
  ): ClubPayload => ({
    type: 'encounter_action',
    companion_id: companionId,
    action,
    ...(options?.itemId ? { item_id: options.itemId } : {}),
    ...(options?.abilityFriendId ? { ability_friend_id: options.abilityFriendId } : {}),
  }),
  soundSwapAction: (
    missionId: string,
    action: 'answer' | 'close' | 'replay',
    spoken?: string,
  ): ClubPayload => ({
    type: 'sound_swap_action',
    mission_id: missionId,
    action,
    ...(spoken ? { spoken } : {}),
  }),
  unlockShortcut: (scene: string, shortcutId: string): ClubPayload => ({
    type: 'unlock_shortcut',
    scene,
    shortcut_id: shortcutId,
  }),
  recordSecret: (scene: string, secretId: string): ClubPayload => ({
    type: 'record_secret',
    scene,
    secret_id: secretId,
  }),
};

/** Persist only the exact uncertain command, never a client-owned progress snapshot. */
export class ClubSession {
  private current?: ClubSnapshot;
  private pending?: string;
  private active = false;
  private reconcile = false;
  readonly storageKey: string;
  constructor(
    private readonly client: Pick<ClubClient, 'snapshot' | 'send'>,
    profileId: string,
    private readonly storage: PendingStore,
    private readonly commandId: () => string = () => crypto.randomUUID(),
  ) {
    this.storageKey = `wonderwilds.club.pending.v1:${profileId}`;
    const saved = storage.getItem(this.storageKey);
    if (saved !== null) {
      if (saved.length > maximumCommandBytes) throw new Error('Stored club command is invalid.');
      let value: unknown;
      try {
        value = JSON.parse(saved);
      } catch {
        throw new Error('Stored club command is invalid.');
      }
      if (!isClubCommand(value)) throw new Error('Stored club command is invalid.');
      this.pending = saved;
    }
  }
  get snapshot() {
    return this.current;
  }
  get busy() {
    return this.active;
  }
  get hasPending() {
    return this.pending !== undefined;
  }
  get needsRefresh() {
    return this.reconcile;
  }
  async refresh() {
    if (this.active) throw new Error('An action is still running.');
    this.active = true;
    try {
      this.current = await this.client.snapshot();
      this.reconcile = false;
      return this.current;
    } finally {
      this.active = false;
    }
  }
  async choose(payload: ClubPayload) {
    if (this.active || this.pending || this.reconcile || !this.current)
      throw new Error('Resolve the previous action before choosing another.');
    const command: ClubCommand = {
      schemaVersion: '1.0',
      commandId: this.commandId(),
      expectedRevision: this.current.revision,
      payload,
    };
    if (!isClubCommand(command)) throw new Error('The club action is invalid.');
    const body = JSON.stringify(command);
    // If storage is blocked, fail before sending so reload cannot lose an uncertain write.
    this.storage.setItem(this.storageKey, body);
    this.pending = body;
    return this.retry();
  }
  adopt(starterFriend?: StarterFriend) {
    return this.choose(clubCommands.adopt(starterFriend));
  }
  selectPartner(friendId: string | null) {
    return this.choose(clubCommands.selectPartner(friendId));
  }
  restAtCamp() {
    return this.choose(clubCommands.restAtCamp());
  }
  equipTricks(friendId: string, tricks: string[]) {
    return this.choose(clubCommands.equipTricks(friendId, tricks));
  }
  equipForm(friendId: string, form: string) {
    return this.choose(clubCommands.equipForm(friendId, form));
  }
  encounterAction(
    companionId: string,
    action: string,
    options?: { itemId?: string; abilityFriendId?: string },
  ) {
    return this.choose(clubCommands.encounterAction(companionId, action, options));
  }
  unlockShortcut(scene: string, shortcutId: string) {
    return this.choose(clubCommands.unlockShortcut(scene, shortcutId));
  }
  recordSecret(scene: string, secretId: string) {
    return this.choose(clubCommands.recordSecret(scene, secretId));
  }
  async retry() {
    if (this.active || !this.pending) throw new Error('There is no action ready to retry.');
    this.active = true;
    try {
      const result = await this.client.send(this.pending);
      this.storage.removeItem(this.storageKey);
      this.pending = undefined;
      // A replay receipt can predate the latest authoritative snapshot.
      this.current = result;
      this.reconcile = true;
      return result;
    } catch (error) {
      // Auth/validation may reject this retry before checking an earlier committed receipt.
      // NOT_FOUND follows the receipt check: no club exists, so nothing was committed.
      if (
        error instanceof ApiFailure &&
        (error.code === 'REVISION_CONFLICT' ||
          error.code === 'INVALID_INPUT' ||
          error.code === 'NOT_FOUND')
      ) {
        this.storage.removeItem(this.storageKey);
        this.pending = undefined;
        this.reconcile = true;
      }
      throw error;
    } finally {
      this.active = false;
    }
  }
}
