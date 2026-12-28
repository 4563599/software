// 题库 in the notes window, on the Rust backend with throwaway data and made-up conversations: finding and naming code,
// pasting answers, categories with several sub-categories, 待整理, how well a question is known. No sync server.
// TNOTES_BACKEND names the backend to test (default: the debug build); TNOTES_BANK_SHOTS a folder for screenshots.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const crypto=require('node:crypto'),fs=require('node:fs'),net=require('node:net'),os=require('node:os'),path=require('node:path'),zlib=require('node:zlib');
const root=path.resolve(__dirname,'..'),repo=path.resolve(root,'..','..'),shots=process.env.TNOTES_BANK_SHOTS||'';
const backend=process.env.TNOTES_BACKEND||path.join(repo,'desktop-rust','target','debug','tnotes-backend.exe');
const work=fs.mkdtempSync(path.join(os.tmpdir(),'tnotes-bank-test-')),master=crypto.randomBytes(15).toString('base64');
const assert=(ok,message)=>{if(!ok)throw Error(message);};
const same=(actual,expected,message)=>assert(JSON.stringify(actual)===JSON.stringify(expected),message+': '+JSON.stringify(actual));
// 题库 is one of the parts of 笔记本.
const openBank=async page=>{const part=page.locator('#notebook-parts [data-filter="question"]');if(!await part.isVisible())await page.locator('[data-filter="notebook"]').click();await part.click();};
const freePort=()=>new Promise((resolve,reject)=>{const probe=net.createServer();probe.once('error',reject);probe.listen(0,'127.0.0.1',()=>{const {port}=probe.address();probe.close(()=>resolve(port));});});

const answer=`抽象类回答“**它是什么**”，接口回答“**它能做什么**”。

## 语法区别

| 对比 | 抽象类 | 接口 |
| --- | --- | --- |
| 关键字 | \`abstract class\` | \`interface\` |
| 使用 | \`extends\`，只能继承一个 | \`implements\`，可以实现多个 |
| 成员变量 | 可以有普通变量 | 只能是 \`public static final\` 常量 |
| 构造方法 | 有 | 没有 |

## 例子

\`\`\`java
public abstract class Animal {
    protected String name;              // 可以有普通成员变量

    public Animal(String name) {
        this.name = name;
    }

    public abstract void speak();       // 子类必须实现
}

interface Flyable {
    int MAX_HEIGHT = 1000;              // 默认是 public static final
    void fly();
}
\`\`\`

Kotlin 里接口也能带默认实现：

\`\`\`
interface Flyable {
    val wings: Int
    fun fly() = println("用 $wings 只翅膀飞")
}
\`\`\`

## 怎么选

1. 几个类有**共同的状态和代码**，用抽象类。
2. 只想约定**一种能力**，用接口：
   - 可以比较：\`Comparable\`
   - 可以点击：\`OnClickListener\`

> 面试回答：抽象类是“是不是”，接口是“有没有”。`;
// What a terminal gives: no marks at all.
const terminal=`HashMap 怎么扩容？

元素个数超过容量乘以负载因子时，容量翻倍并重新分布。

final Node<K,V>[] resize() {
    int newCap = oldCap << 1;   // 翻倍

    for (int j = 0; j < oldCap; ++j) {
        // 拆成两条链表
        split(j);
    }
    return newTab;
}

所以创建时最好指定初始容量：
Map<String, Integer> map = new HashMap<>(64);`;
// What a selection in a web page gives: the language above the block, a copy button inside.
const page=`<h2>Kotlin 协程和线程的区别？</h2><p>协程是<strong>挂起</strong>，线程是阻塞。</p>
<pre><div><span>kotlin</span><button>复制代码</button></div><code>suspend fun load(): User {
    delay(100)
    return api.user()
}</code></pre><p>布局文件：</p><div>xml</div><pre><code>&lt;TextView android:text="你好" /&gt;</code></pre>`;

