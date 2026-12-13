import assert from 'node:assert/strict';
import test from 'node:test';
import { panels } from './panels.ts';
import type { ClubView } from './view.ts';

test('region map wraps non-current thumbnails in a follow-the-trail button', () => {
  const view = { area: { id: 'village' } } as ClubView;
  const html = panels.map!.body(view);

  assert.match(
    html,
    /<article class="region-entry here"><img class="region-thumbnail game-art"/,
    'current region thumbnail stays non-interactive',
  );
  assert.match(
    html,
    /<button type="button" class="region-thumbnail-button" data-route="meadow" aria-label="Follow the trail to Honeybell Meadow" title="Follow the trail to Honeybell Meadow"><img class="region-thumbnail game-art"/,
    'other region thumbnails trigger Follow the trail via data-route',
  );
});
