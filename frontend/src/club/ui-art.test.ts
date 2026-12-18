import assert from 'node:assert/strict';
import test from 'node:test';
import { icon, patchIcon } from './ui-art.ts';

test('signout icon renders a dedicated glyph instead of falling back to paw', () => {
  const signout = icon('signout');
  assert.notEqual(signout, icon('paw'));
  assert.match(signout, /<svg class="icon "[^>]*aria-hidden="true"/);
});

test('garden-potion patch renders its dedicated tree and sparkle emblem', () => {
  const patch = patchIcon('garden-potion', true);
  assert.match(patch, /#62bf82/);
  assert.match(patch, /#ffd45c/);
});

test('multi-chapter saga patches render their dedicated saga palettes and emblems', () => {
  assert.match(patchIcon('compass-reunited', true), /#3b73b0/);
  assert.match(patchIcon('root-song-finale', true), /#4aa16c/);
  assert.match(patchIcon('clockmaker-finale', true), /#c97e38/);
  assert.match(patchIcon('guardian-crown', true), /#9953b8/);
});