const ticks=(day,minute)=>621355968000000000+(Date.UTC(2026,11,day,9,minute))*10000;
function records(){
 const dir=path.join(work,'records'),write=(name,data)=>fs.writeFileSync(path.join(dir,'sessions',name+'.json.gz'),zlib.gzipSync(JSON.stringify(data)));
 fs.mkdirSync(path.join(dir,'sessions'),{recursive:true});
 write('talk',{Session:'talk',Project:'java',Records:[
  {Question:'java [抽象类与接口的区别？](https://github.com/example/issues/10)',Answer:answer,QuestionTicks:ticks(20,1),AnswerTicks:ticks(20,2)},
  {Question:'把这个回答加入题库',Answer:'已记下。',QuestionTicks:ticks(20,3)},
  {Question:'题库在哪里',Answer:'在随手记里',QuestionTicks:ticks(20,4)}]});
 write('codex-talk',{Session:'codex-talk',Project:'evchargo',Source:'Codex',Records:[
  {Question:'StateFlow 和 LiveData 怎么选？加入题库：Android / Jetpack、状态管理',Answer:'界面状态用 `StateFlow`。\n\n```kotlin\nval state = MutableStateFlow(0)\n```',QuestionTicks:ticks(21,1)},
  {Question:'今天星期几',Answer:'星期一',QuestionTicks:ticks(21,5)}]});
 return dir;
}

