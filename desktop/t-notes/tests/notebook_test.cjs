// 笔记本 in the notes window, on the Rust backend with throwaway data and a stand-in for the sync server: writing with
// formats, tables and code, pictures pasted and resized, folders and sub-folders, and all of it on a second computer.
// TNOTES_BACKEND names the backend to test (default: the debug build); TNOTES_NOTEBOOK_SHOTS a folder for screenshots.
const startChrome=require('./start_chrome.cjs');
const {spawn}=require('node:child_process');
const crypto=require('node:crypto'),fs=require('node:fs'),net=require('node:net'),os=require('node:os'),path=require('node:path'),zlib=require('node:zlib');
const answer=require('./fake_records.cjs');
const root=path.resolve(__dirname,'..'),repo=path.resolve(root,'..','..'),shots=process.env.TNOTES_NOTEBOOK_SHOTS||'';
const backend=process.env.TNOTES_BACKEND||path.join(repo,'desktop-rust','target','debug','tnotes-backend.exe');
const work=require.main===module?fs.mkdtempSync(path.join(os.tmpdir(),'tnotes-notebook-test-')):'',master=crypto.randomBytes(15).toString('base64');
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
// A picture of one colour with a darker frame, as a PNG.
function png(width,height,color){
 const rows=Buffer.alloc((width*3+1)*height);for(let y=0;y<height;y++)for(let x=0;x<width;x++){const edge=x<8||y<8||x>=width-8||y>=height-8;for(let c=0;c<3;c++)rows[y*(width*3+1)+1+x*3+c]=edge?color[c]>>1:color[c];}
 const table=Array.from({length:256},(_,n)=>{for(let k=0;k<8;k++)n=n&1?0xedb88320^(n>>>1):n>>>1;return n>>>0;}),crc=data=>{let c=~0;for(const byte of data)c=table[(c^byte)&255]^(c>>>8);return ~c>>>0;};
 const chunk=(type,data)=>{const body=Buffer.concat([Buffer.from(type),data]),out=Buffer.alloc(body.length+8);out.writeUInt32BE(data.length);body.copy(out,4);out.writeUInt32BE(crc(body),body.length+4);return out;};
 const head=Buffer.alloc(13);head.writeUInt32BE(width);head.writeUInt32BE(height,4);head[8]=8;head[9]=2;
 return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',head),chunk('IDAT',zlib.deflateSync(rows)),chunk('IEND',Buffer.alloc(0))]);
}
// The server: records, and the file store the pictures go to.
const vault={user:null,items:new Map(),entries:new Map(),parts:new Map()};
async function computer(browser,name){
 const {port,data}=await start(name),page=await(await browser.newContext({viewport:{width:1440,height:900},deviceScaleFactor:1})).newPage(),errors=[],asked=[],box={page,data,errors,asked,accept:true};
 page.setDefaultTimeout(8000);page.on('pageerror',e=>errors.push(e.message));page.on('dialog',dialog=>{asked.push(dialog.message());return box.accept?dialog.accept():dialog.dismiss();});
 await page.route(url=>url.pathname.startsWith('/v1/')||url.pathname==='/api/config',async route=>{
  const request=route.request(),url=new URL(request.url()),send=(status,json)=>route.fulfill({status,json}).catch(()=>{}),method=request.method(),q=url.searchParams;
  if(url.pathname==='/api/config'){const response=await route.fetch();return route.fulfill({response,json:{...await response.json(),remote:'https://notes.test',enrollment:true}});}
  if(url.pathname==='/v1/files/part'){
   if(request.headers().authorization!=='Bearer t')return send(401,{error:'Session expired'});
   if(method==='GET')return vault.parts.has(q.get('object'))?route.fulfill({status:200,contentType:'application/octet-stream',body:vault.parts.get(q.get('object'))}):send(425,{error:'Not there yet'});
   if(!vault.entries.has(q.get('object')))return send(404,{error:'Object not found'});
   vault.parts.set(q.get('object'),request.postDataBuffer());return send(200,{have:1,parts:1});
  }
  const body=request.postDataJSON();
  if(url.pathname==='/v1/files')return send(200,{items:body.items.map(({id,base,envelope,object})=>{if(vault.entries.has(id)&&base===0)return {id,rev:1,error:409};assert(envelope.iv&&object.parts===1&&object.id===id,'entry of a picture');vault.entries.set(id,object);return {id,rev:1,seq:1};})});
  if(url.pathname==='/v1/profile')return vault.user?send(200,vault.user):send(404,{error:'Vault not found'});
  if(url.pathname==='/v1/register'){const {auth,...user}=body;vault.user=user;return send(200,{ok:true});}
  if(url.pathname==='/v1/login')return send(200,{token:'t'});
  if(method==='GET')return send(200,answer(q,vault.items.values()));
  const row=vault.items.get(body.id);if(row?row.rev!==body.base:body.base!==0)return send(409,{error:'Revision conflict'});
  const rev=(row?.rev||0)+1;vault.items.set(body.id,{id:body.id,rev,envelope:body.envelope,updated:Date.now()});return send(200,{id:body.id,rev});
 });
 await page.goto('http://127.0.0.1:'+port+'/');
 const login=async()=>{
  if(!vault.user){await page.locator('#auth-mode').click();await page.locator('#master-confirm').fill(master);}
  await page.locator('#username').fill('qa-notebook');await page.locator('#master').fill(master);await page.locator('#auth-submit').click();await page.locator('#workspace').waitFor({state:'visible'});
 };
 await login();
 const $=selector=>page.locator(selector),write='.nb-write';
 return Object.assign(box,{login,$,
  // The notes, from the quick window or any page of the library.
  notebook:async()=>{
   if(await $('.nb').isVisible())return;if(await $('[data-quick-filter="notebook"]').isVisible())await $('#view').click();
   const part=$('#notebook-parts [data-filter="page"]');if(!await part.isVisible())await $('.sidebar [data-filter="notebook"]').click();if(!await $('.nb').isVisible())await part.click();await $('.nb').waitFor();
  },
  shot:async name=>{if(shots)await page.screenshot({path:path.join(shots,name+'.png')});},
  sync:async()=>{await $('#sync-now').click();await page.waitForFunction(()=>!document.getElementById('sync-label').textContent.startsWith('同步中'),null,{timeout:8000});await wait(400);},
  folder:name=>$('.nb-folders .nb-row',{hasText:name}).filter({hasText:name}).first(),
  open:title=>page.locator('.nb-item',{hasText:title}).first().click(),
  // Below the folders of a tree, where none of them is.
  blank:async tree=>{const box=await page.locator(tree+' .nb-tree-scroll').boundingBox();await page.mouse.click(box.x+box.width/2,box.y+box.height-30,{button:'right'});return page.locator('#row-menu button').allInnerTexts();},
  menu:async(target,label)=>{await target.click({button:'right'});await page.locator('#row-menu button',{hasText:label}).click();},
  answerName:async name=>{await $('.nb-dialog input').fill(name);await $('.nb-dialog .primary').click();},
  titles:()=>page.locator('.nb-item-title').allInnerTexts(),
  // The clipboard of this computer is left alone: the page gets the event a paste would send.
  paste:({html='',text='',files=[]})=>page.evaluate(({html,text,files,write})=>{
   const data=new DataTransfer();if(html)data.setData('text/html',html);if(text)data.setData('text/plain',text);for(const {name,type,bytes} of files)data.items.add(new File([Uint8Array.from(atob(bytes),c=>c.charCodeAt(0))],name,{type}));
   (document.activeElement.closest(write)||document.querySelector(write)).dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));
  },{html,text,write,files:files.map(({name='image.png',type='image/png',data})=>({name,type,bytes:data.toString('base64')}))}),
  tool:label=>page.locator(`.nb-tools button[aria-label="${label}"]`),
  body:()=>page.evaluate(()=>document.querySelector('.nb-write,.nb-note .nb-body').innerHTML),
  // Selects a piece of the text in the editor, as a mouse would.
  choose:text=>page.evaluate(({text,write})=>{const box=document.querySelector(write),walk=document.createTreeWalker(box,NodeFilter.SHOW_TEXT);box.focus();while(walk.nextNode()){const at=walk.currentNode.data.indexOf(text);if(at<0||walk.currentNode.parentElement.closest('.nb-code'))continue;const r=document.createRange();r.setStart(walk.currentNode,at);r.setEnd(walk.currentNode,at+text.length);getSelection().removeAllRanges();getSelection().addRange(r);return new Promise(done=>setTimeout(done,60,true));}throw Error('not in the text: '+text);},{text,write}),
  save:async()=>{await page.keyboard.press('Control+s');await page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).waitFor({timeout:8000});}
 });
}
const parts={};
module.exports={png,assert,same,wait};

