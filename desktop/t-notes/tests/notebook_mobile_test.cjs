// 笔记本 on the phone page, against a stand-in for the sync server, in Chrome with a phone's screen and touch: folders to
// step into, a note with code and pictures, writing with the toolbar over the keyboard, the back gesture.
// TNOTES_NOTEBOOK_SHOTS names a folder for screenshots.
const crypto=require('node:crypto'),path=require('node:path');
const {devices}=require('playwright');
const startChrome=require('./start_chrome.cjs');
const {fakeServer}=require('./fake_phone.cjs'),{png,assert,same,wait}=require('./notebook_test.cjs');
const root=path.join(__dirname,'..'),shots=process.env.TNOTES_NOTEBOOK_SHOTS||'';

(async()=>{
 const {derive,encrypt,decrypt,randomSalt}=await import('file:///'+path.join(root,'client','web','crypto.js').replace(/\\/g,'/'));
 const master='phone-test-'+crypto.randomBytes(6).toString('hex'),{server,state}=fakeServer();
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));const origin='http://127.0.0.1:'+server.address().port;
 const profile={id:crypto.randomUUID(),name:'qa-phone',salt:randomSalt()},keys=await derive(master,profile.salt);
 profile.check=await encrypt(keys.key,profile.id,'check',{ok:'tnotes-v1'});state.user={...profile,authHash:crypto.createHash('sha256').update(keys.auth).digest('hex')};
 const now=Date.now(),base={kind:'page',tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',deleted:false},ids={};
 const put=async(name,value)=>{const id=ids[name]||=crypto.randomUUID(),rev=(state.records.get(id)?.rev||0)+1;state.records.set(id,{id,rev,envelope:await encrypt(keys.key,profile.id,id,value),updated:Date.now()});return id;};
 const saved=async title=>{for(const row of state.records.values()){const value=await decrypt(keys.key,profile.id,row.id,row.envelope);if(value.title===title&&value.kind==='page')return value;}return null;};
 // What the desktop left there: two folders, notes, and a picture that has not arrived yet.
 const picture=crypto.randomUUID(),sealed=await(async()=>{const iv=crypto.randomBytes(12),data=await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:Buffer.from('tnotes-v1:'+profile.id+':picture:'+picture)},keys.key,png(800,400,[70,130,220]));return Buffer.concat([iv,Buffer.from(data)]);})();
 await put('folders',{...base,kind:'page-folders',title:'笔记本的文件夹',body:'',folders:[{id:'f-android',name:'Android',parent:'',at:now},{id:'f-parts',name:'四大组件',parent:'f-android',at:now}],created:now,updated:now});
 await put('handler',{...base,title:'Handler 消息机制',folder:'f-android',tag:'面试',body:`<h2>流程</h2><p>主线程<span data-s="color: rgb(194, 48, 46);">不能卡住</span></p><pre data-lang="kotlin" data-file="Main.kt">fun main() {\n    println("hi")\n}</pre><p><img data-img="${picture}" alt="流程图" data-s="width: 50%;"></p><table><thead><tr><th>名称</th><th>用途</th></tr></thead><tbody><tr><td>Looper</td><td>取消息</td></tr></tbody></table><ul class="check"><li>看源码</li></ul>`,created:now-9000,updated:now-9000});
 await put('activity',{...base,title:'Activity 启动模式',folder:'f-parts',body:'<p>singleTop 和 singleTask</p>',created:now-8000,updated:now-8000});
 await put('plain',{...base,kind:'note',title:'普通备忘',body:'不在笔记本里',created:now,updated:now});
 const browser=await startChrome(),errors=[];let page;
 try{
  const context=await browser.newContext({...devices['Pixel 7'],locale:'zh-CN'});page=await context.newPage();page.setDefaultTimeout(8000);let accept=true;const asked=[];
  page.on('pageerror',e=>errors.push(e.message));page.on('dialog',dialog=>{asked.push(dialog.message());return accept?dialog.accept():dialog.dismiss();});
  const shot=async name=>{if(shots)await page.screenshot({path:path.join(shots,'phone-'+name+'.png')});},$=selector=>page.locator(selector),texts=selector=>$(selector).allInnerTexts();
  const paste=(files,html='')=>page.evaluate(({files,html})=>{const data=new DataTransfer();if(html)data.setData('text/html',html);for(const bytes of files)data.items.add(new File([Uint8Array.from(atob(bytes),c=>c.charCodeAt(0))],'image.png',{type:'image/png'}));document.querySelector('.nb-write').dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));},{files:files.map(data=>data.toString('base64')),html});
  await page.goto(origin);await $('#login-name').fill('qa-phone');await $('#login-master').fill(master);await $('#login-submit').click();await $('#app').waitFor();await page.waitForFunction(()=>document.getElementById('sync-line').textContent.startsWith('已同步'));
  same(await texts('#record-list .row-title'),['普通备忘'],'notes of the notebook are not among the records');
  await $('.tab-btn[data-tab="notebook"]').tap();await $('.nb-folder').first().waitFor();
  same([await texts('.nb-folder span'),await texts('.nb-item-title')],[['我的笔记','Android'],['Activity 启动模式','Handler 消息机制']],'folders and the latest notes');await shot('1-home');
  // 题库 and 语法 are parts of the notebook, each with the choice at the same spot; the tab opens the one used last.
  const part=name=>page.locator('.tab:not([hidden]) .parts button',{hasText:name}),spot=()=>part('题库').boundingBox().then(({x,y})=>[x,y]),first=await spot();same(await texts('.tab-btn'),['记录','待办','笔记本','保险箱','stocker','我的'],'the tabs');
  for(const [name,id] of [['题库','bank'],['语法','grammar']]){await part(name).tap();await $('#tab-'+id).waitFor();await wait(100);same([await spot(),await texts('.tab-btn.active'),await texts('.tab:not([hidden]) .parts .active')],[first,['笔记本'],[name]],name+' in the notebook');await shot('1-'+id);}
  await $('.tab-btn[data-tab="records"]').tap();await $('.tab-btn[data-tab="notebook"]').tap();await $('#tab-grammar').waitFor();await page.reload();await $('.tab-btn[data-tab="notebook"]').tap();await $('#tab-grammar').waitFor();await part('笔记').tap();await $('.nb-folder').first().waitFor();const folder=name=>page.locator('.nb-folder',{hasText:name});
  // Into a folder and back with the gesture.
  await folder('Android').tap();same([await texts('.nb-folder span'),await texts('.nb-item-title')],[['四大组件'],['Handler 消息机制']],'inside Android');await $('.nb-folder').tap();same(await texts('.nb-item-title'),['Activity 启动模式'],'inside 四大组件');await shot('2-folder');
  await page.goBack();await wait(150);same(await texts('.nb-item-title'),['Handler 消息机制'],'one up');
  // The note: colour, code, table, and the picture once it has arrived.
  await $('.nb-item').tap();await $('.nb-layer .nb-code').waitFor();same(await page.evaluate(()=>getComputedStyle(document.querySelector('.nb-layer .nb-body p span')).color),'rgb(194, 48, 46)','its colour');await $('.nb-layer img.gone').waitFor();
  state.parts.set(picture,sealed);await page.evaluate(()=>window.dispatchEvent(new Event('online')));await page.waitForFunction(()=>document.querySelector('.nb-layer img')?.naturalWidth===800);
  const wide=await page.evaluate(()=>{const img=document.querySelector('.nb-layer img'),box=img.parentElement;return img.getBoundingClientRect().width/box.clientWidth;});assert(Math.abs(wide-.5)<.02,'half as wide as the text: '+wide);assert(await page.evaluate(()=>document.querySelector('.nb-layer .nb-scroll').scrollWidth<=innerWidth),'nothing sticks out');await shot('3-note');
  const tick=await $('.nb-layer ul.check>li').boundingBox();await page.touchscreen.tap(tick.x+10,tick.y+14);await wait(200);assert((await $('.nb-layer li[data-done]').count())===1,'ticked');assert((await $('.nb-layer ul.check>li').boundingBox()).height<40,'its text on one line');
  // Writing: a picture pasted and made smaller with the finger, bold from the toolbar.
  await page.locator('.nb-layer button[aria-label="编辑"]').tap();await $('.nb-write').waitFor();same(await page.evaluate(()=>document.querySelector('.nb-write p span').style.color),'rgb(194, 48, 46)','the colour while writing');
  await page.evaluate(()=>{const p=document.querySelector('.nb-write p'),r=document.createRange();document.querySelector('.nb-write').focus();r.selectNodeContents(p);r.collapse(false);getSelection().removeAllRanges();getSelection().addRange(r);});await page.keyboard.type('，手机上加的');
  await paste([png(500,300,[200,90,60])]);await $('.nb-grip').waitFor();await wait(100);const size=()=>page.evaluate(()=>document.querySelector('.nb-write img').getBoundingClientRect().width),before=await size(),knob=await $('.nb-grip .se').boundingBox(),x=knob.x+knob.width/2,y=knob.y+knob.height/2;await shot('4-writing');
  // Chrome ignores a tap right after a quick swipe, so the next one comes a moment later.
  const cdp=await context.newCDPSession(page),touch=(type,points)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints:points});
  await touch('touchStart',[{x,y}]);for(let i=1;i<=6;i++)await touch('touchMove',[{x:x-i*25,y:y-i*15}]);await touch('touchEnd',[]);await wait(700);const after=await size();assert(Math.abs(before-150-after)<12,'smaller by the finger: '+before+' '+after);
  await page.locator('.nb-tools button[aria-label="插入"]').tap();await shot('5-insert');await page.locator('.nb-pop button',{hasText:'水平线'}).tap();
  assert(await page.evaluate(()=>{const bar=document.querySelector('.nb-tools').getBoundingClientRect();return bar.bottom<=innerHeight+1&&bar.top>innerHeight-80;}),'the toolbar is at the bottom');
  // Going back asks first; saying no stays.
  accept=false;await page.goBack();await wait(150);assert(asked.length===1&&await $('.nb-write').isVisible(),'asked and stayed');accept=true;
  await page.locator('.nb-sub button',{hasText:'保存'}).tap();await $('.nb-layer .nb-code').waitFor();await wait(200);assert((await $('.nb-layer .nb-body').innerText()).includes('手机上加的'),'shown as saved');
  await page.waitForFunction(()=>true);for(let i=0;i<40&&!(await saved('Handler 消息机制'))?.body.includes('手机上加的');i++)await wait(100);
  const value=await saved('Handler 消息机制');assert(value.body.includes('手机上加的')&&value.body.includes('<hr>')&&/data-s="width: \d+(\.\d+)?%/.test(value.body),'saved on the server: '+value.body);same([value.folder,value.tag],['f-android','面试'],'where it was');
  for(let i=0;i<40&&state.parts.size<2;i++)await wait(100);same(state.parts.size,2,'the new picture went up');
  await page.goBack();await wait(150);assert(!await $('.nb-layer').isVisible(),'back at the list');same(await $('.nb-sub h2').innerText().then(text=>text.split('\n')[0]),'Android','in the folder it was opened from');
  // A new note and a new folder.
  await page.locator('#tab-notebook button[aria-label="新建"]').tap();await page.locator('.nb-pop button',{hasText:'新建子文件夹'}).tap();await $('.nb-dialog input').fill('性能');await page.locator('.nb-dialog .primary').tap();await wait(100);same(await texts('.nb-folder span'),['四大组件','性能'],'a new folder');
  await page.locator('#tab-notebook button[aria-label="新建"]').tap();await page.locator('.nb-pop button',{hasText:'新建笔记'}).tap();await page.keyboard.type('手机新笔记');await $('.nb-write').tap();await page.keyboard.type('第一行');await page.locator('.nb-sub button',{hasText:'保存'}).tap();await $('.nb-layer article').waitFor();same(await $('.nb-layer h1').innerText(),'手机新笔记','opened once saved');
  // Moved, then deleted and brought back from the trash.
  await page.locator('.nb-layer button[aria-label="更多"]').tap();await page.locator('.nb-pop button',{hasText:'移动到'}).tap();await page.locator('.nb-pick button',{hasText:'性能'}).tap();await shot('6-move');await page.locator('.nb-dialog .primary').tap();await wait(100);same(await $('.nb-layer h2').innerText(),'Android › 性能','moved');
  await page.locator('.nb-layer button[aria-label="更多"]').tap();await page.locator('.nb-pop button',{hasText:'删除'}).tap();await wait(200);assert(!await $('.nb-layer').isVisible(),'closed');
  await $('.tab-btn[data-tab="me"]').tap();await $('#me-trash').tap();same(await texts('#me-sub-list .row-title'),['手机新笔记'],'in the trash');await page.locator('#me-sub-list .row-main').tap();await page.waitForFunction(()=>document.querySelector('#sheet-body .nb-body')?.textContent==='第一行');await shot('7-trash');
  await page.locator('#sheet-actions button',{hasText:'恢复'}).tap();await wait(500);await $('.tab-btn[data-tab="notebook"]').tap();await wait(100);
  await page.locator('#tab-notebook input[type=search]').fill('第一行');same(await texts('.nb-item-title'),['手机新笔记'],'found by its text');
  // Offline and after a reload everything is still there, pictures too.
  await wait(1800);state.parts.clear();await page.reload();await $('.tab-btn[data-tab="notebook"]').tap();await page.locator('.nb-item',{hasText:'Handler'}).first().tap();await page.waitForFunction(()=>[...document.querySelectorAll('.nb-layer img')].length===2&&[...document.querySelectorAll('.nb-layer img')].every(img=>img.naturalWidth>0));
  same(errors,[],'page errors');console.log('phone notebook ok');
 }catch(e){if(shots&&page)await page.screenshot({path:path.join(shots,'phone-failed.png')});throw e;}
 finally{await browser.close();server.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
