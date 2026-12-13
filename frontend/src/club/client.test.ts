import assert from 'node:assert/strict';
import test from 'node:test';
import type { ClubSnapshot } from '../../../contracts/generated/contracts.ts';
import { ApiFailure } from '../api/client.ts';
import { ClubClient, ClubSession, type PendingStore } from './client.ts';
import { isClubSnapshot } from './validation.ts';

const snapshot = (revision = 3): ClubSnapshot => ({
  schemaVersion: '1.0',
  revision,
  adopted: false,
});

function storage(): PendingStore & { values: Map<string, string> } {
  const values = new Map<string, string>();
  return {
    values,
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => {
      values.set(key, value);
    },
    removeItem: (key) => {
      values.delete(key);
    },
  };
}

test('uncertain club write survives reload and retries the exact body before refreshing', async () => {
  const store = storage(),
    bodies: string[] = [];
  const client = {
    snapshot: async () => snapshot(8),
    send: async (body: string) => {
      bodies.push(body);
      if (bodies.length === 1) throw new ApiFailure('UNAVAILABLE', 0);
      return snapshot(4);
    },
  };
  const session = new ClubSession(client, 'a', store, () => 'd65e137d-e686-4070-aa1c-bea1b5ff8f47');
  await session.refresh();
  await assert.rejects(session.choose({ type: 'adopt' }));
  const resumed = new ClubSession(client, 'a', store);
  await resumed.refresh();
  assert.equal(resumed.hasPending, true);
  await assert.rejects(resumed.choose({ type: 'adopt' }));
  await resumed.retry();
  assert.equal(bodies[0], bodies[1]);
  assert.equal(resumed.needsRefresh, true);
  await assert.rejects(resumed.choose({ type: 'adopt' }));
  await resumed.refresh();
  assert.equal(resumed.snapshot?.revision, 8);
  assert.equal(store.values.size, 0);
});

test('definitive rejection clears club intent; uncertain failures retain it', async () => {
  for (const code of [
    'INVALID_INPUT',
    'REVISION_CONFLICT',
    'NOT_FOUND',
    'UNAVAILABLE',
    'FORBIDDEN',
  ] as const) {
    const store = storage();
    const session = new ClubSession(
      {
        snapshot: async () => snapshot(),
        send: async () => {
          throw new ApiFailure(code, 400);
        },
      },
      'a',
      store,
      () => 'd65e137d-e686-4070-aa1c-bea1b5ff8f47',
    );
    await session.refresh();
    await assert.rejects(session.choose({ type: 'adopt' }));
    assert.equal(session.hasPending, code === 'UNAVAILABLE' || code === 'FORBIDDEN');
  }
});

test('club client validates snapshots against the wire schema', async () => {
  const json = (value: unknown) =>
    new Response(JSON.stringify(value), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  const good = new ClubClient('p', 'csrf', async () => json(snapshot(5)));
  assert.equal((await good.snapshot()).revision, 5);
  const bad = new ClubClient('p', 'csrf', async () => json({ schemaVersion: '0.9', revision: 1 }));
  await assert.rejects(bad.snapshot(), ApiFailure);
  assert.equal(isClubSnapshot(snapshot()), true);
  assert.equal(isClubSnapshot({ schemaVersion: '1.0', revision: -1, adopted: true }), false);
  assert.equal(
    isClubSnapshot({ schemaVersion: '1.0', revision: 1, adopted: true, club: { scene: 4 } }),
    false,
  );
});