parts.write=async one=>{
 const {page,$}=one;
 await one.notebook();
 assert(await page.evaluate(()=>document.querySelector('.sidebar').offsetWidth)===52,'the other pages are icons');
 await one.shot('01-empty');
 await $('.nb-empty button').click();await page.keyboard.type('Handler 消息机制');await page.keyboard.press('Enter');
 await page.keyboard.type('主线程只有一个，');await page.keyboard.press('Control+b');await page.keyboard.type('不能卡住');await page.keyboard.press('Control+b');await page.keyboard.type('。');await page.keyboard.press('Enter');
 await page.keyboard.type('## 流程');await page.keyboard.press('Enter');
 await page.keyboard.type('- 发消息');await page.keyboard.press('Enter');await page.keyboard.type('取消息');await page.keyboard.press('Enter');await page.keyboard.press('Enter');
 await page.keyboard.type('```kotlin');await page.keyboard.press('Enter');
 await page.keyboard.type('fun post() {');await page.keyboard.press('Enter');await page.keyboard.type('handler.post { show() }');await page.keyboard.press('Enter');await page.keyboard.press('Shift+Tab');await page.keyboard.type('}');await page.keyboard.press('Control+Enter');
 await page.keyboard.type('截图：');await page.keyboard.press('Enter');
 await one.paste({files:[{data:png(640,360,[70,130,220])}]});await $('.nb-write img.on').waitFor();
 await one.shot('02-writing');
 let doc=await one.body();
 for(const [what,wanted] of [['bold','<b>不能卡住</b>。'],['heading','<h2>流程</h2>'],['list','<ul><li>发消息</li><li>取消息</li></ul>']])assert(doc.includes(wanted),what+' while writing: '+doc.slice(0,600));
 same(await $('.nb-write textarea').inputValue(),'fun post() {\n    handler.post { show() }\n}','code keeps its indent');
 // The picture: a corner is dragged to half its width, once more with Escape, and undone and done again.
 const size=async()=>page.evaluate(()=>{const img=document.querySelector('.nb-write img').getBoundingClientRect();return [Math.round(img.width),Math.round(img.height)];});
 const full=await size();same(full,[642,362],'a pasted picture has its own size');
 const drag=async(corner,dx,dy,key)=>{const at=await $('.nb-grip .'+corner).boundingBox(),x=at.x+at.width/2,y=at.y+at.height/2;await page.mouse.move(x,y);await page.mouse.down();await page.mouse.move(x+dx/2,y+dy/2,{steps:4});await page.mouse.move(x+dx,y+dy,{steps:4});if(key)await page.keyboard.press(key);await one.shot('03-resizing-'+corner);await page.mouse.up();await wait(60);};
 await drag('se',-320,-180);const half=await size();assert(Math.abs(half[0]-322)<=3&&Math.abs(half[0]/half[1]-full[0]/full[1])<.02,'half as large in its own proportions: '+half);
 await drag('nw',60,40,'Escape');same(await size(),half,'Escape leaves it as it was');
 await page.keyboard.press('Control+z');same(await size(),full,'undo of a resize');await page.keyboard.press('Control+y');same(await size(),half,'and again');
 await $('.nb-write img').click();await page.locator('.nb-bar button',{hasText:'占满'}).click();assert((await size())[0]>=818,'as wide as the text: '+await size());
 await page.locator('.nb-bar button',{hasText:'中'}).click();const middle=await size();assert(Math.abs(middle[0]-410)<=2,'half the width of the text: '+middle);
 await one.save();await one.shot('04-saved');
 doc=await one.body();assert(/<img[^>]*data-img="[-\da-f]{36}"/.test(doc),'the picture is in the note: '+doc);
 same(await page.evaluate(()=>{const img=document.querySelector('.nb-note .nb-body img');return [Math.round(img.getBoundingClientRect().width),img.naturalWidth,img.naturalHeight];}),[middle[0],640,360],'read at the size it was given');
 await one.sync();await wait(600);
 same([vault.entries.size,vault.parts.size],[1,1],'the picture went up');
 const [sealed]=vault.parts.values(),[id]=vault.parts.keys();assert(sealed.indexOf('IHDR')<0&&sealed.length===png(640,360,[70,130,220]).length+28,'sealed: '+sealed.length);
 assert(fs.readFileSync(path.join(one.data,'pictures',id)).equals(sealed),'and lies on this computer as it was sent');
 assert(!fs.readFileSync(path.join(one.data,'encrypted-cache.json'),'utf8').includes('Handler'),'the note is not readable on the disk');
};

// A note begun in the notebook, with the caret in its text.
async function begin(one,title){
 const {page,$}=one;await one.notebook();await $('.nb-list .searchbar button').click();await page.keyboard.type(title);await page.keyboard.press('Enter');
}
const styles=(page,text)=>page.evaluate(text=>{const walk=document.createTreeWalker(document.querySelector('.nb-write,.nb-note .nb-body'),NodeFilter.SHOW_TEXT);while(walk.nextNode())if(walk.currentNode.data.includes(text)&&!walk.currentNode.parentElement.closest('.nb-code')){const cs=getComputedStyle(walk.currentNode.parentElement);let mark=walk.currentNode.parentElement;while(mark.parentElement&&getComputedStyle(mark).backgroundColor==='rgba(0, 0, 0, 0)')mark=mark.parentElement;return [cs.fontSize,cs.color,getComputedStyle(mark).backgroundColor,cs.fontWeight,cs.fontFamily.split(',')[0]];}},text);

parts.format=async one=>{
 const {page,$,tool}=one;
 await begin(one,'格式');await page.keyboard.type('红色大字 普通 刷过来');await page.keyboard.press('Enter');await page.keyboard.type('第二行');
 const pick=async(label,item)=>{await tool(label).click();await page.locator('.nb-pop button',{hasText:item}).first().click();await wait(40);};
 // Size, colour, mark and font are seen while writing, although the page's rules forbid style attributes.
 await one.choose('红色大字');await pick('字号','24');await one.choose('红色大字');await tool('文字颜色').click();await wait(40);await one.choose('红色大字');await tool('标记颜色').click();await wait(40);await one.choose('红色大字');await tool('加粗').click();await one.choose('红色大字');await pick('字体','楷体');
 const big=['24px','rgb(194, 48, 46)','rgb(255, 241, 168)','600','KaiTi'];same(await styles(page,'红色大字'),big,'size, colour, mark, bold and font');same((await styles(page,'普通'))[0],'15px','and nothing beside it');
 // The painter carries them over with the mouse; the eraser takes them away.
 await one.choose('红色大字');await tool('格式刷').click();assert(await tool('格式刷').getAttribute('aria-pressed')==='true','painter in hand');
 await one.choose('刷过来');await $('.nb-write').dispatchEvent('pointerup');await wait(120);same(await styles(page,'刷过来'),big,'painted');same(await tool('格式刷').getAttribute('aria-pressed'),'false','painter put back');
 await one.shot('10-format');
 await one.choose('刷过来');await tool('清除格式').click();await wait(40);same((await styles(page,'刷过来')).slice(0,2),['15px','rgb(32, 43, 48)'],'cleared');
 await tool('撤销').click();same(await styles(page,'刷过来'),big,'undo');await tool('重做').click();same((await styles(page,'刷过来'))[0],'15px','redo');
 await one.choose('第二行');await pick('正文和标题','三级标题');same(await page.locator('.nb-write h3').innerText(),'第二行','a heading');await one.choose('第二行');await pick('对齐','居中');await one.choose('第二行');await pick('行距','2.0');
 same(await page.evaluate(()=>{const {textAlign,lineHeight}=document.querySelector('.nb-write h3').style;return [textAlign,lineHeight];}),['center','2'],'alignment and line height');
 // A table with the keyboard and its bar.
 await page.keyboard.press('End');await page.keyboard.press('Enter');await tool('插入').click();await page.locator('.nb-pop button',{hasText:'表格'}).click();await page.locator('.nb-size button[aria-label="2 行 3 列"]').click();
 for(const text of ['名称','用途','说明','Looper','取消息']){await page.keyboard.type(text);await page.keyboard.press('Tab');}await page.keyboard.type('一直循环');await page.keyboard.press('Tab');await page.keyboard.type('Handler');
 same(await page.locator('.nb-write tr').count(),3,'Tab in the last cell adds a row');
 await page.locator('.nb-bar button',{hasText:'加一列'}).click();same(await page.locator('.nb-write tr').first().locator('th').count(),4,'a column more');await page.locator('.nb-bar button',{hasText:'删这列'}).click();
 same(await page.locator('.nb-write table').evaluate(t=>[...t.rows].map(r=>[...r.cells].map(c=>c.textContent.trim()).join('|'))),['|用途|说明','|取消息|一直循环','||'],'the column in use goes');
 await tool('撤销').click();
 // A link, a check list, a quote and a line.
 await page.locator('.nb-write>p').last().click();await page.keyboard.type('官网');await one.choose('官网');await tool('插入').click();await page.locator('.nb-pop button',{hasText:'链接'}).click();await one.answerName('developer.android.com');
 same(await page.locator('.nb-write a').getAttribute('href'),'https://developer.android.com/','a link');
 await page.keyboard.press('End');await page.keyboard.press('Enter');await page.keyboard.type('[] 买菜');await page.keyboard.press('Enter');await page.keyboard.type('做饭');
 same(await page.locator('.nb-write ul.check>li').allInnerTexts(),['买菜','做饭'],'a check list from [] ');
 await one.save();same(await styles(page,'红色大字'),big,'read with the same looks');await one.shot('11-format-read');
 // Ticked while reading, and kept.
 const box=await page.locator('.nb-body ul.check>li').first().boundingBox();await page.mouse.click(box.x+10,box.y+14);await wait(300);same(await page.locator('.nb-body li[data-done]').allInnerTexts(),['买菜'],'ticked');
 await page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).click();same(await page.locator('.nb-write li[data-done]').innerText(),'买菜','and still when it is edited');
 same(await styles(page,'红色大字'),big,'edited again it looks the same');await page.keyboard.press('Escape');assert(await page.locator('.nb-note .nb-body').isVisible()&&!one.asked.length,'nothing changed, nothing asked');
};

