import assert from 'node:assert/strict';
import test from 'node:test';
import {
  MeadowPresenceClient,
  buildPresenceUrl,
  parseServerPresenceMessage,
  type PresenceSocketLike,
  type RemoteExplorer,
} from './presence.ts';

class FakeSocket implements PresenceSocketLike {
  readyState = 0;
  sent: string[] = [];
  closed = false;
  private listeners = new Map<string, Set<(event: unknown) => void>>();

  constructor(public readonly url: string) {}

  send(data: string): void {
    this.sent.push(data);
  }

  close(): void {
    this.closed = true;
    this.readyState = 3;
    this.emit('close', {});
  }

  addEventListener(type: string, listener: (event: unknown) => void): void {
    let set = this.listeners.get(type);
    if (!set) {
      set = new Set();
      this.listeners.set(type, set);
    }
    set.add(listener);
  }

  removeEventListener(type: string, listener: (event: unknown) => void): void {
    this.listeners.get(type)?.delete(listener);
  }

  open(): void {
    this.readyState = 1;
    this.emit('open', {});
  }

  receive(payload: unknown): void {
    this.emit('message', { data: JSON.stringify(payload) });
  }

  drop(): void {
    this.readyState = 3;
    this.emit('close', {});
  }

  private emit(type: string, event: unknown): void {
    const handlers = Array.from(this.listeners.get(type) ?? []);
    for (const listener of handlers) {
      listener(event);
    }
  }
}

test('buildPresenceUrl encodes profile, room, and rounded coordinates', () => {
  const url = buildPresenceUrl(
    'profile-1',
    'meadow',
    { x: 61.4, y: 137.8 },
    'wss://wonderwilds.tallstreet.com',
  );
  assert.equal(
    url,
    'wss://wonderwilds.tallstreet.com/api/v1/club/presence?profileId=profile-1&room=meadow&x=61&y=138',
  );
});

test('parseServerPresenceMessage validates untrusted payloads', () => {
  assert.equal(parseServerPresenceMessage('not json'), null);
  assert.equal(parseServerPresenceMessage(JSON.stringify({ type: 'unknown' })), null);
  assert.equal(
    parseServerPresenceMessage(
      JSON.stringify({
        type: 'joined',
        room: 'meadow',
        explorer: { profileId: 'p1', name: 'Fern', x: 'bad', y: 1, targetX: 1, targetY: 1 },
      }),
    ),
    null,
  );
  const joined = parseServerPresenceMessage(
    JSON.stringify({
      type: 'joined',
      room: 'meadow',
      explorer: {
        profileId: 'p2',
        name: 'Fern',
        x: 70,
        y: 120,
        targetX: 70,
        targetY: 120,
        facing: 'right',
      },
    }),
  );
  assert.deepEqual(joined, {
    type: 'joined',
    room: 'meadow',
    explorer: {
      profileId: 'p2',
      name: 'Fern',
      x: 70,
      y: 120,
      targetX: 70,
      targetY: 120,
      facing: 'right',
    },
  });
});

test('MeadowPresenceClient dispatches events, sends moves, reconnects on drop, and sends leave on disconnect', async () => {
  const sockets: FakeSocket[] = [];
  const snapshots: RemoteExplorer[][] = [];
  const joined: RemoteExplorer[] = [];
  const moved: RemoteExplorer[] = [];
  const left: Array<{ profileId: string; name: string }> = [];

  const client = new MeadowPresenceClient({
    profileId: 'profile-rowan',
    baseUrl: 'ws://127.0.0.1:5173',
    getPosition: () => ({ x: 61, y: 137 }),
    reconnectBaseMs: 15,
    pingIntervalMs: 60_000,
    createSocket: (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket;
    },
    onSnapshot: (list) => snapshots.push(list),
    onJoined: (explorer) => joined.push(explorer),
    onMoved: (explorer) => moved.push(explorer),
    onLeft: (profileId, name) => left.push({ profileId, name }),
  });

  client.connect();
  assert.equal(sockets.length, 1);
  sockets[0]!.open();
  sockets[0]!.receive({
    type: 'snapshot',
    room: 'meadow',
    selfProfileId: 'profile-rowan',
    explorers: [],
  });
  sockets[0]!.receive({
    type: 'joined',
    room: 'meadow',
    explorer: {
      profileId: 'profile-fern',
      name: 'Fern',
      x: 80,
      y: 140,
      targetX: 80,
      targetY: 140,
      facing: 'down',
    },
  });
  sockets[0]!.receive({
    type: 'moved',
    room: 'meadow',
    explorer: {
      profileId: 'profile-fern',
      name: 'Fern',
      x: 80,
      y: 140,
      targetX: 190,
      targetY: 120,
      facing: 'right',
    },
  });

  client.sendMove({ x: 61, y: 137, targetX: 150, targetY: 120, facing: 'right' });
  assert.equal(sockets[0]!.sent.length, 1);
  assert.deepEqual(JSON.parse(sockets[0]!.sent[0]!), {
    type: 'move',
    x: 61,
    y: 137,
    targetX: 150,
    targetY: 120,
    facing: 'right',
  });

  // Brief drop schedules a reconnect.
  sockets[0]!.drop();
  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.equal(sockets.length, 2);
  sockets[1]!.open();
  sockets[1]!.receive({
    type: 'left',
    room: 'meadow',
    profileId: 'profile-fern',
    name: 'Fern',
  });

  assert.equal(snapshots.length, 1);
  assert.equal(joined.length, 1);
  assert.equal(joined[0]!.name, 'Fern');
  assert.equal(moved.length, 1);
  assert.equal(moved[0]!.targetX, 190);
  assert.deepEqual(left, [{ profileId: 'profile-fern', name: 'Fern' }]);

  // Explicit disconnect sends leave and does not reconnect.
  client.disconnect(true);
  assert.deepEqual(JSON.parse(sockets[1]!.sent[0]!), { type: 'leave' });
  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.equal(sockets.length, 2);
});

