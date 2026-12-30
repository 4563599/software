// The folders of the memos on the phone page, against a stand-in for the sync server, in Chrome with a phone's screen and
// touch: what the computer left there, a folder and a sub-folder made on the phone, memos written, moved and deleted, and
// what a version without folders does to them. TNOTES_NOTEBOOK_SHOTS names a folder for screenshots.
const crypto=require('node:crypto'),path=require('node:path');
const {devices}=require('playwright');
const startChrome=require('./start_chrome.cjs');
const {fakeServer}=require('./fake_phone.cjs'),{same,assert,wait}=require('./notebook_test.cjs');
const root=path.join(__dirname,'..'),shots=process.env.TNOTES_NOTEBOOK_SHOTS||'';

(async()=>{
 const {derive,encrypt,decrypt,randomSalt}=await import('file:///'+path.join(root,'client','web','crypto.js').replace(/\\/g,'/'));
 const master='phone-test-'+crypto.randomBytes(6).toString('hex'),{server,state}=fakeServer();
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));const origin='http://127.0.0.1:'+server.address().port;
 const profile={id:crypto.randomUUID(),name:'qa-phone',salt:randomSalt()},keys=await derive(master,profile.salt);
 profile.check=await encrypt(keys.key,profile.id,'check',{ok:'tnotes-v1'});state.user={...profile,authHash:crypto.createHash('sha256').update(keys.auth).digest('hex')};
 const now=Date.now(),base={kind:'note',tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',deleted:false},ids={};
 const put=async(name,value)=>{const id=ids[name]||=crypto.randomUUID(),rev=(state.records.get(id)?.rev||0)+1;state.records.set(id,{id,rev,envelope:await encrypt(keys.key,profile.id,id,value),updated:Date.now()});};
 const all=async()=>Promise.all([...state.records.values()].map(async row=>({id:row.id,...await decrypt(keys.key,profile.id,row.id,row.envelope)}))),saved=async title=>(await all()).find(value=>value.title===title);
 const until=async(check,message)=>{for(let i=0;i<50;i++){if(await check())return;await wait(100);}throw Error(message);};
 const folders={...base,kind:'note-folders',title:'备忘录的文件夹（请勿删除）',body:'',folders:[{id:'f-work',name:'工作',parent:'',at:now},{id:'f-gate',name:'网关',parent:'f-work',at:now}],created:now,updated:now};
 await put('folders',folders);await put('gate',{...base,title:'网关调试',body:'串口',folder:'f-gate',tag:'蓝牙',created:now-3000,updated:now-3000});await put('week',{...base,title:'周报',body:'本周',folder:'f-work',created:now-2000,updated:now-2000});await put('loose',{...base,title:'没放进去的',body:'随便',created:now-1000,updated:now-1000});
 const browser=await startChrome(),errors=[];let page;
 try{
  page=await(await browser.newContext({...devices['Pixel 7'],locale:'zh-CN'})).newPage();page.setDefaultTimeout(8000);let accept=true;const asked=[];
  page.on('pageerror',e=>errors.push(e.message));page.on('dialog',dialog=>{asked.push(dialog.message());return accept?dialog.accept():dialog.dismiss();});
  const $=selector=>page.locator(selector),shot=async name=>{if(shots)await page.screenshot({path:path.join(shots,'phone-memos-'+name+'.png')});};
  const titles=()=>$('#record-list .row-title').allInnerTexts(),meta=async title=>(await page.locator('#record-list .row',{hasText:title}).locator('.row-meta').innerText()).split(' · ')[0];
  const lines=()=>$('#memo-folders .chips').evaluateAll(all=>all.map(line=>[...line.children].map(chip=>chip.firstChild.textContent))),chip=name=>page.locator('#memo-folders .chip',{hasText:name}),active=()=>$('#memo-folders .chip.active').evaluateAll(all=>all.map(chip=>chip.firstChild.textContent));
  const answer=async name=>{await $('.nb-dialog input').fill(name);await page.locator('.nb-dialog .primary').tap();await wait(100);},sync=async()=>{await $('#sync-now').tap();await wait(700);};
  await page.goto(origin);await $('#login-name').fill('qa-phone');await $('#login-master').fill(master);await $('#login-submit').click();await $('#app').waitFor();await page.waitForFunction(()=>document.getElementById('sync-line').textContent.startsWith('已同步'));
  same([await titles(),await meta('网关调试'),await $('#memo-folders').isVisible()],[['没放进去的','周报','网关调试'],'工作 › 网关',false],'among all records, with their folders');
  // Into the folder and the one inside it, and back up.
  await page.locator('#record-chips .chip',{hasText:'备忘录'}).tap();same([await lines(),await active()],[[['全部','未分类','工作','＋ 文件夹']],['全部']],'the outermost');
  await chip('工作').tap();same([await lines(),await titles()],[[['全部','未分类','工作','＋ 文件夹'],['网关']],['周报','网关调试']],'with what is inside');await shot('1');
  await chip('网关').tap();same([await active(),await titles(),await $('#record-search').getAttribute('placeholder')],[['工作','网关'],['网关调试'],'在「网关」里搜索'],'the inner one');await chip('网关').tap();same(await active(),['工作'],'one up');
  await chip('未分类').tap();same(await titles(),['没放进去的'],'in no folder');
  // A sub-folder from here, and a memo written into it.
  await chip('工作').tap();await page.locator('.memo-place button').tap();await shot('2-manage');await page.locator('.nb-dialog button',{hasText:'新建子文件夹'}).tap();await answer('手机建的');same([await active(),await titles()],[['工作','手机建的'],[]],'shown at once');
  await $('#new-record').tap();same(await $('#ed-folder').innerText(),'工作 › 手机建的','the editor says where');
  // The page puts the cursor into the title by itself, a moment after opening.
  await page.waitForFunction(()=>document.activeElement?.id==='ed-title');await $('#ed-title').fill('路上想到的');await $('#ed-body').fill('回去再写');await shot('3-editor');await $('#editor-save').tap();await wait(200);same(await titles(),['路上想到的'],'and there it is');
  await until(async()=>(await saved('路上想到的'))?.folder,'did not reach the server');const lists=(await all()).filter(value=>value.kind==='note-folders');same([lists.length,lists[0].folders.map(f=>f.name).sort()],[1,['工作','手机建的','网关'].sort()],'one list of folders');same((await saved('路上想到的')).folder,lists[0].folders.find(f=>f.name==='手机建的').id,'its folder');
  // Moved from the sheet, and in the editor.
  await page.locator('#record-list .row-main').tap();await $('#sheet .bank-crumb').tap();await page.locator('.nb-dialog .nb-pick button',{hasText:'网关'}).tap();await shot('4-move');await page.locator('.nb-dialog .nb-buttons .primary').tap();await wait(150);same(await $('#sheet .bank-crumb').innerText(),'工作 › 网关','moved');
  await page.locator('#sheet-actions button',{hasText:'编辑'}).tap();await $('#ed-folder').tap();await page.locator('.nb-dialog .nb-pick button',{hasText:'未分类'}).tap();await page.locator('.nb-dialog .nb-buttons .primary').tap();await $('#editor-save').tap();await wait(300);same([await active(),(await titles()).sort()],[['未分类'],['没放进去的','路上想到的'].sort()],'out of the folders, the list along');
  // Editing something else leaves the folder and its other fields.
  await chip('全部').tap();await page.locator('#record-list .row',{hasText:'网关调试'}).locator('.row-main').tap();await page.locator('#sheet-actions button',{hasText:'编辑'}).tap();await $('#ed-body').fill('串口 921600');await $('#editor-save').tap();await until(async()=>(await saved('网关调试')).body==='串口 921600','not saved');same([(await saved('网关调试')).folder,(await saved('网关调试')).tag],['f-gate','蓝牙'],'as it was');
  // A version without folders threw the list away and rewrote a memo: the folders stay, only that memo is out.
  await put('folders',{...(await all()).find(value=>value.kind==='note-folders'),deleted:true,updated:Date.now()});await put('week',{...base,title:'周报',body:'旧版本改的',created:now-2000,updated:Date.now()});await sync();
  same([(await lines())[0],await meta('网关调试'),await meta('周报')],[['全部','未分类','工作','＋ 文件夹'],'工作 › 网关','备忘录'],'the folders stay');
  // Deleted with what is in it (after asking), undone; the list is there again for good.
  await chip('工作').tap();accept=false;await page.locator('.memo-place button').tap();await page.locator('.nb-dialog button',{hasText:'删除文件夹'}).tap();await wait(150);same([asked.length,await active()],[1,['工作']],'asked, and stayed');accept=true;
  await page.locator('.memo-place button').tap();await page.locator('.nb-dialog button',{hasText:'删除文件夹'}).tap();await wait(150);same([await lines(),await titles().then(all=>all.length)],[[['＋ 文件夹']],3],'gone');await page.locator('.nb-toast button').tap();await wait(150);same([(await lines())[0].length,(await titles()).length],[4,4],'undone');
  await until(async()=>(await all()).some(value=>value.kind==='note-folders'&&!value.deleted&&value.folders.every(f=>!f.gone)),'the list was not saved');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'fits the screen');
  await page.reload();await page.locator('#record-chips .chip',{hasText:'备忘录'}).tap();same((await lines())[0],['全部','未分类','工作','＋ 文件夹'],'kept on the phone');
  await $('.tab-btn[data-tab="me"]').tap();await $('#me-logout').tap();await $('#login-form').waitFor();assert(!(await page.evaluate(()=>document.body.textContent)).includes('工作 ›'),'no names after logging out');same(await $('#memo-folders').innerHTML(),'','no folders either');
  same(errors,[],'page errors');console.log('phone memos ok');
 }catch(e){if(shots&&page)await page.screenshot({path:path.join(shots,'phone-memos-failed.png')});throw e;}
 finally{await browser.close();server.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
