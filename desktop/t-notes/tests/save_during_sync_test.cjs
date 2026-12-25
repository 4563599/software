// Saving while a sync is running, on the Rust backend with throwaway data and a stand-in for a slow sync server: Ctrl+S
// never waits for the server, and nothing typed, saved or changed on another computer gets lost on the way.
// TNOTES_BACKEND names the backend to test (default: the debug build).
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const crypto=require('node:crypto'),fs=require('node:fs'),net=require('node:net'),os=require('node:os'),path=require('node:path');
const answer=require('./fake_records.cjs');
const root=path.resolve(__dirname,'..'),repo=path.resolve(root,'..','..');
const backend=process.env.TNOTES_BACKEND||path.join(repo,'desktop-rust','target','debug','tnotes-backend.exe');
const work=fs.mkdtempSync(path.join(os.tmpdir(),'tnotes-save-test-')),master=crypto.randomBytes(15).toString('base64');
const assert=(ok,message)=>{if(!ok)throw Error(message);};
const same=(actual,expected,message)=>assert(JSON.stringify(actual)===JSON.stringify(expected),message+': '+JSON.stringify(actual));
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const freePort=()=>new Promise((resolve,reject)=>{const probe=net.createServer();probe.once('error',reject);probe.listen(0,'127.0.0.1',()=>{const {port}=probe.address();probe.close(()=>resolve(port));});});
const children=[];
async function start(name){
 const port=await freePort(),data=path.join(work,name);fs.mkdirSync(data,{recursive:true});
 children.push(spawn(backend,[],{env:{...process.env,TNOTES_PORT:String(port),TNOTES_DATA:data,TNOTES_CONFIG:path.join(data,'no-server.json'),DESKTOP_SOURCE_DIR:path.join(repo,'desktop'),TNOTES_AI_RECORDS:path.join(work,'records'),TNOTES_NO_AI_SYNC:'1'},stdio:'ignore',windowsHide:true}));
 for(let attempt=0;;attempt++){try{if((await fetch('http://127.0.0.1:'+port+'/health')).ok)return {port,data};}catch{}if(attempt>60)throw Error('Backend did not start');await wait(100);}
}
// The server: `gate` holds requests of one kind ('GET' or 'PUT') until it is opened, `down` answers like the backend does
// when the server cannot be reached.
const vault={user:null,items:new Map(),gate:{},down:false,lists:0,puts:[]};
const hold=kind=>{let open;vault.gate[kind]=new Promise(resolve=>{open=resolve;});return ()=>{vault.gate[kind]=null;open();};};
async function computer(browser,name){
 const {port,data}=await start(name),page=await(await browser.newContext({viewport:{width:1320,height:880}})).newPage(),errors=[],box={page,data,errors,uploads:0,answers:[]};
 page.on('pageerror',e=>errors.push(e.message));page.on('dialog',dialog=>dialog.accept());
 await page.route(url=>url.pathname.startsWith('/v1/')||url.pathname==='/api/config',async route=>{
  const request=route.request(),url=new URL(request.url()),send=(status,json)=>route.fulfill({status,json}).catch(()=>{}),body=request.postDataJSON(),method=request.method();
  if(url.pathname==='/api/config'){const response=await route.fetch();return route.fulfill({response,json:{...await response.json(),remote:'https://notes.test',enrollment:true}});}
  if(url.pathname==='/v1/profile')return vault.user?send(200,vault.user):send(404,{error:'Vault not found'});
  if(url.pathname==='/v1/register'){const {auth,...user}=body;vault.user=user;return send(200,{ok:true});}
  if(url.pathname==='/v1/login')return send(200,{token:'t'});
  // An answer is what the server had when it was asked, however long it takes to arrive.
  const found=method==='GET'?answer(url.searchParams,vault.items.values()):null;
  if(!found)box.uploads++;else if(!found.items)vault.lists++;
  await vault.gate[method];
  if(vault.down)return send(502,{error:'同步服务器暂时无法连接，本机已保存的内容会继续保留 (ETIMEDOUT)'});
  if(found){box.answers.push(found);return send(200,found);}
  const row=vault.items.get(body.id);
  if(row?row.rev!==body.base:body.base!==0)return send(409,{error:'Revision conflict'});
  const rev=(row?.rev||0)+1;vault.items.set(body.id,{id:body.id,rev,envelope:body.envelope,updated:Date.now()});vault.puts.push(body.id);return send(200,{id:body.id,rev});
 });
 await page.goto('http://127.0.0.1:'+port+'/');
 const login=async()=>{
  if(!vault.user){await page.locator('#auth-mode').click();await page.locator('#master-confirm').fill(master);}
  await page.locator('#username').fill('qa-save-sync');await page.locator('#master').fill(master);await page.locator('#auth-submit').click();
  await page.locator('#workspace').waitFor({state:'visible'});
 };
 await login();await page.locator('#view').click();
 const label=()=>page.locator('#sync-label').innerText();
 return Object.assign(box,{login,label,
  idle:()=>page.waitForFunction(()=>/^已同步/.test(document.getElementById('sync-label').textContent),null,{timeout:8000}),
  sync:async()=>{await page.locator('#sync-now').click();await page.waitForFunction(()=>!document.getElementById('sync-label').textContent.startsWith('同步中'),null,{timeout:8000});await wait(250);},
  add:async(title,body)=>{await page.locator('#new-record').click();await page.locator('#title').fill(title);await page.locator('#body').fill(body);await page.keyboard.press('Control+s');await page.locator('#record-view').waitFor({state:'visible',timeout:8000});},
  open:title=>page.locator('#record-list .record-open',{hasText:title}).first().click(),
  edit:async body=>{await page.locator('#edit').click();await page.locator('#body').fill(body);},
  // Ctrl+S, and how long the form stayed on the screen afterwards.
  save:async()=>{const from=Date.now();await page.keyboard.press('Control+s');await page.locator('#record-view').waitFor({state:'visible',timeout:8000}).catch(()=>{});return Date.now()-from;},
  body:()=>page.locator('#read-body').innerText(),titles:async()=>(await page.locator('#record-list .record strong').allInnerTexts()).sort(),
  cache:()=>JSON.parse(fs.readFileSync(path.join(data,'encrypted-cache.json'),'utf8'))});
}
const quick=(ms,what)=>assert(ms<1000,what+' waited '+ms+' ms');

