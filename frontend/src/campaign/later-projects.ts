type Move = (label: string, movement: string, disabled?: boolean) => string;
export function laterProject(id: string, flags: string[], selected: string, move: Move) {
  const has = (part: string) => flags.includes(`project:${id}:${part}`);
  const value = (part: string, fallback = 0) => {
    const prefix = `project:${id}:${part}:`;
    const raw = flags.find((flag) => flag.startsWith(prefix))?.slice(prefix.length);
    return raw !== undefined && /^\d+$/.test(raw) ? Number(raw) : fallback;
  };
  const tray = (items: string[], active: string) =>
    `<div class="campaign-piece-tray">${items.map((item) => `<button data-project-piece="${item}" aria-pressed="${active === item}">${item}</button>`).join('')}</div>`;
  const board = (label: string, body: string) =>
    `<section class="campaign-project" aria-label="${label}">${body}</section>`;
  if (id === 'trial_echo') {
    const step = value('signal');
    return board(
      'Watchtower signal',
      `<p>Orla’s rubbing shows <strong>two rings → one ring → three rings</strong>. Ring the chimes in that order, open both shutters, then send the warning.</p><ol class="signal-pattern">${['● ●', '●', '● ● ●'].map((rings, i) => `<li class="${i < step ? 'project-done' : ''}">${rings}<span>${i < step ? 'Sent ✓' : i === step ? 'Next' : 'Waiting'}</span></li>`).join('')}</ol><div class="campaign-actions">${['one', 'two', 'three'].map((n) => move(`Ring ${n}`, `echo_ring:${n}`, step === 3)).join('')}</div><div class="project-pair">${['east', 'west'].map((side) => `<article><h3>${side} shutter</h3><div class="shutter ${has(side) ? 'open' : ''}" aria-hidden="true"></div>${move(has(side) ? 'Shutter open ✓' : 'Open shutter', `echo_shutter:${side}`, step < 3 || has(side))}</article>`).join('')}</div><div class="campaign-actions">${move('Send Orla’s warning', 'echo_send', step < 3 || !has('east') || !has('west'))}</div>`,
    );
  }
  if (id === 'trial_harvest') {
    const gear = ['small', 'large'].includes(selected) ? selected : 'small';
    const cargo = ['berries', 'wood', 'leaves'].includes(selected) ? selected : 'berries';
    return board(
      'Mill delivery sorter',
      `<p>Fit the <strong>small gear on the left</strong> and the <strong>large gear on the right</strong>. Then select each supply and send it to the neighbour who needs it.</p>${tray(['small', 'large'], gear)}<div class="mill-gears">${['left', 'right'].map((side) => move(has(side) ? `${side} gear fitted ✓` : `Fit ${gear} gear on ${side}`, `mill_gear:${side}:${gear}`, has(side))).join('')}</div><h3>Delivery belt</h3>${tray(['berries', 'wood', 'leaves'], cargo)}<p>Pantry needs food. Workshop needs wood. Refuge needs leaf bedding.</p><div class="project-three">${['pantry', 'workshop', 'refuge'].map((place) => `<article><h3>${place}</h3>${move(`Send ${cargo} here`, `mill_sort:${cargo}:${place}`, !has('left') || !has('right') || has(cargo))}</article>`).join('')}</div><p>Delivered: ${['berries', 'wood', 'leaves'].filter(has).join(', ') || 'none yet'}</p><div class="campaign-actions">${move('Start Cleo’s deliveries', 'mill_run', !['left', 'right', 'berries', 'wood', 'leaves'].every(has))}</div>`,
    );
  }
  if (id === 'trial_current') {
    const x = value('x'),
      y = value('y', 2),
      passenger = has('passenger');
    return board(
      'River raft route',
      `<p>Patter has marked a shallow route. Tie the rope, steer around the central rocks, collect the waiting traveller at the far landing, and return home.</p><div class="raft-grid" role="img" aria-label="Raft at column ${x + 1}, row ${y + 1}. Home bottom left, traveller top right, rocks in the centre.">${Array.from(
        { length: 9 },
        (_, i) => {
          const cx = i % 3,
            cy = Math.floor(i / 3);
          return `<div class="raft-cell ${cx === 1 && cy === 1 ? 'rocks' : ''}">${cx === x && cy === y ? '⛵' : cx === 2 && cy === 0 ? (passenger ? 'Far landing' : 'Traveller') : cx === 0 && cy === 2 ? 'Home' : cx === 1 && cy === 1 ? 'Rocks' : '≈'}</div>`;
        },
      ).join(
        '',
      )}</div><p>${passenger ? 'Traveller aboard. Return to Home.' : 'Traveller waiting at the far landing.'}</p><div class="campaign-actions">${move(has('rope') ? 'Rope secured ✓' : 'Tie the rescue rope', 'raft_rope', has('rope'))}</div><div class="raft-controls">${[
        ['north', 0, -1],
        ['west', -1, 0],
        ['east', 1, 0],
        ['south', 0, 1],
      ]
        .map(([dir, dx, dy]) => {
          const nx = x + Number(dx),
            ny = y + Number(dy);
          return move(
            `Steer ${dir}`,
            `raft_move:${dir}`,
            !has('rope') || nx < 0 || nx > 2 || ny < 0 || ny > 2 || (nx === 1 && ny === 1),
          );
        })
        .join(
          '',
        )}</div><div class="campaign-actions">${move('Welcome the traveller aboard', 'raft_board', passenger || x !== 2 || y !== 0)}${move('Help the traveller ashore', 'raft_land', !passenger || x !== 0 || y !== 2)}</div>`,
    );
  }
  if (id === 'trial_tide') {
    const animal = ['crab', 'bird', 'otter'].includes(selected) ? selected : 'crab';
    const habitats = ['pool', 'roof', 'bank'];
    return board(
      'Beach refuge planner',
      `<p>Choose safe homes before the tide rises. <strong>Crab needs a rock pool, bird needs a raised roof, and otter needs a dry bank.</strong> You can move them again before checking.</p>${tray(['crab', 'bird', 'otter'], animal)}<div class="project-three">${habitats.map((habitat, i) => `<article class="habitat"><h3>${['Rock pool', 'Reed roof', 'Dry bank'][i]}</h3><p>${['crab', 'bird', 'otter'].filter((a) => value(a, 9) === i).join(' · ') || 'Empty'}</p>${move(`Place ${animal} here`, `refuge_place:${animal}:${habitat}`)}</article>`).join('')}</div><p>Tide gate: <strong>${value('gate') === 1 ? 'closed — shelters protected' : 'open — tide can enter'}</strong></p><div class="campaign-actions">${move('Close the tide gate', 'refuge_gate:closed', value('gate') === 1)}${move('Open the tide gate', 'refuge_gate:open', value('gate') === 0)}${move('Test the refuge with Marina', 'refuge_check')}</div>`,
    );
  }
  if (id === 'trial_beacon') {
    const directions = ['↑', '→', '↓', '←'],
      aligned = value('first') === 1 && value('second') === 3;
    return board(
      'Lighthouse mirror alignment',
      `<p>Sail’s chart shows the first mirror pointing <strong>right →</strong> and the second pointing <strong>left ←</strong>. Turn them to connect the lamp to the Observatory, then open the shutter.</p><div class="beam-line ${aligned ? 'aligned' : ''}"><span>Lamp ☀</span>${['first', 'second'].map((mirror) => `<div class="mirror"><strong>${mirror} mirror</strong><span aria-label="Direction ${['up', 'right', 'down', 'left'][value(mirror) % 4]}">${directions[value(mirror) % 4]}</span>${move('Turn a quarter turn', `beam_turn:${mirror}`)}</div>`).join('')}<span>Observatory</span></div><p>${aligned ? 'The beam reaches the Observatory.' : 'The beam misses the next reflector. Compare the arrows with Sail’s chart.'}</p><div class="campaign-actions">${move(has('open') ? 'Shutter open ✓' : 'Open the lighthouse shutter', 'beam_shutter', has('open'))}${move('Send the guiding beam', 'beam_send', !aligned || !has('open'))}</div>`,
    );
  }
  if (id === 'trial_accord') {
    const regions = ['meadow', 'orchard', 'cove'],
      sum = regions.reduce((n, r) => n + value(r), 0);
    return board(
      'Shared moonlight network',
      `<p>Vell has six units in the reserve. Share them so <strong>each region receives two</strong>. You can take a unit back and try another arrangement.</p><p class="reserve-count">Reserve remaining: <strong>${6 - sum} / 6</strong></p><div class="project-three">${regions.map((region) => `<article><h3>${region}</h3><meter min="0" max="6" value="${value(region)}" aria-label="${region} allocation"></meter><p>${value(region)} units · needs 2</p><div class="campaign-actions">${move('Add one', `share_adjust:${region}:add`, sum >= 6)}${move('Take one back', `share_adjust:${region}:remove`, value(region) === 0)}</div></article>`).join('')}</div><div class="campaign-actions">${move(has('return') ? 'Return line open ✓' : 'Open the return line', 'share_return', has('return'))}${move('Share the reserve with Vell', 'share_send', !has('return') || !regions.every((r) => value(r) === 2))}</div>`,
    );
  }
  return undefined;
}
