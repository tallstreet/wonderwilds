import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { chromium } from 'playwright';
import { campaignUrl } from './campaign-ui.mjs';
const definition=JSON.parse(await readFile(new URL('../../content/campaign/runtime.v1.json',import.meta.url)));
const plans=JSON.parse(await readFile(new URL('../../content/campaign/chapter-play.v1.json',import.meta.url))).chapters;
const origin=process.env.WW_DEMO_TEST_URL ?? 'http://127.0.0.1:5180';
const browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH});
const page=await browser.newPage({viewport:{width:1100,height:900},reducedMotion:'reduce'});
const errors=[]; page.on('pageerror',error=>errors.push(error.message));
try {
  const bootstrap=await (await page.request.get(origin+'/__demo/bootstrap')).json();
  const headers={'X-Wonderwilds-Profile':bootstrap.profileId,'X-CSRF-Token':bootstrap.csrf,Origin:origin};
  const get=async(path='campaign')=>(await page.request.get(origin+'/api/v1/'+path,{headers})).json();
  const send=async(path,revision,payload)=>{
    const response=await page.request.post(origin+'/api/v1/'+path+'/commands',{headers,data:{schemaVersion:'1.0',commandId:crypto.randomUUID(),expectedRevision:revision,payload}});
    assert.equal(response.status(),200,await response.text()); return response.json();
  };
  const command=async payload=>send('campaign',(await get()).revision,payload);
  const action=async id=>{
    const state=await get(); const a=state.campaign.legal_actions.find(a=>a.id===id); assert.ok(a,`Legal ${id} at ${state.campaign.state.location}`);
    if (a.learning) {
      const begun=await send('mission-learning',(await get('mission-learning')).revision,{type:'begin_campaign_step',actionId:id,campaignRevision:state.revision});
      await send('mission-learning',begun.revision,{type:'finish_together',encounterId:begun.activeActivity.id,variantId:begun.activeActivity.variantId});
      assert.ok((await get()).campaign.state.flags.includes(id+'_done')||(await get()).campaign.state.flags.includes(id),id+' learning commits story');
    } else await command({type:'action',action_id:id});
  };
  const travel=async target=>{
    let state=await get(); const start=state.campaign.state.location;
    const queue=[[start,[]]], seen=new Set(); let path;
    while(queue.length){const [at,steps]=queue.shift(); if(at===target){path=steps;break;} if(seen.has(at))continue; seen.add(at); for(const r of definition.locations.find(l=>l.id===at).routes)queue.push([r.to,[...steps,r.to]]);}
    assert.ok(path, target);
    for(const location_id of path){assert.ok(state.campaign.travel.includes(location_id),'Every adjacent path is open');state=await command({type:'travel',location_id});}
  };
  const reload=async()=>{await page.goto(campaignUrl(origin));await page.locator('#campaign-missions').waitFor();};
  const refresh=async()=>{await page.reload();await page.locator('#campaign-missions').waitFor();};
  const open=async id=>{
    const button=page.locator(`[data-campaign-command="${id}"]`);
    if(!await button.isVisible())await page.locator('.campaign-optional summary').click();
    await button.click();
  };
  const waitRevision=async rev=>page.waitForFunction(rev=>Number(document.querySelector('#game')?.getAttribute('data-campaign-revision'))>rev,rev);
  const uiMove=async movement=>{
    const revision=(await get()).revision;
    const written=page.waitForResponse(r=>r.url().endsWith('/campaign/commands')&&r.request().postDataJSON()?.payload?.movement===movement);
    await page.locator(`[data-campaign-move="${movement}"]`).click();
    assert.equal((await written).status(),200);await waitRevision(revision);
  };
  await send('mission-learning',(await get('mission-learning')).revision,{type:'set_age',age:8});
  await command({type:'adopt'});await command({type:'choose_starter',companion_id:'pip'});
  await reload();await page.locator('#campaign-map').click();
  assert.equal(await page.locator('[data-campaign-destination]').count(),definition.locations.length);
  const walk=page.waitForResponse(r=>r.url().endsWith('/campaign/commands')&&r.request().postDataJSON()?.payload?.type==='travel');
  await page.locator('[data-campaign-destination="flower_garden"]').click();assert.equal((await walk).status(),200);
  assert.ok(!(await get()).campaign.state.flags.includes('bridge_seal'),'Walking is not gated on the bridge mission');
  const setup={
    accord:['accord_evidence','accord_plan','vell_response_share'], beacon:['beacon_store','beacon_record'],
    current:['current_leaves','current_plan'],echo:['echo_tracks','echo_record'],tide:['tide_tracks','tide_record'],harvest:['harvest_ledger','harvest_record'],
  };
  const finishSetup={accord:['accord_lines','accord_central'],beacon:['beacon_fit'],current:['current_relieve','rowan_response_kind','pump_valves_first_inlet','pump_valves_second_bypass','pump_valves_third_landing','pump_valves_check'],echo:['echo_cradle','tower_chimes_first_one_ring','tower_chimes_second_two_rings','tower_chimes_third_three_rings','tower_chimes_check'],tide:['tide_overflow','tide_shelter'],harvest:['harvest_fit']};
  for(const key of ['accord','beacon','current','echo','tide','harvest']){
    console.log('Chapter',key);
    const plan=plans.find(p=>p.key===key);
    await travel(definition.actions.find(a=>a.id===plan.entry).location);
    for(const id of setup[key]) if(!(await get()).campaign.state.grants.includes('action:'+id)) await action(id);
    for(const find of plan.finds){
      await travel(find.location);await refresh();const id='explore_find_'+find.id,revision=(await get()).revision;
      const written=page.waitForResponse(r=>r.url().endsWith('/campaign/commands')&&r.request().postDataJSON()?.payload?.action_id===id);
      await open(id);assert.equal((await written).status(),200);await waitRevision(revision);
      assert.ok((await get()).campaign.state.flags.includes(id));assert.equal(await page.locator('#dialog').isVisible(),false,'Found things return to walking');
    }
    if(key==='harvest'){await travel('courier_pond');await action('harvest_gear_canal');}
    if(key==='beacon'){await travel('hidden_tide_garden');await action('beacon_lens_tunnel');}
    await travel(plan.home);await refresh();
    const beginStudy=async()=>{
      await open('explore_study_'+key);await page.locator('.campaign-purpose').waitFor();
      while(await page.getByRole('button',{name:'Next',exact:true}).count())await page.getByRole('button',{name:'Next',exact:true}).click();
      await page.getByRole('button',{name:'Practise together',exact:true}).click();await page.locator('.ww-mission-activity').waitFor();
    };
    await beginStudy();
    if(key==='accord'){
      await page.getByRole('button',{name:'Put this task aside',exact:true}).click();await page.locator('.ww-mission-activity').waitFor({state:'hidden'});
      assert.ok(!(await get()).campaign.state.flags.includes('explore_study_accord'),'Abandoning grants no completed task');
      await refresh();await beginStudy();
    }
    await page.getByRole('button',{name:/^(Let’s do it together|Finish activity)$/}).click();
    await page.locator('.ww-mission-activity').waitFor({state:'hidden'});
    assert.ok((await get()).campaign.state.flags.includes('explore_study_'+key),'Supported learning advances the project');
    for(const id of finishSetup[key])await action(id);
    await action(key+'_trial');await refresh();
    assert.equal(await page.locator('[data-campaign-move="focus"]').count(),0,'Local project replaces tactics');
    if(key==='accord'){
      await uiMove('share_adjust:meadow:add');await uiMove('pause');
      assert.equal((await get()).campaign.state.encounter,null);
      await travel('harbour_lookout');await action('beacon_store');await travel('observatory');await action('accord_trial');await refresh();
      assert.match(await page.locator('.reserve-count').innerText(),/5 \/ 6/,'Partial project survived changing missions');
      for(const m of ['share_adjust:meadow:add','share_adjust:orchard:add','share_adjust:orchard:add','share_adjust:cove:add','share_adjust:cove:add','share_return'])await uiMove(m);
    } else if(key==='beacon'){
      for(const m of ['beam_turn:first','beam_turn:second','beam_turn:second','beam_turn:second','beam_shutter'])await uiMove(m);
    } else if(key==='current'){
      for(const m of ['raft_rope','raft_move:north','raft_move:north','raft_move:east','raft_move:east','raft_board','raft_move:west','raft_move:west','raft_move:south','raft_move:south'])await uiMove(m);
    } else if(key==='echo'){
      for(const m of ['echo_ring:two','echo_ring:one','echo_ring:three','echo_shutter:east','echo_shutter:west'])await uiMove(m);
    } else if(key==='tide'){
      await uiMove('refuge_place:crab:pool');await page.locator('[data-project-piece="bird"]').click();await uiMove('refuge_place:bird:roof');await page.locator('[data-project-piece="otter"]').click();await uiMove('refuge_place:otter:bank');await uiMove('refuge_gate:closed');
    } else {
      await uiMove('mill_gear:left:small');await page.locator('[data-project-piece="large"]').click();await uiMove('mill_gear:right:large');await page.locator('[data-project-piece="berries"]').click();await uiMove('mill_sort:berries:pantry');await page.locator('[data-project-piece="wood"]').click();await uiMove('mill_sort:wood:workshop');await page.locator('[data-project-piece="leaves"]').click();await uiMove('mill_sort:leaves:refuge');
    }
    await page.screenshot({path:`/tmp/wonderwilds-${key}-project-desktop.png`,fullPage:true});
    await page.setViewportSize({width:390,height:844});await refresh();
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'Phone fits');
    await page.screenshot({path:`/tmp/wonderwilds-${key}-project-phone.png`,fullPage:true});
    await uiMove({accord:'share_send',beacon:'beam_send',current:'raft_land',echo:'echo_send',tide:'refuge_check',harvest:'mill_run'}[key]);
    assert.ok((await get()).campaign.state.flags.includes(key+'_seal'));
    await page.setViewportSize({width:1100,height:900});
  }
  assert.ok(!(await get()).campaign.state.flags.includes('bridge_seal'),'Later chapters completed without forced early missions');
  assert.deepEqual(errors,[]);
  console.log('All six later chapters: open travel, 12 walked discoveries, six real learning joins, abandoning practice, switching missions, saved projects and desktop/phone gameplay passed.');
} catch(error){await page.screenshot({path:'/tmp/wonderwilds-open-adventure-failure.png',fullPage:true});console.error((await page.locator('body').innerText()).slice(-5500));throw error;}
finally{await browser.close();}
