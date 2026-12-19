import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const origin = process.env.WONDERWILDS_TEST_URL ?? 'http://127.0.0.1:5173';
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM_PATH || undefined,
});

function assertInside(rect, container, label) {
  assert.ok(rect, `${label} should have a bounding box`);
  assert.ok(
    rect.top >= container.top - 1 && rect.bottom <= container.bottom + 1,
    `${label} (${Math.round(rect.top)}..${Math.round(rect.bottom)}) must fit inside (${Math.round(container.top)}..${Math.round(container.bottom)})`,
  );
  assert.ok(
    rect.left >= container.left - 1 && rect.right <= container.right + 1,
    `${label} horizontal bounds (${Math.round(rect.left)}..${Math.round(rect.right)}) must fit inside (${Math.round(container.left)}..${Math.round(container.right)})`,
  );
}

try {
  // 1. Signed-out Welcome dialog at 320x568
  {
    const context = await browser.newContext({ viewport: { width: 320, height: 568 } });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.addInitScript(() => {
      sessionStorage.setItem('wonderwilds.signed_out.v1', '1');
    });
    await page.route('**/api/v1/auth/session', (route) =>
      route.fulfill({
        json: {
          authenticated: false,
          workosEnabled: true,
          loginUrl: '/api/v1/auth/login',
        },
      }),
    );

    await page.goto(`${origin}/`, { waitUntil: 'domcontentloaded' });
    await page.locator('dialog.auth-gate[open]').waitFor({ state: 'visible' });

    const metrics = await page.evaluate(() => {
      const dlg = document.querySelector('dialog.auth-gate');
      const rect = (el) => {
        const b = el.getBoundingClientRect();
        return { top: b.top, bottom: b.bottom, left: b.left, right: b.right };
      };
      return {
        viewport: { top: 0, bottom: window.innerHeight, left: 0, right: window.innerWidth },
        dialog: rect(dlg),
        playAnonymous: rect(dlg.querySelector('#play-anonymous')),
        ageSelect: rect(dlg.querySelector('#signup-age')),
        signUp: rect(dlg.querySelector('#signup-form button[type="submit"]')),
        signIn: rect(dlg.querySelector('a.secondary')),
      };
    });

    assertInside(metrics.dialog, metrics.viewport, 'Welcome dialog');
    assertInside(metrics.playAnonymous, metrics.dialog, 'Play without an account CTA');
    assertInside(metrics.ageSelect, metrics.dialog, 'Age selector');
    assertInside(metrics.signUp, metrics.dialog, 'Sign up with WorkOS CTA');
    assertInside(metrics.signIn, metrics.dialog, 'Sign in with WorkOS CTA');
    assertInside(metrics.signUp, metrics.viewport, 'Sign up with WorkOS CTA in viewport');
    assertInside(metrics.signIn, metrics.viewport, 'Sign in with WorkOS CTA in viewport');

    // Empty live region stays in the accessibility tree before validation fires
    const emptyStatusDisplay = await page.evaluate(
      () => getComputedStyle(document.querySelector('#signup-status')).display,
    );
    assert.notEqual(emptyStatusDisplay, 'none', '#signup-status live region must not use display: none');

    // Submitting without age shows validation status while keeping CTAs accessible
    await page.locator('#signup-form button[type="submit"]').click();
    await page.waitForFunction(
      () =>
        document.querySelector('#signup-status')?.textContent?.includes('choose the player') ===
        true,
    );
    const afterError = await page.evaluate(() => {
      const dlg = document.querySelector('dialog.auth-gate');
      const rect = (el) => {
        const b = el.getBoundingClientRect();
        return { top: b.top, bottom: b.bottom, left: b.left, right: b.right };
      };
      return {
        viewport: { top: 0, bottom: window.innerHeight, left: 0, right: window.innerWidth },
        dialog: rect(dlg),
        signIn: rect(dlg.querySelector('a.secondary')),
      };
    });
    assertInside(afterError.signIn, afterError.viewport, 'Sign in CTA after validation error');
    assert.deepEqual(errors, []);
    await context.close();
  }

  // 2. Guest Rescue Club starter adoption dialog at 320x568
  {
    const context = await browser.newContext({ viewport: { width: 320, height: 568 } });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.route('**/api/v1/auth/session', (route) =>
      route.fulfill({
        json: {
          authenticated: true,
          provider: 'anonymous',
          profileId: '00000000-0000-4000-8000-000000000001',
          csrf: 'synthetic-token-for-browser-testing-only',
          workosEnabled: true,
          loginUrl: '/api/v1/auth/login',
        },
      }),
    );
    await page.route('**/api/v1/auth/profiles*', (route) =>
      route.fulfill({
        json: {
          defaultProfileId: '00000000-0000-4000-8000-000000000001',
          maxProfiles: 12,
          profiles: [{ id: '00000000-0000-4000-8000-000000000001', adopted: false }],
        },
      }),
    );
    await page.route('**/api/v1/club*', (route) =>
      route.fulfill({
        json: {
          schemaVersion: '1.0',
          revision: 0,
          adopted: false,
        },
      }),
    );
    await page.route('**/api/v1/learning*', (route) =>
      route.fulfill({
        json: {
          schemaVersion: '1.0',
          revision: 0,
        },
      }),
    );

    await page.goto(`${origin}/?guest=1`, { waitUntil: 'domcontentloaded' });
    await page.locator('.field-panel[open][data-screen="adopt"]').waitFor({ state: 'visible' });

    const metrics = await page.evaluate(() => {
      const dlg = document.querySelector('.field-panel[open][data-screen="adopt"]');
      const body = dlg.querySelector('.panel-body');
      const adoptBtn = dlg.querySelector('[data-adopt]');
      const rect = (el) => {
        const b = el.getBoundingClientRect();
        return { top: b.top, bottom: b.bottom, left: b.left, right: b.right };
      };
      return {
        viewport: { top: 0, bottom: window.innerHeight, left: 0, right: window.innerWidth },
        dialog: rect(dlg),
        body: rect(body),
        adoptBtn: rect(adoptBtn),
      };
    });

    assertInside(metrics.dialog, metrics.viewport, 'Adoption dialog');
    assertInside(metrics.adoptBtn, metrics.body, 'Adopt primary CTA inside panel body');
    assertInside(metrics.adoptBtn, metrics.viewport, 'Adopt primary CTA inside viewport');

    // Selecting another starter updates the sticky CTA and keeps it visible
    await page.locator('[data-pick-starter="mochi"]').click();
    await page.waitForFunction(
      () => document.querySelector('[data-adopt]')?.textContent?.includes('Adopt Mochi') ||
        document.querySelector('[data-adopt]')?.textContent?.includes('adopt Mochi'),
    );
    const afterPick = await page.evaluate(() => {
      const dlg = document.querySelector('.field-panel[open][data-screen="adopt"]');
      const body = dlg.querySelector('.panel-body');
      const adoptBtn = dlg.querySelector('[data-adopt]');
      const rect = (el) => {
        const b = el.getBoundingClientRect();
        return { top: b.top, bottom: b.bottom, left: b.left, right: b.right };
      };
      return {
        viewport: { top: 0, bottom: window.innerHeight, left: 0, right: window.innerWidth },
        body: rect(body),
        adoptBtn: rect(adoptBtn),
      };
    });
    assertInside(afterPick.adoptBtn, afterPick.body, 'Updated Mochi CTA inside panel body');
    assertInside(afterPick.adoptBtn, afterPick.viewport, 'Updated Mochi CTA inside viewport');

    // Empty live region stays in the accessibility tree and missing-age submit focuses select above sticky footer
    const emptyAdoptStatusDisplay = await page.evaluate(
      () => getComputedStyle(document.querySelector('#adopt-age-status')).display,
    );
    assert.notEqual(
      emptyAdoptStatusDisplay,
      'none',
      '#adopt-age-status live region must not use display: none',
    );
    await page.locator('[data-adopt]').click();
    await page.waitForFunction(
      () => document.activeElement?.id === 'adopt-age-select' &&
        (document.querySelector('#adopt-age-status')?.textContent?.trim().length ?? 0) > 0,
    );
    const focusClearance = await page.evaluate(() => {
      const dlg = document.querySelector('.field-panel[open][data-screen="adopt"]');
      const body = dlg.querySelector('.panel-body').getBoundingClientRect();
      const select = dlg.querySelector('#adopt-age-select').getBoundingClientRect();
      const footer = dlg.querySelector('.result-buttons').getBoundingClientRect();
      return { bodyTop: body.top, selectTop: select.top, selectBottom: select.bottom, footerTop: footer.top };
    });
    assert.ok(
      focusClearance.selectTop >= focusClearance.bodyTop - 1 &&
        focusClearance.selectBottom <= focusClearance.footerTop + 1,
      `Focused #adopt-age-select (${Math.round(focusClearance.selectTop)}..${Math.round(focusClearance.selectBottom)}) must stay visible above sticky footer (${Math.round(focusClearance.footerTop)})`,
    );

    assert.deepEqual(errors, []);
    await context.close();
  }

  console.log('PASS: onboarding dialogs keep primary CTAs visible above the fold at 320x568');
} finally {
  await browser.close();
}
