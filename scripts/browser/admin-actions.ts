import fs from 'node:fs/promises';
import http from 'node:http';
import path from 'node:path';
import assert from 'node:assert/strict';
import {chromium, expect} from '@playwright/test';
import {adminBundle, adminShell, serveStatic, staticMounts, waitForApp} from './bundle.ts';
const bundle = adminBundle();
const artifacts = path.join(import.meta.dirname, 'artifacts/admin-actions');
const html = adminShell(bundle);
async function fixture(options = {}) {
  const state = {requests: [], rows: {}, unexpected: [], hold: null, afterHold: null, fail: null, failNetwork: null, releases: [], completed: [], itemReplies: {},
    config: {_TYPE:'global_config',version:'proof',ann_title:'server title',ann_url:'https://example.invalid/notice',medical_price:7777,egg_price:3210},
    ...options};
  const server = http.createServer(async (req, res) => {
    try {
      const url = new URL(req.url, 'http://localhost');
      if (req.method === 'POST' && url.pathname === '/plugin.php') {
        let body = ''; for await (const part of req) body += part;
        const payload = JSON.parse(body); state.requests.push(payload);
        // 「服务器没答上来」：回一页非信封的正文（同步指示灯判丢的依据是
        // 正文解析不出信封，见 api.rs 的 not_envelope）。`'*'` 让这一段里的
        // 每条请求都坏——只看单条的话，同一页并发的另一条请求到达服务器就
        // 把红掐回绿了。不用 res.destroy()：连接被重置且没有响应时 Chromium
        // 会自己重发 POST，观测到的请求数就不止 wasm 发出去的那些了。
        if (state.failNetwork === '*' || state.failNetwork === payload.action) {
          // 正文不能以 `<` 开头：那会被当成 Discuz 的登录提示页（session_lost）。
          res.writeHead(503, {'Content-Type':'text/plain; charset=utf-8'});
          res.end('service unavailable');
          return;
        }
        const [operation, entity] = payload.action.split('::');
        if (state.hold === payload.action || (typeof state.hold === 'function' && state.hold(payload))) await new Promise(resolve => state.releases.push(resolve));
        let result;
        if (state.fail === payload.action) result = {success:false,reason:'proof rejected save'};
        else if (payload.action === 'list::global_config') {
          result = state.failInitialConfig && state.requests.filter(p=>p.action==='list::global_config').length===1
            ? {success:false,reason:'initial config unavailable'} : {success:true,data:[state.config]};
        } else if (payload.action === 'set::global_config') {
          state.config = {...JSON.parse(payload.data),_TYPE:'global_config'};
          state.config.ann_title = state.config.ann_title.trim();
          result = {success:true,data:[state.config]};
        }
        else if (payload.action === 'get_wild_pokemons_for_map') {
          // 打开已保存地图的编辑器会拉一次野怪列表；夹具统一回空表。
          result = {success:true,data:[]};
        }
        else {
          const rows = state.rows[entity] ||= [];
          if (operation === 'count') result = {success:true,data:[{count:rows.length}]};
          else if (operation === 'list' || operation === 'filter') result = {success:true,data:entity === 'item_info' && state.itemReplies[payload.uid] ? state.itemReplies[payload.uid] : payload.uid ? rows.filter(row=>row.owner===Number(payload.uid)) : rows};
          else if (operation === 'insert') {
            const row = {...JSON.parse(payload.data), id:rows.length+1, _TYPE:entity}; rows.push(row);
            result = {success:true,data:[row]};
          } else if (operation === 'set') {
            const row = {...JSON.parse(payload.data),_TYPE:entity};
            const index = rows.findIndex(item=>item.id===row.id);assert.notEqual(index,-1);rows[index]=row;
            result = {success:true,data:[row]};
          }
          else throw new Error(`Unexpected action ${payload.action}`);
        }
        if (state.afterHold?.(payload)) await new Promise(resolve => state.releases.push(resolve));
        state.completed.push(payload);
        res.writeHead(200, {'Content-Type':'application/json; charset=utf-8'}); res.end(JSON.stringify(result));
      } else if (await serveStatic(req, res, url, staticMounts(bundle))) {
        // Static bundle assets are served by bundle.ts.
      } else if (url.pathname === '/plugin.php') { res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'});res.end(html); }
      else {res.writeHead(404);res.end();}
    } catch (error) {state.unexpected.push(String(error));res.writeHead(500);res.end(String(error));}
  });
  await new Promise(resolve => server.listen(0,'127.0.0.1',resolve));
  return {state,url:`http://127.0.0.1:${server.address().port}/plugin.php?id=pokemon:pokemon&index=admin`,close:async()=>{state.releases.splice(0).forEach(resolve=>resolve());server.closeAllConnections();await new Promise(resolve=>server.close(resolve));}};
}
// `viewport` only sizes the window; every other key is fixture state (see `fixture`).
async function run(name, action, {viewport = {width:1440,height:1000}, ...options} = {}) {
  if (process.env.ADMIN_CASE_FILTER && !new RegExp(process.env.ADMIN_CASE_FILTER).test(name)) return;
  await fs.mkdir(artifacts,{recursive:true});
  const app = await fixture(options); const browser = await chromium.launch({headless:true});
  const context = await browser.newContext({viewport});
  context.setDefaultTimeout(10000);context.setDefaultNavigationTimeout(20000);
  await context.tracing.start({screenshots:true,snapshots:true});
  const page = await context.newPage();const errors=[];page.on('pageerror',error=>errors.push(error.message));
  try {
    await page.goto(app.url);
    await waitForApp(page, bundle);
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await action(page,app.state);
    assert.deepEqual(errors,[],'No unhandled browser errors');
    assert.deepEqual(app.state.unexpected,[],'All API requests match the fixture contract');
    console.log(`PASS ${name}`);
  } finally {
    await page.screenshot({path:path.join(artifacts,`${name}.png`),fullPage:true}).catch(()=>{});
    await fs.writeFile(path.join(artifacts,`${name}.json`),JSON.stringify({errors,unexpected:app.state.unexpected,requests:app.state.requests},null,2));
    await context.tracing.stop({path:path.join(artifacts,`${name}.zip`)}).catch(()=>{});
    await browser.close();await app.close();
  }
}
// 弹窗自己的入场过渡（宿主 admin-chrome 驱动）走完：注入的 rotateX 之类的
// 常驻变换/动画不算，只等 transition。位置前提要在弹窗停稳之后量。
async function settleModalEnter(page) {
  await page.evaluate(()=>new Promise(resolve=>{
    const panel=[...document.querySelectorAll('.hk-modal-content')].pop();
    if(!panel) return resolve();
    requestAnimationFrame(()=>requestAnimationFrame(function tick(){
      if(panel.getAnimations().some(animation=>animation.transitionProperty)) requestAnimationFrame(tick);
      else resolve();
    }));
  }));
}
async function openCreate(page, nav, create) {
  await page.getByRole('button',{name:nav,exact:true}).click();
  await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
  await page.getByRole('button',{name:create,exact:true}).click();
  await expect(page.getByRole('button',{name:'创建记录',exact:true})).toBeVisible();
}
function seedUsers(state) {
  state.rows.user_info=[1,2].map(id=>({_TYPE:'user_info',id,name:`Trainer${id}`,win_count:0,lose_count:0,money:50,experience:0,pokemon_list:[],item_list:[id*100]}));
  state.rows.item_type=[{_TYPE:'item_type',id:1,name:'Potion',img_name:'',description:'',is_selling:false,price:0,tag:'drug',limits:{min_level:0,kind_require:null},effects:{}}];
  state.rows.item_info=[1,2].map(owner=>({_TYPE:'item_info',id:owner*100,owner,type_id:1,count:5}));
}
async function openUser(page, uid) {
  await page.locator('tbody tr').filter({hasText:`Trainer${uid}`}).click();
  await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
  await expect(page.locator('.admin-table--user-item-info tbody tr')).toHaveCount(1);
}
(async()=>{
  await run('config-initial-failure-blocks-default-save-and-can-retry',async(page,state)=>{
    const title=page.getByPlaceholder('输入公告标题',{exact:true});
    await expect(page.locator('.admin-toast--error')).toContainText('initial config unavailable');
    await expect(title).toBeDisabled();
    await expect(page.getByRole('button',{name:'保存配置',exact:true})).toBeDisabled();
    await page.getByRole('button',{name:'道具数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await page.getByRole('button',{name:'全局配置',exact:true}).click();
    assert.equal(state.requests.filter(p=>p.action==='set::global_config').length,0);
    await page.getByRole('button',{name:'重新读取配置',exact:true}).click();
    await expect(title).toHaveValue('server title');
    await expect(title).toBeEnabled();
    await title.fill('changed title');
    await page.getByRole('button',{name:'保存配置',exact:true}).click();
    await expect(page.locator('.admin-toast--success')).toContainText('全局配置已保存');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    const saved=JSON.parse(state.requests.find(p=>p.action==='set::global_config').data);
    assert.equal(saved.medical_price,7777);assert.equal(saved.egg_price,3210);
    assert.equal(saved.ann_url,'https://example.invalid/notice');assert.equal(saved.ann_title,'changed title');
    assert.equal(state.requests.filter(p=>p.action==='list::global_config').length,2);
  },{failInitialConfig:true});
  await run('config-rejected-save-retains-draft-for-retry',async(page,state)=>{
    const title=page.getByPlaceholder('输入公告标题',{exact:true});
    await expect(title).toHaveValue('server title');
    await title.fill('keep this draft');
    state.fail='set::global_config';
    await page.getByRole('button',{name:'保存配置',exact:true}).click();
    await expect(page.locator('.admin-toast--error')).toContainText('proof rejected save');
    await expect(title).toHaveValue('keep this draft');await expect(title).toBeEnabled();
    assert.equal(state.config.ann_title,'server title');
    state.fail=null;
    await page.getByRole('button',{name:'保存配置',exact:true}).click();
    await expect(page.locator('.admin-toast--success')).toContainText('全局配置已保存');
    assert.equal(state.config.ann_title,'keep this draft');
    assert.equal(state.requests.filter(p=>p.action==='set::global_config').length,2);
  });
  await run('config-pending-save-blocks-edits-and-repeat-submission',async(page,state)=>{
    const title=page.getByPlaceholder('输入公告标题',{exact:true});
    await expect(title).toHaveValue('server title');
    await title.fill('  canonical title  ');
    state.hold='set::global_config';
    // 连点的意义是「只发一次」，前提是按钮已启用：fill 之后按钮要等一帧重渲染才从
    // disabled 变回来，慢机器上同一 tick 的 evaluate 会点到禁用态（celestia-island/tairitsu#187）。
    const save=page.getByRole('button',{name:'保存配置',exact:true});await expect(save).toBeEnabled();
    await save.evaluate(button=>{button.click();button.click();button.click();});
    await expect.poll(()=>state.releases.length).toBe(1);
    await expect(title).toBeDisabled();
    await title.focus();await page.keyboard.type('late edit');
    await expect(title).toHaveValue('  canonical title  ');
    assert.equal(state.requests.filter(p=>p.action==='set::global_config').length,1);
    state.hold=null;state.releases.splice(0).forEach(resolve=>resolve());
    await expect(title).toHaveValue('canonical title');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.getByRole('button',{name:'保存配置',exact:true})).toBeDisabled();
    assert.equal(state.requests.filter(p=>p.action==='list::global_config').length,1);
  });
  await run('map-position-fields-round-trip',async(page,state)=>{
    state.rows.map_info=[{_TYPE:'map_info',id:1,name:'常磐森林',area_type:'f',is_enabled:true,min_level:3,max_level:8,min_quality:0,mode:'wild',experience:35,experience_increase_times:0,boss_config:'0',region:'关都',pos_x:50,pos_y:50,wild_pokemons:[]}];
    await page.getByRole('button',{name:'地图设定',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    const posX=page.locator('#hkf-mp-pos-x'),posY=page.locator('#hkf-mp-pos-y');
    await page.locator('tbody tr').filter({hasText:'常磐森林'}).click();
    // 新坐标输入框默认落在地图中心。
    await expect(posX).toHaveValue('50');
    await expect(posY).toHaveValue('50');
    await posX.fill('12');await posY.fill('88');
    await page.getByRole('button',{name:'保存修改',exact:true}).click();
    await expect.poll(()=>state.rows.map_info[0].pos_x).toBe(12);
    assert.equal(state.rows.map_info[0].pos_y,88);
    // 保存回调把服务端返回的行直接写回列表状态（不重新拉取），弹窗关掉后即可重开。
    await expect(page.locator('.hk-modal-content')).toHaveCount(0);
    // 重开编辑器：坐标从保存后的行回读。
    await page.locator('tbody tr').filter({hasText:'常磐森林'}).click();
    await expect(posX).toHaveValue('12');
    await expect(posY).toHaveValue('88');
  });
  await run('map-save-busy',async(page,state)=>{
    await openCreate(page,'地图设定','新增地图');
    await page.getByPlaceholder('地图名称',{exact:true}).fill('proof map');
    await page.getByRole('button',{name:'创建记录',exact:true}).click();
    await expect.poll(()=>state.rows.map_info?.length).toBe(1);
    await expect(page.locator('.admin-toast--success')).toContainText('已新增地图');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.getByRole('button',{name:'用户数据',exact:true})).toBeEnabled();
  });
  await run('evolution-save-busy',async(page,state)=>{
    state.rows.evolution_info=[{_TYPE:'evolution_info',id:1,source_id:25,target_id:26,source_name:'Pikachu',target_name:'Raichu',condition:{min_level:20},priority:1}];
    await page.getByRole('button',{name:'进化路线',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await page.locator('tbody tr').filter({hasText:'Pikachu'}).click();
    await page.getByRole('button',{name:'保存修改',exact:true}).click();
    await expect(page.locator('.admin-toast--success')).toContainText('已更新');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.getByRole('button',{name:'用户数据',exact:true})).toBeEnabled();
  });
  await run('skill-save-busy',async(page,state)=>{
    await openCreate(page,'技能数据','新增技能');
    await page.getByPlaceholder('技能名称',{exact:true}).fill('proof skill');
    await page.getByRole('button',{name:'创建记录',exact:true}).click();
    await expect.poll(()=>state.rows.skill_type?.length).toBe(1);
    await expect(page.locator('.admin-toast--success')).toContainText('已创建');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.getByRole('button',{name:'用户数据',exact:true})).toBeEnabled();
  });
  await run('item-double-create',async(page,state)=>{
    await openCreate(page,'道具数据','新增道具');
    await page.getByPlaceholder('道具名称',{exact:true}).fill('proof item');
    state.hold='insert::item_type';
    const create=page.getByRole('button',{name:'创建记录',exact:true});await expect(create).toBeEnabled();
    await create.evaluate(button=>{button.click();button.click();button.click();});
    await expect.poll(()=>state.requests.filter(p=>p.action==='insert::item_type').length).toBeGreaterThan(0);
    await page.waitForTimeout(100);
    assert.equal(state.requests.filter(p=>p.action==='insert::item_type').length,1,'One click burst creates one request');
    await expect(page.getByRole('button',{name:'用户数据',exact:true})).toBeDisabled();
    state.releases.splice(0).forEach(resolve=>resolve());
    await expect.poll(()=>state.rows.item_type?.length).toBeGreaterThan(0);
    assert.equal(state.rows.item_type.length,1);
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.locator('.hk-modal-content')).toHaveCount(0);
  });
  await run('item-rejected-save',async(page,state)=>{
    await openCreate(page,'道具数据','新增道具');
    await page.getByPlaceholder('道具名称',{exact:true}).fill('unsaved important draft');
    state.fail='insert::item_type';
    await page.getByRole('button',{name:'创建记录',exact:true}).click();
    await expect(page.locator('.admin-toast--error')).toContainText('proof rejected save');
    await expect(page.locator('.hk-modal-content')).toHaveCount(1);
    await expect(page.getByPlaceholder('道具名称',{exact:true})).toHaveValue('unsaved important draft');
    state.fail=null;
    await page.getByRole('button',{name:'创建记录',exact:true}).click();
    await expect.poll(()=>state.rows.item_type?.length).toBe(1);
    await expect(page.locator('.hk-modal-content')).toHaveCount(0);
  });
  await run('user-related-wrong-owner',async(page,state)=>{
    seedUsers(state);
    await page.getByRole('button',{name:'用户数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await page.locator('tbody tr').filter({hasText:'Trainer1'}).click();
    await expect(page.locator('.admin-table--user-item-info tbody tr')).toContainText('100');
    await page.locator('.admin-table--user-item-info tbody tr').click();
    const itemModal=page.locator('.hk-modal-content').filter({has:page.getByRole('heading',{name:'编辑物品 #100 - Potion #1',exact:true})});
    await itemModal.locator('input[type=number]').fill('6');
    state.hold=p=>p.action==='list::pokemon_info' && p.uid==='1';
    await itemModal.getByRole('button',{name:'保存修改',exact:true}).click();
    await expect.poll(()=>state.releases.length).toBe(1);
    await expect(page.locator('.hk-loading-veil')).toHaveCount(1);
    // 保存成功的回调里编辑器状态置空和刷新请求一起发出，而编辑器从 DOM 上消失要
    // 等下一帧：先等它关掉，剩下的那个「关闭」才是外层用户数据弹窗的。
    await expect(itemModal).toHaveCount(0);
    await page.getByRole('button',{name:'关闭',exact:true}).focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await page.locator('tbody tr').filter({hasText:'Trainer2'}).click();
    await expect(page.locator('.admin-table--user-item-info tbody tr')).toContainText('200');
    state.hold=null;state.releases.splice(0).forEach(resolve=>resolve());
    await expect.poll(()=>state.completed.filter(p=>p.action==='list::item_info' && p.uid==='1').length).toBe(2);
    await page.waitForTimeout(100);
    await expect(page.locator('.hk-modal-header')).toContainText('用户 #2');
    await expect(page.locator('.admin-table--user-item-info tbody tr')).toContainText('200');
    await page.locator('.admin-table--user-item-info tbody tr').click();
    await page.getByRole('button',{name:'保存修改',exact:true}).click();
    await expect.poll(()=>state.requests.filter(p=>p.action==='set::item_info').length).toBe(2);
    const mutation=JSON.parse(state.requests.filter(p=>p.action==='set::item_info').at(-1).data);
    assert.equal(mutation.id,200);assert.equal(mutation.owner,2);
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.locator('.admin-table--user-item-info tbody tr')).toContainText('200');
  });
  await run('user-owner-mismatch-rejects-write-and-delete',async(page,state)=>{
    seedUsers(state);
    state.itemReplies[1]=[state.rows.item_info[1]];
    await page.getByRole('button',{name:'用户数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await openUser(page,1);
    await page.locator('.admin-table--user-item-info tbody tr').click();
    await page.getByRole('button',{name:'保存修改',exact:true}).click();
    await expect(page.locator('.admin-toast--error')).toContainText('数据不属于当前用户');
    await expect(page.locator('.hk-modal-content')).toHaveCount(2);
    assert.equal(state.requests.filter(p=>p.action==='set::item_info').length,0);
    await page.getByRole('button',{name:'删除物品',exact:true}).click();
    // 页脚按钮是 hikari Button：danger 变体的类名是 hk-btn-danger。
    await page.locator('.admin-confirm-dialog .admin-form-actions .hk-btn-danger').click();
    assert.equal(state.requests.filter(p=>p.action==='delete::item_info'||p.action==='set::item_info').length,0);
    await expect(page.locator('.hk-modal-content')).toHaveCount(2);
  });
  await run('user-close-clears-other-owner-confirmations',async(page,state)=>{
    seedUsers(state);
    await page.getByRole('button',{name:'用户数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await openUser(page,1);
    await page.locator('.admin-table--user-item-info tbody tr').click();
    await page.getByRole('button',{name:'删除物品',exact:true}).click();
    await expect(page.locator('.hk-modal-content')).toHaveCount(2);
    await page.getByRole('button',{name:'关闭',exact:true}).first().focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('.hk-modal-content')).toHaveCount(0);
    await openUser(page,2);
    await expect(page.locator('.hk-modal-content')).toHaveCount(1);
    await expect(page.locator('.admin-table--user-item-info tbody tr')).toContainText('200');
    assert.equal(state.requests.filter(p=>p.action.startsWith('delete::')).length,0);
    await page.getByRole('button',{name:'关闭',exact:true}).click();
    await page.getByRole('button',{name:'地图设定',exact:true}).click();
    await expect(page.getByRole('button',{name:'新增地图',exact:true})).toBeEnabled();
  });
  await run('user-old-metadata-response-preserves-newer-save',async(page,state)=>{
    seedUsers(state);
    await page.getByRole('button',{name:'用户数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await openUser(page,1);
    // 字段是 hikari FormField（hk::number_input_cb）：.hk-form-field + .hk-form-field-label。
    const money=page.locator('.admin-modal-section--user-meta .hk-form-field').filter({has:page.locator('.hk-form-field-label').filter({hasText:/^金钱$/})}).locator('input');
    await money.fill('100');
    state.afterHold=p=>p.action==='set::user_info' && JSON.parse(p.data).money===100;
    await page.getByRole('button',{name:'保存用户信息',exact:true}).click();
    await expect.poll(()=>state.releases.length).toBe(1);
    await page.getByRole('button',{name:'关闭',exact:true}).focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await openUser(page,1);
    await money.fill('200');
    await page.getByRole('button',{name:'保存用户信息',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect.poll(()=>state.completed.filter(p=>p.action==='set::user_info').length).toBe(1);
    state.afterHold=null;state.releases.splice(0).forEach(resolve=>resolve());
    await expect.poll(()=>state.completed.filter(p=>p.action==='set::user_info').length).toBe(2);
    await page.waitForTimeout(100);
    await page.getByRole('button',{name:'关闭',exact:true}).click();
    await openUser(page,1);
    await expect(money).toHaveValue('200');
    assert.equal(state.rows.user_info[0].money,200);
  });
  await run('user-grant-keeps-pending-draft-and-refresh-busy',async(page,state)=>{
    seedUsers(state);
    await page.getByRole('button',{name:'用户数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await openUser(page,1);
    await page.getByRole('button',{name:'给予物品',exact:true}).click();
    await page.getByPlaceholder('输入物品名称搜索...',{exact:true}).fill('Potion');
    await page.locator('.admin-search-dropdown-portal__item').filter({hasText:'Potion'}).click();
    await page.getByRole('button',{name:'下一步',exact:true}).click();
    const grant=page.locator('.hk-modal-content').filter({has:page.getByRole('heading',{name:'给予物品给用户 #1',exact:true})});
    await grant.locator('input[type=number]').fill('7');
    state.hold='insert::item_info';state.fail='insert::item_info';
    const confirm=grant.getByRole('button',{name:'确认',exact:true});await expect(confirm).toBeEnabled();
    await confirm.evaluate(button=>{button.click();button.click();button.click();});
    await expect.poll(()=>state.releases.length).toBe(1);
    assert.equal(state.requests.filter(p=>p.action==='insert::item_info').length,1);
    await grant.getByRole('button',{name:'关闭',exact:true}).focus();
    await page.keyboard.press('Enter');
    await expect(grant.locator('input[type=number]')).toHaveValue('7');
    state.hold=null;state.releases.splice(0).forEach(resolve=>resolve());
    await expect(page.locator('.admin-toast--error')).toContainText('proof rejected save');
    await expect(grant.locator('input[type=number]')).toHaveValue('7');
    state.fail=null;state.hold=p=>p.action==='list::pokemon_info'&&p.uid==='1';
    await grant.getByRole('button',{name:'确认',exact:true}).click();
    await expect.poll(()=>state.releases.length).toBe(1);
    await expect(page.locator('.hk-loading-veil')).toHaveCount(1);
    await expect(grant).toHaveCount(0);
    state.hold=null;state.releases.splice(0).forEach(resolve=>resolve());
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect(page.locator('.admin-table--user-item-info tbody tr')).toHaveCount(2);
    assert.equal(state.rows.item_info.find(row=>row.id===3).count,7);
  });
  // 一次往返里量几个元素的屏幕矩形：动画还在走的时候分几次量，会差出一帧。
  const rectsOf=(page,selectors)=>page.evaluate(selectors=>selectors.map(selector=>{
    const box=document.querySelector(selector).getBoundingClientRect();
    return {x:box.x,y:box.y,width:box.width,height:box.height};
  }),selectors);
  const searchInput='.admin-search-box__input',searchDropdown='.admin-search-dropdown-portal';
  const itemTrigger='[data-hk-select="it-tag-kind"] .hk-select-trigger',itemHost='.hk-select-popout-host';
  // 「给予物品」第一步的搜索下拉是 fixed 定位。种两个用户，打开向导、搜出
  // 一个结果，返回输入框定位器与输入框 / 下拉的矩形。
  async function grantDropdownBoxes(page,state) {
    seedUsers(state);
    const nav=page.getByRole('button',{name:'用户数据',exact:true});
    // 窄屏（< 1024px）下导航收在抽屉里，先点汉堡按钮。
    if (!(await nav.count())) await page.locator('button:has(.s-admin-header-hamburger-icon)').click();
    await nav.click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await openUser(page,1);
    await page.getByRole('button',{name:'给予物品',exact:true}).click();
    const input=page.getByPlaceholder('输入物品名称搜索...',{exact:true});
    // 聚焦和输入放在同一个任务里：`--active` 类要到下一帧才进 DOM，分两步做
    // （Playwright 的 fill）时中间可能恰好插进一帧，量不到的竞态就复现不出来。
    // 先把弹窗动画的时间归零：注入了入场动画的用例因此不依赖开弹窗花了多久。
    await input.evaluate(el=>{
      for (const animation of el.closest('.hk-modal-content').getAnimations()) animation.currentTime=0;
      el.focus();el.value='Potion';el.dispatchEvent(new Event('input',{bubbles:true}));
    });
    await expect(page.locator(searchDropdown)).toBeVisible();
    const [inputBox,dropdownBox]=await rectsOf(page,[searchInput,searchDropdown]);
    return {input,inputBox,dropdownBox};
  }
  const dropdownBoxes=page=>rectsOf(page,[searchInput,searchDropdown]).then(([inputBox,dropdownBox])=>({inputBox,dropdownBox}));
  // 下拉贴住输入框：左缘对齐、顶边压在输入框底边、同宽（left/top 四舍五入到整像素）。
  function expectDropdownAnchored({inputBox,dropdownBox}) {
    expect(Math.abs(dropdownBox.x-inputBox.x),`left ${dropdownBox.x} vs ${inputBox.x}`).toBeLessThanOrEqual(1);
    expect(Math.abs(dropdownBox.y-(inputBox.y+inputBox.height)),`top ${dropdownBox.y} vs ${inputBox.y+inputBox.height}`).toBeLessThanOrEqual(1);
    expect(Math.abs(dropdownBox.width-inputBox.width),`width ${dropdownBox.width} vs ${inputBox.width}`).toBeLessThanOrEqual(1);
  }
  // 页面侧按 CSS 规范找 fixed 后代最近的包含块祖先，判据与 measure_fixed 一致：
  // 它匹配 `selector` → true，是别的元素 → false，一路到根都没有 → null。
  // 每个用例先把自己的前提钉死，免得布局一变用例就空转。
  const containingBlockIs=(input,selector)=>input.evaluate((el,selector)=>{
    const properties=['transform','translate','rotate','scale','perspective','offset-path','filter','backdrop-filter'];
    for (let node=el.parentElement;node;node=node.parentElement){
      const style=getComputedStyle(node);const value=p=>style.getPropertyValue(p);
      const tokens=p=>value(p).split(/[\s,]+/).filter(Boolean);
      if (properties.some(p=>value(p)&&value(p)!=='none')
        ||tokens('will-change').some(t=>properties.includes(t))
        ||tokens('contain').some(t=>['layout','paint','strict','content'].includes(t))
        ||(value('container-type')&&value('container-type')!=='normal')
        ||(value('content-visibility')&&value('content-visibility')!=='visible')) return node.matches(selector);
    }
    return null;
  },selector);
  const wizardPanel=page=>page.locator('.hk-modal-content:has(.admin-search-box)');
  // hikari Modal 的面板是 fixed 后代的包含块：桌面靠 translate 居中，窄屏
  // （≤ 767px）变成底部弹层、改靠 contain: layout。两种面板下一出现就得贴住
  // 输入框——定位是在 focus / input 事件里量的，等 `--active` 类渲染出来再量
  // 就晚了，第一次展开会落在面板左上角。
  for (const [mode,viewport] of [['desktop',{width:1440,height:1000}],['sheet',{width:390,height:844}]]) await run(`user-grant-search-dropdown-follows-input-${mode}`,async(page,state)=>{
    const {input,...boxes}=await grantDropdownBoxes(page,state);
    expectDropdownAnchored(boxes);
    expect(await containingBlockIs(input,'.hk-modal-content')).toBe(true);
    // 面板自己的入场过渡（0.42s）结束后再量它落在哪：过渡中底边还差着一点。
    await page.evaluate(()=>new Promise(resolve=>{
      const panel=document.querySelector('.hk-modal-content:has(.admin-search-box)');
      if(!panel) return resolve();
      requestAnimationFrame(()=>requestAnimationFrame(function tick(){
        if(panel.getAnimations().some(animation=>animation.transitionProperty)) requestAnimationFrame(tick);
        else resolve();
      }));
    }));
    const panel=await wizardPanel(page).evaluate(el=>{const style=getComputedStyle(el);return {translate:style.translate,contain:style.contain,rect:el.getBoundingClientRect().toJSON()};});
    if (mode==='sheet') {
      expect(panel.translate).toBe('none');
      expect(panel.contain.split(/\s+/)).toContain('layout');
      // 底部弹层贴满整宽、底边落在视口底边；亚像素舍入允许 1px。
      assert.ok(Math.abs(panel.rect.width-viewport.width)<=1,`sheet width ${panel.rect.width} vs ${viewport.width}`);
      assert.ok(Math.abs(panel.rect.bottom-viewport.height)<=1,`sheet bottom ${panel.rect.bottom} vs ${viewport.height}`);
    } else {
      expect(panel.translate).not.toBe('none');
    }
  },{viewport});
  // 包含块是按计算样式找的，不是认 .hk-modal-content。注入样式换掉谁是包含块，
  // 下拉都得照旧贴住输入框。只动带搜索框的那个面板：用户下钻弹窗也用
  // .hk-modal-content，挪走它就点不到「给予物品」了。
  // 让带搜索框的那个面板不再是包含块。
  const noBlock='.hk-modal-content:has(.admin-search-box){translate:none!important;transform:none!important;contain:none!important;will-change:auto!important;filter:none!important;backdrop-filter:none!important;}';
  for (const [variant,css,block] of [
    // 面板不再是包含块 → 按视口坐标。
    ['viewport',noBlock,null],
    // 半路的祖先成了包含块 → 按它的坐标。
    ['inner-block','.hk-modal-body:has(.admin-search-box){transform:translateZ(0)!important;}', '.hk-modal-body'],
    // 同上，但只靠 will-change 的逗号列表点名 transform。
    ['inner-will-change','.hk-modal-body:has(.admin-search-box){will-change:transform, opacity;}','.hk-modal-body'],
    // 包含块从 padding box 算起：面板留出粗边框，坐标差的就是这 20px。
    ['padding-box','.hk-modal-content:has(.admin-search-box){border-left-width:20px!important;border-top-width:20px!important;}','.hk-modal-content'],
    // 常驻的缩放（等比 / 不等比）：屏幕上的矩形被缩放了，位置要换算回本地坐标。
    ['inner-scale','.hk-modal-body:has(.admin-search-box){transform:scale(1.05);}','.hk-modal-body'],
    ['inner-stretch','.hk-modal-body:has(.admin-search-box){transform:scale(1.2,0.85);}','.hk-modal-body'],
    // 纯平移的 transform：线性部分是单位矩阵，位置照旧准确。
    ['inner-offset','.hk-modal-body:has(.admin-search-box){transform:translate(30px,12px);}','.hk-modal-body'],
  ]) await run(`user-grant-search-dropdown-follows-input-${variant}`,async(page,state)=>{
    await page.addStyleTag({content:css});
    const {input,...boxes}=await grantDropdownBoxes(page,state);
    expectDropdownAnchored(boxes);
    expect(await containingBlockIs(input,block??'*')).toBe(block?true:null);
    if (variant==='padding-box') {
      expect(await wizardPanel(page).evaluate(el=>getComputedStyle(el).borderLeftWidth)).toBe('20px');
    }
  });
  // 弹窗入场动画期间（面板被 scale 0.97 → 1）屏幕上的矩形是缩放过的。位置换算回
  // 包含块的本地坐标，所以与动画走到哪一帧无关。hikari 的 Modal 镜像现在不驱动
  // 这段动画（样式已就位），所以按它的关键帧注入一段，放慢到 3s 线性——慢机器
  // 上「下拉出现时动画还没停」的前提也还站得住。
  const enterAnimation='@keyframes diag-modal-enter{from{transform:translateY(10px) scale(0.97)}to{transform:none}}';
  // 算不了的那种：带透视的变换不是仿射的，只能退回直接相减、盯着变换追到它停下。
  const tiltAnimation='@keyframes diag-modal-tilt{from{transform:perspective(600px) rotateX(24deg)}to{transform:none}}';
  const animating=panel=>panel.evaluate(el=>getComputedStyle(el).transform).then(value=>value!=='none');
  // 应用每请求一次重渲染记一次数（#app 的 data-dbg-req）。
  const remounts=page=>page.evaluate(()=>Number(document.querySelector('#app').getAttribute('data-dbg-req')||0));
  // 接下来约 600ms 里应用不该在逐帧重渲染：重渲染的次数远小于同一窗口的帧数
  // （逐帧追踪时两者相当；零星一两次无关的重渲染不算）。窗口两头核对前提仍成立。
  const expectFewRemountsWhile=async(page,stillHolds)=>{
    expect(await stillHolds()).toBe(true);
    const frames=page.evaluate(()=>new Promise(resolve=>{
      const end=performance.now()+600;let ticks=0;
      const tick=()=>{ticks+=1;if(performance.now()<end)requestAnimationFrame(tick);else resolve(ticks);};
      requestAnimationFrame(tick);
    }));
    const before=await remounts(page);
    const ticks=await frames;
    const added=(await remounts(page))-before;
    expect(await stillHolds()).toBe(true);
    expect(added,`${added} remounts in ${ticks} frames`).toBeLessThan(Math.max(3,ticks/2));
  };
  // 追踪的最后一次测量在 rAF 里，补丁要到下一帧才落到 DOM：变换停下后多等两帧再量。
  const settledTransform=async panel=>{
    await expect.poll(()=>animating(panel)).toBe(false);
    await panel.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  };
  await run('user-grant-search-dropdown-follows-input-enter-animation',async(page,state)=>{
    await page.addStyleTag({content:`${enterAnimation}.hk-modal-content:has(.admin-search-box){animation:diag-modal-enter 3s linear;}`});
    const boxes=await grantDropdownBoxes(page,state);
    // 前提：下拉出现时动画还没停——位置是在动画里量的。
    expect(await animating(wizardPanel(page))).toBe(true);
    // 动画还在走的时候就贴得住，也不用逐帧重量。
    expectDropdownAnchored(boxes);
    await expectFewRemountsWhile(page,()=>animating(wizardPanel(page)));
    await settledTransform(wizardPanel(page));
    expectDropdownAnchored(await dropdownBoxes(page));
  });
  // 兜底的那条路不能因为「位置暂时没变」就撒手：延迟开始的动画、暂停中的动画
  // 都会先停一阵。这里让它先停 0.7s。
  await run('user-grant-search-dropdown-follows-input-tilted-modal',async(page,state)=>{
    await page.addStyleTag({content:`${tiltAnimation}.hk-modal-content:has(.admin-search-box){animation:diag-modal-tilt 2s linear .7s backwards;}`});
    await grantDropdownBoxes(page,state);
    expect(await animating(wizardPanel(page))).toBe(true);
    await settledTransform(wizardPanel(page));
    expectDropdownAnchored(await dropdownBoxes(page));
  });
  // 弹窗外面（一路到根都没有包含块）也是同一个规矩：褪不掉输入框自己的透视
  // 变换时贴屏幕上的外接框，追到它停下。
  await run('user-grant-search-dropdown-follows-input-tilted-input',async(page,state)=>{
    await page.addStyleTag({content:`${noBlock}${tiltAnimation}.admin-search-box__input:focus{animation:diag-modal-tilt 3s linear;}`});
    const {input}=await grantDropdownBoxes(page,state);
    // 前提：没有包含块祖先，而且下拉出现时输入框还在动画里。
    expect(await containingBlockIs(input,'*')).toBe(null);
    expect(await animating(input)).toBe(true);
    await settledTransform(input);
    expectDropdownAnchored(await dropdownBoxes(page));
  });
  // 同一件事的另一半：弹窗里的 hikari Select 没有「下一次输入」来纠正，打开那
  // 一刻量的位置就是它一直用的位置。
  // hikari 的 Select 弹层自己也有一段入场过渡（0.2s 缩放 + 位移）：量它的位置
  // 之前先等这段过渡走完，否则量到的是起始姿态的盒子。
  const settledPopout=async page=>{
    await page.evaluate(()=>new Promise(resolve=>{
      const host=document.querySelector('.hk-select-popout-host');
      if(!host) return resolve();
      requestAnimationFrame(()=>requestAnimationFrame(function tick(){
        if(host.getAnimations().some(animation=>animation.transitionProperty)) requestAnimationFrame(tick);
        else resolve();
      }));
    }));
  };
  const expectPopoutUnderTrigger=async page=>{
    await settledPopout(page);
    const [triggerBox,hostBox]=await rectsOf(page,[itemTrigger,itemHost]);
    expect(Math.abs(hostBox.x-triggerBox.x),`left ${hostBox.x} vs ${triggerBox.x}`).toBeLessThanOrEqual(1);
    expect(Math.abs(hostBox.width-triggerBox.width),`width ${hostBox.width} vs ${triggerBox.width}`).toBeLessThanOrEqual(1);
    // hikari 的下拉与触发钮之间留一条小缝；位置算错时缝会变成压盖。
    const gap=hostBox.y-(triggerBox.y+triggerBox.height);
    expect(gap,`gap ${gap}`).toBeGreaterThan(1);
    expect(gap,`gap ${gap}`).toBeLessThan(7);
  };
  await run('item-select-popout-follows-trigger-tilted-modal',async(page,state)=>{
    await openCreate(page,'道具数据','新增道具');
    await page.addStyleTag({content:`${tiltAnimation}.hk-modal-content:has([data-hk-select="it-tag-kind"]){animation:diag-modal-tilt 3s linear;}`});
    const panel=page.locator('.hk-modal-content:has([data-hk-select="it-tag-kind"])');
    const trigger=page.locator(itemTrigger),host=page.locator(itemHost);
    // 动画还在走：Playwright 的 click 会等元素停稳，而要的正是停稳之前点开。
    // 点开前把动画时间归零，不依赖注入样式到点击之间隔了多久。
    const open=reset=>trigger.evaluate((el,reset)=>{
      if (reset) for (const animation of el.closest('.hk-modal-content').getAnimations()) animation.currentTime=0;
      el.click();
    },reset);
    await open(true);
    await expect(host).toBeVisible();
    // 前提：打开下拉时动画还没停——位置是在动画里量的。
    expect(await animating(panel)).toBe(true);
    // 关掉之后追踪就该收摊，哪怕祖先还在动：不再逐帧重渲染。
    await page.locator('.admin-select-backdrop').dispatchEvent('click');
    await expect(host).toHaveCount(0);
    await page.waitForTimeout(150);
    await expectFewRemountsWhile(page,()=>animating(panel));
    await open(false);
    await expect(host).toBeVisible();
    await settledTransform(panel);
    await expectPopoutUnderTrigger(page);
  });
  // 常驻的缩放：位置换算回包含块的本地坐标，下拉跟着触发钮一起被缩放。
  await run('item-select-popout-follows-trigger-under-scaled-ancestor',async(page,state)=>{
    await openCreate(page,'道具数据','新增道具');
    await page.addStyleTag({content:'.hk-modal-body:has([data-hk-select="it-tag-kind"]){transform:scale(1.05);}'});
    await settleModalEnter(page);
    const trigger=page.locator(itemTrigger),host=page.locator(itemHost);
    // 前提：缩放的那个祖先就是包含块。
    expect(await containingBlockIs(trigger,'.hk-modal-body')).toBe(true);
    await trigger.click();
    await expect(host).toBeVisible();
    await expectPopoutUnderTrigger(page);
  });
  // 不带透视的 rotateX 是线性变换，只是各层压平了再乘（transform-style 是 flat）：
  // 两层 rotateX(30°) 下触发钮压到 40 × cos30²，下拉照样贴它布局盒子的下沿。按
  // 3×3 合成会当成转了 60°，下拉掉到离触发钮 90 多像素的地方去。
  await run('item-select-popout-follows-trigger-under-tilted-ancestors',async(page,state)=>{
    await openCreate(page,'道具数据','新增道具');
    const body='.hk-modal-body:has([data-hk-select="it-tag-kind"])';
    await page.addStyleTag({content:`${body},${body} > *{transform:rotateX(30deg);}`});
    await settleModalEnter(page);
    const trigger=page.locator(itemTrigger),host=page.locator(itemHost);
    // 前提：里层那个祖先就是包含块，触发钮在屏幕上压到 40 × cos30² = 30 高。
    const tilted=()=>containingBlockIs(trigger,'.hk-modal-body-scroll');
    expect(await tilted()).toBe(true);
    expect(Math.abs((await trigger.boundingBox()).height-30)).toBeLessThan(0.5);
    await trigger.click();
    await expect(host).toBeVisible();
    await expectPopoutUnderTrigger(page);
    // 变换是常驻的：量一次就对，不逐帧重量。
    await expectFewRemountsWhile(page,tilted);
  });
   await run('user-grant-search-dropdown-survives-quick-refocus',async(page,state)=>{
    await grantDropdownBoxes(page,state);
    const input=page.getByPlaceholder('输入物品名称搜索...',{exact:true});
    const dropdown=page.locator('.admin-search-dropdown-portal');
    // 失焦 200ms 后才收下拉；这 200ms 里焦点回到搜索框，这次收起作废。
    await input.blur();await input.focus();
    await page.waitForTimeout(400);
    await expect(dropdown).toBeVisible();
    await input.blur();
    await expect(dropdown).toHaveCount(0);
  });
  // 宿主的 admin-chrome.js 按 hikari 的相位机驱动弹窗过渡：起始姿势 → 终姿
  // → 过渡跑完摘类。这期间弹窗正文可滚，轨道挂在 .hk-modal-body 末尾。
  await run('modal-enter-transitions-and-overlay-scrollbar',async(page,state)=>{
    seedUsers(state);
    // 弹窗一出现就把过渡类收集下来：类在 0.42s 后摘掉，事后再看就扑空了。
    await page.evaluate(()=>{
      window.__hkTransitionClasses=[];
      new MutationObserver(records=>{
        for (const record of records){
          if (record.type!=='attributes'||record.attributeName!=='class') continue;
          const hits=[...record.target.classList].filter(name=>/-(enter|leave)-(from|to|active)$/.test(name));
          if (hits.length) window.__hkTransitionClasses.push({tag:record.target.className.split(' ')[0],hits});
        }
      }).observe(document.documentElement,{attributes:true,subtree:true,attributeFilter:['class']});
    });
    await page.getByRole('button',{name:'用户数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await page.locator('tbody tr').filter({hasText:'Trainer1'}).click();
    const panel=page.locator('.hk-modal-content');
    await expect(panel).toBeVisible();
    // 面板与遮罩都走过 enter-from → enter-to，并最终摘干净。
    const seen=await expect.poll(()=>page.evaluate(()=>{
      const names=window.__hkTransitionClasses.map(entry=>entry.tag);
      return names.includes('hk-modal-content')&&names.includes('hk-modal-overlay')
        &&window.__hkTransitionClasses.some(entry=>entry.tag==='hk-modal-content'&&entry.hits.includes('hk-modal-content-enter-from'))
        &&window.__hkTransitionClasses.some(entry=>entry.tag==='hk-modal-content'&&entry.hits.includes('hk-modal-content-enter-to'));
    })).toBe(true);
    await expect.poll(()=>panel.evaluate(el=>/-(enter|leave)-/.test(el.className))).toBe(false);
    // 覆盖式滚动条：原生条藏起来，hikari 的轨道挂在 .hk-modal-body 末尾。
    const scrollbar=await page.evaluate(()=>{
      const scroller=document.querySelector('.hk-modal-body-scroll');
      const track=document.querySelector('.hk-modal-body > .hk-scrollbar-track');
      return {
        nativeHidden:getComputedStyle(scroller).scrollbarWidth==='none',
        track:!!track,trackVisible:track?getComputedStyle(track).display!=='none':false,
        thumb:!!(track&&track.querySelector('.hk-scrollbar-thumb')),
        hostPosition:getComputedStyle(track?.parentElement??scroller).position,
      };
    });
    assert.deepEqual(scrollbar,{nativeHidden:true,track:true,trackVisible:true,thumb:true,hostPosition:'relative'});
    // 关上：节点演完退场才真正移除（先成为 data-hk-leaving 残影，再消失）。
    await page.getByRole('button',{name:'关闭',exact:true}).click();
    await expect(page.locator('[data-hk-leaving]')).toHaveCount(1);
    await expect(page.locator('[data-hk-leaving]')).toHaveCount(0,{timeout:2000});
    await expect(page.locator('.hk-modal-root')).toHaveCount(0);
    // 退场中用户一上手（这里是一下焦点 / 点击），残影当场撤掉，不空等动画。
    await page.locator('tbody tr').filter({hasText:'Trainer1'}).click();
    await expect(page.locator('.hk-modal-root')).toHaveCount(1);
    await page.getByRole('button',{name:'关闭',exact:true}).click();
    await expect(page.locator('[data-hk-leaving]')).toHaveCount(1);
    await page.locator('tbody tr').filter({hasText:'Trainer1'}).click();
    await expect(page.locator('[data-hk-leaving]')).toHaveCount(0);
    await expect(page.locator('.hk-modal-root')).toHaveCount(1);
    await expect(page.getByRole('heading',{name:'用户 #1 的附属数据'})).toBeVisible();
  });
  // 页头动作：hikari 通用页头的右翼。列表页按 [新建][筛选][刷新] 排，效果管理
  // 的「新增效果」带 testid，配置页是 [刷新][恢复][保存]、保存最靠右。
  await run('page-actions-live-in-the-shared-header',async(page,state)=>{
    const actionsBy=()=>page.evaluate(()=>Array.from(document.querySelectorAll('.s-admin-header-actions button'))
      .map(button=>({label:button.getAttribute('aria-label'),disabled:button.disabled,size:Math.round(button.getBoundingClientRect().width),glyph:button.querySelector('svg')?.getAttribute('width')})));
    // 桌面：ghost 图标钮，32px 尺寸的图标钮、16px 字形。
    await page.getByRole('button',{name:'道具数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    const items=await actionsBy();
    assert.deepEqual(items.map(action=>action.label),['新增道具','展开筛选','刷新']);
    assert.deepEqual(items.map(action=>action.size),[32,32,32]);
    assert.deepEqual(items.map(action=>action.glyph),['16','16','16']);
    // 展开筛选：图标钮的 aria-expanded 跟着面板开合，筛选生效时带一个圆点。
    const filterButton=page.getByRole('button',{name:'展开筛选',exact:true});
    await expect(filterButton).toHaveAttribute('aria-expanded','false');
    await filterButton.click();
    await expect(page.getByRole('button',{name:'收起筛选',exact:true})).toHaveAttribute('aria-expanded','true');
    await expect(page.locator('.adm-list-filter')).toBeVisible();
    await page.getByRole('button',{name:'收起筛选',exact:true}).click();
    await expect(page.locator('.adm-list-filter')).toHaveCount(0);
    // 配置页：保存靠右，闲置时禁用；改一笔就启用。页面上不再有底部 dock。
    await page.getByRole('button',{name:'全局配置',exact:true}).click();
    await expect(page.getByRole('button',{name:'保存配置',exact:true})).toBeVisible();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    assert.deepEqual((await actionsBy()).map(action=>action.label),['重新读取配置','恢复已保存版本','保存配置']);
    const save=page.getByRole('button',{name:'保存配置',exact:true});
    await expect(save).toBeDisabled();
    const title=page.getByPlaceholder('输入公告标题',{exact:true});
    await title.fill('页头动作测试');
    await expect(save).toBeEnabled();
    await expect(page.locator('.admin-list-bottom-dock')).toHaveCount(0);
    await expect(page.locator('.admin-config-bottom-bar')).toHaveCount(0);
    // 效果管理：新增 / 刷新带 testid，按钮仍可按可访问名称找到。
    await page.getByTestId('nav-effects').click();
    await expect(page.getByTestId('effect-create')).toBeVisible();
    assert.deepEqual((await actionsBy()).map(action=>action.label),['新增效果','刷新']);
    // 窄屏（< 1024px）动作钮缩一档（28px），字形仍是 16px。
    await page.setViewportSize({width:390,height:844});
    await expect.poll(()=>actionsBy().then(actions=>actions.map(action=>action.size))).toEqual([28,28]);
  });
  // 状态栏：左下角是身份胶囊（版本来自 data-pm-plugin-version）+ 同步指示灯。
  // 灯色走 hikari 的三态：绿 = 已同步、黄 = 请求在途 / 配置有未保存修改、
  // 红 = 上一次请求没到达服务器；红过之后回绿的那一下闪一次恢复。
  await run('status-bar-sync-indicator-follows-the-link',async(page,state)=>{
    const light=()=>page.evaluate(()=>{
      const tag=document.querySelector('[data-test-adm-sync]');
      const dot=tag&&tag.querySelector('.s-status-bar-dot');
      return tag?{mode:tag.getAttribute('data-test-adm-sync'),text:tag.textContent.trim(),dot:getComputedStyle(dot).backgroundColor,
        connecting:tag.classList.contains('s-status-bar-tag-reconnecting'),recovered:tag.classList.contains('s-status-bar-tag-recovered'),
        inLeft:!!tag.closest('.s-status-bar-left')}:null;
    });
    const green='rgb(31, 101, 48)',yellow='rgb(137, 72, 0)',red='rgb(166, 41, 55)';
    // 身份胶囊在左区，档位显示页脚给的版本。
    const brand=await page.evaluate(()=>{
      const left=document.querySelector('.s-status-bar-left');
      const pill=left&&left.querySelector('.s-status-bar-tag');
      return pill?{text:pill.textContent.trim(),version:pill.querySelector('.s-status-bar-version__static')?.textContent,
        dot:!!pill.querySelector('.s-status-bar-dot'),rightEmpty:!document.querySelector('.s-status-bar-right [data-test-adm-sync]')}:null;
    });
    assert.equal(brand.text,'宠物插件后台vbrowser-test');
    assert.equal(brand.version,'vbrowser-test');
    assert.equal(brand.dot,false,'身份胶囊不带灯');
    assert.equal(brand.rightEmpty,true);
    await expect.poll(light).toMatchObject({mode:'connected',text:'已同步',dot:green,connecting:false,recovered:false,inLeft:true});
    // 普通请求的黄 → 绿不算恢复：不闪「恢复」。
    await page.getByRole('button',{name:'道具数据',exact:true}).click();
    await expect(page.locator('.hk-loading-veil')).toHaveCount(0);
    await expect.poll(light).toMatchObject({mode:'connected',recovered:false});
    // 配置页有未保存改动 → 黄灯「有未保存修改」。
    await page.getByRole('button',{name:'全局配置',exact:true}).click();
    await expect(page.getByRole('button',{name:'保存配置',exact:true})).toBeDisabled();
    await page.getByPlaceholder('输入公告标题',{exact:true}).fill('未保存的改动');
    await expect.poll(light).toMatchObject({mode:'connecting',text:'有未保存修改',dot:yellow,connecting:true});
    // 保存挂起：请求在途 → 仍是黄灯，文案回到「正在同步」。
    state.hold='set::global_config';
    await page.getByRole('button',{name:'保存配置',exact:true}).click();
    await expect.poll(()=>state.releases.length).toBe(1);
    await expect.poll(light).toMatchObject({mode:'connecting',text:'正在同步',dot:yellow});
    state.hold=null;state.releases.splice(0).forEach(resolve=>resolve());
    await expect(page.locator('.admin-toast--success')).toContainText('全局配置已保存');
    await expect.poll(light).toMatchObject({mode:'connected',text:'已同步',dot:green,recovered:false});
    // 请求没到达服务器 → 红灯；下一次成功 → 绿，并闪一次恢复。道具页已经
    // 加载过，切回来不会再发请求——点页头的「刷新」触发一次。
    await page.getByRole('button',{name:'道具数据',exact:true}).click();
    await expect(page.getByRole('button',{name:'刷新',exact:true})).toBeVisible();
    state.failNetwork='*';
    await page.getByRole('button',{name:'刷新',exact:true}).click();
    await expect.poll(light).toMatchObject({mode:'disconnected',text:'同步中断',dot:red});
    state.failNetwork=null;
    await page.getByRole('button',{name:'刷新',exact:true}).click();
    await expect.poll(light).toMatchObject({mode:'connected',text:'已同步',dot:green,recovered:true});
    // 闪一下就熄（约 1.1s）。
    await expect.poll(()=>light().then(state=>state.recovered),{timeout:3000}).toBe(false);
  });
})().catch(error=>{console.error(error);process.exitCode=1;});