parts.paste=async one=>{
 const {page,$,tool}=one,blue=png(300,200,[40,120,220]).toString('base64');
 await begin(one,'粘贴');
 // Code goes into a code block by itself, a plain line stays a line.
 await one.paste({text:'普通的一句话'});await page.keyboard.press('Enter');
 await one.paste({text:'package com.demo\n\nclass Main {\n    fun main() {\n        println("你好")\n    }\n}'});await $('.nb-write .nb-code').waitFor();
 same(await $('.nb-write .nb-code select').inputValue(),'kotlin','its language');assert((await $('.nb-write textarea').inputValue()).startsWith('package com.demo'),'its text');
 // An answer copied from a page: heading, table, code and a picture that comes along; one on the web does not.
 await page.keyboard.press('Control+Enter');
 await one.paste({html:`<html><body><!--StartFragment--><h2>对比</h2><p>两种<b>方式</b></p><table><thead><tr><th>名称</th><th>用途</th></tr></thead><tbody><tr><td>A</td><td>快</td></tr></tbody></table><p>图：<img alt="示意图" src="data:image/png;base64,${blue}"></p><img src="https://example.com/a.png"><pre><code class="language-java">int a = 1;\nint b = 2;</code></pre><!--EndFragment--></body></html>`,text:'对比'});
 await $('.nb-write img').waitFor();await wait(200);assert((await page.locator('.nb-toast').innerText()).includes('1 张图片没有带过来'),'told of the picture on the web');
 same([await page.locator('.nb-write h2').innerText(),await page.locator('.nb-write td').allInnerTexts(),await page.locator('.nb-write img').getAttribute('alt'),await page.locator('.nb-write textarea').last().inputValue()],['对比',['A','快'],'示意图','int a = 1;\nint b = 2;'],'the answer');
 await one.shot('12-pasted');
 // Word and Excel put a picture of the text beside it: the text counts.
 await page.locator('.nb-write>p').last().click();await one.paste({html:'<p>来自 Word</p>',text:'来自 Word',files:[{data:png(80,40,[1,2,3])}]});await wait(200);same(await page.locator('.nb-write img').count(),1,'no second picture');assert((await one.body()).includes('来自 Word'),'its text');
 // A picture copied from a page comes as a picture beside bare HTML; several are placed one after another.
 await one.paste({html:'<img src="https://example.com/x.png">',files:[{data:png(120,80,[200,80,80])}]});await page.waitForFunction(()=>document.querySelectorAll('.nb-write img').length===2);
 await one.paste({files:[{name:'一.png',data:png(60,40,[9,99,9])},{name:'二.png',data:png(60,40,[99,9,9])}]});await page.waitForFunction(()=>document.querySelectorAll('.nb-write img').length===4);
 same(await page.locator('.nb-write img').evaluateAll(all=>all.map(img=>img.alt)),['示意图','截图','一.png','二.png'],'in their order');
 // Files that are dropped.
 await page.evaluate(bytes=>{const data=new DataTransfer();data.items.add(new File([Uint8Array.from(atob(bytes),c=>c.charCodeAt(0))],'拖进来.png',{type:'image/png'}));const p=[...document.querySelectorAll('.nb-write>p')].find(p=>p.textContent==='普通的一句话');p.scrollIntoView();const at=p.getBoundingClientRect();p.dispatchEvent(new DragEvent('drop',{dataTransfer:data,clientX:at.left+4,clientY:at.top+10,bubbles:true,cancelable:true}));},blue);
 await page.waitForFunction(()=>document.querySelectorAll('.nb-write img').length===5);same(await page.locator('.nb-write img').first().getAttribute('alt'),'拖进来.png','dropped at the top');
 // One too large is made smaller.
 await page.locator('.nb-write>p').last().click();await one.paste({files:[{data:png(4000,1000,[30,30,30])}]});await page.waitForFunction(()=>document.querySelectorAll('.nb-write img').length===6);
 assert(await page.evaluate(()=>[...document.querySelectorAll('.nb-write img')].some(img=>img.naturalWidth===2560&&img.naturalHeight===640)),'at most 2560 wide');
 await one.save();
 // Copied from a note into another one it keeps its looks, code and pictures; nothing is stored twice.
 const copied=await page.evaluate(()=>{const box=document.querySelector('.nb-note .nb-body');getSelection().selectAllChildren(box);const data=new DataTransfer(),event=new ClipboardEvent('copy',{clipboardData:data,bubbles:true,cancelable:true});box.querySelector('h2').dispatchEvent(event);return {html:data.getData('text/html'),text:data.getData('text/plain')};});
 assert(copied.text.includes('名称\t用途\nA\t快')&&copied.text.includes('println("你好")'),'as plain text: '+copied.text);
 await begin(one,'第二篇');await one.paste(copied);await page.waitForFunction(()=>document.querySelectorAll('.nb-write img').length===6);
 same([await page.locator('.nb-write .nb-code').count(),await page.locator('.nb-write table').count(),await page.locator('.nb-write h2').innerText()],[2,1,'对比'],'code, table and heading');
 // A picture clicked and deleted with the keyboard.
 await page.locator('.nb-write img').first().click();await page.keyboard.press('Delete');await wait(80);same(await page.locator('.nb-write img').count(),5,'deleted');await page.keyboard.press('Control+z');await wait(80);same(await page.locator('.nb-write img').count(),6,'and back');
 await one.save();await one.sync();await wait(500);same(vault.parts.size,6,'six pictures went up');
 // Shown in full while reading.
 await page.locator('.nb-note .nb-body img').first().click();await $('.nb-large img').waitFor();await page.keyboard.press('Escape');await $('.nb-large').waitFor({state:'detached'});
};

parts.input=async one=>{
 const {page,$}=one,cdp=await page.context().newCDPSession(page);
 // Chinese typed through an input method: the text underway belongs to the input method until it is confirmed.
 const type=async(steps,text)=>{for(const step of steps)await cdp.send('Input.imeSetComposition',{text:step,selectionStart:step.length,selectionEnd:step.length});await cdp.send('Input.insertText',{text});await wait(30);};
 await begin(one,'输入法');
 await type(['n','ni','ni h','ni hao'],'你好');await type(['s','sh','shi jie'],'世界');same(await page.locator('.nb-write').innerText(),'你好世界','words');
 await page.keyboard.press('Enter');await page.keyboard.type('- ');await type(['l','lie','lie biao'],'列表');await page.keyboard.press('Enter');await type(['x','xiang'],'项');
 same(await page.locator('.nb-write ul>li').allInnerTexts(),['列表','项'],'in a list');
 // Slower than the pause after which a step of the history is kept.
 await page.keyboard.press('Enter');await page.keyboard.press('Enter');for(const step of ['c','chang','chang ju'])await cdp.send('Input.imeSetComposition',{text:step,selectionStart:step.length,selectionEnd:step.length}).then(()=>wait(420));await cdp.send('Input.insertText',{text:'长句'});await wait(420);
 same(await page.locator('.nb-write>p').last().innerText(),'长句','a slow word');
 await page.keyboard.press('Control+z');await wait(60);assert(!(await page.locator('.nb-write').innerText()).includes('长句')&&!(await page.locator('.nb-write').innerText()).includes('chang'),'undone as a whole');await page.keyboard.press('Control+y');await wait(60);
 // In a table and in code.
 await one.tool('插入').click();await page.locator('.nb-pop button',{hasText:'代码块'}).click();await type(['z','zhu shi'],'// 注释');assert((await $('.nb-write textarea').inputValue())==='// 注释','in code');await page.keyboard.press('Control+Enter');
 // Coloured text goes on being coloured.
 await page.keyboard.type('abc');await one.choose('abc');await one.tool('文字颜色').click();await page.keyboard.press('End');await type(['h','hong'],'红');same((await styles(page,'红'))[1],'rgb(194, 48, 46)','goes on in red');
 await one.save();same((await page.locator('.nb-note .nb-body').innerText()).replace(/\s+/g,' ').includes('你好世界 列表 项 长句'),true,'saved');
};

parts.folders=async(one,browser)=>{
 const {page,$}=one,row=name=>page.locator('.nb-folders .nb-row').filter({has:page.locator('.nb-name span',{hasText:new RegExp('^'+name+'$')})});
 const write=async(folder,title,text)=>{await one.menu(row(folder),'新建笔记');await page.keyboard.type(title);await page.keyboard.press('Enter');await page.keyboard.type(text);await one.save();};
 await one.notebook();
 same((await one.blank('#notebook-page')).slice(0,2),['新建文件夹','新建笔记'],'the menu beside the folders');await page.keyboard.press('Escape');
 await page.locator('#notebook-page .nb-tree-head button[title="新建文件夹"]').click();await one.answerName('Android');await one.menu(row('Android'),'新建子文件夹');await one.answerName('四大组件');await one.menu(row('四大组件'),'新建子文件夹');await one.answerName('Service');
 await write('Android','Handler','主线程的消息机制 looper');await write('四大组件','Activity 启动模式','singleTop 和 singleTask');await write('Service','前台服务','startForeground');await write('我的笔记','杂记','随便写写');
 // A folder shows what is in its sub-folders too, or only its own.
 await row('Android').locator('.nb-name').click();same((await one.titles()).sort(),['Activity 启动模式','Handler','前台服务'],'with sub-folders');await page.locator('.nb-place button',{hasText:'仅本层'}).click();same(await one.titles(),['Handler'],'its own');
 await one.shot('20-folders');
 await $('.nb-list .searchbar input').fill('singletask');same(await one.titles(),['Activity 启动模式'],'found in the text');await $('.nb-list .searchbar input').fill('随便');same(await one.titles(),[],'not in this folder');await page.locator('.nb-place button',{hasText:'全部笔记'}).click();same(await one.titles(),['杂记'],'but among all');await $('.nb-list .searchbar input').fill('');
 // Moved by hand, and from the menu.
 await row('我的笔记').locator('.nb-name').click();await page.locator('.nb-item',{hasText:'杂记'}).dragTo(row('Service'));await wait(150);same(await one.titles(),[],'dragged away');await row('Service').locator('.nb-name').click();same((await one.titles()).sort(),['前台服务','杂记'],'into the sub-folder');
 await one.menu(row('Service'),'重命名');await one.answerName('服务');await wait(100);await one.menu(row('服务'),'移动到');await page.locator('.nb-pick button',{hasText:'最外层'}).click();await page.locator('.nb-dialog .primary').click();await wait(100);
 same(await page.locator('.nb-crumbs').innerText(),'服务','moved to the outside');
 await one.sync();await wait(300);
 // The same on a second computer.
 const two=await computer(browser,'two');await two.notebook();await two.page.waitForFunction(()=>document.querySelectorAll('.nb-item').length===4);
 same(await two.page.locator('.nb-folders .nb-name span').allInnerTexts(),['服务','我的笔记','Android'],'its folders');
 // Both change folders at once: both changes count.
 const twoRow=name=>two.page.locator('.nb-folders .nb-row').filter({has:two.page.locator('.nb-name span',{hasText:new RegExp('^'+name+'$')})});
 await two.menu(twoRow('服务'),'重命名');await two.answerName('后台服务');await one.menu(row('Android'),'重命名');await one.answerName('安卓');await wait(200);
 await two.sync();await one.sync();await two.sync();await one.sync();await wait(300);
 for(const which of [one,two])same((await which.page.locator('.nb-folders .nb-name span').allInnerTexts()).filter(name=>!/四大/.test(name)).sort(),['后台服务','安卓','我的笔记'].sort(),'both changes');
 // One note changed on both: nothing is lost.
 await one.open('杂记');await page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).click();await page.keyboard.press('Control+End');await page.keyboard.type('，这边加的');
 await two.open('杂记');await two.page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).click();await two.page.keyboard.press('Control+End');await two.page.keyboard.type('，那边加的');await two.save();await two.sync();
 await one.sync();assert(await $('.nb-write').isVisible()&&(await $('.nb-write').innerText()).includes('这边加的'),'a sync leaves the editor alone');await one.save();await one.sync();await two.sync();await wait(200);
 for(const which of [one,two]){await which.page.locator('.nb-quick button',{hasText:'全部笔记'}).click();assert((await which.titles()).includes('杂记（冲突副本）'),'both versions: '+await which.titles());}
 // Leaving with something unsaved asks; saying no stays.
 await one.open('Handler');await page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).click();await page.keyboard.type('改了');one.accept=false;one.asked.length=0;
 await page.locator('[data-filter="note"]').click();assert(await $('.nb-write').isVisible()&&one.asked.length===1,'asked, and stayed: '+one.asked);await one.open('Activity');assert(await $('.nb-write').isVisible()&&one.asked.length===2,'asked for another note too');
 await page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange')));assert((await page.title()).includes('未保存'),'the toolbar can see it');
 one.accept=true;await page.keyboard.press('Escape');assert(await page.locator('.nb-note .nb-body').isVisible(),'given up');assert(!(await page.locator('.nb-note .nb-body').innerText()).includes('改了'),'as it was');
 // A deleted folder takes its notes to the trash; undone, and done again. One restored from there brings its folder back.
 await one.menu(row('安卓'),'删除文件夹');await wait(150);same(await page.locator('.nb-toast span').innerText(),'「安卓」和里面的 2 篇笔记已放进回收站','what went');await page.locator('.nb-toast button').click();await wait(150);assert(await row('安卓').isVisible()&&(await one.titles()).includes('Handler'),'undone');
 await one.menu(row('安卓'),'删除文件夹');await wait(150);await page.locator('[data-filter="trash"]').click();same((await page.locator('#record-list .record strong').allInnerTexts()).sort(),['Activity 启动模式','Handler'],'in the trash');
 await page.locator('#record-list .record-open',{hasText:'Activity'}).click();await page.waitForFunction(()=>document.getElementById('read-body').textContent.includes('singleTop'));await one.shot('21-trash');await page.locator('#delete').click();await wait(200);
 await one.notebook();await wait(150);same(await page.locator('.nb-folders .nb-name span').allInnerTexts(),['安卓','四大组件','后台服务','我的笔记'],'its folder is back');
 // The other lists of the app never show notes of the notebook.
 await page.locator('[data-filter="all"]').click();same(await page.locator('#record-list .record').count(),0,'not among all records');
 // Where the user was is kept over a reload.
 await one.notebook();await row('后台服务').locator('.nb-name').click();await wait(500);await page.reload();await wait(800);if(await $('#auth-screen').isVisible())await one.login();await $('.nb-item').first().waitFor();same(await page.locator('.nb-folders .nb-row.active .nb-name span').innerText(),'后台服务','the same folder after a reload');
 // Logging out saves what is being written.
 await one.open('前台服务');await page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).click();await page.keyboard.type('退出前写的');await page.locator('#lock').click();await $('#auth-screen').waitFor();await one.login();await one.notebook();await one.open('前台服务');assert((await page.locator('.nb-note .nb-body').innerText()).includes('退出前写的'),'kept');
 same(two.errors,[],'errors on the second computer');
};