(async()=>{
 assert(fs.existsSync(backend),'Build the backend first: '+backend);
 let browser;
 try{
  browser=await chromium.launch({headless:true,channel:'chrome'});
  const one=await computer(browser,'one');await one.add('慢网络','第一版');await one.idle();

  // The list is on its way for as long as the server likes: saving is done at once, and goes up afterwards.
  let open=hold('GET');await one.page.locator('#sync-now').click();await wait(200);
  await one.edit('第二版');const ms=await one.save();quick(ms,'Saving during a sync');
  same(await one.body(),'第二版','The saved text is not shown');assert(one.cache().data.items[0].pending===true,'The change was not saved on this computer');
  console.log('list on its way: saved in '+ms+' ms');
  open();
  await one.page.waitForFunction(()=>/^已同步/.test(document.getElementById('sync-label').textContent),null,{timeout:8000});await wait(400);
  same([vault.items.size,[...vault.items.values()][0].rev,one.cache().data.items[0].pending],[1,2,false],'The change made during a sync did not go up');

  // Saved again while the first version is going up: both go up in order, without a 冲突副本.
  const settled=async pc=>{for(let i=0;i<60;i++){if(/^已同步/.test(await pc.label())&&!pc.cache().data.items.some(x=>x.pending))return;await wait(100);}throw Error('Changes never went up: '+await pc.label());};
  open=hold('PUT');const uploads=one.uploads;await one.edit('第三版');await one.save();await wait(600);assert(one.uploads>uploads,'No upload was started');
  await one.edit('第四版');quick(await one.save(),'Saving during an upload');open();await settled(one);
  same([vault.items.size,[...vault.items.values()][0].rev,await one.body(),await one.titles()],[1,4,'第四版',['慢网络']],'Saving twice during an upload');

  // The server does not answer at all: saved at once, one entry in the error log, and it goes up when the server is back.
  open=hold('GET');vault.down=true;await one.page.locator('#sync-now').click();await wait(100);
  await one.edit('第五版');quick(await one.save(),'Saving without a server');open();await one.page.waitForFunction(()=>document.getElementById('sync-label').textContent.startsWith('离线 · 1 条待同步'));
  assert((await one.page.locator('#error-log').innerText()).includes('1 个错误'),'The failed sync is not in the error log');
  vault.down=false;await one.sync();await settled(one);assert(!(await one.page.locator('#error-log').getAttribute('class')||'').includes('open'),'The error is not struck out after a good sync');

  // Checks that find nothing new write nothing and leave the page alone; asked for five times, one more follows.
  const version=one.cache().version;await one.page.evaluate(()=>getSelection().selectAllChildren(document.getElementById('read-body')));
  one.answers=[];await one.sync();same([one.cache().version,await one.page.evaluate(()=>getSelection().toString())],[version,'第五版'],'An idle sync wrote the copy again or lost the selection');
  same(one.answers,[{same:true}],'An idle sync loaded more than one word');
  open=hold('GET');const lists=vault.lists;for(let i=0;i<5;i++)await one.page.locator('#sync-now').click();open();await wait(900);assert(vault.lists-lists<=2,'Five clicks on sync asked for '+(vault.lists-lists)+' lists');

  // Changed on two computers, the second one while the first one's version is still on its way to it: both are kept.
  const two=await computer(browser,'two');await two.idle();await two.open('慢网络');same(await two.body(),'第五版','The second computer did not get the record');
  await one.edit('电脑一');await one.save();await settled(one);
  open=hold('GET');await two.page.locator('#sync-now').click();await wait(200);await two.edit('电脑二');quick(await two.save(),'Saving while a change arrives');open();
  await two.page.locator('#record-list .record strong',{hasText:'（冲突副本）'}).waitFor();await settled(two);await one.sync();
  const both=async pc=>{const found=[];for(const title of await pc.titles()){await pc.page.locator('#record-list .record-open').filter({has:pc.page.getByText(title,{exact:true})}).first().click();found.push(title+'='+await pc.body());}return found;};
  same([await both(one),await both(two)],Array(2).fill(['慢网络=电脑一','慢网络（冲突副本）=电脑二']),'A change made on two computers was lost');

  // Something arriving while a form is open leaves what is being typed alone.
  await one.add('新来的','来自电脑一');await settled(one);
  await two.page.locator('#new-record').click();await two.page.locator('#title').fill('正在写');await two.page.locator('#body').fill('写到一半');await two.sync();
  same([await two.page.locator('#body').inputValue(),(await two.titles()).includes('新来的')],['写到一半',true],'A sync disturbed the form');
  quick(await two.save(),'Saving a new record');await settled(two);

  // A slow disk (every save takes 700 ms): what is typed meanwhile stays in the form, Ctrl+S twice saves once, and going to
  // another record meanwhile stays there.
  let writes=0;await two.page.route('**/api/cache',async route=>{if(route.request().method()==='PUT'){writes++;await wait(700);}await route.continue();});
  const down=vault.down;vault.down=true;
  await two.edit('先写的');await two.page.keyboard.press('Control+s');await wait(150);await two.page.locator('#body').press('End');await two.page.keyboard.type('，后写的');await wait(1200);
  same([await two.page.locator('#body').isVisible(),await two.page.locator('#body').inputValue(),await two.page.locator('#edited').innerText()],[true,'先写的，后写的','未保存的修改'],'Text typed during a save was lost');
  writes=0;await two.page.keyboard.press('Control+s');await two.page.keyboard.press('Control+s');await two.page.locator('#record-view').waitFor({state:'visible'});await wait(900);same([writes,await two.body()],[1,'先写的，后写的'],'Ctrl+S twice');
  await two.edit('离开前保存');await two.page.keyboard.press('Control+s');await wait(100);await two.open('新来的');await two.page.locator('#edit').click();await wait(1300);
  same([await two.page.locator('#body').isVisible(),await two.page.locator('#body').inputValue()],[true,'来自电脑一'],'The save pulled the page back');await two.page.locator('#cancel-edit').click();await two.open('正在写');same(await two.body(),'离开前保存','The record left during a save was not saved');
  await two.page.unroute('**/api/cache');vault.down=down;await two.sync();await settled(two);

  // The other computer's change to one record arrives with a list fetched before another record goes up; saving the first
  // one during that upload keeps both versions as well.
  await one.open('新来的');await one.edit('电脑一又改了');await one.save();await settled(one);
  vault.down=true;await two.open('正在写');await two.edit('上传要等');await two.save();await two.sync();vault.down=false;
  open=hold('PUT');const before=two.uploads;await two.page.locator('#sync-now').click();while(two.uploads===before)await wait(50);
  await two.open('新来的');await two.edit('电脑二也改了');quick(await two.save(),'Saving during the upload of another record');open();
  await two.page.locator('#record-list .record strong',{hasText:'新来的（冲突副本）'}).waitFor();await settled(two);await one.sync();
  same([(await both(one)).filter(x=>x.startsWith('新来的')),(await both(two)).filter(x=>x.startsWith('新来的'))],Array(2).fill(['新来的=电脑一又改了','新来的（冲突副本）=电脑二也改了']),'A change saved during another upload was lost');

  // Logging out does not wait for the server; the sync that was running changes nothing afterwards, and logging in again works.
  open=hold('GET');await one.page.locator('#sync-now').click();await wait(200);const left=Date.now();await one.page.locator('#lock').click();await one.page.locator('#auth-screen').waitFor({state:'visible'});quick(Date.now()-left,'Logging out');
  const kept=one.cache().version;open();await wait(500);same([await one.label(),one.cache().version,await one.page.locator('#record-list .record').count()],['已退出登录',kept,0],'A sync went on after logging out');
  await one.login();await one.idle();const names=['慢网络','慢网络（冲突副本）','新来的','新来的（冲突副本）','正在写'];same(await one.titles(),names,'Records after logging in again');
  // The same while a change is going up: the server has it, and the next login finds that out without a second copy.
  await one.open('正在写');vault.down=true;await one.edit('退出前上传');await one.save();await one.sync();vault.down=false;
  open=hold('PUT');const sofar=one.uploads;await one.page.locator('#sync-now').click();while(one.uploads===sofar)await wait(50);await one.page.locator('#lock').click();await one.page.locator('#auth-screen').waitFor({state:'visible'});
  const last=one.cache().version;open();await wait(500);same([await one.label(),one.cache().version],['已退出登录',last],'An upload wrote to the copy after logging out');
  await one.login();await settled(one);await one.open('正在写');same([await one.titles(),await one.body()],[names,'退出前上传'],'Records after logging out during an upload');

  // The window title tells the toolbar what is not saved: it does not change to a new version meanwhile.
  const titled=text=>one.page.waitForFunction(text=>document.title===text,text,{timeout:5000});
  await titled('T Notes v4');await one.edit('标题里看得出');await titled('T Notes v4 · 未保存');await one.save();await titled('T Notes v4');await settled(one);

  // The other computer's version arrives while the same record is open in the form here: the text typed here is saved, the
  // other one stays beside it as a 冲突副本. A save that fails in between leaves no half of it behind.
  const found=async pc=>(await both(pc)).filter(x=>x.startsWith('同时改')),notice=()=>two.page.locator('#notice').innerText();
  const elsewhere=async step=>{await one.open('同时改');await step();await settled(one);await two.sync();};
  await one.add('同时改','原来的');await settled(one);await two.sync();await two.open('同时改');await two.edit('电脑二正在写');
  await elsewhere(async()=>{await one.edit('电脑一先写完');await one.save();});
  same(await two.page.locator('#body').inputValue(),'电脑二正在写','The other version replaced what was being typed');
  await two.page.route('**/api/cache',route=>route.request().method()==='PUT'?route.fulfill({status:500,json:{error:'磁盘写入失败'}}):route.continue());
  await two.page.keyboard.press('Control+s');await two.page.waitForFunction(()=>document.getElementById('error-log').textContent.includes('1 个错误'),null,{timeout:5000});
  same([await two.page.locator('#body').isVisible(),(await two.titles()).filter(x=>x.startsWith('同时改'))],[true,['同时改']],'A failed save left something behind');await two.page.unroute('**/api/cache');
  quick(await two.save(),'Saving over a newer version');assert((await notice()).includes('同时改（冲突副本）'),'Keeping both was not mentioned: '+await notice());
  await settled(two);await one.sync();const kept2=['同时改=电脑二正在写','同时改（冲突副本）=电脑一先写完'];
  same([await found(one),await found(two)],[kept2,kept2],'Saving over a newer version lost it');
  // Nothing typed here: the text from the other computer stays, without a copy.
  await two.page.locator('#record-list .record-open').filter({has:two.page.getByText('同时改',{exact:true})}).first().click();await two.page.locator('#edit').click();
  const exactly=async(pc,title)=>pc.page.locator('#record-list .record-open').filter({has:pc.page.getByText(title,{exact:true})}).first().click();
  await exactly(one,'同时改');await one.edit('只有电脑一改了');await one.save();await settled(one);await two.sync();await two.save();await settled(two);await one.sync();
  const alone=['同时改=只有电脑一改了',kept2[1]];same([await found(one),await found(two)],[alone,alone],'Saving an untouched form put the old text back');
  // Only pinned over there: that is no other text, so no copy. Moved to the trash over there: what is saved here comes back.
  await exactly(two,'同时改');await two.edit('电脑二接着写');await exactly(one,'同时改');await one.page.locator('#pin').click();await wait(1200);await settled(one);await two.sync();await two.save();await settled(two);await one.sync();
  const pinned=['同时改=电脑二接着写',kept2[1]];same([await found(one),await found(two)],[pinned,pinned],'Pinning elsewhere made a copy');
  await exactly(two,'同时改');await two.edit('删了也要留下');await exactly(one,'同时改');await one.page.locator('#delete').click();await wait(1200);await settled(one);assert(!(await one.titles()).includes('同时改'),'The record was not deleted');
  await two.sync();await two.save();await settled(two);await one.sync();
  const back=['同时改=删了也要留下',kept2[1]];same([await found(one),await found(two)],[back,back],'What was typed in a record deleted elsewhere was lost');

  // Left alone, both end up with the same as the server.
  await one.sync();await two.sync();
  const all=pc=>pc.cache().data.items.map(x=>x.id+x.rev+x.envelope.iv).sort(),server=()=>[...vault.items.values()].map(x=>x.id+x.rev+x.envelope.iv).sort();
  same([all(one),all(two)],[server(),server()],'The computers and the server differ');

  // Only what changed travels: the one record changed on the other computer.
  await exactly(one,'新来的');await one.edit('只有这条变了');await one.save();await settled(one);two.answers=[];await two.sync();
  same([two.answers.length,two.answers[0].list?.length,two.answers[1].items.length],[2,vault.items.size,1],'One changed record brought more than itself');
  await exactly(two,'新来的');same(await two.body(),'只有这条变了','The changed record did not arrive');
  // Many new ones come in parts of a size a slow line can carry, also to a computer that has nothing yet.
  const {derive,encrypt}=await import('file:///'+path.join(root,'client','web','crypto.js').replace(/\\/g,'/')),{key}=await derive(master,vault.user.salt);
  for(let i=0;i<130;i++){const id=crypto.randomUUID();vault.items.set(id,{id,rev:1,updated:Date.now(),envelope:await encrypt(key,vault.user.id,id,{kind:'note',title:'很多 '+i,body:'字'.repeat(2500),tag:'',pinned:false,deleted:false,created:i,updated:i})});}
  const parts=pc=>pc.answers.filter(x=>x.items),count=pc=>parts(pc).reduce((sum,x)=>sum+x.items.length,0),largest=pc=>Math.max(...parts(pc).map(x=>JSON.stringify(x).length));
  one.answers=[];await one.sync();same([all(one),count(one),parts(one).length>2,largest(one)<450000],[server(),130,true,true],'Many new records did not arrive in parts');
  const three=await computer(browser,'three');await three.idle();same([all(three),count(three),largest(three)<450000],[server(),vault.items.size,true],'A new computer did not get everything in parts');
  three.answers=[];await three.sync();same(three.answers,[{same:true}],'A new computer loads everything again');
  // The list draws the rows as they are looked at.
  const drawn=()=>one.page.locator('#record-list .record').count();
  await one.page.locator('#search').fill('很多');same(await drawn(),80,'A long list is drawn at once');
  await one.page.locator('#record-list').evaluate(async list=>{for(let i=0;i<6;i++){list.scrollTop=list.scrollHeight;await new Promise(resolve=>requestAnimationFrame(()=>setTimeout(resolve,30)));}});same([await drawn(),(await one.titles()).length],[130,130],'Scrolling does not draw the rest');
  await one.page.locator('#search').fill('很多 1');same([await one.page.locator('#record-list').evaluate(list=>list.scrollTop),await drawn()],[0,41],'A search does not start from the top');
  same([one.errors,two.errors,three.errors],[[],[],[]],'Page errors');
 }finally{await browser?.close();for(const child of children)child.kill();await wait(300);fs.rmSync(work,{recursive:true,force:true});}
})().then(()=>console.log('save during sync: ok'),error=>{console.error(error);process.exitCode=1;});
