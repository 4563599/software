// The phone page (t-notes/mobile) against a stand-in for the sync server (the same /v1 rules as server/server.py,
// which needs Python and so cannot run on this computer), in Chrome with a phone's screen and touch. The vault is
// made with the real crypto.js, so logging in, decrypting, editing and syncing are the real thing.
const assert=(ok,message)=>{if(!ok)throw Error(message);};
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),os=require('node:os'),zlib=require('node:zlib');
const {chromium,devices}=require('playwright');
const answer=require('./fake_records.cjs');
const root=path.join(__dirname,'..'),shots=process.env.TNOTES_MOBILE_SHOTS||'';
// The same headers server.py sends with the page, so the page is tested under the same rules.
const policy="default-src 'self'; img-src 'self' data: https://webquoteklinepic.eastmoney.com/GetPic.aspx; style-src 'self'; script-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; manifest-src 'self'";
const files={'/':'mobile/index.html','/index.html':'mobile/index.html','/app.js':'mobile/app.js','/style.css':'mobile/style.css','/manifest.webmanifest':'mobile/manifest.webmanifest','/crypto.js':'client/web/crypto.js','/rich.js':'client/web/rich.js','/grammar.js':'client/web/grammar.js','/bank.js':'client/web/bank.js','/icon.svg':'client/web/icon.svg'};
files['/stocks.js']='client/web/stocks.js';
const types={'.html':'text/html; charset=utf-8','.js':'text/javascript; charset=utf-8','.css':'text/css; charset=utf-8','.svg':'image/svg+xml','.webmanifest':'application/manifest+json'};

function fakeServer(){
 const state={user:null,records:new Map(),sessions:new Map(),puts:0,blobs:new Map(),blobGets:0,answers:[]};
 const send=(res,code,data)=>{const raw=Buffer.from(JSON.stringify(data));res.writeHead(code,{'Content-Type':'application/json; charset=utf-8','Content-Length':raw.length,'Cache-Control':'no-store'});res.end(raw);};
 const server=http.createServer((req,res)=>{
  const url=new URL(req.url,'http://x');
  if(req.method==='GET'&&files[url.pathname]){
   const file=path.join(root,files[url.pathname]),raw=fs.readFileSync(file);
   res.writeHead(200,{'Content-Type':types[path.extname(file)],'Content-Length':raw.length,'Cache-Control':'no-cache','Content-Security-Policy':policy,'X-Content-Type-Options':'nosniff','Referrer-Policy':'no-referrer'});return res.end(raw);
  }
  let body='';req.on('data',chunk=>body+=chunk);req.on('end',()=>{
   try{
    const data=body?JSON.parse(body):{};
    const owner=()=>{const session=state.sessions.get((req.headers.authorization||'').replace('Bearer ',''));if(!session||session<Date.now())throw [401,'Session expired'];return true;};
    if(req.method==='GET'&&url.pathname==='/v1/profile'){if(!state.user||url.searchParams.get('name')!==state.user.name)throw [404,'Vault not found'];const {id,name,salt,check}=state.user;return send(res,200,{id,name,salt,check,kdf:'pbkdf2-sha256-hkdf-v1'});}
    if(req.method==='POST'&&url.pathname==='/v1/login'){
     if(!state.user||data.name!==state.user.name||crypto.createHash('sha256').update(String(data.auth)).digest('hex')!==state.user.authHash)throw [401,'Invalid credentials'];
     const token=crypto.randomBytes(16).toString('hex');state.sessions.set(token,Date.now()+3600000);return send(res,200,{token});
    }
    if(req.method==='GET'&&url.pathname==='/v1/records'){owner();const found=answer(url.searchParams,state.records.values());state.answers.push(found);return send(res,200,found);}
    if(req.method==='PUT'&&url.pathname==='/v1/records'){
     owner();const row=state.records.get(data.id);state.puts++;
     if(row&&JSON.stringify(row.envelope)===JSON.stringify(data.envelope))return send(res,200,{id:data.id,rev:row.rev});
     if((!row&&data.base!==0)||(row&&row.rev!==data.base))throw [409,'Revision conflict'];
     const rev=(row?row.rev:0)+1;state.records.set(data.id,{id:data.id,rev,envelope:data.envelope,updated:Date.now()});return send(res,200,{id:data.id,rev});
    }
    if(req.method==='GET'&&url.pathname==='/v1/stocks/intraday'){
     owner();
     const day=url.searchParams.get('date');
     if(!day||day===state.market.date)return send(res,200,state.market);
     if(day===state.history?.date)return send(res,200,state.history);
     throw [404,'No market snapshot'];
    }
    // The blob store (AI records and the grammar books); the page only reads it.
    if(req.method==='GET'&&url.pathname==='/v1/blobs'){
     owner();const id=url.searchParams.get('id');
     if(!id)return send(res,200,{items:[...state.blobs].map(([id,row])=>({id,rev:row.rev,size:JSON.stringify(row.envelope).length,updated:0})),used:0,limit:33554432});
     state.blobGets++;const row=state.blobs.get(id);if(!row)throw [404,'Not found'];return send(res,200,{id,rev:row.rev,envelope:row.envelope,updated:0});
    }
    throw [404,'Not found'];
   }catch(e){if(Array.isArray(e))return send(res,e[0],{error:e[1]});send(res,500,{error:String(e.message||e)});}
  });
 });
 return {server,state};
}