// The folders beside the memos, and the list.
const tree=on=>{
 const row=name=>on.page.locator('#memo-tree .nb-row').filter({has:on.page.locator('.nb-name span',{hasText:new RegExp('^'+name+'$')})});
 return {row,pick:async name=>{await row(name).locator('.nb-name').click();await wait(60);},names:()=>on.page.locator('#memo-tree .nb-folders .nb-name span').allInnerTexts(),count:name=>row(name).locator('small').innerText(),list:()=>on.page.locator('#record-list .record strong').allInnerTexts(),meta:title=>on.page.locator('#record-list .record',{hasText:title}).locator('small').innerText().then(text=>text.replace(' · 待同步','')),active:()=>on.page.locator('#memo-tree .nb-row.active .nb-name span').innerText()};
};
// The memos have folders of the same kind, beside their list in the library and as chips in the quick window.
parts.memos=async(one,browser)=>{
 const memo=async(on,title,body)=>{await on.page.locator('#title').fill(title);await on.page.locator('#body').fill(body);await on.page.locator('#save').click();await on.page.locator('#read-content').waitFor();await wait(80);};
 const {page,$}=one,here=tree(one),{row,pick,names,list,meta}=here,choose=async name=>{await page.locator('.nb-dialog .nb-pick button',{hasText:name}).click();await page.locator('.nb-dialog .nb-buttons .primary').click();await wait(80);};
 // Two memos from before there were folders.
 await $('#view').click();await page.locator('[data-filter="note"]').click();
 for(const [title,body] of [['旧的一条','没有文件夹'],['会议','周一上午']]){await $('#new-record').click();await memo(one,title,body);}
 same([await names(),await page.locator('#memo-tree .nb-hint').isVisible(),await meta('会议'),await $('#read-bank').isVisible()],[[],true,'备忘录 · 未分类',false],'no folders yet');
 // A folder, a folder in it, and memos written there.
 // Beside the folders the right button makes one as well.
 same(await one.blank('#memo-tree'),['新建文件夹','新建备忘录'],'the menu without folders');await one.shot('54-blank-menu');await page.keyboard.press('Escape');assert(await $('#row-menu').isHidden(),'closed by Esc');
 await one.blank('#memo-tree');await page.locator('#row-menu button',{hasText:'新建文件夹'}).click();await one.answerName('工作');await wait(80);same([await here.active(),await list()],['工作',[]],'the new folder is shown');
 assert((await $('#record-list').innerText()).startsWith('这里还没有备忘录'),'says it is empty');
 await one.menu(row('工作'),'新建子文件夹');await one.answerName('网关');await wait(80);same([await names(),await here.active()],[['工作','网关'],'网关'],'a folder in the folder');
 await $('#new-record').click();same(await $('#folder').innerText(),'工作 › 网关','the form says where');await memo(one,'网关调试','串口 115200');
 same([await list(),await meta('网关调试'),await $('#read-bank').innerText()],[['网关调试'],'工作 › 网关','工作 › 网关'],'written into the sub-folder');
 // The chosen folder is named there with what can be done to it; all of them fold and unfold; a folder keeps its own menu.
 const beside=async label=>{const labels=await one.blank('#memo-tree');await page.locator('#row-menu button',{hasText:label}).click();await wait(80);return labels;};
 same([await beside('全部收起'),await names()],[['新建文件夹','在「网关」里新建子文件夹','新建备忘录','复制「网关」的路径','重命名「网关」','移动「网关」','删除「网关」','全部收起'],['工作']],'all folded');
 await one.blank('#memo-tree');await one.shot('55-blank-menu-folder');await page.keyboard.press('Escape');
 same([(await beside('全部展开')).at(-1),await names()],['全部展开',['工作','网关']],'all unfolded');
 await beside('新建备忘录');same(await $('#folder').innerText(),'工作 › 网关','into the folder shown');await $('#cancel-edit').click();await wait(80);
 await row('工作').click({button:'right'});same(await page.locator('#row-menu button').allInnerTexts(),['新建备忘录','新建子文件夹','复制名称','复制路径','重命名','移动到…','删除文件夹'],'the menu of the folder');await one.shot('57-folder-menu');await page.keyboard.press('Escape');
 // Deleting from there: the chosen one at once, or one picked by name; both can be taken back.
 const undo=async()=>{const text=await page.locator('.nb-toast span').innerText();await page.locator('.nb-toast button').click();await wait(150);return text;};
 await beside('删除「网关」');same([await names(),await undo(),await names()],[['工作'],'「网关」和里面的 1 条备忘录已放进回收站',['工作','网关']],'the chosen folder goes and comes back');
 await pick('全部备忘录');same(await beside('删除文件夹'),['新建文件夹','新建备忘录','删除文件夹…','全部收起'],'the menu with none chosen');
 const go=page.locator('.nb-dialog .nb-buttons .primary');same([await go.innerText(),await go.isDisabled()],['删除',true],'nothing goes unnamed');await page.locator('.nb-dialog .nb-pick button',{hasText:'网关'}).dblclick();assert(await page.locator('.nb-dialog').isVisible(),'not by a double click');await one.shot('56-delete-which');
 await go.click();await wait(150);same([await names(),(await list()).includes('网关调试'),await undo(),await names(),(await list()).includes('网关调试')],[['工作'],false,'「网关」和里面的 1 条备忘录已放进回收站',['工作','网关'],true],'the picked folder goes and comes back');
 await beside('删除文件夹');await page.locator('.nb-dialog .nb-buttons button',{hasText:'取消'}).click();await wait(80);same(await names(),['工作','网关'],'thought better of it');await pick('网关');
 await one.menu(row('工作'),'新建备忘录');await memo(one,'周报','本周做了什么');same([(await list()).sort(),await here.count('工作'),await here.count('网关')],[['周报','网关调试'],'2','1'],'the outer folder shows what is inside too');
 await one.shot('50-memos');
 await pick('未分类');same((await list()).sort(),['会议','旧的一条'],'what is in no folder');await pick('全部备忘录');same((await list()).length,4,'everything');
 // Searched in the folder shown.
 await pick('网关');same(await $('#search').getAttribute('placeholder'),'在「网关」里搜索','says where it searches');await $('#search').fill('本周');same(await list(),[],'not in this folder');await pick('工作');same(await list(),['周报'],'but in the one around it');await $('#search').fill('');
 // Moved by hand, from the menu, over the memo, in the form, and out again.
 await pick('未分类');await page.locator('#record-list .record',{hasText:'会议'}).dragTo(row('工作'));await wait(150);same(await list(),['旧的一条'],'dragged into the folder');
 await pick('工作');await page.locator('#record-list .record',{hasText:'会议'}).dragTo(row('未分类'));await wait(150);same((await list()).sort(),['周报','网关调试'],'and out again');await page.locator('.nb-toast button').click();await wait(100);same((await list()).length,3,'undone');
 await one.menu(page.locator('#record-list .record',{hasText:'会议'}),'移动到文件夹');await choose('网关');same(await meta('会议'),'工作 › 网关','by the menu');
 await page.locator('#record-list .record-open',{hasText:'周报'}).click();await page.locator('#read-bank button').click();await page.locator('.nb-dialog button',{hasText:'新建文件夹'}).click();await page.locator('.nb-dialog').last().locator('input').fill('汇报');await page.locator('.nb-dialog').last().locator('.primary').click();await wait(80);await page.locator('.nb-dialog .nb-buttons .primary').click();await wait(80);
 same([await $('#read-bank').innerText(),await names()],['工作 › 汇报',['工作','汇报','网关']],'into a folder made on the way');
 await $('#edit').click();await $('#folder').click();await choose('未分类');same(await $('#folder').innerText(),'未分类','changed in the form');await $('#title').fill('周报二');await page.locator('#save').click();await wait(200);same([await here.active(),(await list()).sort()],['未分类',['周报二','旧的一条']],'the list goes along');
 // Pinning and editing leave the folder alone; another kind of record has none.
 await pick('网关');await page.locator('#record-list .record-open',{hasText:'网关调试'}).click();await $('#pin').click();await wait(80);await $('#edit').click();await $('#body').fill('串口 921600');await $('#save').click();await wait(200);same(await meta('网关调试'),'工作 › 网关','still there');
 await $('#new-record').click();await $('#kind').selectOption('prompt');assert(!await $('#folder-row').isVisible(),'no folder for a prompt');await $('#title').fill('提示');await $('#save').click();await wait(200);same(await meta('提示'),'AI 提示词 · 未分类','a prompt');await page.locator('[data-filter="all"]').click();same(await meta('会议'),'工作 › 网关','says its folder among all records');assert(!(await list()).some(title=>/文件夹/.test(title)),'the list of folders is no record to show');
 // The notebook has folders of its own.
 await one.notebook();same(await page.locator('#notebook-page .nb-folders .nb-name span').allInnerTexts(),['我的笔记'],'not in the notebook');
 await page.locator('[data-filter="note"]').click();await one.sync();
 // The same on a second computer; both change folders, then one edits a memo the other moves: nothing doubles.
 const two=await computer(browser,'two'),there=tree(two);await two.page.locator('#view').click();await two.page.locator('[data-filter="note"]').click();await two.page.waitForFunction(()=>document.querySelectorAll('#record-list .record').length===4);
 await there.row('工作').locator('.nb-fold').click();same(await there.names(),['工作','汇报','网关'],'its folders');
 await two.menu(there.row('网关'),'重命名');await two.answerName('网关项目');await one.menu(row('汇报'),'重命名');await one.answerName('周报月报');await wait(150);await two.sync();await one.sync();await two.sync();await one.sync();await wait(200);
 for(const which of [here,there])same(await which.names(),['工作','网关项目','周报月报'].sort((a,b)=>a.localeCompare(b,'zh-CN',{numeric:true})),'both changes');
 await pick('全部备忘录');await page.locator('#record-list .record-open',{hasText:'会议'}).click();await $('#edit').click();await $('#body').fill('改到周二');
 await two.menu(two.page.locator('#record-list .record',{hasText:'会议'}),'移动到文件夹');await two.page.locator('.nb-dialog .nb-pick button',{hasText:'周报月报'}).click();await two.page.locator('.nb-dialog .nb-buttons .primary').click();await wait(80);await two.sync();
 await one.sync();await $('#save').click();await wait(200);await one.sync();await two.sync();await wait(200);
 for(const which of [here,there])same([(await which.list()).length,await which.meta('会议')],[4,'工作 › 周报月报'],'moved there and rewritten here, once');
 // Deleted with what is in it, undone, and brought back from the trash.
 one.asked.length=0;await one.menu(row('工作'),'删除文件夹');await wait(150);same(await page.locator('.nb-toast span').innerText(),'「工作」和里面的 2 条备忘录已放进回收站','what went');same([await names(),(await list()).length],[[],2],'gone');
 await page.locator('.nb-toast button').click();await wait(150);same([(await names())[0],(await list()).length],['工作',4],'undone');
 await one.menu(row('工作'),'删除文件夹');await wait(100);await page.locator('[data-filter="trash"]').click();await one.menu(page.locator('#record-list .record',{hasText:'会议'}),'恢复');await page.locator('[data-filter="note"]').click();await wait(100);same([await names(),await meta('会议')],[['工作','周报月报'],'工作 › 周报月报'],'its folders come back with it');
 // A memo being written in a folder that goes asks first.
 await pick('周报月报');await $('#new-record').click();await $('#title').fill('写到一半');one.accept=false;one.asked.length=0;await one.menu(row('周报月报'),'删除文件夹');await wait(80);assert(await $('#edit-fields').isVisible()&&one.asked.length===1&&await row('周报月报').isVisible(),'asked, and stayed');one.accept=true;await page.keyboard.press('Escape');await wait(80);
 // Every width has room for the folders, the list and the memo.
 for(const width of [1440,1180,1021,900,781,700,500]){
  await page.setViewportSize({width,height:760});await wait(120);await one.shot('51-memos-'+width);
  const boxes=await page.evaluate(()=>['#memo-tree','.index','.editor'].map(selector=>{const r=document.querySelector(selector).getBoundingClientRect();return {selector,left:r.left,right:r.right,top:r.top,width:r.width,height:r.height};})),out=await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth);
  assert(!out&&boxes.every(b=>b.width>150&&b.height>60&&b.right<=width+1),'fits at '+width+': '+JSON.stringify(boxes));
  for(const [a,b] of [[0,1],[1,2],[0,2]]){const [p,q]=[boxes[a],boxes[b]];assert(p.right<=q.left+1||q.right<=p.left+1||p.top+p.height<=q.top+1||q.top+q.height<=p.top+1,'nothing overlaps at '+width+': '+JSON.stringify([p,q]));}
 }
 await page.setViewportSize({width:1440,height:900});
 // Where the user was is kept over a reload.
 await pick('周报月报');await wait(400);await page.reload();await wait(800);if(await $('#auth-screen').isVisible())await one.login();await page.locator('#memo-tree .nb-row.active').waitFor();same([await here.active(),await list()],['周报月报',['会议']],'the same folder after a reload');
 // The quick window: a line for each level, the chosen one again goes back up, and a new memo goes where one is.
 await $('#view').click();await page.setViewportSize({width:470,height:810});const chip=name=>page.locator('#memo-quick button',{hasText:name}),lines=()=>page.locator('#memo-quick .todo-tags').evaluateAll(all=>all.map(line=>[...line.children].map(b=>b.firstChild.textContent)));
 await page.locator('[data-quick-filter="note"]').click();same([await lines(),await page.locator('#memo-quick .active').evaluateAll(all=>all.map(b=>b.firstChild.textContent))],[[['全部','未分类','工作'],['周报月报']],['工作','周报月报']],'both levels');await one.shot('52-quick');
 same(await page.locator('#recent-list .record strong').allInnerTexts(),['会议'],'its memos');await chip('周报月报').click();same(await page.locator('#memo-quick .active').evaluateAll(all=>all.map(b=>b.firstChild.textContent)),['工作'],'one up');
 await $('#quick-new').click();same(await $('#folder').innerText(),'工作','goes into the folder shown');await one.shot('53-quick-form');await $('#title').fill('小窗写的');await $('#save').click();await page.locator('#recent-list .record',{hasText:'小窗写的'}).waitFor();
 await one.menu(chip('工作'),'重命名');await one.answerName('公司');await wait(100);await chip('公司').waitFor();
 // Logging out leaves no name of a folder behind, not even in what was just said.
 await one.menu(chip('公司'),'新建子文件夹');await one.answerName('公司档案');await wait(80);assert((await page.locator('.nb-toast').innerText()).includes('公司档案'),'says what was made');
 await $('#lock').click();await $('#auth-screen').waitFor();assert(!(await page.evaluate(()=>document.body.textContent)).includes('公司'),'no names after logging out');
 same(two.errors,[],'errors on the second computer');
};

