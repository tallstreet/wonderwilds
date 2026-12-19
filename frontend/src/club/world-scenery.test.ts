import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { CLUB } from './content.ts';
import {
  CROWNED_FORMS,
  PROP_SPRITES,
  SHORTCUT_SPRITES,
  resolveCompanionForm,
  shortcutTextureKey,
} from './world-scenery.ts';

const ASSETS_DIR = path.resolve(import.meta.dirname, '../../public/assets/club');
const STAGES = CLUB.stages.map((stage) => stage.name);

test('resolveCompanionForm prefers explicit equipped form and falls back to stage rank', () => {
  assert.equal(resolveCompanionForm('Rookie', '', STAGES), 'rookie');
  assert.equal(resolveCompanionForm('Scout', '', STAGES), 'scout');
  assert.equal(resolveCompanionForm('Guardian', '', STAGES), 'guardian');
  assert.equal(resolveCompanionForm('Guardian', 'rookie', STAGES), 'rookie');
  assert.equal(resolveCompanionForm('Rookie', 'keepsake', STAGES), 'keepsake');
  assert.equal(resolveCompanionForm('Scout', 'guardian', STAGES), 'guardian');
});

test('shortcutTextureKey maps bundled vine, frost, sandstone, wind, and runes shortcut artwork', () => {
  assert.equal(shortcutTextureKey('shortcut-vines', false), 'shortcut-vines');
  assert.equal(shortcutTextureKey('shortcut-vines', true), 'shortcut-vines-open');
  assert.equal(shortcutTextureKey('shortcut-frost', false), 'shortcut-frost');
  assert.equal(shortcutTextureKey('shortcut-frost', true), 'shortcut-frost-open');
  assert.equal(shortcutTextureKey('shortcut-sandstone', false), 'shortcut-sandstone');
  assert.equal(shortcutTextureKey('shortcut-sandstone', true), 'shortcut-sandstone-open');
  assert.equal(shortcutTextureKey('shortcut-wind', false), 'shortcut-wind');
  assert.equal(shortcutTextureKey('shortcut-wind', true), 'shortcut-wind-open');
  assert.equal(shortcutTextureKey('shortcut-runes', false), 'shortcut-runes');
  assert.equal(shortcutTextureKey('shortcut-runes', true), 'shortcut-runes-open');
  assert.equal(shortcutTextureKey('shortcut-mist', false), null);
});

test('bundled crowned companion sprites, Bloom unicorn, Dewleaf, prop, and shortcut PNGs exist', () => {
  for (const filename of [
    'sprite-bloom.png',
    'harvest-dewleaf.png',
    'harvest-dewleaf-picked.png',
    'item-dewleaf.png',
  ]) {
    assert.ok(fs.existsSync(path.join(ASSETS_DIR, filename)), `missing ${filename}`);
  }

  const stems = new Set(Object.values(CLUB.companions).map((c) => c.art || c.id));
  for (const stem of stems) {
    for (const form of CROWNED_FORMS) {
      for (const suffix of ['', '-side', '-back']) {
        const filename = `sprite-${stem}-${form}${suffix}.png`;
        assert.ok(fs.existsSync(path.join(ASSETS_DIR, filename)), `missing ${filename}`);
      }
    }
  }

  for (const kind of SHORTCUT_SPRITES) {
    assert.ok(fs.existsSync(path.join(ASSETS_DIR, `${kind}.png`)), `missing ${kind}.png`);
    assert.ok(fs.existsSync(path.join(ASSETS_DIR, `${kind}-open.png`)), `missing ${kind}-open.png`);
  }

  for (const kind of PROP_SPRITES) {
    assert.ok(fs.existsSync(path.join(ASSETS_DIR, `${kind}.png`)), `missing ${kind}.png`);
  }
});
