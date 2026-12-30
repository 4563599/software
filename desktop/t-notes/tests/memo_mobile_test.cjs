// The folders of the memos on the phone page, against a stand-in for the sync server, in Chrome with a phone's screen and
// touch: what the computer left there, a folder and a sub-folder made on the phone, memos written, moved and deleted, and
// what a version without folders does to them. The folders stand in a drawer at the left, pulled out and pushed back with
// real touches. TNOTES_NOTEBOOK_SHOTS names a folder for screenshots.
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
  const context=await browser.newContext({...devices['Pixel 7'],locale:'zh-CN'});page=await context.newPage();const touch=await context.newCDPSession(page);page.setDefaultTimeout(8000);let accept=true;const asked=[];
  page.on('pageerror',e=>errors.push(e.message));page.on('dialog',dialog=>{asked.push(dialog.message());return accept?dialog.accept():dialog.dismiss();});
  const $=selector=>page.locator(selector),shot=async name=>{if(shots)await page.screenshot({path:path.join(shots,'phone-memos-'+name+'.png')});};
  const titles=()=>$('#record-list .row-title').allInnerTexts(),meta=async title=>(await page.locator('#record-list .row',{hasText:title}).locator('.row-meta').innerText()).split(' · ')[0];
  // The drawer: its rows, one “-” for each folder around them; what is chosen in it; and the line that says where one is.
  const drawer=$('#drawer'),line=name=>page.locator('.drawer-row').filter({has:page.locator('.drawer-name span',{hasText:new RegExp('^'+name+'$')})}),place=()=>$('.memo-path').evaluate(e=>e.textContent);
  const tree=()=>page.locator('.drawer-row').evaluateAll(all=>all.map(row=>'-'.repeat(+row.style.getPropertyValue('--depth'))+row.querySelector('.drawer-name span').textContent)),chosen=()=>page.locator('.drawer-row.active .drawer-name span').allInnerTexts();
  const shut=()=>drawer.waitFor({state:'hidden'}),open=async()=>{if(!(await drawer.isVisible()))await $('.memo-at').tap();await page.waitForFunction(()=>document.getElementById('drawer').getBoundingClientRect().left===0);},hide=async()=>{await $('#drawer-close').tap();await shut();},go=async name=>{await open();await line(name).locator('.drawer-name').tap();await hide();};
  const manage=async(name,label)=>{await line(name).locator('.drawer-more').tap();await page.locator('.nb-dialog .nb-pick button',{hasText:label}).tap();await wait(150);};
  // One finger from a place to another in steps of 16 ms; `hold` keeps it still before it is lifted, so that it is no flick.
  // The touches carry these times themselves: on a busy computer they arrive later.
  const swipe=async(from,to,{hold=150,steps=10,lift=true}={})=>{
   let at=Date.now();const send=(type,x,y)=>touch.send('Input.dispatchTouchEvent',{type,timestamp:at/1000,touchPoints:type==='touchEnd'?[]:[{x,y}]});await send('touchStart',...from);
   for(let i=1;i<=steps;i++){at+=16;await send('touchMove',from[0]+(to[0]-from[0])*i/steps,from[1]+(to[1]-from[1])*i/steps);await wait(16);}
   if(hold)await wait(hold);if(lift){at+=hold+1;await send('touchEnd');await wait(350);}
  };
  const answer=async name=>{await $('.nb-dialog input').fill(name);await page.locator('.nb-dialog .primary').tap();await wait(100);},sync=async()=>{await $('#sync-now').tap();await wait(700);};
  await page.goto(origin);await $('#login-name').fill('qa-phone');await $('#login-master').fill(master);await $('#login-submit').click();await $('#app').waitFor();await page.waitForFunction(()=>document.getElementById('sync-line').textContent.startsWith('已同步'));
  same([await titles(),await meta('网关调试'),await $('#memo-folders').isVisible()],[['没放进去的','周报','网关调试'],'工作 › 网关',false],'among all records, with their folders');
  // Into the folder and the one inside it, and back up.
  await page.locator('#record-chips .chip',{hasText:'备忘录'}).tap();same([await place(),await drawer.isVisible()],['全部备忘录',false],'all of them');
  await open();same([await tree(),await chosen()],[['全部备忘录','未分类','工作','-网关'],['全部备忘录']],'the folders by level');await line('工作').locator('.drawer-name').tap();await shot('0-drawer');same([await place(),await titles(),await drawer.isVisible()],['工作',['周报','网关调试'],true],'with what is inside, beside the folders');
  // A third of the screen for the folders, the rest for the list, nothing covered.
  same(await page.evaluate(()=>{const side=document.getElementById('drawer').getBoundingClientRect(),row=document.querySelector('#record-list .row').getBoundingClientRect();return [Math.round(side.width/innerWidth*100),row.left>=side.right-1,Math.round(row.right)<=innerWidth,document.documentElement.scrollWidth<=innerWidth];}),[33,true,true,true],'side by side');await hide();await shot('1');
  await go('网关');same([await place(),await titles(),await $('#record-search').getAttribute('placeholder')],['工作 › 网关',['网关调试'],'在「网关」里搜索'],'the inner one');
  await go('未分类');same([await place(),await titles()],['未分类',['没放进去的']],'in no folder');
  // Folded and unfolded, one or all; it is kept, and choosing something inside shows it again.
  await open();await line('工作').locator('.drawer-fold').tap();same(await tree(),['全部备忘录','未分类','工作'],'folded');await $('#drawer-close').tap();await shut();await page.reload();await page.locator('#record-chips .chip',{hasText:'备忘录'}).tap();await open();same(await tree(),['全部备忘录','未分类','工作'],'still folded');
  await $('#drawer-fold').tap();same(await tree(),['全部备忘录','未分类','工作','-网关'],'all unfolded');await $('#drawer-fold').tap();same((await tree()).length,3,'all folded');await line('工作').locator('.drawer-fold').tap();
  // Closed beside it and by the phone's back gesture, which stays on the page.
  await open();await $('.memo-at').tap();await shut();await open();await page.goBack();await shut();assert(await $('#record-list').isVisible(),'still on the page');
  // From among all records too: choosing a folder there goes to the memos.
  await page.locator('#record-chips .chip',{hasText:'全部'}).tap();await $('#open-folders').tap();await wait(350);same(await chosen(),[],'none chosen among all records');await line('网关').locator('.drawer-name').tap();await hide();same([await place(),await titles()],['工作 › 网关',['网关调试']],'from all records');await go('全部备忘录');
  // Pulled out by a finger moving right over a memo, which is not opened by it; the drawer goes along with the finger.
  const box=()=>$('#drawer').evaluate(e=>Math.round(e.getBoundingClientRect().left)),width=await page.evaluate(()=>innerWidth/3),row=await page.locator('#record-list .row-main').first().boundingBox(),y=row.y+row.height/2;
  await swipe([60,y],[130,y],{lift:false});same([await box(),await page.locator('#record-list .row.dragging').count()],[Math.round(70-width),0],'goes along, the row does not');await shot('0-pulled');await touch.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await wait(350);same([await box(),await $('#sheet-layer').isVisible(),await tree()],[0,false,['全部备忘录','未分类','工作','-网关']],'out');
  // A short pull goes back, a long one and a flick close it, over the folders and over the memos beside them; a drag that
  // starts on a folder does not choose it, one that starts on a memo neither opens it nor slides it.
  const name=await line('工作').locator('.drawer-name').boundingBox(),at=name.y+20;
  await swipe([120,at],[90,at]);same([await box(),await drawer.isVisible()],[0,true],'not far enough');await swipe([125,at],[20,at]);await shut();same(await place(),'全部备忘录','closed, nothing chosen');
  await open();await swipe([120,at],[60,at],{hold:0,steps:3});await shut();await open();await swipe([395,600],[200,600]);await shut();
  await open();{const beside=await page.locator('#record-list .row-main').first().boundingBox();await swipe([380,beside.y+30],[200,beside.y+30]);await shut();same([await page.locator('#record-list .row.open').count(),await $('#sheet-layer').isVisible()],[0,false],'closed from over a memo');}
  await swipe([60,y],[95,y]);await shut();await swipe([60,y],[130,y],{hold:0,steps:3});same(await box(),0,'a flick opens it');await page.goBack();await shut();await swipe([100,700],[300,700]);same(await box(),0,'also from the empty part');await $('#drawer-close').tap();await shut();
  // What a finger did there before still works: a row slides left, and back without the drawer; up and down scrolls.
  await swipe([300,y],[120,y]);same([await page.locator('#record-list .row.open').count(),await drawer.isVisible()],[1,false],'a row slides open');await swipe([100,y],[290,y]);same([await page.locator('#record-list .row.open').count(),await drawer.isVisible()],[0,false],'and shut, no drawer');
  const chips=await $('#record-chips').boundingBox();await swipe([350,chips.y+30],[150,chips.y+30]);const moved=await $('#record-chips').evaluate(e=>e.scrollLeft);assert(moved>20,'the filters scroll sideways');await swipe([100,chips.y+30],[350,chips.y+30]);same([await $('#record-chips').evaluate(e=>e.scrollLeft<20),await drawer.isVisible()],[true,false],'and back, no drawer');
  await wait(450);await go('未分类');
  // A sub-folder from here, and a memo written into it.
  await go('工作');await page.locator('#memo-folders .text').tap();await shot('2-manage');await page.locator('.nb-dialog button',{hasText:'新建子文件夹'}).tap();await answer('手机建的');same([await place(),await titles()],['工作 › 手机建的',[]],'shown at once');
  // The same from the drawer, which stays open: moved down and up, a new one beside, renamed and deleted again.
  await open();same([await tree(),await chosen()],[['全部备忘录','未分类','工作','-手机建的','-网关'],['手机建的']],'in its place');await manage('手机建的','下移');same(await tree(),['全部备忘录','未分类','工作','-网关','-手机建的'],'moved down');await manage('手机建的','上移');same((await tree())[3],'-手机建的','and up');
  await $('#drawer-add').tap();await answer('临时');same([(await tree()).sort(),await chosen(),await drawer.isVisible()],[['全部备忘录','未分类','工作','-手机建的','-网关','临时'].sort(),['临时'],true],'a new one outside');await manage('临时','重命名');await answer('临时二');same(await chosen(),['临时二'],'renamed');await manage('临时二','删除文件夹');same([await tree(),asked.length],[['全部备忘录','未分类','工作','-手机建的','-网关'],1],'deleted, after asking');asked.length=0;await line('手机建的').locator('.drawer-name').tap();await hide();
  await $('#new-record').tap();same(await $('#ed-folder').innerText(),'工作 › 手机建的','the editor says where');
  // The page puts the cursor into the title by itself, a moment after opening.
  await page.waitForFunction(()=>document.activeElement?.id==='ed-title');await $('#ed-title').fill('路上想到的');await $('#ed-body').fill('回去再写');await shot('3-editor');await $('#editor-save').tap();await wait(200);same(await titles(),['路上想到的'],'and there it is');
  await until(async()=>(await saved('路上想到的'))?.folder,'did not reach the server');const lists=(await all()).filter(value=>value.kind==='note-folders');same([lists.length,lists[0].folders.filter(f=>!f.gone).map(f=>f.name).sort()],[1,['工作','手机建的','网关'].sort()],'one list of folders');same((await saved('路上想到的')).folder,lists[0].folders.find(f=>f.name==='手机建的').id,'its folder');
  // Moved from the sheet, and in the editor.
  await page.locator('#record-list .row-main').tap();await $('#sheet .bank-crumb').tap();await page.locator('.nb-dialog .nb-pick button',{hasText:'网关'}).tap();await shot('4-move');await page.locator('.nb-dialog .nb-buttons .primary').tap();await wait(150);same(await $('#sheet .bank-crumb').innerText(),'工作 › 网关','moved');
  await page.locator('#sheet-actions button',{hasText:'编辑'}).tap();await $('#ed-folder').tap();await page.locator('.nb-dialog .nb-pick button',{hasText:'未分类'}).tap();await page.locator('.nb-dialog .nb-buttons .primary').tap();await $('#editor-save').tap();await wait(300);same([await place(),(await titles()).sort()],['未分类',['没放进去的','路上想到的'].sort()],'out of the folders, the list along');
  // Editing something else leaves the folder and its other fields.
  await go('全部备忘录');await page.locator('#record-list .row',{hasText:'网关调试'}).locator('.row-main').tap();await page.locator('#sheet-actions button',{hasText:'编辑'}).tap();await $('#ed-body').fill('串口 921600');await $('#editor-save').tap();await until(async()=>(await saved('网关调试')).body==='串口 921600','not saved');same([(await saved('网关调试')).folder,(await saved('网关调试')).tag],['f-gate','蓝牙'],'as it was');
  // A version without folders threw the list away and rewrote a memo: the folders stay, only that memo is out.
  await put('folders',{...(await all()).find(value=>value.kind==='note-folders'),deleted:true,updated:Date.now()});await put('week',{...base,title:'周报',body:'旧版本改的',created:now-2000,updated:Date.now()});await sync();
  await open();same([await tree(),await meta('网关调试'),await meta('周报')],[['全部备忘录','未分类','工作','-手机建的','-网关'],'工作 › 网关','备忘录'],'the folders stay');await $('#drawer-close').tap();await shut();
  // Deleted with what is in it (after asking), undone; the list is there again for good.
  await go('工作');accept=false;await page.locator('#memo-folders .text').tap();await page.locator('.nb-dialog button',{hasText:'删除文件夹'}).tap();await wait(150);same([asked.length,await place()],[1,'工作'],'asked, and stayed');accept=true;
  await page.locator('#memo-folders .text').tap();await page.locator('.nb-dialog button',{hasText:'删除文件夹'}).tap();await wait(150);same([await place(),(await titles()).length],['全部备忘录',3],'gone');await page.locator('.nb-toast button').tap();await wait(150);await open();same([(await tree()).length,(await titles()).length],[5,4],'undone');await $('#drawer-close').tap();await shut();
  await until(async()=>(await all()).some(value=>value.kind==='note-folders'&&!value.deleted&&value.folders.every(f=>!f.gone===(f.name!=='临时二'))),'the list was not saved');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'fits the screen');
  await page.reload();await page.locator('#record-chips .chip',{hasText:'备忘录'}).tap();await open();same(await tree(),['全部备忘录','未分类','工作','-手机建的','-网关'],'kept on the phone');await $('#drawer-close').tap();await shut();
  // How a memo reads: Markdown in full, with nothing lost and nothing wider than the screen; its own text is what is copied.
  const paper='# 巡检\n\n- 外层 *斜*\n  - 内层\n- [x] 做完了\n- [ ] 还没做\n\n> 注意接线\n\n3. 第三步：\n\n   ```bash\n   ssh -p 2222 admin@192.168.1.10 -o StrictHostKeyChecking=no -o ConnectTimeout=5\n   ```\n\n4. 第四步\n\n| 参数 | 默认值 | 说明 |\n| --- | --- | --- |\n| `baud` | 115200 | 波特率 |\n\n| 机器 | 地址 | 系统 | 磁盘 |\n| --- | --- | --- | --- |\n| 一号 | 10.0.0.11 | CentOS | 78% |\n\n第一行\n第二行 ~~旧的~~';
  const rough='测试环境\n地址：http://192.168.1.20:8080/admin\n端口：8080\n\n定时\n* * * * * /opt/a.sh\n\n步骤\n1、先停服务\n2、替换 jar 包，注意不要覆盖 config 目录下面的配置文件，也不要动日志目录\n\nservices:\n  web:\n    - "80:80"';
  await put('paper',{...base,title:'排版文档',body:paper,created:now,updated:Date.now()});await put('rough',{...base,title:'随手写的',body:rough,created:now,updated:Date.now()});await sync();
  const read=async title=>{await page.locator('#record-list .row',{hasText:title}).locator('.row-main').tap();await $('#sheet-body .note-card').waitFor();await wait(400);},words=selector=>page.locator('#sheet-body '+selector).allInnerTexts(),shows=selector=>page.locator('#sheet-body '+selector).first().evaluate(e=>getComputedStyle(e).display);
  same(await page.locator('#record-list .row',{hasText:'排版文档'}).locator('.row-preview').innerText(),'巡检','the preview without signs');await read('排版文档');await shot('5-markdown');
  same([await words('.md-h1'),await words('.bank-list .bank-list li'),await words('li.task'),await words('.bank-quote'),await page.locator('#sheet-body ol>li').evaluateAll(all=>all.map((li,i)=>li.value||li.parentElement.start+i)),await words('.note-card>.note-text .note-line'),await words('em'),await words('s,del')],[['巡检'],['内层'],['☑ 做完了','☐ 还没做'],['注意接线'],[3,4],['第一行','第二行 旧的'],['斜'],['旧的']],'drawn as Markdown');
  same([await shows('.md-table:not(.wide) td'),await shows('.md-table.wide thead'),await page.locator('#sheet-body .md-table.wide td').nth(1).getAttribute('data-label')],['table-cell','none','地址'],'a small table stays one, a big one becomes cards');
  assert(await page.evaluate(()=>{const body=document.getElementById('sheet-body'),pre=body.querySelector('.bank-pre');return body.scrollWidth<=body.clientWidth&&pre.scrollWidth>pre.clientWidth;}),'only the code scrolls sideways');
  await page.evaluate(()=>{window.copied=[];Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async text=>{window.copied.push(text);}}});});
  await $('#sheet-body .bank-code-copy').tap();await page.locator('#sheet-actions button',{hasText:'复制'}).tap();same(await page.evaluate(()=>window.copied),['ssh -p 2222 admin@192.168.1.10 -o StrictHostKeyChecking=no -o ConnectTimeout=5',paper],'copied');await page.goBack();await wait(400);
  await read('随手写的');await shot('6-plain');same([await words('.note-title'),await words('.note-label'),await words('.hang'),await page.locator('#sheet-body a.web-link').count()],[['测试环境','定时','步骤'],['地址：','端口：'],['1、先停服务','2、替换 jar 包，注意不要覆盖 config 目录下面的配置文件，也不要动日志目录'],1],'plain text put in order');
  same((await words('.note-card')).join('').replace(/\s/g,''),rough.replace('- "80','"80').replace(/\s/g,''),'every word is there');
  assert(await page.locator('#sheet-body .hang').nth(1).evaluate(e=>{const range=document.createRange();range.selectNodeContents(e);const lines=[...range.getClientRects()],left=e.getBoundingClientRect().left;return lines.length>1&&lines[lines.length-1].left-left>15;}),'the second line stands beside the number');await page.goBack();await wait(400);
  await $('.tab-btn[data-tab="me"]').tap();await $('#me-logout').tap();await $('#login-form').waitFor();assert(!(await page.evaluate(()=>document.body.textContent)).includes('工作 ›'),'no names after logging out');same([await $('#memo-folders').innerHTML(),await $('#drawer-list').innerHTML(),await page.evaluate(()=>localStorage.getItem('tnotes-mobile-folded'))],['','',null],'no folders either');
  same(errors,[],'page errors');console.log('phone memos ok');
 }catch(e){if(shots&&page)await page.screenshot({path:path.join(shots,'phone-memos-failed.png')});throw e;}
 finally{await browser.close();server.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