// Memos written as files by Claude or Codex (skills/mem) come into the folder they name, which is made when it is not there;
// the file goes once the memo is saved, and only then.
parts.mem=async(one,browser)=>{
 const {folderAt,writtenMemo}=await import('file:///'+path.join(repo,'desktop/t-notes/client/web/folders.js').replace(/\\/g,'/'));
 // What a file says.
 same(writtenMemo('a.md','\uFEFF文件夹：工作 / 网关\r\n标题: 甲\r\n\r\n  缩进的\r\n标题：正文里的\r\n'),{folder:'工作 / 网关',title:'甲',body:'  缩进的\n标题：正文里的'},'a file with both lines');
 same([writtenMemo('a.md','## 第一行\n正文'),writtenMemo('记一下.md','文件夹：工作\n')],[{folder:'',title:'第一行',body:'## 第一行\n正文'},{folder:'工作',title:'记一下',body:''}],'without a title');
 // Where a place is, among 工作 › 网关, 归档 › 网关, 工作 › 串口 and 蓝牙/WiFi.
 const all=[['w','工作',''],['g','网关','w'],['a','归档',''],['h','网关','a'],['s','串口','w'],['b','蓝牙/WiFi','']].map(([id,name,parent])=>({id,name,parent})),shelf={folders:new Map(all.map(f=>[f.id,f])),subs:id=>all.filter(f=>f.parent===id)};
 const at=text=>{const {id,make}=folderAt(shelf,text);return make.length?make.map((f,i)=>f.name+'<'+(i?f.parent===make[i-1].id:f.parent)).join()+(make.at(-1).id===id):id;};
 same(['','未分类','工作','工作 / 网关','归档›网关','工作／ 网 关 / ','串口','蓝牙 / wifi'].map(at),['','','w','g','h','g','s','b'],'folders that are there');
 same(['生活','工作 > 蓝牙','网关','串口/日志/2026'].map(at),['生活<true','蓝牙<wtrue','网关<true','日志<s,2026<truetrue'],'folders to make');

 const {page,$}=one,folder=path.join(work,'records','memo'),meta=async title=>(await page.locator('#record-list .record',{hasText:title}).locator('small').innerText()).replace(' · 待同步',''),names=()=>page.locator('#memo-tree .nb-folders .nb-name span').allInnerTexts();
 fs.mkdirSync(folder,{recursive:true});let age=100;
 // `time` is when the file was written; looked at again as when the window comes back to the front.
 const write=(name,text,time=new Date(Date.now()-1000*age--))=>{const file=path.join(folder,name);fs.writeFileSync(file,text);fs.utimesSync(file,time,time);return {file,time};};
 const look=()=>page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange'))),gone=async file=>{for(let i=0;i<60;i++){if(!fs.existsSync(file))return;if(i%10===0)await look();await wait(100);}throw Error('still there: '+file);};
 await $('#view').click();await page.locator('[data-filter="note"]').click();
 // Folder and sub-folder are made, and the text is what was written, down to lines that start like a mark.
 const body='## 步骤\n\n1. 接线\n2. 打开串口\n\n| 参数 | 值 |\n| --- | --- |\n| 波特率 | 115200 |\n\n```diff\n@@ -1,2 +1,2 @@\n-旧\n+新\n```\n\n文件夹：正文里的字';
 let {file,time}=write('1.md','文件夹：工作 / 网关\n标题：串口调试步骤\n\n'+body+'\n');await gone(file);
 await $('#notice',{hasText:'「串口调试步骤」→ 工作 › 网关'}).waitFor();await page.locator('#memo-tree .nb-row',{hasText:'工作'}).locator('.nb-fold').click();
 same([await names(),await meta('串口调试步骤')],[['工作','网关'],'工作 › 网关'],'made and placed');await page.locator('#record-list .record-open',{hasText:'串口调试步骤'}).click();
 await $('#edit').click();same(await $('#body').inputValue(),body,'word for word');await $('#cancel-edit').click();await one.shot('60-mem');
 // The same file once more, as if it could not be deleted: no second memo.
 write('1.md','文件夹：工作 / 网关\n标题：串口调试步骤\n\n'+body+'\n',time);await gone(file);await wait(150);same(await page.locator('#record-list .record').count(),1,'taken once');
 // The inner folder alone, one more level, and no folder; several at once.
 const files=[write('2.md','文件夹：网关\n标题：只写里层\n\n二'),write('3.md','文件夹：工作／网关／日志\n标题：再深一层\n\n三'),write('4.md','文件夹：工作/网关/日志\n标题：同一个新文件夹\n\n四'),write('5.md','标题：没写文件夹\n\n五')];
 for(const {file} of files)await gone(file);await $('#notice',{hasText:'已收进备忘录：'}).waitFor();await wait(200);
 for(const title of ['只写里层','再深一层','同一个新文件夹'])assert((await meta(title)).startsWith('工作 › 网关'),title+': '+await meta(title));
 same([await meta('再深一层'),await meta('同一个新文件夹'),await meta('没写文件夹')],['工作 › 网关 › 日志','工作 › 网关 › 日志','备忘录 · 未分类'],'their folders');
 await page.locator('#memo-tree .nb-row',{hasText:'网关'}).locator('.nb-fold').click();same(await names(),['工作','网关','日志'],'made once');
 // A folder's path, copied from its menu, is where the next one goes, also with a slash in a name; the name alone is copied as well.
 await page.evaluate(()=>{window.copied='';Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async text=>{window.copied=text;}}});});
 const folderRow=name=>page.locator('#memo-tree .nb-folders .nb-row',{hasText:name}),copied=async(name,label)=>{await one.menu(folderRow(name),label);await page.locator('.nb-toast',{hasText:'已复制「'}).waitFor();return page.evaluate(()=>window.copied);};
 same([await copied('日志','复制名称'),await copied('日志','复制路径'),await copied('工作','复制路径')],['日志','工作 / 网关 / 日志','工作'],'copied');
 await one.menu(folderRow('日志'),'新建子文件夹');await one.answerName('TCP/IP');await wait(150);const place=await copied('TCP/IP','复制路径');same(place,'工作 / 网关 / 日志 / TCP/IP','with a slash');
 ({file}=write('9.md','文件夹：'+place+'\n标题：按路径存\n\n九'));await gone(file);await wait(150);same([await meta('按路径存'),(await names()).filter(name=>/TCP|IP/.test(name))],['工作 › 网关 › 日志 › TCP/IP',['TCP/IP']],'into the folder copied');
 await one.menu(folderRow('TCP/IP'),'删除文件夹');await wait(150);await page.locator('#memo-tree .nb-quick .nb-name',{hasText:'全部备忘录'}).click();
 // What cannot be read, or is too long, stays where it is and is named; an empty one just stays.
 const kept=[write('坏的.md',Buffer.from([0xff,0xfe,0x25,0x54])),write('长的.md','标题：太长\n\n'+'长'.repeat(50001)),write('空的.md','')];await look();
 await $('#notice',{hasText:/坏的\.md|长的\.md/}).waitFor();await wait(500);for(const {file} of kept)assert(fs.existsSync(file),'was deleted: '+file);same(await page.locator('#record-list .record').count(),5,'nothing half taken');for(const {file} of kept)fs.rmSync(file);
 // Someone writing is left alone; in the notebook they come in as well.
 await $('#new-record').click();await $('#title').fill('正在写');await $('#body').fill('写到一半');({file}=write('6.md','文件夹：生活\n标题：别打扰\n\n六'));await gone(file);await wait(150);
 same([await $('#title').inputValue(),await $('#body').inputValue(),await $('#edit-fields').isVisible()],['正在写','写到一半',true],'the form is as it was');await $('#save').click();await wait(200);
 await one.notebook();({file}=write('7.md','文件夹：生活\n标题：在笔记本里\n\n七'));await gone(file);await wait(150);assert(await $('.nb').isVisible(),'still in the notebook');await page.locator('[data-filter="note"]').click();same(await meta('在笔记本里'),'生活','came in');
 // Nobody logged in: the file waits. After the login it comes in by itself, and after a reload nothing is there twice.
 await one.sync();await $('#lock').click();await $('#auth-screen').waitFor();({file}=write('8.md','文件夹：生活\n标题：等登录\n\n八'));await look();await wait(500);assert(fs.existsSync(file),'taken without a login');
 await one.login();for(let i=0;i<60&&fs.existsSync(file);i++)await wait(100);assert(!fs.existsSync(file),'not taken after the login');await one.sync();
 const two=await computer(browser,'two');await two.page.locator('#view').click();await two.page.locator('[data-filter="note"]').click();await two.page.waitForFunction(()=>document.querySelectorAll('#record-list .record').length===9);
 same(await two.page.locator('#record-list .record strong',{hasText:'冲突副本'}).count(),0,'no copies');assert(![...vault.items.values()].some(row=>JSON.stringify(row).includes('串口')),'only sealed on the server');same(fs.readdirSync(folder),[],'no plain copy left');same(two.errors,[],'errors on the second computer');
};