(async()=>{
 const {derive,encrypt,decrypt,randomSalt}=await import('file:///'+path.join(root,'client','web','crypto.js').replace(/\\/g,'/'));
 const master='phone-test-'+crypto.randomBytes(6).toString('hex');
 const {server,state}=fakeServer();
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
 const origin='http://127.0.0.1:'+server.address().port;
 // The vault, as the desktop would have made it.
 const profile={id:crypto.randomUUID(),name:'qa-phone',salt:randomSalt()};
 const keys=await derive(master,profile.salt);
 profile.check=await encrypt(keys.key,profile.id,'check',{ok:'tnotes-v1'});
 state.user={...profile,authHash:crypto.createHash('sha256').update(keys.auth).digest('hex')};
 const now=Date.now(),base={tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',done:false,deleted:false};
 const table='| 类名 | 位置 | 后面怎么做 |\n| --- | --- | --- |\n| `ChargerInfoState` | Repo.kt:108 | 等后端给字段名 |\n| `MoreSettingsActivity` | More.kt:443 | 需要确认 |';
 const seed={
  note:{...base,kind:'note',title:'部署笔记',body:'1. git pull\n2. npm ci\n访问 https://example.com/health',tag:'运维',pinned:true,created:now-5000,updated:now-5000},
  summary:{...base,kind:'note',title:'TODO 总结',body:table,created:now-6000,updated:now-6000},
  prompt:{...base,kind:'prompt',title:'翻译提示词',body:'把下面的 {{语言}} 文字翻译成中文：\n{{原文}}',created:now-7000,updated:now-7000},
  account:{...base,kind:'password',title:'公司邮箱',account:'someone@example.com',password:'Secret-123!',site:'mail.example.com',body:'每 90 天改一次密码',created:now-8000,updated:now-8000},
  config:{...base,kind:'config',title:'同步配置',body:'server:\n  port: 47321   # 本机端口\nsync:\n  interval: 60',note:'换服务器时改 sync.remote',created:now-9000,updated:now-9000},
  todo1:{...base,kind:'todo',title:'设置页添加2项',body:table,tag:'2.9.5',created:now-1000,updated:now-1000},
  todo2:{...base,kind:'todo',title:'买牛奶',created:now-2000,updated:now-2000},
  todo3:{...base,kind:'todo',title:'发布测试包',tag:'工作',done:true,doneAt:now-500,created:now-3000,updated:now-500},
  old:{...base,kind:'note',title:'旧笔记',body:'不要了',deleted:true,created:now-10000,updated:now-10000},
  // 题库: the list of categories (never shown itself), one question sorted, one waiting in 待整理.
  catalog:{...base,kind:'bank-catalog',title:'题库分类',body:'',categories:[{name:'Java',subs:['面向对象','集合']},{name:'Kotlin',subs:['协程']}],created:now-9500,updated:now-9500},
  question:{...base,kind:'question',title:'抽象类与接口的区别？',body:'抽象类回答“**它是什么**”。\n\n## 语法区别\n\n| 对比 | 抽象类 | 接口 |\n| --- | --- | --- |\n| 关键字 | `abstract class` | `interface` |\n| 使用 | `extends`，只能继承一个 | `implements`，可以实现多个 |\n\n```java\npublic abstract class Animal {\n    protected String name;              // 可以有普通成员变量\n\n    public abstract void speak();       // 子类必须实现\n}\n```\n\n1. 有共同代码用抽象类\n2. 只约定能力用接口',category:'Java',subs:['面向对象'],qtype:'interview',level:1,from:'Claude',created:now-9100,updated:now-9100},
  waiting:{...base,kind:'question',title:'协程是什么？',body:'挂起函数不阻塞线程。\n\n```\nsuspend fun load() = delay(100)\n```',category:'Kotlin',subs:['协程'],qtype:'point',from:'Codex',inbox:true,created:now-9200,updated:now-9200}
 };
 const ids={};
 for(const [key,value] of Object.entries(seed)){const id=crypto.randomUUID();ids[key]=id;state.records.set(id,{id,rev:1,envelope:await encrypt(keys.key,profile.id,id,value),updated:now});}
 const serverValue=async id=>{const row=state.records.get(id);return row?decrypt(keys.key,profile.id,id,row.envelope):null;};
 // 语法学习 books, published the way the desktop's notes backend does it (grammar.cjs) from made-up archives, one per
 // tool (Claude or Codex) as the AI records keep them.
 const rawKey=Buffer.from((await derive(master,profile.salt,true)).material,'base64');
 const {createGrammar}=require(path.join(root,'client','grammar.cjs')),aiSync=require(path.join(root,'client','ai-sync.cjs'));
 const lessonAnswer=(feature,file,names)=>['> **功能**：'+feature,'','## 1 / 1　'+file,'……','','---','','## 语法学习（按主题分组）','','### 一、空安全','',
  ...names.flatMap((name,i)=>['#### '+(i+1)+'. '+name+'（Kotlin 独有）','- **代码**：`val a = b ?: c`','','| 写法 | 结果 |','| --- | --- |','| `a ?: b` | a 是 null 时得到 b |','',
   '```kotlin','val name: String? = null','val label = if (name == null) "未知" else name.trim()          // name 是 null 时显示 未知，否则去掉首尾空格','```','']),'---','','收尾'].join('\n');
 async function publishLessons(list){
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'phone-grammar-'));
  try{
   const ticks=(d,h,m)=>Date.UTC(d.getFullYear(),d.getMonth(),d.getDate(),h,m)*10000+621355968000000000;
   fs.mkdirSync(path.join(dir,'sessions'));
   for(const source of ['Claude','Codex']){
    const records=list.filter(l=>(l.source||'Claude')===source).map(l=>({Question:'/kte',Answer:lessonAnswer(l.feature,l.file,l.names),QuestionTicks:ticks(l.day,l.h,l.m)}));
    if(records.length)fs.writeFileSync(path.join(dir,'sessions',source+'.json.gz'),zlib.gzipSync(JSON.stringify({Session:source,Project:'evchargo',Source:source,Records:records})));
   }
   const remote=new Map([...state.blobs].map(([id,row])=>[id,{id,rev:row.rev}]));
   await createGrammar({root:dir}).sync({key:rawKey,vault:profile.id,remote,unseal:aiSync.unseal,pack:aiSync.pack,unpack:aiSync.unpack,
    fetchBlob:async id=>{const row=state.blobs.get(id);return row?{id,rev:row.rev,envelope:row.envelope}:null;},
    putBlob:async(id,plain)=>{const rev=(state.blobs.get(id)?.rev||0)+1;state.blobs.set(id,{rev,envelope:aiSync.seal(rawKey,profile.id,id,plain)});remote.set(id,{id,rev});return rev;}});
  }finally{fs.rmSync(dir,{recursive:true,force:true});}
 }
 const weekdayName=d=>(d.getFullYear()===new Date().getFullYear()?'':d.getFullYear()+'年')+(d.getMonth()+1)+'月'+d.getDate()+'日  '+['星期日','星期一','星期二','星期三','星期四','星期五','星期六'][d.getDay()];
 const lessonDays=[0,-3].map(offset=>{const d=new Date();d.setDate(d.getDate()+offset);return d;});

 const browser=await chromium.launch({headless:true,channel:'chrome'});
 const errors=[];
 try{
  const context=await browser.newContext({...devices['Pixel 7'],locale:'zh-CN'});
  await context.grantPermissions(['clipboard-read','clipboard-write'],{origin});
  const page=await context.newPage();
  let expectedMissingURL='';
  page.on('pageerror',e=>errors.push(e.message));page.on('console',m=>{
   if(m.type()!=='error')return;
   if(expectedMissingURL&&m.location().url===expectedMissingURL&&m.text().includes('404'))return;
   errors.push(m.text());
  });
  let typed='';page.on('dialog',d=>d.type()==='prompt'?d.accept(typed):d.accept());
  const shot=async name=>{if(shots)await page.screenshot({path:path.join(shots,name+'.png')});};
  // Windows hands clipboard text back with CRLF line ends.
  const clipboard=async()=>(await page.evaluate(()=>navigator.clipboard.readText())).replace(/\r\n/g,'\n');
  const toast=text=>page.waitForFunction(wanted=>{const box=document.getElementById('toast');return box.classList.contains('show')&&box.textContent.includes(wanted);},text,{timeout:8000});
  const row=(list,title)=>page.locator('#'+list+' .row',{has:page.locator('.row-title span',{hasText:title})});
  const titles=list=>page.locator('#'+list+' .row-title span').allTextContents();
  // The list catches up with changes a moment after a row closes; a swipe starts once it has.
  const swipe=async(list,title)=>{
   await page.waitForTimeout(600);await row(list,title).locator('.row-main').waitFor();
   const box=await row(list,title).locator('.row-main').boundingBox();const y=box.y+box.height/2;
   await page.mouse.move(box.x+box.width-30,y);await page.mouse.down();
   for(let step=1;step<=8;step++)await page.mouse.move(box.x+box.width-30-step*25,y);
   await page.mouse.up();await page.waitForTimeout(300);
  };
  const sheetOpen=()=>page.waitForFunction(()=>document.getElementById('sheet-layer').classList.contains('show'));
  const sheetClosed=()=>page.waitForFunction(()=>document.getElementById('sheet-layer').hidden);
  const synced=async()=>{await page.waitForFunction(()=>/已同步/.test(document.getElementById('sync-line').textContent),null,{timeout:15000});};

  // Logging in: a wrong master password is refused; the right one opens the vault and syncs it down.
  await page.goto(origin);
  await page.locator('#login').waitFor({state:'visible'});
  await shot('01-login');
  await page.locator('#login-name').fill('qa-phone');await page.locator('#login-master').fill('wrong-password');await page.locator('#login-submit').click();
  await page.waitForFunction(()=>document.getElementById('login-error').textContent.includes('主密码不对'),null,{timeout:20000});
  await page.locator('#login-master').fill(master);await page.locator('#login-submit').click();
  await page.locator('#app').waitFor({state:'visible',timeout:20000});await synced();
  // 全部 leaves out to-dos and configs (they are features of their own), pinned first; the trash is not listed.
  assert(JSON.stringify(await titles('record-list'))==='["部署笔记","TODO 总结","翻译提示词","公司邮箱"]','全部 shows the wrong records: '+JSON.stringify(await titles('record-list')));
  await shot('02-records');
  await page.locator('#record-chips .chip',{hasText:'配置'}).click();
  assert(JSON.stringify(await titles('record-list'))==='["同步配置"]','配置 does not show the config');
  await page.locator('#record-chips .chip',{hasText:'全部'}).click();
  await page.locator('#record-search').fill('someone');assert(JSON.stringify(await titles('record-list'))==='["公司邮箱"]','Search by account failed');
  await page.locator('#record-search').fill('');

  // A tap opens the record in the sheet: a table becomes cards on the phone; copying puts the Markdown on the clipboard.
  await row('record-list','TODO 总结').locator('.row-text').click();await sheetOpen();
  const cards=await page.evaluate(()=>{const td=document.querySelector('#sheet-body .md-table td:nth-child(2)');return {rows:document.querySelectorAll('#sheet-body tbody tr').length,display:td&&getComputedStyle(td).display,label:td?.dataset.label};});
  assert(cards.rows===2&&cards.display==='block'&&cards.label==='位置','The table is not shown as cards: '+JSON.stringify(cards));
  await shot('03-sheet-table');
  await page.locator('#sheet-actions button',{hasText:'复制'}).click();await toast('已复制');
  { const got=await clipboard(); assert(got===seed.summary.body,'Copy did not give the Markdown text: '+JSON.stringify(got).slice(0,200)); }
  // Dragging the top edge down closes the sheet; the back gesture does too.
  const grip=await page.locator('#sheet-grip').boundingBox();
  await page.mouse.move(grip.x+grip.width/2,grip.y+10);await page.mouse.down();await page.mouse.move(grip.x+grip.width/2,grip.y+80,{steps:4});await page.mouse.move(grip.x+grip.width/2,grip.y+200,{steps:4});await page.mouse.up();
  await sheetClosed();
  await row('record-list','部署笔记').locator('.row-text').click();await sheetOpen();
  assert(await page.locator('#sheet-body a.web-link').getAttribute('href')==='https://example.com/health','A web address in a note is not a link');
  // A short note still opens a sheet of some height, its text on a card reaching down to the buttons.
  await page.waitForTimeout(350);
  { const size=await page.evaluate(()=>{const sheet=document.getElementById('sheet').getBoundingClientRect(),body=document.getElementById('sheet-body').getBoundingClientRect(),card=document.querySelector('#sheet-body .note-card').getBoundingClientRect();return {sheet:sheet.height,view:innerHeight,gap:body.bottom-card.bottom};});
    assert(size.sheet>=size.view*0.55&&size.gap>=0&&size.gap<=20,'A short note does not fill the sheet: '+JSON.stringify(size)); }
  await shot('03b-sheet-short');
  await page.goBack();await sheetClosed();

  // Sliding a row left shows 置顶 and 删除: pinning moves the record to the top, deleting puts it in the trash.
  await swipe('record-list','公司邮箱');
  assert(await row('record-list','公司邮箱').evaluate(el=>el.classList.contains('open')),'Sliding left did not open the row');
  await shot('04-row-swiped');
  await row('record-list','公司邮箱').locator('.row-actions .pin').click();await toast('已置顶');
  assert((await titles('record-list'))[0]==='公司邮箱'||(await titles('record-list'))[1]==='公司邮箱','A pinned record did not move up: '+JSON.stringify(await titles('record-list')));
  await swipe('record-list','翻译提示词');await row('record-list','翻译提示词').locator('.row-actions .del').click();await toast('已移到回收站');
  assert(await row('record-list','翻译提示词').count()===0,'A deleted record is still listed');
  await page.locator('.tab-btn[data-tab="me"]').click();await page.locator('#me-trash').click();
  assert(JSON.stringify(await titles('me-sub-list'))==='["翻译提示词","旧笔记"]','The trash is wrong: '+JSON.stringify(await titles('me-sub-list')));
  await page.locator('#me-sub-list .row',{hasText:'翻译提示词'}).locator('button[aria-label="恢复"]').click();await toast('已恢复');
  await page.locator('#me-back').click();await page.locator('#me-home').waitFor({state:'visible'});
  await page.locator('.tab-btn[data-tab="records"]').click();
  assert(await row('record-list','翻译提示词').count()===1,'Restoring did not bring the record back');

  // Accounts: the row copies the password; the sheet shows it hidden until asked.
  await row('record-list','公司邮箱').locator('button[aria-label="复制密码"]').click();await toast('已复制密码');
  assert(await clipboard()==='Secret-123!','The row did not copy the password');
  await row('record-list','公司邮箱').locator('.row-text').click();await sheetOpen();
  const passwordBox=page.locator('#sheet-body input[aria-label="密码"]');
  assert(await passwordBox.getAttribute('type')==='password','The password shows without being asked');
  await page.locator('#sheet-body button[aria-label="显示或隐藏密码"]').click();
  assert(await passwordBox.getAttribute('type')==='text'&&await passwordBox.inputValue()==='Secret-123!','Showing the password failed');
  await shot('05-sheet-account');
  await page.goBack();await sheetClosed();

  // A prompt with {{variables}}: the sheet fills them in and copies the result.
  await row('record-list','翻译提示词').locator('button[aria-label="填充变量后复制"]').click();await sheetOpen();
  await page.locator('#sheet-body input[aria-label="语言"]').fill('英语');await page.locator('#sheet-body input[aria-label="原文"]').fill('Hello');
  await page.locator('#sheet-actions button',{hasText:'复制结果'}).click();await toast('已复制');
  assert(await clipboard()==='把下面的 英语 文字翻译成中文：\nHello','The filled prompt is wrong: '+JSON.stringify(await clipboard()));
  await page.goBack();await sheetClosed();

  // A config shows its code with line numbers and coloured syntax, its 说明 under it.
  await page.locator('#record-chips .chip',{hasText:'配置'}).click();
  await row('record-list','同步配置').locator('.row-text').click();await sheetOpen();
  const code=await page.evaluate(()=>({lines:document.querySelectorAll('#sheet-body .code-line').length,comment:document.querySelector('#sheet-body .tk-comment')?.textContent,note:document.querySelector('#sheet-body .rich')?.textContent}));
  assert(code.lines===4&&code.comment==='# 本机端口'&&code.note==='换服务器时改 sync.remote','The config is not shown right: '+JSON.stringify(code));
  await shot('06-sheet-config');
  await page.goBack();await sheetClosed();
  await page.locator('#record-chips .chip',{hasText:'全部'}).click();

  // To-dos: a title and a note, a tag; checked off, a to-do folds under 已完成; 清除 moves the finished ones away.
  await page.locator('.tab-btn[data-tab="todo"]').click();
  assert(await page.locator('#todo-badge').textContent()==='2'&&await page.locator('#todo-count').textContent()==='2 条未完成','Wrong open count');
  await page.locator('#todo-title').fill('网络选择');await page.locator('#todo-body').fill('步骤一\n步骤二');await page.locator('#todo-tag').fill('2.9.5');
  await page.locator('#todo-submit').click();await row('todo-list','网络选择').waitFor();
  assert(await row('todo-list','网络选择').locator('.row-preview').textContent()==='步骤一'&&await row('todo-list','网络选择').locator('.pill').textContent()==='2.9.5','A new to-do lost its note or tag');
  assert(await page.locator('#todo-chips .chip',{hasText:'2.9.5'}).textContent()==='2.9.52','The tag filter does not count open to-dos');
  await shot('07-todos');
  await row('todo-list','买牛奶').locator('.check').click();await toast('已完成');
  assert(await page.locator('#todo-done-toggle').textContent()==='已完成 2','A finished to-do did not move under 已完成');
  await page.locator('#todo-clear').click();await toast('已移到回收站');
  assert(await page.locator('#todo-done-head').isHidden(),'清除 did not clear the finished to-dos');
  await swipe('todo-list','设置页添加2项');await row('todo-list','设置页添加2项').locator('.row-actions .pin').click();await toast('已置顶');

  // Editing: a new note, then a change to it, from the sheet.
  await page.locator('.tab-btn[data-tab="records"]').click();
  await page.locator('#new-record').click();await page.locator('#editor').waitFor({state:'visible'});
  // 内容 grows with its text, so all of it shows (no box scrolling inside the page), and shrinks back with it.
  const bodyBox=()=>page.locator('#ed-body').evaluate(e=>({height:e.clientHeight,content:e.scrollHeight}));
  const emptyBox=await bodyBox();
  await page.locator('#ed-body').fill(Array.from({length:16},(_,i)=>'第 '+(i+1)+' 行：需要一个几乎光头，添加1阴1阳被吃').join('\n'));
  const longBox=await bodyBox();
  assert(longBox.content<=longBox.height+1&&longBox.height>emptyBox.height*1.5,'A long 内容 does not show in full: '+JSON.stringify([emptyBox,longBox]));
  await shot('08-editor-long');
  await page.locator('#ed-title').fill('手机上新建');await page.locator('#ed-body').fill('第一行\n第二行');await page.locator('#ed-tag').fill('手机');
  const shortBox=await bodyBox();assert(Math.abs(shortBox.height-emptyBox.height)<=1,'内容 did not shrink back with its text: '+JSON.stringify([emptyBox,longBox,shortBox]));
  await page.locator('#editor-save').click();await toast('已保存');await page.locator('#editor').waitFor({state:'hidden'});
  await row('record-list','手机上新建').locator('.row-text').click();await sheetOpen();
  await page.locator('#sheet-actions button',{hasText:'编辑'}).click();await page.locator('#editor').waitFor({state:'visible'});
  assert(await page.locator('#sheet-layer').isHidden(),'The sheet stayed open under the editor');
  await page.locator('#ed-title').fill('手机上新建（改）');await page.locator('#editor-save').click();await toast('已保存');
  await row('record-list','手机上新建（改）').waitFor();

  // Everything reached the server encrypted, and reads back as written.
  // (The label may still say 已同步 from the sync before, so the server itself is watched.)
  await page.locator('#sync-now').click();
  let values=[];const byTitle=title=>values.find(v=>v&&v.title===title);
  for(const deadline=Date.now()+15000;Date.now()<deadline;await new Promise(resolve=>setTimeout(resolve,300))){
   values=await Promise.all([...state.records.keys()].map(serverValue));
   if(byTitle('手机上新建（改）')&&byTitle('网络选择')&&(await serverValue(ids.account)).pinned)break;
  }
  if(!byTitle('手机上新建（改）')){
   const seen=await page.evaluate(()=>({sync:document.getElementById('sync-line').textContent,errors:localStorage.getItem('tnotes-mobile-errors')}));
   throw Error('The edited note did not reach the server. Server titles: '+JSON.stringify(values.map(v=>v&&v.title))+' page: '+JSON.stringify(seen)+' puts: '+state.puts);
  }
  assert(byTitle('手机上新建（改）').body==='第一行\n第二行'&&byTitle('手机上新建（改）').tag==='手机','The edited note reached the server changed');
  assert(byTitle('网络选择')?.body==='步骤一\n步骤二'&&byTitle('网络选择').kind==='todo','The new to-do did not reach the server');
  assert((await serverValue(ids.account)).pinned===true&&(await serverValue(ids.todo2)).deleted===true&&(await serverValue(ids.todo1)).pinned===true,'Pin or delete did not reach the server');
  assert(![...state.records.values()].some(row=>JSON.stringify(row.envelope).includes('手机上新建')),'Plain text reached the server');
  // A change made on another device (the desktop) comes down on the next sync.
  const desktopValue={...seed.note,title:'部署笔记（电脑改）',updated:Date.now()};
  state.records.set(ids.note,{id:ids.note,rev:state.records.get(ids.note).rev+1,envelope:await encrypt(keys.key,profile.id,ids.note,desktopValue),updated:Date.now()});
  await page.locator('#sync-now').click();await synced();await row('record-list','部署笔记（电脑改）').waitFor();

  // 语法学习: the books the desktop publishes, one class of one day at a time, marked Claude or Codex; ‹ › and a
  // sideways swipe turn to the next, the name above lists them by day, a chip leads to its syntax. Code keeps its lines
  // whole and scrolls sideways.
  await publishLessons([{day:lessonDays[0],h:9,m:17,feature:'网络配置页',file:'DeviceCaroActivity.kt',names:['安全调用 `?.`','Elvis 操作符 `?:`']},
   {day:lessonDays[0],h:14,m:5,feature:'接地检测页',file:'EarthingSystemActivity.kt',source:'Codex',names:['安全调用 `?.`']},
   {day:lessonDays[1],h:20,m:40,feature:'设备列表',file:'DeviceListFragment.kt',names:['伴生对象 `companion object`']}]);
  assert([...state.blobs.values()].every(row=>!JSON.stringify(row.envelope).includes('网络配置页')),'A grammar book reached the server in plain text');
  const showing=name=>page.waitForFunction(name=>document.getElementById('grammar-date-text').textContent===name&&document.querySelector('#grammar-day .g-lesson'),name,{timeout:15000});
  const sub=()=>page.locator('#grammar-date-sub').textContent();
  await page.locator('.tab-btn[data-tab="grammar"]').click();
  await showing('EarthingSystemActivity.kt');
  assert(await sub()==='Codex'+weekdayName(lessonDays[0])+' · 1 个语法'&&await page.locator('#grammar-date-sub .g-source.codex').count()===1,'The newest class is not shown first: '+await sub());
  assert(await page.locator('#grammar-line').innerText()==='2 天 · 3 篇'&&await page.locator('#grammar-next').isDisabled()&&await page.locator('#grammar-prev').isEnabled(),'Grammar header is wrong');
  assert(await page.locator('#grammar-day .g-lesson').count()===1&&JSON.stringify(await page.locator('#grammar-day .g-chip').allInnerTexts())===JSON.stringify(['安全调用 ?.'])&&await page.locator('#grammar-day .md-table-wrap').count()===1,'The lesson page is incomplete');
  const codeBlock=await page.locator('#grammar-day .md-pre').first().evaluate(e=>({whiteSpace:getComputedStyle(e).whiteSpace,scrolls:e.scrollWidth>e.clientWidth,width:Math.round(e.getBoundingClientRect().width),card:Math.round(e.closest('.g-lesson').clientWidth)}));
  assert(codeBlock.whiteSpace==='pre'&&codeBlock.scrolls&&codeBlock.width===codeBlock.card,'Code lines are broken, or the block is not as wide as the card: '+JSON.stringify(codeBlock));
  await shot('20-grammar');
  const swipeLesson=(selector,dx)=>page.evaluate(([selector,dx])=>{
   const area=document.getElementById('grammar-day'),target=area.querySelector(selector)||area,at=(x,y)=>new Touch({identifier:1,target,clientX:x,clientY:y});
   target.dispatchEvent(new TouchEvent('touchstart',{touches:[at(200,400)],changedTouches:[at(200,400)],bubbles:true}));
   target.dispatchEvent(new TouchEvent('touchend',{touches:[],changedTouches:[at(200+dx,410)],bubbles:true}));
  },[selector,dx]);
  await swipeLesson('.md-pre',160);await page.waitForTimeout(300);
  assert(await page.locator('#grammar-date-text').textContent()==='EarthingSystemActivity.kt','A swipe in code that scrolls sideways turned the page');
  await swipeLesson('.g-meta',160);await showing('DeviceCaroActivity.kt');
  assert((await sub()).startsWith('Claude'+weekdayName(lessonDays[0]))&&await page.locator('#grammar-day .g-lesson').count()===1,'Another class of the same day is not shown on its own');
  await swipeLesson('.g-meta',160);await showing('DeviceListFragment.kt');
  assert(await page.locator('#grammar-prev').isDisabled(),'Swiping right did not reach the oldest');
  await swipeLesson('.g-meta',-160);await showing('DeviceCaroActivity.kt');
  await page.locator('#grammar-prev').click();await showing('DeviceListFragment.kt');
  await page.locator('#grammar-next').click();await showing('DeviceCaroActivity.kt');
  await page.locator('#grammar-date').click();await page.locator('#grammar-days').waitFor({state:'visible'});
  assert(await page.locator('#grammar-days .g-day-head').count()===2&&await page.locator('#grammar-days .g-entry').count()===3&&await page.locator('#grammar-day').isHidden(),'The list does not show each class under its day');
  assert((await page.locator('#grammar-days .g-entry.active').innerText()).includes('DeviceCaroActivity.kt')&&await page.locator('#grammar-days .g-source.codex').count()===1,'The list does not mark the open class or the tool');
  await shot('21-grammar-days');
  await page.locator('#grammar-days .g-entry').nth(2).click();await page.locator('#grammar-days').waitFor({state:'hidden'});
  await showing('DeviceListFragment.kt');
  // The back gesture closes the list.
  await page.locator('#grammar-date').click();await page.locator('#grammar-days').waitFor({state:'visible'});
  await page.goBack();await page.locator('#grammar-days').waitFor({state:'hidden'});
  await page.locator('#grammar-next').click();await showing('DeviceCaroActivity.kt');
  await page.locator('#grammar-day .g-chip').nth(1).click();
  await page.waitForFunction(()=>[...document.querySelectorAll('#grammar-day .md-h')].some(h=>h.classList.contains('g-flash')&&h.textContent.startsWith('2. Elvis')));
  const bookReads=state.blobGets;
  await page.locator('.tab-btn[data-tab="records"]').click();

  // Remembered: reopening the page goes straight in, with the records kept on the phone.
  await page.reload();await page.locator('#app').waitFor({state:'visible',timeout:20000});await row('record-list','手机上新建（改）').waitFor().catch(()=>{});
  assert(await page.locator('#login').isHidden()&&await row('record-list','手机上新建（改）').count()===1,'The remembered phone did not reopen the vault');
  // The books were kept on the phone: the lessons show again without downloading them a second time.
  await page.locator('.tab-btn[data-tab="grammar"]').click();
  await showing('EarthingSystemActivity.kt');
  await page.waitForFunction(()=>!/正在读取/.test(document.getElementById('grammar-line').textContent),null,{timeout:15000});
  assert(state.blobGets===bookReads,'Unchanged grammar books were downloaded again');
  // The phone has only a vault key and the authenticated blob endpoint, never Excel or the QMT API.
  const stockId='22d5f872-9c0a-48d8-99cf-a6ecf0a4ba56';
  const day=n=>new Date(now+8*3600000-n*86400000).toISOString().slice(0,10).replaceAll('-','');
  const stock=(code,name,reason)=>({code,name,boards:'2连板',gain:'10.01%',time:'09:30',reasons:[reason]});
  const rows=[stock('000001','星海电子','新一代半导体材料'),stock('000002','明远科技','智能制造'),stock('000003','银山股份','电力设备')];
  const pick=(s,i)=>({code:s.code,body_center_ma5_avg_pct_10d:[1.73,4.21,null][i]});
  async function publishStocks(edition,rev){
   const week=[0,3,7].map(n=>({date:day(n),edition,time:'15:32',sections:[
    {title:'市场焦点股',rows},{title:'机器人',attribution:'归因：产业升级',rows:[stock('000002','明远科技',n?'历史题材':'机器人组件')]}
   ],focus:n?null:{date:day(0),matches:rows.map(pick)}}));
   const iv=crypto.randomBytes(12),additionalData=Buffer.from('tnotes-stocker-v1:'+profile.id);
   const data=await crypto.webcrypto.subtle.encrypt({name:'AES-GCM',iv,additionalData},keys.key,zlib.gzipSync(JSON.stringify(week)));
   state.blobs.set(stockId,{rev,envelope:{iv:iv.toString('base64'),data:Buffer.from(data).toString('base64')}});
  }
  const oldPuts=state.puts;
  const live=(s,yin,gain)=>({code:s.code,name:s.name,yin_count_20:yin,today_change:gain});
  state.market={success:true,date:day(0),snapshot_at:'2026-12-25 14:29:15',
    five_pull_yin_yang:{updated_at:'2026-12-25 14:29:16',stocks:[
     {code:'600888',name:'重心独立',today_change:1.35,body_center_ma5_avg_pct_10d:5.129},
     {code:'000002',name:'明远科技',today_change:7.15,body_center_ma5_avg_pct_10d:0,nearly_bare_yin_yang_10d:true}
    ]},
    stocks:[live({name:'盘中独立',code:'600519'},0,5),live(rows[1],4,7.15)]};
  const charts=[];
  await page.route('https://webquoteklinepic.eastmoney.com/GetPic.aspx?*',async route=>{
   const req=route.request(),url=new URL(req.url());
   charts.push({id:url.searchParams.get('nid'),kind:url.searchParams.get('imageType'),headers:req.headers()});
   if(process.env.TNOTES_TEST_MARKET_LIVE==='1')return route.continue();
   return route.fulfill({contentType:'image/svg+xml',body:'<svg xmlns="http://www.w3.org/2000/svg" width="520" height="365"/>'});
  });
  await publishStocks('午间',1);
  await page.locator('.tab-btn[data-tab="stocks"]').click();
  const stockLine=page.locator('#stock-line'),summary=page.locator('#stock-tables .stock-group').first();
  await stockLine.filter({hasText:'午间版'}).waitFor();
  const intraday=page.locator('#stock-live .st-primary'),center=page.locator('#stock-live .st-center');
  const barefoot=page.locator('#stock-live .st-barefoot');
  await intraday.getByText('盘中独立').waitFor();
  assert((await intraday.locator('tbody strong').allTextContents()).join(',')==='盘中独立,明远科技','Intraday depends on Excel');
  assert((await intraday.innerText()).includes('智能制造 / 机器人组件'),'Intraday join failed');
  assert((await center.locator('tbody strong').allTextContents()).join(',')==='重心独立,明远科技','Center must not intersect with the workbook or the primary list');
  assert((await center.locator('.st-center-rule').innerText()).includes('收盘价 ≥ 开盘价，且不能跌停'),'Missing candle criteria');
  assert((await barefoot.locator('tbody strong').allTextContents()).join(',')==='明远科技','Wrong reference-day subset');
  assert((await barefoot.innerText()).includes('智能制造 / 机器人组件'),'Missing reasons in barefoot subset');
  assert((await center.innerText()).includes('智能制造 / 机器人组件')&&(await center.innerText()).includes('+5.13%'),'Missing center metrics or reasons');
  assert(await center.locator('th[aria-sort="descending"]').count()===1,'Missing average distance sort');
  assert(await page.locator('#stock-days button').count()===2,'Expired reports must be hidden');
  assert((await summary.locator('tbody strong').allTextContents()).join(',')==='明远科技,星海电子,银山股份','Wrong focus order or duplicate stock');
  assert((await summary.innerText()).includes('智能制造 / 机器人组件'),'Missing merged reasons');
  const reads=state.blobGets;
  await page.locator('#stock-refresh').click();
  await page.locator('#stock-refresh:enabled').waitFor();
  assert(state.blobGets===reads,'An unchanged report was downloaded again');
  const cached=await page.evaluate(id=>new Promise((resolve,reject)=>{
   const open=indexedDB.open('tnotes-mobile');
   open.onerror=()=>reject(open.error);
   open.onsuccess=()=>{
    const db=open.result,request=db.transaction('kv').objectStore('kv').get('stocker-v1:'+id);
    request.onsuccess=()=>{resolve(request.result);db.close();};
    request.onerror=()=>reject(request.error);
   };
  }),profile.id);
  assert(cached?.envelope?.data===state.blobs.get(stockId).envelope.data&&!JSON.stringify(cached).includes('明远科技'),'Invalid encrypted report cache');
  await shot('22-stocker');
  assert(!charts.length,'Charts should load only on tap');
  const chart=page.locator('#stock-kline');
  const checkChart=async(cell,nid)=>{
   await cell.tap();
   await page.waitForFunction(nid=>{
    const img=document.querySelector('#stock-kline img');
    return img.complete&&img.naturalWidth>0&&!img.hidden&&img.src.includes('nid='+nid+'&');
   },nid,{timeout:9000});
   assert(charts.some(r=>r.id===nid)&&charts.every(r=>r.kind==='KXL'&&!r.headers.authorization&&!r.headers.referer),'Unexpected chart request');
   const box=await chart.boundingBox(),row=await cell.boundingBox(),bar=await page.locator('#tabbar').boundingBox();
   assert(box.width>=page.viewportSize().width-8&&box.x>=0&&box.y>=0&&box.y+box.height<=bar.y,'Chart clipped');
   assert(box.y>=row.y+row.height||box.y+box.height<=row.y,'Chart covered selected row');
  };
  const liveCell=intraday.locator('tbody tr').first().locator('td').last();
  await checkChart(liveCell,'1.600519');
  await shot('23-phone-live-chart');
  state.market.stocks[0].today_change=5.42;
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await intraday.getByText('+5.42%').waitFor();
  assert(await intraday.locator('tr.is-kline-open').getAttribute('data-stock-code')==='600519'&&await chart.isVisible(),'Chart lost its row during intraday refresh');
  await checkChart(intraday.locator('tbody tr').nth(1).locator('td').nth(2),'0.000002');
  await intraday.locator('tbody tr').nth(1).locator('td').first().tap();
  assert(await chart.isHidden(),'Second tap should close chart');
  await checkChart(barefoot.locator('tbody td').first(),'0.000002');
  await shot('26-phone-barefoot-chart');
  state.market.five_pull_yin_yang.stocks[1].nearly_bare_yin_yang_10d=false;
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await barefoot.getByText('暂无符合条件的股票').waitFor();
  assert(await chart.isHidden()&&await center.locator('tbody tr').count()===2,'Chart should close when the stock leaves the subset');
  await checkChart(center.locator('tbody tr').first().locator('td').nth(1),'1.600888');
  await shot('25-phone-center-chart');
  await checkChart(center.locator('tbody tr').nth(1).locator('td').last(),'0.000002');
  state.market.five_pull_yin_yang.stocks[1].today_change=7.88;
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));
  await center.getByText('+7.88%').waitFor();
  assert(await center.locator('tr.is-kline-open').count()===1&&await intraday.locator('tr.is-kline-open').count()===0,'Chart moved to the other list on refresh');
  await chart.tap();
  await checkChart(summary.locator('tbody tr').nth(1).locator('td').first(),'0.000001');
  await shot('24-phone-picks-chart');
  await chart.tap();
  const theme=page.locator('#stock-tables .stock-group').last().locator('tbody td').last();
  await theme.evaluate(cell=>cell.scrollIntoView({block:'center'}));
  await checkChart(theme,'0.000002');
  assert((await chart.boundingBox()).y<(await theme.boundingBox()).y,'Last-row chart should open above the selection');
  await chart.tap();
  await page.locator('#tab-stocks').evaluate(tab=>tab.scrollTop=0);
  await checkChart(liveCell,'1.600519');
  await page.locator('#tab-stocks .tab-title h1').tap();
  assert(await chart.isHidden(),'Outside tap should close chart');
  for(const width of [320,390,430]){
   await page.setViewportSize({width,height:820});
   assert(await page.evaluate(()=>{
    const [dates,tools,market]=['stock-days','stock-tools','stock-live'].map(id=>document.getElementById(id).getBoundingClientRect());
    const [primary,barefoot,center,excel]=['.st-primary','.st-barefoot','.st-center','#stock-tables'].map(s=>document.querySelector(s).getBoundingClientRect());
    return tools.height>0&&dates.bottom<=tools.top&&tools.bottom<=market.top&&primary.bottom<=barefoot.top&&barefoot.bottom<=center.top&&center.bottom<=excel.top;
   }),'Search must be between dates and intraday at '+width);
   assert(await page.evaluate(()=>['.tabbar','#tab-stocks','#stock-live table','#stock-tables table'].every(s=>{const n=document.querySelector(s);return n.scrollWidth<=n.clientWidth+1;})),'Stock layout overflow at '+width);
  }
  await page.setViewportSize(devices['Pixel 7'].viewport);
  await page.locator('#stock-search').fill('半导体');
  assert(await summary.locator('tbody tr').count()===1,'Reason search failed');
  await page.locator('#stock-search').fill('');
  await page.locator('#stock-sector').selectOption('机器人');
  assert(await page.locator('#stock-tables .stock-group').count()===2,'Sector filter failed');
  state.history={...state.market,date:day(3),stocks:[live(rows[1],2,8.33)],five_pull_yin_yang:{unavailable:404}};
  await page.locator('#stock-days button').nth(1).click();
  await intraday.getByText('+8.33%').waitFor();
  assert((await center.innerText()).includes('当日暂无5拉升重心快照')&&await center.locator('tbody tr').count()===0,'Center reused previous date');
  assert((await barefoot.innerText()).includes('当日暂无5拉升重心快照'),'Missing snapshot misrepresented as empty subset');
  assert((await intraday.innerText()).includes('历史题材')&&!(await intraday.innerText()).includes('盘中独立'),'Previous date was not loaded');
  assert((await summary.innerText()).includes('待同步')&&await page.locator('#stock-tables .stock-group table').count()===2,'Pending focus hid the report');
  await publishStocks('收盘',2);
  await page.locator('#stock-refresh').click();
  await stockLine.filter({hasText:'收盘版'}).waitFor();
  await intraday.getByText('+8.33%').waitFor();
  assert(!(await intraday.innerText()).includes('机器人组件'),'Intraday reused a reason from a different day');
  state.history=null;
  expectedMissingURL=origin+'/v1/stocks/intraday?date='+day(3);
  const missingResponse=page.waitForResponse(expectedMissingURL);
  await page.locator('#stock-refresh').click();
  assert((await missingResponse).status()===404,'Missing date did not return 404');
  await intraday.getByText('当日暂无盘中快照').waitFor();
  expectedMissingURL='';
  assert(await intraday.locator('tbody tr').count()===0,'Missing date kept previous rows');
  await page.locator('#stock-days button').first().click();
  await intraday.getByText('盘中独立').waitFor();
  assert(await page.locator('#stock-days button').count()===2&&state.puts===oldPuts,'Phone duplicated or wrote the report');
  await page.locator('.tab-btn[data-tab="records"]').click();
  // Logging out forgets the phone: the next visit asks for the master password.
  // 题库: categories with their sub-categories, an answer with its code coloured, 待整理, and a pasted answer.
  assert(!(await titles('record-list')).some(t=>/接口|协程|题库/.test(t)),'Questions show among the records');
  await page.locator('.tab-btn[data-tab="bank"]').click();
  const chips=async id=>(await page.locator('#'+id+' button').allInnerTexts()).map(t=>t.trim().replace(/\s*(\d+)$/,' $1'));
  assert(JSON.stringify(await chips('bank-chips'))===JSON.stringify(['全部','待整理 1','Java 1','Kotlin']),'Bank categories are wrong: '+await chips('bank-chips'));
  assert(JSON.stringify(await titles('bank-list'))===JSON.stringify(['抽象类与接口的区别？']),'What waits in 待整理 should not be in the list yet');
  await page.locator('#bank-chips button',{hasText:'Java'}).click();
  assert(JSON.stringify(await chips('bank-subs'))===JSON.stringify(['面向对象 1','集合']),'Sub-categories are wrong');
  await shot('30-bank');
  await row('bank-list','抽象类').locator('.row-main').click();await page.locator('#sheet-layer.show').waitFor();await page.waitForTimeout(350);
  assert(await page.locator('.bank-code-head span').innerText()==='Java'&&await page.locator('.bank-pre .tk-keyword').count()>=5&&await page.locator('.bank-pre .tk-comment').count()===2,'The code is not coloured');
  assert(await page.locator('.bank-answer ol>li').count()===2&&await page.locator('.bank-answer tbody tr').count()===2,'The answer lost its form');
  await shot('31-bank-sheet');
  await page.locator('.bank-code-copy').click();await toast('已复制代码');assert((await clipboard()).startsWith('public abstract class Animal {\n    protected String name;'),'The code was not copied');
  await page.locator('.level-row .level-2').click();await page.waitForFunction(()=>document.querySelector('.level-row .level-2').getAttribute('aria-pressed')==='true');
  await page.locator('.level-row').scrollIntoViewIfNeeded();await shot('32-bank-code');
  await page.goBack();await page.locator('#sheet-layer').waitFor({state:'hidden'});
  await page.locator('#bank-level').selectOption('2');assert((await titles('bank-list')).length===1,'Filter by level');await page.locator('#bank-level').selectOption('');
  await page.locator('#bank-chips button',{hasText:'待整理'}).click();await row('bank-list','协程是什么').locator('.row-main').click();await page.locator('.read-inbox').waitFor();await page.waitForTimeout(350);
  assert(await page.locator('.bank-code-head span').innerText()==='Kotlin','Code without a language was not named');await shot('33-bank-inbox');
  await page.locator('.read-inbox button',{hasText:'换个分类'}).click();typed='Flow';await page.locator('.place-panel .bank-chip',{hasText:'新子分类'}).click();
  await page.locator('.place-panel .bank-chip.active',{hasText:'Flow'}).waitFor();await shot('34-bank-place');
  await page.locator('.place-buttons .primary').click();await toast('Kotlin › 协程、Flow');await page.locator('#sheet-layer').waitFor({state:'hidden'});
  await page.locator('#bank-chips button',{hasText:'Kotlin'}).click();assert((await chips('bank-subs')).join()==='协程 1,Flow 1','A question should be in both sub-categories');
  await page.locator('#bank-chips button',{hasText:'全部'}).click();await page.locator('#new-question').click();
  await page.evaluate(()=>{const data=new DataTransfer();data.setData('text/plain','HashMap 怎么扩容？\n\n容量翻倍并重新分布。\n\nfinal Node<K,V>[] resize() {\n    int newCap = oldCap << 1;\n    return newTab;\n}');const box=document.getElementById('ed-body');box.focus();box.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));});
  assert(await page.locator('#ed-title').inputValue()==='HashMap 怎么扩容？'&&(await page.locator('#ed-body').inputValue()).includes('```java\nfinal Node'),'The pasted answer was not split into question and code');
  assert((await page.locator('#ed-bank .bank-chip.active').allInnerTexts()).join()==='Java,集合,面试题'&&(await page.locator('#ed-bank-hint').innerText()).includes('1 段代码：Java'),'No category or language was suggested');
  await shot('35-bank-editor');
  await page.locator('#editor-save').click();await toast('已保存');
  assert((await titles('bank-list'))[0]==='HashMap 怎么扩容？'&&(await titles('bank-list')).length===3,'The new question is not listed');
  // (The label may still say 已同步 from the sync before, so the server itself is watched.)
  let sorted,level;
  for(const deadline=Date.now()+15000;Date.now()<deadline;await page.waitForTimeout(300)){sorted=await serverValue(ids.waiting);level=(await serverValue(ids.question)).level;if(sorted.inbox===false&&level===2)break;}
  assert(sorted.inbox===false&&sorted.subs.join()==='协程,Flow'&&level===2,'The changes did not reach the server: '+JSON.stringify([sorted.inbox,sorted.subs,level]));
  const look=tab=>page.evaluate(tab=>['body','.tabbar','.tab-btn.active','#tab-'+tab+' h1','#tab-'+tab+' .chip.active'].map(s=>{const c=getComputedStyle(document.querySelector(s));return [c.color,c.backgroundColor,c.fontFamily,c.getPropertyValue('--accent')].join(' ');}).join('\n'),tab);
  const bankLook=await look('bank');await page.locator('.tab-btn[data-tab="records"]').click();assert(await look('records')===bankLook,'题库 and the other tabs have different colours');
  // The computer's version of a record arrives while the same record is open in the editor: both are kept. When nothing was
  // changed in the editor, the computer's text stays and there is no copy.
  const fromComputer=async body=>{
   const row=state.records.get(ids.note),value={...await serverValue(ids.note),title:'两边都改',body,updated:Date.now()};
   state.records.set(ids.note,{id:ids.note,rev:row.rev+1,envelope:await encrypt(keys.key,profile.id,ids.note,value),updated:Date.now()});
   state.answers=[];const arrived=page.waitForResponse(r=>new URL(r.url()).searchParams.has('id'));await page.evaluate(()=>window.dispatchEvent(new Event('online')));await arrived;await page.waitForTimeout(700);
   assert(state.answers[0].list?.length===state.records.size&&state.answers[1].items.map(item=>item.id).join()===ids.note,'More than the changed record came down');
  };
  const editNote=async title=>{await row('record-list',title).first().locator('.row-text').click();await sheetOpen();await page.locator('#sheet-actions button',{hasText:'编辑'}).click();await page.locator('#editor').waitFor({state:'visible'});};
  const noteTexts=async()=>(await Promise.all([...state.records.keys()].map(serverValue))).filter(v=>v.title.startsWith('两边都改')).map(v=>v.title+'='+v.body).sort();
  const reached=async(expected,message)=>{let got;for(let i=0;i<40;i++){got=JSON.stringify(await noteTexts());if(got===JSON.stringify(expected))break;await page.waitForTimeout(250);}await page.waitForTimeout(500);got=JSON.stringify(await noteTexts());assert(got===JSON.stringify(expected),message+': '+got);};
  await editNote('部署笔记（电脑改）');await page.locator('#ed-title').fill('两边都改');await page.locator('#ed-body').fill('手机写的');await fromComputer('电脑写的');
  assert(await page.locator('#ed-body').inputValue()==='手机写的','A sync changed the text in the editor');
  await page.locator('#editor-save').click();await toast('冲突副本');await shot('36-both-kept');
  await reached(['两边都改=手机写的','两边都改（冲突副本）=电脑写的'],'Saving on the phone lost the computer\'s text');
  await page.waitForTimeout(600);await row('record-list','两边都改').first().waitFor();
  assert((await titles('record-list')).filter(t=>t.startsWith('两边都改')).length===2,'Both versions are not listed');
  const open=(await titles('record-list')).indexOf('两边都改');await page.locator('#record-list .row').nth(open).locator('.row-text').click();await sheetOpen();
  await page.locator('#sheet-actions button',{hasText:'编辑'}).click();await page.locator('#editor').waitFor({state:'visible'});await fromComputer('只有电脑改了');
  await page.locator('#editor-save').click();await toast('已保存');await reached(['两边都改=只有电脑改了','两边都改（冲突副本）=电脑写的'],'Saving an untouched editor put the old text back');
  // A check that finds nothing new brings one word and leaves the page alone.
  await page.waitForTimeout(1800);await synced();state.answers=[];await page.evaluate(()=>{document.querySelector('#record-list .row').dataset.kept='yes';});
  await page.evaluate(()=>window.dispatchEvent(new Event('online')));for(let i=0;i<40&&!state.answers.length;i++)await page.waitForTimeout(50);await page.waitForTimeout(300);
  assert(JSON.stringify(state.answers)==='[{"same":true}]'&&await page.locator('#record-list .row[data-kept]').count()===1,'A check without news loaded or drew something: '+JSON.stringify(state.answers).slice(0,200));
  // A long list draws its rows as they come into view.
  for(let i=0;i<200;i++){const id=crypto.randomUUID();state.records.set(id,{id,rev:1,updated:now,envelope:await encrypt(keys.key,profile.id,id,{...base,kind:'note',title:'很多 '+i,created:i,updated:i})});}
  await page.locator('#sync-now').click();await page.waitForFunction(()=>document.querySelectorAll('#record-list .row').length>=80,null,{timeout:8000});await synced();
  const rowsDrawn=()=>page.locator('#record-list .row').count();assert(await rowsDrawn()===80,'A long list is drawn at once: '+await rowsDrawn());
  await page.locator('#tab-records').evaluate(async tab=>{for(let i=0;i<8;i++){tab.scrollTop=tab.scrollHeight;await new Promise(resolve=>requestAnimationFrame(()=>setTimeout(resolve,30)));}});
  assert(await rowsDrawn()>200,'Scrolling does not draw the rest: '+await rowsDrawn());
  await page.locator('.tab-btn[data-tab="me"]').click();await page.locator('#me-logout').click();
  await page.locator('#login').waitFor({state:'visible'});assert(await rowsDrawn()===0,'Records stay in the page after logging out');
  assert(await page.locator('#stock-tables').textContent()==='','Reports stay in the page after logout');
  assert(await intraday.locator('tr').count()===0,'Live prices stay after logout');
  assert(await center.locator('tr').count()===0,'Center rows stay after logout');
  assert(await barefoot.locator('tr').count()===0,'Barefoot rows stay after logout');
  await page.reload();await page.locator('#login').waitFor({state:'visible'});
  assert(await page.locator('#login-name').inputValue()==='qa-phone','The vault name is not offered again');
  assert(!errors.length,'The page reported errors: '+errors.join(' | '));
  console.log(JSON.stringify({mobile_login:'passed',mobile_lists:'passed',mobile_sheet:'passed',mobile_swipe:'passed',mobile_accounts:'passed',mobile_prompt:'passed',mobile_config:'passed',mobile_todos:'passed',mobile_editor:'passed',mobile_sync:'passed',mobile_grammar:'passed',mobile_bank:'passed',mobile_remember:'passed',mobile_stocker:'passed',mobile_chart:'passed'}));
 }finally{await browser.close();server.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
