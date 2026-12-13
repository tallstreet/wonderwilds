import assert from 'node:assert/strict';

export async function getSession(page, origin) {
  const response = await page.request.get(`${origin}/api/v1/auth/session`, {
    headers: { Accept: 'application/json' },
  });
  assert.equal(response.status(), 200, 'Session endpoint must return 200');
  return response.json();
}

export async function signInWithMockWorkOs(page, origin) {
  await page.goto(`${origin}/api/v1/auth/login`);
  const session = await getSession(page, origin);
  assert.equal(session.authenticated, true, 'Mock WorkOS auto-login must establish a session');
  assert.equal(session.provider, 'workos');
  assert.equal(typeof session.profileId, 'string');
  assert.equal(typeof session.csrf, 'string');
  return session;
}