// Folders stand where the user puts them, by the menu or dragged; a memo changes its folder right in the list.
parts.order=async(one,browser)=>{
 const {page,$}=one,here=tree(one),{row}=here,names=here.names,toast=page.locator('.nb-toast span'),undo=async()=>{await page.locator('.nb-toast button').click();await wait(120);};
 const labels=async name=>{await row(name).click({button:'right'});const all=await page.locator('#row-menu button').allInnerTexts();await page.keyboard.press('Escape');return ['上移','下移'].filter(label=>all.includes(label)).join();};
 const step=async(name,label)=>{await one.menu(row(name),label);await wait(120);},drop=async(name,to,y)=>{await row(name).dragTo(row(to),{targetPosition:{x:70,y}});await wait(150);};
 await $('#view').click();await page.locator('[data-filter="note"]').click();
 for(const name of ['A','B','C','D']){await page.locator('#memo-tree .nb-tree-head button[title="新建文件夹"]').click();await one.answerName(name);await wait(80);}
 same([await names(),await labels('A'),await labels('B'),await labels('D')],[['A','B','C','D'],'下移','上移,下移','上移'],'by name at first');
 await step('C','上移');same([await names(),await toast.innerText()],[['A','C','B','D'],'「C」已移到「B」前面'],'up');await undo();same(await names(),['A','B','C','D'],'taken back');
 await step('A','下移');await step('A','下移');same([await names(),await toast.innerText()],[['B','C','A','D'],'「A」已移到「C」后面'],'down twice');
 // Dragged to the upper edge, to the lower one, and back to where it is.
 await drop('D','B',3);same(await names(),['D','B','C','A'],'before the first');await drop('B','A',29);same(await names(),['D','C','A','B'],'after the last');await drop('C','D',29);same(await names(),['D','C','A','B'],'already there');
 // The line that shows where it would go.
 const from=await row('B').boundingBox(),to=await row('C').boundingBox();await page.mouse.move(from.x+70,from.y+16);await page.mouse.down();await page.mouse.move(from.x+75,from.y+10,{steps:3});await page.mouse.move(to.x+70,to.y+4,{steps:5});await wait(80);same(await page.locator('#memo-tree .nb-row.before .nb-name span').allInnerTexts(),['C'],'shown before C');await one.shot('80-between');
 await page.mouse.move(to.x+70,to.y+16,{steps:3});await wait(60);same([await page.locator('#memo-tree .nb-row.drop').count(),await page.locator('#memo-tree .nb-row.before').count()],[1,0],'the middle is into it');await page.mouse.up();await wait(150);
 same([await names(),await toast.innerText()],[['D','C','B','A'],'「B」已移到「C」里'],'into the folder');
 // Beside a folder in another one it goes in there; the unfolded one takes nothing below its row; not into itself.
 await drop('A','B',3);same([await names(),await toast.innerText()],[['D','C','A','B'],'「A」已移到「B」前面'],'beside the inner one');same(await labels('A'),'下移','first inside');
 await drop('D','C',29);same(await names(),['C','A','B','D'],'an open folder takes it in');await drop('C','A',3);same(await names(),['C','A','B','D'],'not into itself');
 // One that was never put anywhere comes after those that were, by name; a new name changes no place.
 await one.menu(row('C'),'新建子文件夹');await one.answerName('AA');await wait(100);await one.menu(row('B'),'重命名');await one.answerName('Z');await wait(100);same(await names(),['C','A','Z','AA','D'],'new ones last');
 await drop('D','C',3);await one.sync();same(await names(),['D','C','A','Z','AA'],'out again, before the outer one');
 // The same order on a second computer, after a reload, in the dialog and as chips. Changed on both, both end up alike.
 const two=await computer(browser,'two'),there=tree(two);await two.page.locator('#view').click();await two.page.locator('[data-filter="note"]').click();await there.row('C').waitFor();await there.row('C').locator('.nb-fold').click();same(await there.names(),['D','C','A','Z','AA'],'on the second computer');
 await two.menu(there.row('AA'),'上移');await one.menu(row('D'),'下移');await wait(150);for(const which of [two,one,two,one])await which.sync();await wait(200);same([await names(),await there.names()],[['C','A','AA','Z','D'],['C','A','AA','Z','D']],'both changes on both');

 // How often a character is repeated is still said after the dialog that said it is gone.
 await one.menu(row('AA'),'重命名');await page.locator('.nb-dialog input').selectText();await page.locator('.nb-dialog #run-count:not([hidden])').waitFor();await page.locator('.nb-dialog .nb-buttons button',{hasText:'取消'}).click();
 await $('#search').fill('AAA');await $('#search').selectText();await page.locator('#run-count:not([hidden])').waitFor();same(await $('#run-count').innerText(),'连续 3 个 A','said again');await $('#search').fill('');await wait(80);
 // The folder of a memo, changed in the list: a click there opens no memo.
 const line=title=>page.locator('#record-list .record',{hasText:title}),place=title=>line(title).locator('.record-place'),choose=async name=>{await page.locator('.nb-dialog .nb-pick button',{hasText:name}).first().click();await page.locator('.nb-dialog .nb-buttons .primary').click();await wait(120);};
 await page.locator('#memo-tree .nb-quick .nb-name',{hasText:'全部备忘录'}).click();for(const title of ['第一条','第二条']){await $('#new-record').click();await $('#title').fill(title);await $('#body').fill('正文');await $('#save').click();await wait(150);}
 same(await place('第一条').innerText(),'未分类','in no folder');await place('第一条').click();same(await page.locator('.nb-dialog .nb-pick .nb-name span').allInnerTexts(),['未分类','C','A','AA','Z','D'],'the dialog in the same order');await choose('Z');
 same([await place('第一条').innerText(),await line('第一条').getAttribute('class'),await $('#read-title').innerText()],['C › Z','record','第二条'],'moved, the other one still open');await one.shot('81-place');
 await place('第一条').click();await choose('未分类');same(await line('第一条').locator('small').innerText(),'备忘录 · 未分类 · 待同步','and out');
 // The one being edited: the choice belongs to the form.
 await line('第二条').locator('.record-open').click();await $('#edit').click();await $('#title').fill('第二条改');await place('第二条').click();await choose('D');same([await $('#folder').innerText(),await $('#title').inputValue()],['D','第二条改'],'the form has it');await $('#save').click();await wait(200);same(await place('第二条改').innerText(),'D','saved');
 // In the quick window, among all records, and in the trash.
 await page.locator('[data-filter="all"]').click();same(await place('第二条改').innerText(),'D','among all records');await one.menu(line('第一条'),'删除');await page.locator('[data-filter="trash"]').click();same(await page.locator('#record-list .record-place').count(),0,'not in the trash');
 await page.locator('[data-filter="note"]').click();await $('#view').click();await page.setViewportSize({width:470,height:810});await page.locator('[data-quick-filter="note"]').click();await wait(100);same((await page.locator('#memo-quick button').allInnerTexts()).map(text=>text.replace(/\s*\d+$/,'').trim()).filter(text=>/^[A-Z]+$/.test(text)),['C','D'],'the chips');
 await page.locator('#recent-list .record-place').click();await choose('C');same(await page.locator('#recent-list .record-place').innerText(),'C','from the quick window');await one.shot('82-quick');
 same(two.errors,[],'errors on the second computer');
};