async function logic(){
 const bank=await import('file:///'+path.join(root,'client','web','bank.js').replace(/\\/g,'/'));
 for(const [code,lang] of [
  ['val name: String? = null\nval label = name?.trim() ?: "未知"','kotlin'],['public abstract class Animal {\n    protected String name;\n}','java'],['interface Flyable {\n    void fly();\n}','java'],
  ['viewModelScope.launch {\n    delay(100)\n}','kotlin'],['const a = [1,2].map(x => x * 2);\nconsole.log(a);','javascript'],['<LinearLayout\n    android:id="@+id/a" />','xml'],['<div class="a">hi</div>','html'],
  ['SELECT * FROM user WHERE id = 1;','sql'],['adb shell am start -n com.a/.Main','bash'],['{"a":1}','json'],['.box { display: flex; }','css'],['def foo(a):\n    return a + 1','python'],['Activity -> Window -> DecorView',''],['一段说明文字','']
 ])same(bank.detectCode(code),lang,'Wrong language for '+code);
 const fenced=bank.fenceCode(terminal);
 same([...fenced.matchAll(/^```(\w*)$/gm)].map(m=>m[1]),['java','','java',''],'Code without marks was not found');
 assert(fenced.includes('```\n\n所以创建时')&&fenced.includes('负载因子时，容量翻倍并重新分布。\n\n```java\nfinal Node'),'Text and code were mixed: '+fenced);
 for(const prose of ['1. 只定义能力用接口; 例如 Comparable.\n2. 有状态用抽象类','class loading process explained\nreturn the book (please).','| a | b |\n| --- | --- |','- 单继承：class A extends B'])same(bank.fenceCode(prose),prose,'Prose was taken for code');
 same(bank.tidyAnswer('例子\n\njava\n复制代码\n\n```\nclass A {}\n```\n\nJava\n\n是一种语言'),'例子\n\n```java\nclass A {}\n```\n\nJava\n\n是一种语言','Labels above a block were not taken in');
 const catalog=bank.catalogOf([]);
 for(const [title,body,category,sub] of [['抽象类与接口的区别？','','Java','面向对象'],['Kotlin 协程和线程的区别','launch','Kotlin','协程'],['Handler 的消息机制','Looper','Android','Handler 与线程'],['HashMap 扩容','红黑树','Java','集合'],['什么是事件循环','浏览器 Promise','Web','JavaScript'],['内存泄漏怎么排查','LeakCanary','Android','性能优化'],['今天天气','晴','',undefined]]){
  const place=bank.guessPlace({title,body},catalog);same([place.category,place.subs[0]],[category,sub],'Wrong place for '+title);
 }
 same(bank.readPlace('java 集合、并发 面试题',catalog),{category:'Java',subs:['集合','并发'],type:'interview'},'Named place misread');
 same(bank.readPlace('Android / View 与绘制、handler 与线程 · 知识点',catalog),{category:'Android',subs:['View 与绘制','Handler 与线程'],type:'point'},'A name with a space in it was taken apart');
 same(bank.writtenQuestions(written,catalog).map(item=>[item.title,item.category,item.subs,item.qtype,item.body]),[['HashMap 的实现原理？','Java',['集合','源码'],'interview','数组加链表。\n\n```java\nint a = 1;\n```'],['View 怎么画出来？','Android',['View 与绘制'],'point','量、摆、画，`onDraw`'],['什么是快速排序？','数据结构',[],'interview','选一个数分堆']],'Written questions misread');
 same(bank.readPlace('协程',catalog),{category:'Kotlin',subs:['协程'],type:''},'A sub-category alone should name its category');
 same(bank.readPlace('Flutter / 状态管理',catalog),{category:'Flutter',subs:['状态管理'],type:''},'A new category was not taken');
 same(await bank.bankId('v','round|s1|5'),await bank.bankId('v','round|s1|5'),'Ids differ');
}

// Questions written straight into the bank: one file, places of their own, the last one with no answer left out.
const written='\uFEFF说明\r\n@@ java / 集合、源码 · 面试题\r\n# HashMap 的实现原理？\r\n\r\n数组加链表。\r\n\r\n```java\r\nint a = 1;\r\n```\r\n\n@@ Android / View 与绘制 · 知识点\n\n## View 怎么画出来？\n量、摆、画，`onDraw`\n@@ 数据结构\n什么是快速排序？\n选一个数分堆\n@@ Java / 集合\n# 没有答案\n';
async function directly(browser){
 const folder=path.join(work,'records','bank'),file=path.join(folder,'one.md'),port=await start('direct'),page=await(await browser.newContext({viewport:{width:1320,height:880}})).newPage(),errors=[];
 fs.mkdirSync(folder,{recursive:true});fs.writeFileSync(file,written);
 page.on('pageerror',e=>errors.push(e.message));page.on('dialog',dialog=>dialog.accept());
 const sign=async()=>{await page.locator('#username').fill('qa-direct');await page.locator('#master').fill(master);if(await page.locator('#master-confirm').isVisible())await page.locator('#master-confirm').fill(master);await page.locator('#auth-submit').click();await page.locator('#workspace').waitFor({state:'visible'});};
 const titles=()=>page.locator('#record-list .record strong').allInnerTexts(),open=title=>page.locator('#record-list .record',{hasText:title}).locator('.record-open').click();
 const again=async()=>{await page.waitForTimeout(500);await page.reload();await page.waitForTimeout(700);if(await page.locator('#auth-screen').isVisible())await sign();await page.locator('#record-list .record').first().waitFor();await page.waitForTimeout(700);};
 await page.goto('http://127.0.0.1:'+port+'/');await page.locator('#auth-mode').click();await sign();
 await page.locator('#view').click();await openBank(page);
 await page.locator('#record-list .record',{hasText:'快速排序'}).waitFor();
 same(await titles(),['HashMap 的实现原理？','View 怎么画出来？','什么是快速排序？'],'Written questions did not come in, in their order');
 same((await page.locator('#bank-tree .bank-node:has(.bank-fold) .bank-name span').allInnerTexts()).join(),'Java,Kotlin,Android,Web,数据结构','The new category is missing');
 await open('HashMap');assert(await page.locator('#read-inbox').isHidden()&&await page.locator('#read-bank .bank-crumb').innerText()==='Java › 集合、源码','A written question waits to be sorted');
 // One edited here, one thrown away, one marked; then the file gets new answers for all of them.
 await page.locator('#level-row .level-2').click();
 await open('View 怎么');await page.locator('#edit').click();await page.locator('#body').fill('我自己的答案');await page.keyboard.press('Control+s');await page.locator('#read-content').waitFor({state:'visible'});
 await page.locator('#record-list .record',{hasText:'快速排序'}).click({button:'right'});await page.locator('#row-menu button',{hasText:/^删除$/}).click();
 fs.writeFileSync(file,written.replace('数组加链表。','数组、链表、红黑树。').replace('量、摆、画','新的画法').replace('选一个数分堆','新的排法')+'答了\n');
 await again();
 same(await titles(),['没有答案','HashMap 的实现原理？','View 怎么画出来？'],'After the file changed');
 await open('HashMap');assert((await page.locator('#read-body').innerText()).includes('红黑树')&&await page.locator('#level-row .level-2').getAttribute('aria-pressed')==='true','The new answer or the level is missing');
 await open('View 怎么');same((await page.locator('#read-body').innerText()).trim(),'我自己的答案','An answer edited here was overwritten');
 // Without the files everything stays; a file that is no text is named.
 fs.writeFileSync(file,Buffer.from([0xff,0xfe,0x25,0x54]));await page.reload();await page.waitForTimeout(700);if(await page.locator('#auth-screen').isVisible())await sign();
 await page.locator('#notice',{hasText:'one.md'}).waitFor();same((await titles()).length,3,'Questions left with their file');
 same(errors,[],'Page errors with written questions');
 fs.rmSync(folder,{recursive:true});
}

const children=[];
async function start(name,records=path.join(work,'records')){
 const port=await freePort(),data=path.join(work,name);fs.mkdirSync(data,{recursive:true});
 children.push(spawn(backend,[],{env:{...process.env,TNOTES_PORT:String(port),TNOTES_DATA:data,TNOTES_CONFIG:path.join(data,'no-server.json'),DESKTOP_SOURCE_DIR:path.join(repo,'desktop'),TNOTES_AI_RECORDS:records,TNOTES_NO_AI_SYNC:'1'},stdio:'ignore',windowsHide:true}));
 for(let attempt=0;;attempt++){try{if((await fetch('http://127.0.0.1:'+port+'/health')).ok)return port;}catch{}if(attempt>60)throw Error('Backend did not start');await new Promise(r=>setTimeout(r,100));}
}

// A computer signed in to a vault, on a stand-in for the sync server.
const newVault=()=>({user:null,items:new Map(),hold:new Set(),lists:0});
async function computer(browser,vault,name,records){
 const port=await start(name,records),page=await(await browser.newContext({viewport:{width:1320,height:880}})).newPage();
 await page.route(url=>url.pathname.startsWith('/v1/')||url.pathname==='/api/config',async route=>{
  const request=route.request(),url=new URL(request.url()),send=(status,json)=>route.fulfill({status,json}),body=request.postDataJSON();
  if(url.pathname==='/api/config'){const response=await route.fetch();return route.fulfill({response,json:{...await response.json(),remote:'https://notes.test',enrollment:true}});}
  if(url.pathname==='/v1/profile')return vault.user?send(200,vault.user):send(404,{error:'Vault not found'});
  if(url.pathname==='/v1/register'){const {auth,...user}=body;vault.user=user;return send(200,{ok:true});}
  if(url.pathname==='/v1/login')return send(200,{token:'t'});
  if(request.method()==='GET'){vault.lists++;return send(200,{items:[...vault.items.values()]});}
  if(vault.hold.has(name))return send(503,{error:'Busy'});
  const row=vault.items.get(body.id);
  if(row?row.rev!==body.base:body.base!==0)return send(409,{error:'Revision conflict'});
  const rev=(row?.rev||0)+1;vault.items.set(body.id,{id:body.id,rev,envelope:body.envelope,updated:Date.now()});return send(200,{id:body.id,rev});
 });
 await page.goto('http://127.0.0.1:'+port+'/');
 if(!vault.user){await page.locator('#auth-mode').click();await page.locator('#master-confirm').fill(master);}
 await page.locator('#username').fill('qa-bank-sync');await page.locator('#master').fill(master);await page.locator('#auth-submit').click();
 await page.locator('#workspace').waitFor({state:'visible'});await page.locator('#view').click();await openBank(page);
 return {page,sync:async()=>{await page.locator('#sync-now').click();await page.waitForTimeout(700);},
  waiting:async()=>{await page.locator('#bank-tree .bank-name',{hasText:'待整理'}).click();return page.locator('#record-list .record strong').allInnerTexts();},
  categories:async()=>(await page.locator('#bank-tree .bank-node:has(.bank-fold) .bank-name span').allInnerTexts()).join(),
  add:async name=>{await page.locator('.bank-add').click();await page.locator('#name-input').fill(name);await page.locator('#name-input').press('Enter');await page.locator('#bank-place',{hasText:name}).waitFor();}};
}

// Two computers with one vault and the same conversations: a round both took over while they could not see each other stays
// one question, and categories both added come together.
async function twoComputers(browser){
 const vault=newVault();
 vault.hold.add('one');
 const one=await computer(browser,vault,'one');await one.page.locator('#bank-tree .bank-name',{hasText:'待整理'}).locator('small',{hasText:'2'}).waitFor();
 const two=await computer(browser,vault,'two');await two.page.locator('#bank-tree .bank-name',{hasText:'待整理'}).locator('small',{hasText:'2'}).waitFor();
 await two.sync();assert(vault.items.size===2,'The second computer did not upload its rounds: '+vault.items.size);
 vault.hold.clear();await one.sync();await two.sync();
 same([(await one.waiting()).length,(await two.waiting()).length,vault.items.size],[2,2,2],'A round taken over twice became two questions');
 vault.hold.add('one').add('two');await one.add('Flutter');await two.add('Go');vault.hold.clear();
 await one.sync();await two.sync();await one.sync();
 same([(await one.categories()).split(',').sort(),(await two.categories()).split(',').sort()],Array(2).fill(['Android','Flutter','Go','Java','Kotlin','Web']),'Categories added on two computers did not come together');
 const before=vault.lists;await two.sync();assert(vault.lists===before+1,'An idle sync downloads the list twice');
 // Many written questions, taken over by both while neither sees the other: they go up 60 at a time and stay one each.
 const folder=path.join(work,'records','bank'),had=vault.items.size;vault.hold.add('one').add('two');
 fs.mkdirSync(folder);fs.writeFileSync(path.join(folder,'many.md'),Array.from({length:70},(_,i)=>'@@ Java\n# 第 '+i+' 题？\n答案\n').join(''));
 await one.page.waitForTimeout(5000);
 for(const {page} of [one,two]){await page.locator('[data-filter="all"]').click();await openBank(page);await page.locator('#bank-tree .bank-name',{hasText:'全部题目'}).click();await page.locator('#record-list .record',{hasText:'第 69 题'}).waitFor();}
 await one.page.waitForTimeout(2500);vault.hold.clear();
 const done=async({page})=>{await page.locator('#sync-now').click();await page.waitForTimeout(300);await page.waitForFunction(()=>!document.getElementById('sync-label').textContent.startsWith('同步中'));};
 await done(one);assert(vault.items.size===had+60,'More than 60 records went up at once: '+(vault.items.size-had));
 await done(one);await done(two);await done(two);await done(one);
 same([vault.items.size-had,await one.page.locator('#record-list .record').count(),await two.page.locator('#record-list .record').count()],[70,70,70],'Written questions taken over twice');
 fs.rmSync(folder,{recursive:true});
}

// The same question written on two computers, each in a file of its own: the answer written last stays on both.
async function sameQuestion(browser){
 const vault=newVault();
 async function own(name){
  const records=path.join(work,name+'-records'),file=path.join(records,'bank','q.md');fs.mkdirSync(path.dirname(file),{recursive:true});
  const {page,sync}=await computer(browser,vault,name,records);
  const answers=async()=>{const all=[];for(const title of ['第一题','第二题']){await page.locator('#record-list .record',{hasText:title}).locator('.record-open').click();await page.waitForTimeout(150);all.push((await page.locator('#read-body').innerText()).trim());}return all.join();};
  // Opening the window again reads the files; `at` is when the file was written, in minutes from now.
  const open=async()=>{
   const asked=page.waitForResponse(response=>response.url().includes('/api/bank'));
   await page.reload();await page.waitForTimeout(700);
   if(await page.locator('#auth-screen').isVisible()){await page.locator('#username').fill('qa-bank-sync');await page.locator('#master').fill(master);await page.locator('#auth-submit').click();await page.locator('#workspace').waitFor({state:'visible'});}
   await asked;await openBank(page);await page.waitForTimeout(700);await sync();
  };
  const write=async(one,two,at=0)=>{fs.writeFileSync(file,'@@ Java\n# 第一题？\n'+one+'\n@@ Java\n# 第二题？\n'+two+'\n');const time=new Date(Date.now()+at*60000);fs.utimesSync(file,time,time);await open();};
  return {page,sync,answers,open,write};
 }
 const a=await own('a'),b=await own('b');
 await a.write('甲写的','二');await b.sync();same(await b.answers(),'甲写的,二','A question written on one computer is missing on the other');
 await b.write('乙改的','二');await a.sync();same(await a.answers(),'乙改的,二','The other computer did not get the new answer');
 await a.open();await b.sync();same([await a.answers(),await b.answers()],['乙改的,二','乙改的,二'],'An old file brought its answer back');
 await a.write('甲写的','改了二');await b.open();same([await a.answers(),await b.answers()],['乙改的,改了二','乙改的,改了二'],'Changing one question brought back the old answer of another');
 await a.write('甲又改的','改了二');await b.open();await a.open();same([await a.answers(),await b.answers()],['甲又改的,改了二','甲又改的,改了二'],'The answer written last did not stay');
 await a.write('甲写的','改了二');await b.sync();same(await b.answers(),'甲写的,改了二','An answer put back in its file was not taken');
 // A computer that does not know yet what its files said goes by which is newer.
 const forget=()=>b.page.evaluate(()=>{for(const key of Object.keys(localStorage))if(key.startsWith('tnotes-bank-files'))localStorage.removeItem(key);});
 await forget();await b.write('乙旧的','改了二',-60);same(await b.answers(),'甲写的,改了二','An older file won over a newer answer');
 await forget();await b.write('乙新的','改了二',1);await a.sync();same(await a.answers(),'乙新的,改了二','A newer file was not taken');
}

(async()=>{
 await logic();
 assert(fs.existsSync(backend),'Build the backend first: '+backend);
 records();
 let browser;
 try{
  const port=await start('data');
  browser=await chromium.launch({headless:true,channel:'chrome'});
  const context=await browser.newContext({viewport:{width:1320,height:880}}),a=await context.newPage(),errors=[];
  await context.addInitScript(()=>{window.qaClipboard='';Object.defineProperty(navigator,'clipboard',{value:{writeText:async value=>{window.qaClipboard=value;},readText:async()=>window.qaClipboard}});});
  a.on('pageerror',e=>errors.push(e.message));a.on('console',m=>{if(m.type()==='error'&&!m.text().startsWith('Pattern attribute'))errors.push(m.text());});a.on('dialog',dialog=>dialog.accept());
  const shot=async name=>{if(shots)await a.screenshot({path:path.join(shots,name+'.png')});};
  const text=selector=>a.locator(selector).innerText(),texts=selector=>a.locator(selector).allInnerTexts();
  const node=name=>a.locator('#bank-tree .bank-node').filter({has:a.locator('.bank-name span',{hasText:new RegExp('^'+name+'$')})});
  const count=async name=>Number(await node(name).locator('.bank-name small').innerText());
  const titles=()=>texts('#record-list .record strong');
  const paste=(selector,plain,html='')=>a.evaluate(([selector,plain,html])=>{const data=new DataTransfer();data.setData('text/plain',plain);if(html)data.setData('text/html',html);const box=document.querySelector(selector);box.focus();box.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));},[selector,plain,html]);
  const name=async value=>{await a.locator('#name-dialog').waitFor({state:'visible'});await a.locator('#name-input').fill(value);await a.locator('#name-input').press('Enter');await a.locator('#name-dialog').waitFor({state:'hidden'});await a.waitForTimeout(80);};
  await a.goto('http://127.0.0.1:'+port+'/');
  await a.locator('#auth-mode').click();await a.locator('#username').fill('qa-bank');await a.locator('#master').fill(master);await a.locator('#master-confirm').fill(master);await a.locator('#auth-submit').click();
  await a.locator('#workspace').waitFor({state:'visible'});

  // The quick window: the bank is a filter of its own with the categories as chips.
  await a.setViewportSize({width:470,height:810});
  await a.locator('[data-quick-filter="notebook"]').click();await a.locator('#quick-parts [data-quick-filter="question"]').click();
  await a.locator('#bank-quick button',{hasText:'待整理'}).waitFor();
  same((await texts('#bank-quick .todo-tags button')).map(t=>t.replace(/\s+/g,' ')),['全部','待整理 2','Java','Kotlin','Android','Web'],'Quick chips are wrong');
  await a.locator('#bank-quick button',{hasText:'待整理'}).click();
  same(await texts('#recent-list .record strong'),['StateFlow 和 LiveData 怎么选？','java 抽象类与接口的区别？'],'Marked rounds did not arrive in 待整理');
  await shot('bank-quick');
  await a.setViewportSize({width:1320,height:880});await a.locator('#view').click();

  // 待整理: the named place is taken, otherwise one is guessed; keeping it moves on to the next one.
  assert(await a.locator('body').evaluate(e=>e.classList.contains('bank-open')&&e.classList.contains('library')),'The bank did not open in the library');
  const look=()=>a.evaluate(()=>['body','.appbar','.brand','.sidebar','.index','#read-title'].map(s=>{const c=getComputedStyle(document.querySelector(s));return [s,c.color,c.backgroundColor,c.borderColor,c.fontFamily,c.getPropertyValue('--accent')].join(' ');}));
  const bankLook=await look();
  await a.locator('#record-list .record-open').nth(1).click();
  assert((await text('#read-inbox-text')).includes('Java › 面向对象')&&(await text('#read-bank')).includes('Claude'),'No place was suggested');
  same(await texts('#read-body .bank-code-head span'),['Java','Kotlin'],'Code languages were not named');
  assert(await a.locator('#read-body .bank-pre .tk-keyword').count()>8&&await a.locator('#read-body .bank-pre .tk-comment').count()===3&&await a.locator('#read-body .bank-pre .tk-variable').count()===1,'Code is not coloured');
  assert(await a.locator('#read-body table tbody tr').count()===4&&await a.locator('#read-body ol>li').count()===2&&await a.locator('#read-body ol ul>li').count()===2&&await a.locator('#read-body blockquote').count()===1,'Tables, lists or quotes are not drawn');
  await shot('bank-inbox');
  await a.locator('#read-body .bank-code-copy').first().click();
  assert((await a.evaluate(()=>window.qaClipboard)).startsWith('public abstract class Animal {\n    protected String name;'),'The code was not copied');
  await a.locator('#inbox-keep').click();
  await a.waitForFunction(()=>document.getElementById('read-title').textContent.startsWith('StateFlow'));
  same([await count('待整理'),await count('全部题目'),await count('Java')],[1,1,1],'Counts after sorting');
  await a.locator('#inbox-place').click();await a.locator('#place-dialog').waitFor({state:'visible'});
  same(await texts('#place-fields .bank-chip.active'),['Android','Jetpack','状态管理','面试题'],'The named place is not chosen');
  await a.locator('#place-fields .bank-chip',{hasText:'性能优化'}).click();await shot('bank-place');
  await a.locator('#place-save').click();await a.locator('#place-dialog').waitFor({state:'hidden'});
  same([await count('待整理'),await count('Android')],[0,1],'The question did not leave 待整理');
  await node('Android').locator('.bank-name').click();
  same([await count('Jetpack'),await count('状态管理'),await count('性能优化')],[1,1,1],'One question should be in all its sub-categories');

  // A new question: a terminal's text gets its code found, its question taken as title and a category suggested.
  await node('全部题目').locator('.bank-name').click();await a.locator('#new-record').click();
  assert(await text('#title-label')==='题目'&&await a.locator('#tag-label').isHidden(),'The form does not ask for a question');
  await paste('#body',terminal);
  assert(await a.locator('#title').inputValue()==='HashMap 怎么扩容？','The question did not become the title');
  same(await texts('#bank-fields .bank-chip.active'),['Java','集合','面试题'],'No category was suggested');
  await a.waitForFunction(()=>document.getElementById('bank-hint').textContent==='识别到 2 段代码：Java');
  await a.locator('#bank-fields .bank-chip',{hasText:'并发'}).click();
  await a.locator('#bank-fields .bank-chip',{hasText:'新子分类'}).click();await name('源码');
  same(await texts('#bank-fields .bank-chip.active'),['Java','集合','并发','源码','面试题'],'Several sub-categories cannot be chosen');
  await shot('bank-edit');
  await a.locator('#save').click();await a.locator('#read-content').waitFor({state:'visible'});
  same(await text('#read-bank .bank-crumb'),'Java › 集合、并发、源码','The place was not saved');
  await a.locator('#new-record').click();await paste('#body','',page);
  assert(await a.locator('#title').inputValue()==='Kotlin 协程和线程的区别？','The heading did not become the title');
  const body=await a.locator('#body').inputValue();
  assert(body.includes('```kotlin\nsuspend fun load()')&&body.includes('```xml\n<TextView')&&!body.includes('复制代码')&&body.includes('**挂起**'),'A pasted page lost its code: '+body);
  // The selected lines become a code block.
  await a.evaluate(()=>{const box=document.getElementById('body');box.value+='\n\nx = 1';box.setSelectionRange(box.value.length-5,box.value.length);box.focus();});
  await a.locator('#bank-code').click();assert(/\n```\w*\nx = 1\n```$/.test(await a.locator('#body').inputValue()),'The selection was not marked as code');
  await a.keyboard.press('Control+s');await a.locator('#read-content').waitFor({state:'visible'});
  same(await count('Kotlin'),1,'The new question is not counted');

  // How well it is known, and what the list can be narrowed to.
  await a.locator('#level-row .level-0').click();
  assert(await a.locator('#level-row .level-0').getAttribute('aria-pressed')==='true'&&(await text('#record-list .record.active small')).startsWith('不会'),'The level is not shown');
  await a.locator('#bank-level').selectOption('0');same(await titles(),['Kotlin 协程和线程的区别？'],'Filter by level');
  await a.locator('#bank-level').selectOption('');await a.locator('#search').fill('负载因子');same(await titles(),['HashMap 怎么扩容？'],'Search does not reach the answers');
  await a.locator('#search').fill('');await a.locator('#bank-type button',{hasText:'知识点'}).click();same(await titles(),[],'Filter by type');
  await a.locator('#bank-type button',{hasText:'全部'}).click();

  // Categories: new, renamed, deleted; the questions follow.
  await a.locator('.bank-add').click();await name('Flutter');same(await text('#bank-place'),'Flutter','The new category is not chosen');
  await node('Flutter').hover();await node('Flutter').locator('.bank-more').click();await name('状态管理');same(await text('#bank-place'),'Flutter › 状态管理','The new sub-category is not chosen');
  await node('Java').locator('.bank-name').click();await node('集合').click({button:'right'});await a.locator('#row-menu button',{hasText:'重命名'}).click();await name('集合框架');
  same(await count('集合框架'),1,'Renaming lost the question');await node('集合框架').locator('.bank-name').click();same(await titles(),['HashMap 怎么扩容？'],'The renamed sub-category is empty');
  await shot('bank-library');
  await node('Android').click({button:'right'});await a.locator('#row-menu button',{hasText:'删除分类'}).click();
  await node('未分类').waitFor();assert(await node('Android').count()===0&&await count('未分类')===1,'Deleting a category should keep its question');
  await node('全部题目').locator('.bank-name').click();same((await titles()).length,4,'A question got lost');
  // The list of categories is never a record of its own, and questions stay out of the other lists.
  await a.locator('[data-filter="all"]').click();same(await titles(),[],'Questions show among the notes');
  assert(!await a.locator('body').evaluate(e=>e.classList.contains('bank-open')),'The other pages took over the columns of the bank');
  same(await look(),bankLook,'The bank and the other pages have different colours');
  await a.locator('[data-filter="trash"]').click();same(await titles(),[],'The category list shows in the trash');
  await openBank(a);

  // Thrown away, a marked round does not come back; everything is there again after a reload.
  await a.locator('#record-list .record',{hasText:'StateFlow'}).click({button:'right'});await a.locator('#row-menu button',{hasText:/^删除$/}).click();
  same((await titles()).length,3,'The question was not deleted');
  await a.waitForTimeout(400);await a.reload();
  if(await a.locator('#auth-screen').isVisible()&&!await a.locator('#workspace').isVisible().catch(()=>false)){await a.waitForTimeout(800);if(await a.locator('#auth-screen').isVisible()){await a.locator('#master').fill(master);await a.locator('#auth-submit').click();}}
  await a.locator('#record-list .record').first().waitFor();await a.waitForTimeout(600);
  same([(await titles()).length,await count('待整理')],[3,0],'After a reload');
  await a.locator('#record-list .record',{hasText:'抽象类'}).locator('.record-open').click();await shot('bank-answer');
  await a.setViewportSize({width:470,height:810});await a.locator('#view').click();await a.locator('#recent-list .record-open').first().click();await a.locator('#read-content').waitFor({state:'visible'});await shot('bank-quick-open');
  same(errors,[],'Page errors');
  await twoComputers(browser);
  await sameQuestion(browser);
  await directly(browser);
  console.log('PASS question bank');
 }catch(e){if(browser){const page=browser.contexts()[0]?.pages()[0];if(page&&shots)await page.screenshot({path:path.join(shots,'bank-failed.png')}).catch(()=>{});}throw e;}
 finally{await browser?.close();for(const child of children)child.kill();await new Promise(r=>setTimeout(r,300));fs.rmSync(work,{recursive:true,force:true});}
})().catch(e=>{console.error(e);process.exitCode=1;});
