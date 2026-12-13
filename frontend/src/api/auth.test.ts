import assert from 'node:assert/strict';
import test from 'node:test';
import { fetchSessionBootstrap, logoutSession } from './auth.ts';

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

void test('fetchSessionBootstrap falls back to synthetic demo bootstrap when WorkOS is disabled', async () => {
  const calls: string[] = [];
  const result = await fetchSessionBootstrap(async (url) => {
    calls.push(String(url));
    if (url === '/api/v1/auth/session') {
      return jsonResponse({ authenticated: false, workosEnabled: false });
    }
    return jsonResponse({
      profileId: '20000000-0000-0000-0000-000000000002',
      csrf: 'b'.repeat(64),
      voiceInput: true,
    });
  });
  assert.deepEqual(calls, ['/api/v1/auth/session', '/__demo/bootstrap']);
  assert.deepEqual(result, {
    status: 'authenticated',
    provider: 'demo',
    profileId: '20000000-0000-0000-0000-000000000002',
    csrf: 'b'.repeat(64),
    voiceInput: true,
    characterGeneration: false,
  });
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
