import assert from 'node:assert/strict';
import test from 'node:test';
import { icon } from './ui-art.ts';

test('signout icon renders a dedicated glyph instead of falling back to paw', () => {
  const signout = icon('signout');
  assert.notEqual(signout, icon('paw'));
  assert.match(signout, /<svg class="icon "[^>]*aria-hidden="true"/);
});