// Bringing a memo up to date (skills/mem): it is asked for with a file, read beside it, and comes back as one.
parts.update=async one=>{
 const {findMemos,looksSecret,memoFolders,memoReply,shelf,writtenMemo}=await import('file:///'+path.join(repo,'desktop/t-notes/client/web/folders.js').replace(/\\/g,'/'));
 // What the files say, and what stays an ordinary memo.
 same([writtenMemo('a.md','\uFEFF取出：工作 / 网关 / 甲\r\n'),writtenMemo('a.md','取出：现金\n还有一行').wanted],[{wanted:'工作 / 网关 / 甲'},undefined],'asking');
 same(writtenMemo('a.md','状态：已取出\n编号：n1\n版本：v1\n标题：甲\n改于：今天\n\n标题：正文里的\n\n版本：2\n'),{id:'n1',version:'v1',folder:'',title:'甲',body:'标题：正文里的\n\n版本：2'},'the new text');
 same(writtenMemo('a.md','标题：甲\n\n版本：2\n编号：7'),{folder:'',title:'甲',body:'版本：2\n编号：7'},'an ordinary memo');same(writtenMemo('a.md','状态：很好\n\n正文').body,'状态：很好\n\n正文','no number, no update');
 // Which memo is meant.
 const memo=(id,title,folder='')=>[id,{kind:'note',title,folder,body:'',updated:0}],tree=[['w','工作',''],['g','网关','w'],['l','生活','']].map(([id,name,parent])=>({id,name,parent,at:1}));
 const s=shelf([['list',{kind:memoFolders.list,folders:tree}],memo('1','串口调试步骤','g'),memo('2','串口','w'),memo('3','串口','l'),memo('4','TCP/IP 笔记'),['5',{...memo('5','串口')[1],deleted:true}]],memoFolders),find=text=>findMemos(s,text).map(n=>n.id).join();
 same(['串口调试步骤','串口','工作 / 网关 / 串口调试步骤','工作›串口','工作 / 串口调试','调试','tcp/ip笔记','未分类 / 串口','3','5','生活 / 调试','没有的',''].map(find),['1','2,3','1','2','1','1','4','','3','','','',''],'found');
 const several=memoReply(s,findMemos(s,'串口'));assert(several.startsWith('状态：找到 2 条')&&several.includes('- 工作 / 串口（编号：2，')&&several.includes('- 生活 / 串口（编号：3，'),several);
 same(['密码：abc','| Password | x |','api_key = 1','**密码**：x','忘记密码怎么办','tokenizer','改密码的步骤'].map(looksSecret),[true,true,true,true,false,false,false],'passwords');

 const {page,$}=one,folder=path.join(work,'records','memo'),read=path.join(folder,'read');fs.mkdirSync(folder,{recursive:true});let age=100;
 const write=(name,text,old=age--)=>{const file=path.join(folder,name),time=new Date(Date.now()-1000*old);fs.writeFileSync(file,text);fs.utimesSync(file,time,time);return file;};
 const look=()=>page.evaluate(()=>document.dispatchEvent(new Event('visibilitychange'))),until=async(ok,what)=>{for(let i=0;i<60;i++){if(await ok())return;if(i%10===0)await look();await wait(100);}throw Error('not yet: '+what);};
 const send=async(name,text)=>{const file=write(name,text);await until(()=>!fs.existsSync(file),name);},answer=name=>fs.readFileSync(path.join(read,name),'utf8'),said=(text,what)=>text.match(new RegExp('^\\uFEFF?'+what+'：(.*)$','m'))?.[1],ask=$('.memo-ask');
 const titles=()=>page.locator('#record-list .record strong').allInnerTexts(),row=title=>page.locator('#record-list .record-open').filter({has:page.locator('strong',{hasText:title})}).first(),body=async title=>{await row(title).click();await $('#edit').click();const text=await $('#body').inputValue();await $('#cancel-edit').click();return text;};
 await $('#view').click();await page.locator('[data-filter="note"]').click();
 // Written by Claude or Codex before: given at once, word for word, and nothing asked.
 const first='## 步骤\n\n1. 接线\n\n标题：正文里的';await send('0.md','文件夹：工作 / 网关\n标题：串口调试步骤\n\n'+first);
 await send('1.md','取出：工作 / 串口调试');let text=answer('1.md');
 assert(text.startsWith('\uFEFF状态：已取出\n')&&text.includes('\n文件夹：工作 / 网关\n标题：串口调试步骤\n')&&text.endsWith('\n\n'+first+'\n'),text);same(await ask.count(),0,'not asked');
 // The new text under the same name: the memo has it, the old one is in the trash, and no plain copy is left.
 const head=()=>'编号：'+said(text,'编号')+'\n版本：'+said(text,'版本')+'\n';let next=first+'\n2. 波特率 115200';
 await send('1.md',head()+'标题：串口调试步骤\n\n'+next+'\n');await $('#notice',{hasText:'已更新备忘录「串口调试步骤」，更新前的内容在回收站'}).waitFor();await one.shot('70-updated');
 same([fs.readdirSync(folder),await titles(),await body('串口调试步骤')],[[],['串口调试步骤'],next],'updated in its place');
 await page.locator('[data-filter="trash"]').click();same((await titles()).map(title=>title.replace(/\d{4}-\d\d-\d\d \d\d:\d\d/,'时间')),['串口调试步骤（时间 更新前）'],'what was there');
 // That one can come back, beside the new one.
 await page.locator('#record-list .record-open').first().click();await $('#delete').click();await page.locator('[data-filter="note"]').click();same([(await titles()).length,await body('更新前')],[2,first],'restored');
 // Changed by hand in the meantime: nothing is lost, and the memo of the user stays.
 await send('2.md','取出：'+said(text,'编号'));text=answer('2.md');await row(/^串口调试步骤$/).click();await $('#edit').click();await $('#body').fill('自己改的');
 const file=write('2.md',head()+'文件夹：生活\n标题：新名字\n\n整理过的');await look();await wait(400);assert(fs.existsSync(file),'taken while the memo is being edited');
 await $('#save').click();await until(()=>!fs.existsSync(file),'2.md');await $('#notice',{hasText:'没有覆盖。更新稿另存为「新名字（更新稿）」'}).waitFor();same([await body(/^串口调试步骤$/),await body('更新稿')],['自己改的','整理过的'],'both are there');
 // A memo changed by hand, or with a password in it: only when the user says so.
 let request=write('3.md','取出：串口调试步骤（');await until(()=>!fs.existsSync(request),'3.md');same(said(answer('3.md'),'状态'),'已取出','the restored one');
 request=write('4.md','取出：编号不对');await until(()=>!fs.existsSync(request),'4.md');same(said(answer('4.md'),'状态'),'没有找到','nothing found');
 const mine=async(name,button)=>{request=write(name,'取出：我自己写的');await until(()=>ask.isVisible(),'asked');await wait(300);assert(fs.existsSync(request)&&!fs.existsSync(path.join(read,name)),'given without a word');if(button){await ask.locator('button',{hasText:button}).click();await until(()=>!fs.existsSync(request),name);}};
 await $('#new-record').click();await $('#title').fill('我自己写的');await $('#body').fill('服务器密码：不能说');await $('#save').click();await wait(200);
 await mine('5.md','不允许');same([answer('5.md'),await ask.count()],['\uFEFF状态：不允许读取\n',0],'refused');
 await mine('6.md');assert((await ask.innerText()).includes('里面好像有密码'),await ask.innerText());await one.shot('71-ask');await page.setViewportSize({width:470,height:810});await one.shot('72-ask-small');await page.setViewportSize({width:1440,height:900});
 await ask.locator('button',{hasText:/^允许$/}).click();await until(()=>!fs.existsSync(request),'6.md');text=answer('6.md');assert(text.includes('服务器密码：不能说'),text);
 // An update without a text wipes nothing; one that moves the memo and names it anew does. With the password it is asked again.
 const empty=write('6.md',head()+'\n');await look();await $('#notice',{hasText:'没有正文'}).waitFor();assert(fs.existsSync(empty),'taken without a text');fs.rmSync(empty);
 await send('6.md',head()+'文件夹：生活\n标题：服务器\n\n服务器密码：不能说\n系统：Linux');assert((await page.locator('#record-list .record',{hasText:'服务器'}).first().locator('small').innerText()).startsWith('生活'),'moved');
 request=write('7.md','取出：服务器');await until(()=>ask.isVisible(),'asked again');
 // Withdrawn, the question goes. Asked long ago, nobody waits any more. Logged out, nothing is given or asked.
 fs.rmSync(request);await until(async()=>!await ask.count(),'question withdrawn');request=write('8.md','取出：更新稿',700);await until(()=>!fs.existsSync(request),'8.md');assert(!fs.existsSync(path.join(read,'8.md')),'answered too late');
 request=write('9.md','取出：服务器');await until(()=>ask.isVisible(),'asked');await one.sync();await $('#lock').click();await $('#auth-screen').waitFor();same(await ask.count(),0,'question gone with the login');await look();await wait(300);assert(fs.existsSync(request),'answered without a login');fs.rmSync(request);
 assert(![...vault.items.values()].some(row=>JSON.stringify(row).includes('串口')),'only sealed on the server');
};

