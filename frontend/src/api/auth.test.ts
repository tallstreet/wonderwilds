import assert from 'node:assert/strict';
import test from 'node:test';
import {
  ageLabel,
  buildAuthUrl,
  childDisplayLabel,
  createChildProfile,
  fetchChildProfiles,
  fetchSessionBootstrap,
  logoutSession,
  renameChildProfile,
  resolveActiveProfileId,
  startAnonymousSession,
  validLearnerAge,
} from './auth.ts';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

void test('fetchSessionBootstrap returns WorkOS session when authenticated', async () => {
  const result = await fetchSessionBootstrap(async (url) => {
    assert.equal(url, '/api/v1/auth/session');
    return jsonResponse({
      authenticated: true,
      provider: 'workos',
      workosEnabled: true,
      profileId: '10000000-0000-0000-0000-000000000001',
      csrf: 'a'.repeat(64),
    });
  });
  assert.deepEqual(result, {
    status: 'authenticated',
    provider: 'workos',
    profileId: '10000000-0000-0000-0000-000000000001',
    csrf: 'a'.repeat(64),
    voiceInput: false,
    characterGeneration: false,
  });
});

void test('fetchSessionBootstrap returns anonymous session with sanitized loginUrl', async () => {
  const result = await fetchSessionBootstrap(async () =>
    jsonResponse({
      authenticated: true,
      provider: 'anonymous',
      anonymous: true,
      workosEnabled: true,
      loginUrl: 'https://evil.example/phish',
      profileId: '10000000-0000-0000-0000-000000000009',
      csrf: 'b'.repeat(64),
    }),
  );
  assert.deepEqual(result, {
    status: 'authenticated',
    provider: 'anonymous',
    profileId: '10000000-0000-0000-0000-000000000009',
    csrf: 'b'.repeat(64),
    voiceInput: false,
    characterGeneration: false,
    loginUrl: '/api/v1/auth/login',
  });
});

void test('startAnonymousSession posts to /api/v1/auth/anonymous and validates optional age', async () => {
  let seenMethod = '';
  let seenBody = '';
  const result = await startAnonymousSession(8, async (url, init) => {
    assert.equal(url, '/api/v1/auth/anonymous');
    seenMethod = init?.method ?? '';
    seenBody = typeof init?.body === 'string' ? init.body : '';
    return jsonResponse({
      authenticated: true,
      provider: 'anonymous',
      anonymous: true,
      workosEnabled: true,
      loginUrl: '/api/v1/auth/login',
      profileId: '10000000-0000-0000-0000-000000000010',
      csrf: 'd'.repeat(64),
    });
  });
  assert.equal(seenMethod, 'POST');
  assert.equal(seenBody, JSON.stringify({ age: 8 }));
  assert.equal(result.provider, 'anonymous');
  assert.equal(result.loginUrl, '/api/v1/auth/login');
  await assert.rejects(() => startAnonymousSession(2), /age between 4 and 12/);
});

void test('fetchSessionBootstrap returns login-required and sanitizes loginUrl when WorkOS is enabled', async () => {
  const result = await fetchSessionBootstrap(async () =>
    jsonResponse({
      authenticated: false,
      workosEnabled: true,
      loginUrl: 'https://evil.example/phish',
    }),
  );
  assert.deepEqual(result, {
    status: 'login-required',
    loginUrl: '/api/v1/auth/login',
  });
});

void test('fetchSessionBootstrap fails closed when WorkOS sign-in is not configured', async () => {
  await assert.rejects(
    () =>
      fetchSessionBootstrap(async () =>
        jsonResponse({ authenticated: false, workosEnabled: false }),
      ),
    /Sign-in unavailable/,
  );
});

void test('logoutSession posts CSRF header with same-origin credentials', async () => {
  let seenMethod = '';
  let seenCsrf = '';
  let seenCredentials = '';
  await logoutSession('c'.repeat(64), async (url, init) => {
    assert.equal(url, '/api/v1/auth/logout');
    seenMethod = init?.method ?? '';
    seenCredentials = init?.credentials ?? '';
    const headers = new Headers(init?.headers);
    seenCsrf = headers.get('X-CSRF-Token') ?? '';
    return jsonResponse({ authenticated: false });
  });
  assert.equal(seenMethod, 'POST');
  assert.equal(seenCredentials, 'same-origin');
  assert.equal(seenCsrf, 'c'.repeat(64));
});