test('parseServerPresenceMessage accepts structured Link Cable signals and rejects free-text payloads', () => {
  const wave = parseServerPresenceMessage(
    JSON.stringify({
      type: 'linkWave',
      room: 'meadow',
      profileId: 'p2',
      name: 'Fern',
      kind: 'want_swap',
    }),
  );
  assert.deepEqual(wave, {
    type: 'linkWave',
    room: 'meadow',
    profileId: 'p2',
    name: 'Fern',
    kind: 'want_swap',
  });

  // Unknown emotes or free-text swap IDs must be rejected.
  assert.equal(
    parseServerPresenceMessage(
      JSON.stringify({
        type: 'linkWave',
        room: 'meadow',
        profileId: 'p2',
        name: 'Fern',
        kind: 'hello world!',
      }),
    ),
    null,
  );
  assert.equal(
    parseServerPresenceMessage(
      JSON.stringify({
        type: 'swapSignal',
        room: 'meadow',
        profileId: 'p2',
        name: 'Fern',
        action: 'offer',
        kind: 'treat',
        id: 'meet me outside!',
      }),
    ),
    null,
  );

  const swap = parseServerPresenceMessage(
    JSON.stringify({
      type: 'swapSignal',
      room: 'meadow',
      profileId: 'p2',
      name: 'Fern',
      action: 'offer',
      kind: 'treat',
      id: 'honey_clover',
    }),
  );
  assert.deepEqual(swap, {
    type: 'swapSignal',
    room: 'meadow',
    profileId: 'p2',
    name: 'Fern',
    action: 'offer',
    kind: 'treat',
    id: 'honey_clover',
  });

  const relay = parseServerPresenceMessage(
    JSON.stringify({
      type: 'relaySignal',
      room: 'meadow',
      profileId: 'p2',
      name: 'Fern',
      action: 'step_done',
    }),
  );
  assert.deepEqual(relay, {
    type: 'relaySignal',
    room: 'meadow',
    profileId: 'p2',
    name: 'Fern',
    action: 'step_done',
  });
});

test('MeadowPresenceClient sends and dispatches structured Link Cable signals', () => {
  const sockets: FakeSocket[] = [];
  const waves: Array<{ profileId: string; kind: string }> = [];
  const swaps: Array<{ profileId: string; action: string; id?: string }> = [];
  const relays: Array<{ profileId: string; action: string }> = [];

  const client = new MeadowPresenceClient({
    profileId: 'profile-rowan',
    baseUrl: 'ws://127.0.0.1:5173',
    getPosition: () => ({ x: 61, y: 137 }),
    reconnectBaseMs: 50,
    pingIntervalMs: 60_000,
    createSocket: (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket;
    },
    onSnapshot: () => {},
    onJoined: () => {},
    onMoved: () => {},
    onLeft: () => {},
    onLinkWave: (event) => waves.push({ profileId: event.profileId, kind: event.kind }),
    onSwapSignal: (event) =>
      swaps.push({ profileId: event.profileId, action: event.action, id: event.id }),
    onRelaySignal: (event) => relays.push({ profileId: event.profileId, action: event.action }),
  });

  client.connect();
  sockets[0]!.open();

  client.sendLinkWave('cheer');
  client.sendSwapSignal('offer', 'treat', 'honey_clover');
  client.sendSwapSignal('offer', 'treat', 'bad free text!');
  client.sendRelaySignal('invite');

  assert.equal(sockets[0]!.sent.length, 3);
  assert.deepEqual(JSON.parse(sockets[0]!.sent[0]!), { type: 'linkWave', kind: 'cheer' });
  assert.deepEqual(JSON.parse(sockets[0]!.sent[1]!), {
    type: 'swapSignal',
    action: 'offer',
    kind: 'treat',
    id: 'honey_clover',
  });
  assert.deepEqual(JSON.parse(sockets[0]!.sent[2]!), { type: 'relaySignal', action: 'invite' });

  sockets[0]!.receive({
    type: 'linkWave',
    room: 'meadow',
    profileId: 'profile-fern',
    name: 'Fern',
    kind: 'want_relay',
  });
  sockets[0]!.receive({
    type: 'swapSignal',
    room: 'meadow',
    profileId: 'profile-fern',
    name: 'Fern',
    action: 'confirm',
  });
  sockets[0]!.receive({
    type: 'relaySignal',
    room: 'meadow',
    profileId: 'profile-fern',
    name: 'Fern',
    action: 'completed',
  });

  assert.deepEqual(waves, [{ profileId: 'profile-fern', kind: 'want_relay' }]);
  assert.deepEqual(swaps, [{ profileId: 'profile-fern', action: 'confirm', id: undefined }]);
  assert.deepEqual(relays, [{ profileId: 'profile-fern', action: 'completed' }]);
  client.disconnect(false);
});
