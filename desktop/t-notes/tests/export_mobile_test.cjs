// 导出 on the phone page, and the folders beside an open record, against a stand-in for the sync server, in Chrome with a
// phone's screen and touch: a memo, a config and a note with a picture as a PDF, a picture and a text, saved and shared; the
// words in the PDF; where its pages end. TNOTES_NOTEBOOK_SHOTS names a folder for screenshots.
const crypto=require('node:crypto'),path=require('node:path');
const {devices}=require('playwright'),startChrome=require('./start_chrome.cjs'),{fakeServer}=require('./fake_phone.cjs'),{png,assert,same}=require('./notebook_test.cjs');
const root=path.join(__dirname,'..'),shots=process.env.TNOTES_NOTEBOOK_SHOTS||'',wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));

// What a PDF reader would find: every object where the table at the end says, and the words of each page.
function readPdf(data){
 const raw=data.toString('latin1');assert(raw.startsWith('%PDF-1.4'),'no PDF');
 const table=raw.slice(+raw.match(/startxref\n(\d+)/)[1]);assert(table.startsWith('xref'),'the table is not where it should be');
 const places=[...table.matchAll(/(\d{10}) 00000 n /g)].map(m=>+m[1]);places.forEach((place,i)=>assert(raw.startsWith((i+1)+' 0 obj',place),'object '+(i+1)+' is somewhere else'));
 const object=id=>raw.slice(places[id-1],places[id]||raw.length),letters=new Map();
 for(const [,f,id] of object(+raw.match(/\/Kids\[(\d+)/)[1]).matchAll(/\/F(\d+) (\d+) 0 R/g)){
  const map=new Map([...object(+object(+id).match(/\/ToUnicode (\d+)/)[1]).matchAll(/<([\dA-F]{2})> <([\dA-F]{4})>/g)].map(m=>[m[1].toLowerCase(),String.fromCharCode(parseInt(m[2],16))]));letters.set(f,map);
 }
 return [...raw.match(/\/Kids\[([^\]]*)/)[1].matchAll(/(\d+) 0 R/g)].map(([,id])=>{
  const page=object(+id),content=object(+page.match(/\/Contents (\d+)/)[1]);
  return {links:[...page.matchAll(/\/URI\((.*?)\)>>/g)].map(m=>m[1]),text:content.split('\n').map(line=>[...line.matchAll(/\/F(\d+) [\d.]+ Tf <([\da-f]*)>/g)].map(([,f,codes])=>codes.match(/../g).map(code=>letters.get(f).get(code)).join('')).join('')).join('\n')};
 });
}

(async()=>{
 const {derive,encrypt,randomSalt}=await import('file:///'+path.join(root,'client','web','crypto.js').replace(/\\/g,'/'));
 const master='phone-test-'+crypto.randomBytes(6).toString('hex'),{server,state}=fakeServer();
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));const origin='http://127.0.0.1:'+server.address().port;
 const profile={id:crypto.randomUUID(),name:'qa-phone',salt:randomSalt()},keys=await derive(master,profile.salt);
 profile.check=await encrypt(keys.key,profile.id,'check',{ok:'tnotes-v1'});state.user={...profile,authHash:crypto.createHash('sha256').update(keys.auth).digest('hex')};
 let at=Date.now();const base={kind:'note',tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',deleted:false};
 const put=async value=>{const id=crypto.randomUUID();at-=1000;state.records.set(id,{id,rev:1,envelope:await encrypt(keys.key,profile.id,id,{...base,created:at,updated:at,...value}),updated:at});};
 const part='## 第N步\n\n- 接线：TX 接 RX\n- 看[说明](https://example.com/a?b=1)\n\n```bash\nssh -p 2222 admin@192.168.1.10 -o StrictHostKeyChecking=no -o ConnectTimeout=5 -o ServerAliveInterval=30\n```\n\n| 参数 | 默认值 |\n| --- | --- |\n| `baud` | 115200 |\n';
 const guide='# 串口调试/步骤\n\n'+Array.from({length:14},(_,i)=>part.replace('N',i+1)).join('\n');
 await put({title:'串口调试/步骤',body:guide,folder:'f-work'});await put({title:'测试环境',body:'地址：10.0.0.8\n密码：123456',folder:'f-work'});await put({title:'只有标题',body:''});
 await put({kind:'config',title:'同步配置',body:'sync:\n  port: 8080',lang:'yaml',note:'换服务器时改'});await put({kind:'password',title:'邮箱',account:'a',password:'b'});
 await put({kind:'note-folders',title:'备忘录的文件夹（请勿删除）',folders:[{id:'f-work',name:'工作',parent:'',at}]});
 const picture=crypto.randomUUID(),sealed=await(async()=>{const iv=crypto.randomBytes(12),data=await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:Buffer.from('tnotes-v1:'+profile.id+':picture:'+picture)},keys.key,png(400,200,[70,130,220]));return Buffer.concat([iv,Buffer.from(data)]);})();state.parts.set(picture,sealed);
 await put({kind:'page-folders',title:'笔记本的文件夹',folders:[{id:'main',name:'我的笔记',parent:'',at}]});await put({kind:'page',title:'接线图',folder:'main',body:`<h2>怎么接</h2><p>按图接线</p><p><img data-img="${picture}" alt="图"></p><pre data-lang="kotlin">val a = 1</pre>`});
 const browser=await startChrome(),errors=[];let page;
 try{
  const context=await browser.newContext({...devices['Pixel 7'],deviceScaleFactor:1,locale:'zh-CN',acceptDownloads:true});page=await context.newPage();page.setDefaultTimeout(8000);page.on('pageerror',e=>errors.push(e.message));page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
  // The phone's own panel for sharing: it takes the kinds of files that Chrome on Android takes.
  await page.addInitScript(()=>{window.shared=[];Object.defineProperty(navigator,'canShare',{configurable:true,value:data=>data.files.every(file=>/\.(pdf|png|txt)$/.test(file.name))});Object.defineProperty(navigator,'share',{configurable:true,value:async data=>{for(const file of data.files){const bytes=new Uint8Array(await file.arrayBuffer());let text='';for(let i=0;i<bytes.length;i+=8192)text+=String.fromCharCode(...bytes.subarray(i,i+8192));window.shared.push({name:file.name,type:file.type,data:btoa(text)});}}});});
  const $=selector=>page.locator(selector),shot=async name=>{if(shots)await page.screenshot({path:path.join(shots,'phone-export-'+name+'.png')});},touch=await context.newCDPSession(page);
  const swipe=async(from,to)=>{let time=Date.now();const send=(type,x,y)=>touch.send('Input.dispatchTouchEvent',{type,timestamp:time/1000,touchPoints:type==='touchEnd'?[]:[{x,y}]});await send('touchStart',...from);for(let i=1;i<=8;i++){time+=16;await send('touchMove',from[0]+(to[0]-from[0])*i/8,from[1]+(to[1]-from[1])*i/8);await wait(16);}time+=150;await wait(150);await send('touchEnd');await wait(350);};
  const show=async title=>{await $('#record-list .row').filter({has:page.locator('.row-title',{hasText:title})}).locator('.row-main').tap();await wait(400);},button=name=>page.locator('#sheet-actions button',{hasText:name}),chip=name=>page.locator('#record-chips .chip',{hasText:name}).tap();
  const ready=form=>page.waitForFunction(form=>document.querySelector('.export-forms [aria-pressed=true]')?.textContent===form&&/ · /.test(document.querySelector('.export-state').textContent),form),choose=async form=>{await page.locator('.export-forms button',{hasText:form}).tap();await ready(form);};
  const share=async()=>{await page.evaluate(()=>{window.shared=[];});await page.locator('.export-panel .primary').tap();await $('.export-panel').waitFor({state:'detached'});return (await page.evaluate(()=>window.shared)).map(file=>({...file,data:Buffer.from(file.data,'base64')}));};
  await page.goto(origin);await $('#login-name').fill('qa-phone');await $('#login-master').fill(master);await $('#login-submit').click();await $('#app').waitFor();await page.waitForFunction(()=>document.getElementById('sync-line').textContent.startsWith('已同步'));

  // The folders beside an open record: out with a finger moving right over it, back with one moving left; the record stays.
  await chip('备忘录');await show('串口调试');const text=await page.locator('#sheet-body li').first().boundingBox(),y=text.y+10,sides=()=>page.evaluate(()=>{const a=document.getElementById('drawer'),b=document.getElementById('sheet').getBoundingClientRect();return [!a.hidden,Math.round(a.getBoundingClientRect().right/innerWidth*100),Math.round(b.left/innerWidth*100),document.getElementById('sheet-body').scrollWidth<=document.getElementById('sheet-body').clientWidth];});
  await swipe([80,y],[240,y]);same(await sides(),[true,33,33,true],'the folders beside the record');await shot('1-beside');await swipe([360,y],[180,y]);same([(await sides()).slice(0,1),await $('#sheet').isVisible()],[[false],true],'put back, the record is still open');
  const code=await page.locator('#sheet-body .bank-pre').first().boundingBox();await swipe([300,code.y+20],[120,code.y+20]);assert(await page.locator('#sheet-body .bank-pre').first().evaluate(e=>e.scrollLeft)>60,'code moves by itself');await swipe([120,code.y+20],[300,code.y+20]);same(await $('#drawer').isVisible(),false,'and brings no folders');
  // Back closes what came last; the editor opens over both; a folder chosen there closes the record and shows its list.
  await swipe([80,y],[240,y]);await page.goBack();await wait(350);same([await $('#drawer').isVisible(),await $('#sheet').isVisible()],[false,true],'back: the folders first');
  await swipe([80,y],[240,y]);await button('编辑').tap();await $('#editor').waitFor();await $('#editor-cancel').tap();await wait(350);same([await $('#editor').isVisible(),await $('#sheet').isVisible(),await $('#drawer').isVisible()],[false,false,true],'after the editor');
  await show('串口调试');await page.locator('.drawer-name',{hasText:'未分类'}).tap();await wait(400);same([await $('#sheet').isVisible(),await $('#drawer').isVisible(),await page.locator('#record-list .row-title').allInnerTexts()],[false,true,['只有标题']],'another folder');
  await show('只有标题');same(await button('导出').count(),0,'nothing to export');await page.goBack();await wait(350);await page.locator('.drawer-name',{hasText:'全部备忘录'}).tap();await $('.tab-btn[data-tab="todo"]').tap();await wait(350);same(await $('#drawer').isVisible(),false,'gone in another part');await $('.tab-btn[data-tab="records"]').tap();

  // As a PDF: made at once, shared with one more tap. Its words, on several pages, each whole and in order.
  await show('串口调试');await button('导出').tap();await ready('PDF');await shot('2-pdf');assert(await page.locator('.export-look img').evaluate(e=>e.naturalWidth>1000),'its first page is shown');same(await page.locator('.export-secret').count(),0,'no password in it');
  const [pdf]=await share();same([pdf.name,pdf.type],['串口调试 步骤.pdf','application/pdf'],'the file');const pages=readPdf(pdf.data),words=pages.map(p=>p.text).join('\n');assert(pages.length>2&&pages.length<8,'pages: '+pages.length);
  same([...words.matchAll(/第(\d+)步/g)].map(m=>+m[1]),Array.from({length:14},(_,i)=>i+1),'every part once, in order');same([words.match(/串口调试\/步骤/g).length,words.includes('复制')],[1,false],'its title once, no buttons');
  same(words.replace(/\s/g,'').split('ssh-p2222admin@192.168.1.10-oStrictHostKeyChecking=no-oConnectTimeout=5-oServerAliveInterval=30').length,15,'long code is whole');for(const p of pages.slice(0,-1))assert(!/第\d+步\s*$/.test(p.text),'a heading alone at the end of a page');same(pages.flatMap(p=>p.links),Array(14).fill('https://example.com/a?b=1'),'its links');
  // As pictures and as a text; the form is kept. What the phone's panel does not take as .md goes as .txt.
  await button('导出').tap();await ready('PDF');await choose('图片');const images=await share();assert(images.length>1&&images.every((file,i)=>file.name==='串口调试 步骤-'+(i+1)+'.png'&&file.data.readUInt32BE(16)===1025&&file.data.length>20000),'pictures: '+JSON.stringify(images.map(file=>[file.name,file.data.length])));
  await button('导出').tap();await ready('图片');await choose('文字');await shot('3-text');const [plain]=await share();same([plain.name,plain.data.toString('utf8')],['串口调试 步骤.txt',guide],'the text itself');
  await button('导出').tap();await ready('文字');const [download]=await Promise.all([page.waitForEvent('download'),page.locator('.export-save').tap()]);same(download.suggestedFilename(),'串口调试 步骤.md','saved');await page.goBack();await wait(400);
  // A warning where a password seems to be in it; where the phone cannot share, saving is left.
  await show('测试环境');await button('导出').tap();await ready('文字');same(await page.locator('.export-secret').count(),1,'warned');await shot('4-secret');await page.evaluate(()=>Object.defineProperty(navigator,'canShare',{configurable:true,value:undefined}));await page.locator('.export-panel .primary').tap();assert((await $('.export-state').innerText()).includes('先保存'),'what to do instead');
  await page.evaluate(()=>Object.defineProperty(navigator,'canShare',{configurable:true,value:()=>true}));await page.locator('.export-panel header button').tap();await page.goBack();await wait(400);
  // A config; an account has no 导出.
  await chip('配置');await show('同步配置');await button('导出').tap();await ready('文字');const [config]=await share();same([config.name,config.data.toString()],['同步配置.txt','sync:\n  port: 8080'],'the config as it is');await button('导出').tap();await ready('文字');await choose('PDF');const [sheet]=await share();same(readPdf(sheet.data)[0].text.replace(/\s/g,''),'同步配置sync:port:8080换服务器时改','the config as a PDF');await page.goBack();await wait(400);
  await chip('账号');await show('邮箱');same(await button('导出').count(),0,'no file of an account');await page.goBack();await wait(400);
  // A note of the notebook, with its picture.
  await $('.tab-btn[data-tab="notebook"]').tap();await $('.nb-item').tap();await page.locator('.nb-layer button[aria-label="更多"]').tap();await page.locator('.nb-pop button',{hasText:'导出'}).tap();await ready('PDF');await choose('图片');await shot('5-note');const [drawn]=await share();
  const blue=await page.evaluate(async data=>{const img=new Image();img.src='data:image/png;base64,'+data;await img.decode();const canvas=document.createElement('canvas');canvas.width=img.width;canvas.height=img.height;const pen=canvas.getContext('2d');pen.drawImage(img,0,0);const dots=pen.getImageData(0,0,img.width,img.height).data;let count=0;for(let i=0;i<dots.length;i+=4)if(Math.abs(dots[i]-70)<12&&Math.abs(dots[i+1]-130)<12&&Math.abs(dots[i+2]-220)<12)count++;return count/(img.width*img.width);},drawn.data.toString('base64'));assert(blue>.3,'the picture is in it: '+blue);
  // Pages never end inside a line, nor for ever look for a place to end.
  same(await page.evaluate(async()=>{const {cuts,fileName}=await import('./export.js');return [cuts([[0,40],[90,110],[95,130]],250,100),cuts([[0,1000]],1000,400),cuts([],50,100),fileName('a/b:c?  "d".',".pdf")];}),[[90,190,250],[400,800,1000],[50],'a b c d.pdf'],'where pages end');
  same([errors,await page.locator('.export').count()],[[],0],'page errors, and nothing left behind');console.log('phone export ok');
 }catch(e){if(shots&&page)await page.screenshot({path:path.join(shots,'phone-export-failed.png')});throw e;}
 finally{await browser.close();server.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