void test('buildAuthUrl encodes signup age and screen hints and rejects invalid ages', () => {
  assert.equal(
    buildAuthUrl('/api/v1/auth/login', 'sign-up', 8),
    '/api/v1/auth/login?screen_hint=sign-up&age=8',
  );
  assert.equal(
    buildAuthUrl('/api/v1/auth/login', 'sign-in'),
    '/api/v1/auth/login?screen_hint=sign-in',
  );
  assert.equal(
    buildAuthUrl('https://evil.example/phish', 'sign-up', 6),
    '/api/v1/auth/login?screen_hint=sign-up&age=6',
  );
  assert.throws(() => buildAuthUrl('/api/v1/auth/login', 'sign-up'), /age between 4 and 12/);
  assert.throws(() => buildAuthUrl('/api/v1/auth/login', 'sign-up', 3), /age between 4 and 12/);
  assert.throws(() => buildAuthUrl('/api/v1/auth/login', 'sign-up', 13), /age between 4 and 12/);
  assert.equal(validLearnerAge(4), true);
  assert.equal(validLearnerAge(12), true);
  assert.equal(validLearnerAge(12.5), false);
  assert.equal(ageLabel(4), '4 or younger');
  assert.equal(ageLabel(7), '7 years');
  assert.equal(ageLabel(12), '12 or older');
});

void test('child profile API helpers validate inputs, send CSRF, and resolve active player safely', async () => {
  const p1 = '10000000-0000-0000-0000-000000000001';
  const p2 = '10000000-0000-0000-0000-000000000002';
  const dir = await fetchChildProfiles(async (url) => {
    assert.equal(url, '/api/v1/auth/profiles');
    return jsonResponse({
      defaultProfileId: p1,
      maxProfiles: 12,
      profiles: [
        { id: p1, displayName: 'Leo', learnerAge: 9, adopted: true },
        { id: p2, learnerAge: 6, adopted: false },
      ],
    });
  });
  assert.equal(dir.profiles.length, 2);
  assert.equal(childDisplayLabel(dir.profiles[0]!, 0), 'Leo');
  assert.equal(childDisplayLabel(dir.profiles[1]!, 1), 'Player 2');
  assert.equal(resolveActiveProfileId(p2, p1, p1, dir.profiles), p2);
  assert.equal(resolveActiveProfileId('unknown-id', p2, p1, dir.profiles), p2);
  assert.equal(resolveActiveProfileId('unknown-id', 'unknown-2', p1, dir.profiles), p1);

  let seenCsrf = '';
  let seenBody = '';
  const created = await createChildProfile('c'.repeat(64), '  Mia  ', 7, async (url, init) => {
    assert.equal(url, '/api/v1/auth/profiles');
    assert.equal(init?.method, 'POST');
    seenCsrf = new Headers(init?.headers).get('X-CSRF-Token') ?? '';
    seenBody = String(init?.body ?? '');
    return jsonResponse(
      {
        profile: { id: p2, displayName: 'Mia', learnerAge: 7, adopted: false },
        profiles: [
          { id: p1, displayName: 'Leo', learnerAge: 9, adopted: true },
          { id: p2, displayName: 'Mia', learnerAge: 7, adopted: false },
        ],
      },
      201,
    );
  });
  assert.equal(seenCsrf, 'c'.repeat(64));
  assert.deepEqual(JSON.parse(seenBody), { displayName: 'Mia', age: 7 });
  assert.equal(created.profile.displayName, 'Mia');
  assert.equal(created.profiles.length, 2);

  await assert.rejects(() => createChildProfile('c'.repeat(64), '   ', 7), /name between 1 and 40/);
  await assert.rejects(() => createChildProfile('c'.repeat(64), 'Mia', 15), /age between 4 and 12/);

  const renamed = await renameChildProfile('c'.repeat(64), p1, 'Sam', async (url, init) => {
    assert.equal(url, `/api/v1/auth/profiles/${p1}`);
    assert.equal(init?.method, 'PATCH');
    return jsonResponse({
      profiles: [{ id: p1, displayName: 'Sam', learnerAge: 9, adopted: true }],
    });
  });
  assert.equal(renamed[0]?.displayName, 'Sam');
});
