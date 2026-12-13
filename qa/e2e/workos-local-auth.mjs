// Full-stack browser E2E test for local mock WorkOS AuthKit sign-in, session
// persistence, authenticated API access, and sign-out against a fresh disposable DB.
// Run with: WW_QA_BROWSER_TEST=qa/e2e/workos-local-auth.mjs node qa/e2e/run-training-qa.mjs
import assert from 'node:assert/strict';
import { chromium } from 'playwright';
import { getSession } from './auth.mjs';

const origin = process.env.WW_DEMO_TEST_URL ?? 'http://127.0.0.1:5180';
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM_PATH || undefined,
});
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const page = await context.newPage();
const errors = [];
page.on('pageerror', error => errors.push(error.message));

try {
  // 1. Unauthenticated API access fails closed.
  const unauthGame = await page.request.get(`${origin}/api/v1/game`);
  assert.equal(unauthGame.status(), 401, 'Unauthenticated /api/v1/game must return 401');

  const unauthSession = await getSession(page, origin);
  assert.equal(unauthSession.authenticated, false);
  assert.equal(unauthSession.workosEnabled, true);
  assert.equal(unauthSession.loginUrl, '/api/v1/auth/login');

  // 2. Visiting / renders the WorkOS sign-in gate.
  await page.goto(`${origin}/`);
  const signInLink = page.locator('dialog.auth-gate a', { hasText: 'Sign in with WorkOS' });
  await signInLink.waitFor({ state: 'visible' });

  // 3. Clicking Sign in traverses /api/v1/auth/login -> mock-workos -> /api/v1/auth/callback -> /.
  await Promise.all([
    page.waitForURL(url => url.origin === origin && url.pathname === '/'),
    signInLink.click(),
  ]);
  await page.locator('dialog.auth-gate').waitFor({ state: 'detached' });

  // 4. Session is authenticated with WorkOS and has a valid profileId + CSRF token.
  const session = await getSession(page, origin);
  assert.equal(session.authenticated, true);
  assert.equal(session.provider, 'workos');
  assert.equal(typeof session.profileId, 'string');
  assert.equal(typeof session.csrf, 'string');

  // 5. Authenticated API calls succeed with the provisioned profile.
  const authGame = await page.request.get(`${origin}/api/v1/game`, {
    headers: { 'X-Wonderwilds-Profile': session.profileId },
  });
  assert.equal(authGame.status(), 200, 'Authenticated /api/v1/game must return 200');

  // 6. Reloading preserves the authenticated session without showing the sign-in gate.
  await page.reload();
  await page.waitForLoadState('networkidle');
  assert.equal(await page.locator('dialog.auth-gate').count(), 0);
  assert.equal((await getSession(page, origin)).authenticated, true);

  // 7. Logging out revokes the session and returns to the sign-in gate.
  const logoutRes = await page.request.post(`${origin}/api/v1/auth/logout`, {
    headers: {
      Origin: origin,
      'X-CSRF-Token': session.csrf,
      Accept: 'application/json',
    },
  });
  assert.equal(logoutRes.status(), 200);
  const afterLogout = await getSession(page, origin);
  assert.equal(afterLogout.authenticated, false);
  assert.equal(afterLogout.workosEnabled, true);

  await page.reload();
  await page.locator('dialog.auth-gate a', { hasText: 'Sign in with WorkOS' }).waitFor({ state: 'visible' });

  assert.deepEqual(errors, [], `Unexpected page errors: ${errors.join('; ')}`);
  console.log('PASS: mock WorkOS auto-login, session persistence, authenticated API, and logout');
} finally {
  await browser.close();
}
