import assert from 'node:assert/strict';
import test from 'node:test';
import {
  ageLabel,
  buildAuthUrl,
  fetchSessionBootstrap,
  logoutSession,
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
