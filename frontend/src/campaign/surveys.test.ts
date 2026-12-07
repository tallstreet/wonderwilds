import assert from 'node:assert/strict';
import test from 'node:test';
import type { CampaignAction } from '../../../contracts/generated/contracts.ts';
import { publishedSurvey, surveyJournal } from './surveys.ts';

const action = (data: Partial<CampaignAction>) => data as CampaignAction;

test('survey journal projects saved clues, attempted route and only server-legal controls', () => {
  const [bridge, picnic, garden] = surveyJournal(
    [
      'bridge_complete',
      'survey:bridge:second',
      'puzzle:survey_bridge:first:Low bank',
      'puzzle:survey_bridge:blocked',
    ],
    [action({ id: 'survey:bridge:first', kind: 'observe' }), action({ id: 'welcome_meet' })],
  );
  assert.equal(bridge!.available, true);
  assert.deepEqual(bridge!.notes, [null, 'The lantern bend has a loose railing.']);
  assert.deepEqual(
    bridge!.visits.map((visit) => visit.id),
    ['survey:bridge:first'],
  );
  assert.equal(bridge!.selected, 'Low bank');
  assert.equal(bridge!.blocked, true);
  assert.equal(bridge!.check, undefined);
  assert.equal(bridge!.report, undefined);
  assert.equal(picnic!.available, false);
  assert.equal(garden!.available, false);
});

test('publishing a report remains complete away from the site and unlocks the next survey', () => {
  const [bridge, picnic, garden] = surveyJournal(
    [
      'bridge_complete',
      'survey:bridge:reported',
      'survey:picnic:reported',
      'bloom_complete',
      'puzzle:survey_garden:solved',
    ],
    [action({ id: 'survey:garden:report' })],
  );
  assert.equal(bridge!.complete, true);
  assert.deepEqual(bridge!.visits, []);
  assert.equal(picnic!.available, true);
  assert.equal(garden!.available, true);
  assert.equal(garden!.solved, true);
  assert.equal(garden!.report?.id, 'survey:garden:report');
});

test('a published map renders its saved route, both clues and reward without controls', () => {
  const [bridge, picnic] = surveyJournal(
    [
      'bridge_complete',
      'survey:bridge:first',
      'survey:bridge:second',
      'puzzle:survey_bridge:first:Stone steps',
      'puzzle:survey_bridge:solved',
      'survey:bridge:reported',
    ],
    [],
  );
  const html = publishedSurvey(bridge!, (text) => text);
  assert.ok(html);
  assert.match(html, /Mapped route:<\/strong> Stone steps/);
  assert.match(html, /The low bank floods after rain\./);
  assert.match(html, /The lantern bend has a loose railing\./);
  assert.match(html, /You earned a berry\./);
  assert.doesNotMatch(html, /<button|Publish this trail map/);
  assert.equal(
    publishedSurvey(picnic!, (text) => text),
    undefined,
  );
});
