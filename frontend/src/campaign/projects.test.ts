import assert from 'node:assert/strict';
import test from 'node:test';
import { projectBoard } from './projects.ts';
const move = (label: string, movement: string, disabled = false) =>
  `<button data-move="${movement}" ${disabled ? 'disabled' : ''}>${label}</button>`;
test('construction needs matching pieces and both braces before crossing', () => {
  const empty = projectBoard('trial_bridge', [], 'long', move)!;
  assert.match(empty, /bridge_fit:middle:long/);
  assert.match(empty, /data-move="bridge_cross" disabled/);
  assert.doesNotMatch(empty, /garden_route/);
  const built = ['near', 'middle', 'far', 'brace_near', 'brace_far'].map(
    (part) => `project:trial_bridge:${part}`,
  );
  assert.match(
    projectBoard('trial_bridge', built, 'short', move)!,
    /data-move="bridge_cross" >Help/,
  );
});
test('garden gates follow the saved channel and mulch follows watering', () => {
  const empty = projectBoard('trial_bloom', [], 'short', move)!;
  assert.match(empty, /data-move="garden_water:north" disabled/);
  assert.match(empty, /data-move="garden_mulch:north" disabled/);
  assert.doesNotMatch(empty, /bridge_fit/);
  const wet = projectBoard(
    'trial_bloom',
    ['project:trial_bloom:north:beds', 'project:trial_bloom:watered:north'],
    'short',
    move,
  )!;
  assert.match(wet, /data-move="garden_mulch:north" >Spread/);
  assert.match(wet, /data-move="garden_check" disabled/);
  assert.equal(projectBoard('rowan_first_board', [], 'short', move), undefined);
});

test('each later chapter has a distinct interactive board', () => {
  for (const [id, label, control] of [
    ['echo', 'Watchtower signal', 'echo_ring'],
    ['harvest', 'Mill delivery sorter', 'mill_sort'],
    ['current', 'River raft route', 'raft_move'],
    ['tide', 'Beach refuge planner', 'refuge_place'],
    ['beacon', 'Lighthouse mirror alignment', 'beam_turn'],
    ['accord', 'Shared moonlight network', 'share_adjust'],
  ]) {
    const html = projectBoard(`trial_${id}`, [], 'short', move)!;
    assert.ok(html.includes(`aria-label="${label}"`));
    assert.ok(html.includes(control!));
    assert.ok(!html.includes('data-move="focus"'));
  }
});
test('raft position and moonlight allocation reflect saved state', () => {
  const raft = projectBoard(
    'trial_current',
    ['project:trial_current:x:2', 'project:trial_current:y:0', 'project:trial_current:rope'],
    'short',
    move,
  )!;
  assert.match(raft, /column 3, row 1/);
  assert.match(raft, /data-move="raft_board" >Welcome/);
  const share = projectBoard(
    'trial_accord',
    [
      'project:trial_accord:meadow:3',
      'project:trial_accord:orchard:2',
      'project:trial_accord:cove:1',
    ],
    'short',
    move,
  )!;
  assert.match(share, /Reserve remaining: <strong>0 \/ 6/);
  assert.match(share, /data-move="share_send" disabled/);
});