// The notes, 题库 and 语法学习 are the parts of the notebook, in the library and in the quick window.
parts.parts=async one=>{
 const {page,$}=one,part=name=>page.locator('#notebook-parts button',{hasText:name}),quick=name=>page.locator('#quick-parts button',{hasText:name}),active=async selector=>(await page.locator(selector+' .active').allInnerTexts()).join();
 same((await page.locator('.quick-filters button:visible').allInnerTexts()).map(text=>text.trim()),['全部','备忘录','提示词','账号','配置','待办','笔记本','置顶','stocker'],'one button in the quick window');
 await page.setViewportSize({width:470,height:810});await $('[data-quick-filter="notebook"]').click();same([await active('.quick-filters'),await active('#quick-parts'),await $('#recent-list').innerText()],['笔记本','笔记','还没有笔记。点“＋”写第一篇。'],'the notes of the quick window');
 // Written from there, in the large window.
 await $('#quick-new').click();await $('.nb-write').waitFor();await page.setViewportSize({width:1440,height:900});await page.keyboard.type('Handler 消息机制');await page.keyboard.press('Enter');await page.keyboard.type('主线程只有一个');await one.save();
 same((await page.locator('.sidebar>button:visible').evaluateAll(all=>all.map(b=>b.title))).filter(name=>/笔记|题|语法/.test(name)),['笔记本'],'one button in the library');
 // Each part has its choice at the same spot, and the notes stay as they were.
 const at=()=>part('题库').evaluate(b=>{const r=b.getBoundingClientRect();return [r.x,r.y,r.width];}),spot=await at();
 await one.shot('40-notes');await part('题库').click();await $('#bank-tree').waitFor();same([await at(),await active('.sidebar'),await active('#notebook-parts'),await $('.nb').isVisible()],[spot,'笔记本','题库',false],'题库 inside the notebook');await one.shot('41-bank');
 await $('.bank-add').click();await $('#name-input').fill('数据结构');await $('#name-input').press('Enter');await page.locator('#bank-place',{hasText:'数据结构'}).waitFor();
 await part('语法').click();await $('#grammar-page').waitFor();await page.waitForFunction(()=>document.querySelector('#grammar-day').textContent.startsWith('还没有语法课'));same([await at(),await active('#notebook-parts'),await $('#bank-tree').isVisible(),await $('.editor').isVisible()],[spot,'语法',false,false],'语法 inside the notebook');await one.shot('42-grammar');
 // The other pages keep their columns; the notebook opens where it was left, also after a reload.
 await $('.sidebar [data-filter="all"]').click();assert(!await $('#notebook-parts').isVisible()&&await page.evaluate(()=>document.querySelector('.sidebar').offsetWidth)===150,'the other pages are as before');
 await $('.sidebar [data-filter="notebook"]').click();await $('#grammar-page').waitFor();await part('题库').click();await $('.sidebar [data-filter="all"]').click();await wait(400);await page.reload();await wait(800);if(await $('#auth-screen').isVisible())await one.login();await $('.sidebar [data-filter="notebook"]').click();await $('#bank-tree').waitFor();
 // What is being written is asked about before another part opens.
 await part('笔记').click();await one.open('Handler');await page.locator('.nb-note .editor-actions button',{hasText:'编辑'}).click();await page.keyboard.type('没保存的');one.accept=false;await part('题库').click();assert(one.asked.length&&await $('.nb-write').isVisible(),'asked and stayed');one.accept=true;await one.save();
 for(const [name,box] of [['笔记','.nb-list'],['题库','#record-list'],['语法','#grammar-page']]){
  await part(name).click();
  for(const width of [1440,1180,900,760,500]){
   await page.setViewportSize({width,height:760});await wait(150);await one.shot('43-'+['笔记','题库','语法'].indexOf(name)+'-'+width);
   const {out,parts,first}=await page.evaluate(box=>{const at=e=>{const r=e.getBoundingClientRect();return {top:r.top,left:r.left,bottom:r.bottom,right:r.right,width:r.width};};return {out:document.documentElement.scrollWidth>innerWidth,parts:at(document.querySelector('#notebook-parts')),first:at(document.querySelector(box))};},box);
   assert(!out&&parts.width>100&&first.width>120&&first.right<=width+1,name+' at '+width+': '+JSON.stringify({out,parts,first}));
  }
  await page.setViewportSize({width:1440,height:900});
 }
 // The quick window has all three; a note opens in the notebook, its menu has what a note can do.
 await part('笔记').click();await page.locator('#view').click();await page.setViewportSize({width:470,height:810});const row=page.locator('#recent-list .record',{hasText:'Handler'});await row.waitFor();await page.waitForFunction(()=>document.querySelector('#recent-list .record small')?.textContent.startsWith('我的笔记'));
 assert((await row.locator('.record-preview').innerText()).includes('主线程只有一个')&&(await $('#quick-count').innerText())==='1 篇','the note in the list');await one.shot('44-quick-notes');
 await page.evaluate(()=>{window.copied=[];navigator.clipboard.writeText=async text=>{window.copied.push(text);};});await row.locator('.record-actions button').click();await one.menu(row,'复制全文');await wait(100);const copied=await page.evaluate(()=>window.copied);assert(copied.length===2&&copied.every(text=>text.startsWith('Handler 消息机制\n\n')&&text.includes('主线程只有一个')&&!text.includes('<')),'copied as text: '+JSON.stringify(copied));
 await one.menu(row,'置顶');await page.locator('#recent-list .record small',{hasText:'置顶'}).waitFor();await $('#quick-search').fill('没有这个');same(await $('#recent-list').innerText(),'没有找到匹配的笔记','searched');await $('#quick-search').fill('主线程');
 await quick('题库').click();await page.locator('#bank-quick button',{hasText:'数据结构'}).waitFor();await quick('语法').click();await $('#grammar-quick').waitFor();assert(!await $('#recent-list').isVisible(),'the days instead of the records');await $('[data-quick-filter="all"]').click();assert(!await $('#quick-parts').isVisible(),'only inside the notebook');
 await $('[data-quick-filter="notebook"]').click();same(await active('#quick-parts'),'语法','the part used last');await quick('笔记').click();await row.locator('.record-open').click();await $('.nb').waitFor();await page.setViewportSize({width:1440,height:900});same(await page.locator('.nb-note h1').first().innerText(),'Handler 消息机制','opened in the notebook');
 await one.notebook();await one.menu(page.locator('.nb-item').first(),'删除');await page.locator('#view').click();await page.locator('#recent-list .empty').waitFor();
};
parts.sizes=async one=>{
 const {page,$}=one;
 await begin(one,'窄窗口');await one.paste({text:'# 一\n\n文字 **粗**\n\n## 二\n\n```java\nint a = 1;\n```\n\n## 三\n\n| 甲 | 乙 |\n| --- | --- |\n| 1 | 2 |'});await wait(150);await one.paste({files:[{data:png(900,500,[90,150,90])}]});await $('.nb-grip').waitFor();
 const overflow=()=>page.evaluate(()=>[...document.querySelectorAll('body,#workspace,.nb,.nb-note,.nb-tools,.nb-scroll')].filter(e=>e.scrollWidth>e.clientWidth+1).map(e=>e.className||e.tagName));
 for(const width of [1440,1180,900,760,640]){await page.setViewportSize({width,height:760});await wait(150);same(await overflow(),[],'fits while writing at '+width);await one.shot('30-write-'+width);}
 await page.setViewportSize({width:1440,height:900});await one.save();
 for(const width of [1700,1440,1180,900,760,640]){await page.setViewportSize({width,height:760});await wait(200);same(await overflow(),[],'fits while reading at '+width);await one.shot('31-read-'+width);}
 await page.setViewportSize({width:1700,height:900});await wait(200);same(await page.locator('.nb-outline button').evaluateAll(all=>all.map(b=>b.className)),['level-1','level-2','level-2'],'the outline shows the levels');await page.locator('.nb-outline button',{hasText:'三'}).click();await wait(100);same(await page.locator('.nb-outline button.active').innerText(),'三','the outline goes there');
 await $('#rail-toggle').click();assert(await page.evaluate(()=>document.querySelector('.sidebar').offsetWidth)===150,'names of the other pages');await one.shot('32-names');
 // Long code is folded while reading.
 await begin(one,'长代码');await one.paste({text:'class Long {\n'+Array.from({length:30},(_,i)=>'    int field'+i+' = '+i+';').join('\n')+'\n}'});await $('.nb-write .nb-code').waitFor();await one.save();
 same(await page.locator('.nb-body .nb-unfold').innerText(),'展开全部 32 行','folded');const low=(await page.locator('.nb-body .nb-code').boundingBox()).height;await page.locator('.nb-body .nb-unfold').click();await wait(80);assert((await page.locator('.nb-body .nb-code').boundingBox()).height>low+100,'opened');
};

if(require.main===module)(async()=>{
 assert(fs.existsSync(backend),'Build the backend first: '+backend);
 const wanted=process.argv.slice(2),run=Object.keys(parts).filter(name=>!wanted.length||wanted.includes(name));let browser;
 try{
  browser=await startChrome();
  // Each part has a vault of its own.
  for(const name of run){
   vault.user=null;for(const map of [vault.items,vault.entries,vault.parts])map.clear();const one=await computer(browser,name);
   try{await parts[name](one,browser);same(one.errors,[],'page errors');console.log(name+' ok');}catch(e){await one.shot('failed-'+name);e.message=name+': '+e.message;throw e;}
   await one.page.context().close();
  }
 }finally{await browser?.close();for(const child of children)child.kill();await wait(300);fs.rmSync(work,{recursive:true,force:true});}
})().catch(e=>{console.error(e);process.exitCode=1;});
