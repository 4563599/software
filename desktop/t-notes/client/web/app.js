import {derive,restore,encrypt,decrypt,randomSalt,serverRecords} from './crypto.js';
import {detectLang,firstLink,formatNames,formatOf,formats,longList,pasteRich,plainText,promptVariables,renderCode,renderLinked,renderRich,renderSite,richPaste,sameRuns,setLinkOpener,shortTime,tabCells} from './rich.js';
import {entrySummary,groupEntries,renderEntryList,renderLessons,sourceBadge} from './grammar.js';
import {findMemos,folderLines,folderTools,folderTree,inPlace,looksSecret,memoFolders,memoReply,minute,outside,placeOn,shelf,writtenMemo} from './folders.js';
import {icon} from './noteicons.js';
import {bankId,catalogKind,catalogOf,cleanName,codeHint,countOf,countPlaces,hiddenKinds,keepBoth,levels,listQuestions,markCode,none,pasteAnswer,placeName,placePicker,questionFromRound,renderAnswer,splitQuestion,subsOf,textOf,types,writtenQuestions} from './bank.js';
const $=id=>document.getElementById(id);
let csrf=document.querySelector('meta[name="tnotes-csrf"]').content;
const names={note:'备忘录',prompt:'AI 提示词',password:'账号密码',todo:'待办',config:'配置',question:'题目',page:'笔记'};
const icons={note:'sticky-note',prompt:'sparkles',password:'key-round',todo:'list-checks',config:'file-code',question:'library',page:'notebook-text'};
// Draws the icons that are still place holders. Without the mark the finished ones carry, the next call would draw every
// icon of the page again.
function refreshIcons(root=document){globalThis.lucide?.createIcons({root});for(const icon of root.querySelectorAll('svg[data-lucide]'))icon.removeAttribute('data-lucide');}
const fields=['title','body','tag','account','password','site','note','lang'];
let config={},cache={version:0,data:null},keys=null,token=null,plain=new Map(),selected=null;
let createMode=false,filter='all',quickFilter='all',dirty=false,pinned=false,library=false,editing=false,busy=true,remembered=false,clipboardTimer;
let restoring=null,noticeTimer,lastSyncError='',todoTag='';
let serial=Promise.resolve();
// 'info' fades by itself; 'keep' and 'error' stay until clicked so results and failures are not missed.
// Errors go to the error log instead of covering the page (see logError). An open dialog covers the rest of the page and
// makes it unclickable, so there a message, errors included, joins the end of the dialog.
function notice(text,level='info',kind='save'){
 const box=$('notice'),dialog=document.querySelector('dialog[open]');
 if(level==='error'&&text){logError(text,kind);if(!dialog)return;}
 clearTimeout(noticeTimer);
 const host=dialog||document.body;if(box.parentElement!==host)host.append(box);
 box.textContent=text;box.classList.toggle('error',level==='error'&&!!text);box.classList.toggle('show',!!text);
 if(text&&dialog)box.scrollIntoView({block:'nearest'});
 if(text&&level==='info')noticeTimer=setTimeout(()=>notice(''),2600);
}
// The error log: the footer shows how many errors are still open and opens the list, newest first. A later successful
// save strikes out the errors before it; a sync failure is struck out by a later successful sync. It is kept in this
// window's browser storage (the messages only, never record content), the newest 100.
const errorKey='tnotes-error-log';let errorLog=[];
try{const saved=JSON.parse(localStorage.getItem(errorKey)||'[]');if(Array.isArray(saved))errorLog=saved.filter(e=>e&&typeof e.text==='string'&&Number.isFinite(e.at)).slice(0,100);}catch{}
function keepErrors(){try{localStorage.setItem(errorKey,JSON.stringify(errorLog));}catch{}showErrors();}
function logError(text,kind){errorLog.unshift({at:Date.now(),text,kind});errorLog.length=Math.min(errorLog.length,100);keepErrors();}
function settleErrors(kind){
 let changed=false;const now=Date.now();
 for(const e of errorLog)if(!e.done&&(kind==='sync')===(e.kind==='sync')){e.done=now;changed=true;}
 if(changed)keepErrors();
}
function showErrors(){
 const open=errorLog.filter(e=>!e.done).length,button=$('error-log');
 button.hidden=!errorLog.length;button.classList.toggle('open',open>0);button.querySelector('span').textContent=open?open+' 个错误':'错误日志';
 if($('error-dialog').open)drawErrors();
}
function drawErrors(){
 const list=$('error-list');list.replaceChildren();
 if(!errorLog.length){const empty=document.createElement('p');empty.className='muted';empty.textContent='没有错误';list.append(empty);}
 for(const e of errorLog){
  const item=document.createElement('li'),time=document.createElement('time'),text=document.createElement('span');
  item.classList.toggle('done',!!e.done);time.textContent=shortTime(e.at);text.textContent=e.text;item.append(time,text);
  if(e.done){const note=document.createElement('small');note.textContent='已于 '+shortTime(e.done)+(e.kind==='sync'?' 同步成功':' 保存成功');item.append(note);}
  list.append(item);
 }
}
const channel=new BroadcastChannel('tnotes-cache');
// Local changes, one after another: each reads the copy on this computer, changes it and writes it to disk. Nothing in this
// queue waits for the sync server (see syncInner).
function exclusive(task){const next=serial.then(task,task);serial=next.catch(()=>{});return next;}
async function api(url,options={}) {
 const body=options.body?JSON.stringify(options.body):undefined;
 for(let attempt=0;attempt<2;attempt++){
  const headers={'X-TNotes-CSRF':csrf,...options.headers};
  if(token)headers.Authorization='Bearer '+token;
  if(body)headers['Content-Type']='application/json';
  // "transient" marks failures worth retrying: the backend not answering yet, or failing for a moment.
  let res;try{res=await fetch(url,{...options,body,headers});}catch{throw Object.assign(Error('本机后台暂时无法连接，当前未保存的修改仍保留在窗口中。'),{transient:true});}
  let data;try{data=await res.json();}catch{throw Object.assign(Error('服务返回了无法识别的响应'),{transient:true});}
  if(res.status===403&&data.code==='LOCAL_SESSION_STALE'&&attempt===0){await freshSession();continue;}
  if(!res.ok){const e=Error(data.error||'操作失败');e.status=res.status;e.transient=res.status>=500;throw e;}return data;
 }
}
// Rejected before dispatch: refreshing this token cannot duplicate a write.
async function freshSession(){
 const bootstrap=await fetch('/api/bootstrap',{cache:'no-store'});
 if(!bootstrap.ok)throw Error('本地连接无法恢复，请从 T 按钮重新打开');
 const fresh=await bootstrap.json();
 if(typeof fresh.csrf!=='string'||!/^[a-f0-9]{64}$/.test(fresh.csrf))throw Error('本地服务校验失败，请重新打开');
 csrf=fresh.csrf;
}
// Sealed pictures go as they are, not as JSON.
async function rawApi(url,{method='GET',body}={}){
 for(let attempt=0;;attempt++){
  const headers={'X-TNotes-CSRF':csrf};if(token)headers.Authorization='Bearer '+token;if(body)headers['Content-Type']='application/octet-stream';
  const res=await fetch(url,{method,headers,body,cache:'no-store'});if(res.ok)return res;
  const data=await res.json().catch(()=>({}));if(res.status===403&&data.code==='LOCAL_SESSION_STALE'&&!attempt){await freshSession();continue;}
  throw Object.assign(Error(data.error||'操作失败'),{status:res.status});
 }
}
async function persist(){
 const result=await api('/api/cache',{method:'PUT',body:cache});cache.version=result.version;
 channel.postMessage({version:cache.version});
}
function profile(){return cache.data.profile;}
function status(text){$('sync-label').textContent=text;}
function pending(){return cache.data?.items.filter(x=>x.pending).length||0;}
async function decryptAll(items){const next=new Map();for(const item of items){const value=await decrypt(keys.key,profile().id,item.id,item.envelope);next.set(item.id,value);}return next;}
const sameEnvelope=(a,b)=>a?.iv===b.iv&&a.data===b.data;
const loggedOut=Error('已退出登录');
async function loginRemote(mine,check){
 if(!cache.data.enrolled){
  let remoteProfile;
  try{remoteProfile=await api('/v1/profile?name='+encodeURIComponent(profile().name));}
  catch(e){if(e.status!==404)throw e;}
  check();
  if(remoteProfile&&remoteProfile.id!==profile().id)throw Error('服务器已有同名资料库，本机数据未上传。请保留本机备份后联系管理员。');
  if(!remoteProfile){if(!config.enrollment)throw Error('需要这台电脑的首次初始化授权才能创建服务器资料库');await api('/v1/register',{method:'POST',body:{...profile(),auth:mine.auth}});config.enrollment=false;}
  await exclusive(async()=>{check();cache.data.enrolled=true;await persist();});
 }
 const login=await api('/v1/login',{method:'POST',body:{name:profile().name,auth:mine.auth}});check();token=login.token;
}
// A sync runs beside the window, never in its way. Everything that waits for the server happens outside the queue of local
// changes (`exclusive`); only the short steps that read or change the copy on this computer take their turn in it (`local`).
// So saving never waits for the server, and a record changed during a sync keeps the change, which goes up with the next one.
async function syncInner(manual=false,retried=false){
 if(!keys)return;
 // Without a server there is nothing to retry and nothing wrong: the encrypted local copy is the vault.
 if(!config.remote){status('已加密保存在本机 · 未配置同步服务器');void takeRounds();return;}
 // Logging out does not wait for the server either: a sync still on its way then stops without touching anything.
 const mine=keys,check=()=>{if(keys!==mine)throw loggedOut;},local=step=>exclusive(()=>{check();return step();});
 status('同步中…');
 try {
  if(!token)await loginRemote(mine,check);
  const remote=await serverRecords(api,cache.data.items);check();
  const remoteMap=new Map(remote.map(r=>[r.id,r])),sent=new Set(),arrived=new Set();let conflicts=0,settled=0,written=0;
  const take=(id,value)=>{plain.set(id,value);arrived.add(id);if(editing&&id===selected)overtaken=true;};
  // The server takes 180 requests a minute; after a large import the rest goes up with the next checks. A change still
  // being saved in the background goes up with the sync that follows it.
  for(const item of await local(()=>cache.data.items.filter(r=>r.pending&&!unsaved.has(r.id)).slice(0,60))) {
   const next=await local(async()=>{
    if(!item.pending||unsaved.has(item.id))return null;
    const other=remoteMap.get(item.id);
    if(other&&sameEnvelope(other.envelope,item.envelope)){item.rev=other.rev;item.pending=false;settled++;return null;}
    // Two computers took the same round or written question over (takeRounds): the one already on the server stays.
    if(other&&item.rev===0&&(plain.get(item.id).inbox||plain.get(item.id).wrote)){Object.assign(item,other,{pending:false});take(item.id,await decrypt(mine.key,profile().id,item.id,other.envelope));await persist();return null;}
    let candidate=item;
    if((other&&other.rev!==item.rev)||(!other&&item.rev!==0)){
     const value={...plain.get(item.id),title:plain.get(item.id).title+'（冲突副本）',deleted:false,updated:Date.now()};
     const id=crypto.randomUUID();candidate={id,rev:0,pending:true,envelope:await encrypt(mine.key,profile().id,id,value)};
     // A second list of the bank's categories or the notebook's folders is folded into the first (catalogOf, shelf); there
     // is nothing to compare.
     cache.data.items.push(candidate);plain.set(id,value);item.pending=false;if(!hiddenKinds.has(value.kind))conflicts++;
     arrived.add(id);if(other){Object.assign(item,other);take(item.id,await decrypt(mine.key,profile().id,item.id,other.envelope));}
     await persist();
    }
    return {candidate,envelope:candidate.envelope,base:candidate.rev};
   });
   if(!next)continue;
   const {candidate,envelope,base}=next;let result;
   try{result=await api('/v1/records',{method:'PUT',body:{id:candidate.id,base,envelope}});}
   catch(e){if(e.status!==409)throw e;continue;}
   // Saved again on its way up: the newer text still waits, now based on the revision the server has. Of many going up in a
   // row the copy is written once a second and at the end; one the server has already is recognised by its content.
   await local(async()=>{
    candidate.rev=result.rev;if(candidate.envelope===envelope)candidate.pending=false;sent.add(candidate.id);settled++;
    if(Date.now()-written>1000){await persist();written=Date.now();settled=0;}
   });
  }
  // What went up just now is newer than the list from above. Of the rest only records that differ from the copy here are
  // decrypted, which verifies their authentication tags before they are accepted.
  const here=new Map(cache.data.items.map(x=>[x.id,x])),news=[];
  for(const item of remote){
   const known=here.get(item.id);
   if(item.envelope&&!sent.has(item.id)&&!(known&&known.rev===item.rev&&sameEnvelope(known.envelope,item.envelope)))news.push([item,await decrypt(mine.key,profile().id,item.id,item.envelope)]);
  }
  await local(async()=>{
   const now=new Map(cache.data.items.map(x=>[x.id,x])),first=!cache.data.lastSync;
   // A change made here in the meantime is newer than anything the server has.
   for(const [item,value] of news){const known=now.get(item.id);if(known?.pending||unsaved.has(item.id))continue;if(known)Object.assign(known,item,{pending:false});else cache.data.items.push({...item,pending:false});take(item.id,value);}
   cache.data.lastSync=Date.now();if(first||settled||arrived.size)await persist();
  });
  // The page is drawn again only when something changed (or a new day did: 今天 is 昨天 then), so reading, selecting and
  // typing are left alone by the checks every 30 seconds.
  const today=new Date().toDateString(),day=today!==drawnOn;drawnOn=today;
  if(!editing&&(day||arrived.size&&(!selected||arrived.has(selected)))){if(selected&&plain.has(selected))loadEditor(selected,false,!document.body.classList.contains('quick-list'));else openDefaultRecord();}
  else if(day||arrived.size||settled||sent.size)renderList();
  lastSyncError='';settleErrors('sync');
  status(pending()?String(pending())+' 条等待同步':'已同步 · '+new Date().toLocaleTimeString([],{hour:'2-digit',minute:'2-digit'}));
  if(conflicts)notice('已保留 '+conflicts+' 个冲突副本，请在资料库中核对。','keep');
  // Do not hold up note edits while a market feed is slow.
  stockView?.sync(manual);
  void syncPictures();
  void takeRounds();
 } catch(e){
  if(keys!==mine)return;
  if(e.status===401){token=null;if(!retried)return syncInner(manual,true);}
  stockView?.offline();
  status(pending()?'离线 · '+pending()+' 条待同步':'同步未完成');
  // The background check repeats every 30 seconds; show an unchanged failure again only when the user asked for a sync.
  if(manual||e.message!==lastSyncError)notice(e.message,'error','sync');
  lastSyncError=e.message;
 }
}
// One sync at a time. Asked for while one is running, one more follows it, however often it is asked for.
let syncing=null,nextSync=null,nextManual=false,drawnOn='';
function sync(manual=false){
 if(!syncing)return syncing=syncInner(manual).finally(()=>{syncing=null;});
 nextManual||=manual;
 const go=()=>{const asked=nextManual;nextSync=null;nextManual=false;return sync(asked);};
 return nextSync||=syncing.then(go,go);
}
function setIcon(button,name,label){
 if(button.dataset.icon===name)return;
 const symbol=document.createElement('i');symbol.dataset.lucide=name;button.dataset.icon=name;
 const parts=[symbol];if(label){const text=document.createElement('span');text.textContent=label;parts.push(text);}
 button.replaceChildren(...parts);
}
// How often the form was typed in, and how often it was filled anew: what changed while a save was being written.
let typed=0,forms=0;
// What the form was filled with, and whether a sync has brought another version of that record since.
let filledWith=null,overtaken=false;
function markDirty(){dirty=true;typed++;$('edited').textContent='未保存的修改';}
// 内容 / 备注 / 说明 grow with their text, so all of it shows and only the panel scrolls, never a box inside it. The
// CSS min-height keeps a short text's box at its usual size. Hidden boxes are left alone (they are fitted when shown).
function fitText(box){
 if(!box.offsetParent)return;
 const panel=box.closest('.editor-body'),top=panel?panel.scrollTop:0;
 box.style.height='auto';box.style.height=box.scrollHeight+box.offsetHeight-box.clientHeight+'px';
 if(panel)panel.scrollTop=top;
}
const fitEditor=()=>{for(const id of ['body','note'])fitText($(id));};
function updateKind(){
 const kind=$('kind').value,secret=kind==='password',config=kind==='config',question=kind==='question';
 $('secret-fields').hidden=!secret;$('prompt-tools').hidden=kind!=='prompt';
 $('body-label').textContent=config?'配置内容':question?'答案':secret||kind==='todo'?'备注':'内容';$('password').type='password';
 $('title-label').textContent=question?'题目':'标题';$('title').placeholder=question?'例如：抽象类与接口的区别？':'给这条记录起个名字';
 for(const id of ['bank-fields','bank-tools'])$(id).hidden=!question;$('tag-label').hidden=question;$('folder-row').hidden=kind!=='note';
 // A config is typed as code: a fixed-width font, no wrapping and no spell check, with its format and 说明 around it.
 $('format-row').hidden=!config;$('note-row').hidden=!config;$('body').classList.toggle('code',config);$('body').spellcheck=!config;
 $('body').placeholder=config?'粘贴配置或代码，注释照常写在里面':question?'把 Claude 或 Codex 的回答粘贴到这里，表格、标题和代码都会保留':'记录你的想法…';formatHint();
 // Editing a to-do, the tag box suggests the tags to-dos have used.
 if(kind==='todo')$('tag').setAttribute('list','todo-tag-list');else $('tag').removeAttribute('list');
 fitEditor();
}
// 自动识别 says which format it sees in what has been typed so far.
function formatHint(){
 const code=$('kind').value==='config'?$('body').value:'';
 $('lang').options[0].textContent='自动识别'+(code.trim()?' · '+formatNames[detectLang(code)]:'');
 if($('kind').value==='question')bankHint();
}
// Editing keeps when a record was added and whether (and when) a to-do was done; the form has no fields for them.
function recordFromForm(){
 const kind=$('kind').value,previous=selected?plain.get(selected)||{}:{},done=kind==='todo'&&!!previous.done;
 const asked=kind==='question'?questionForm(previous):kind==='note'?{folder:memoMoved?memoFolder:previous.folder||''}:{};
 return {kind,title:$('title').value.trim()||'未命名记录',body:$('body').value,tag:$('tag').value.trim(),pinned,account:$('account').value,password:$('password').value,site:$('site').value,note:$('note').value,lang:$('lang').value,created:selected?previous.created:Date.now(),done,doneAt:done?previous.doneAt:undefined,deleted:false,updated:Date.now(),...asked};
}
function todoTime(r){return r.done?'完成于 '+shortTime(r.doneAt||r.updated):shortTime(r.created||r.updated);}
// The bank's list of categories and the notebook's of folders are records too, but never ones to show.
function orderedRecords(){return [...plain].filter(([,r])=>!hiddenKinds.has(r.kind)).sort((a,b)=>Number(b[1].pinned)-Number(a[1].pinned)||b[1].updated-a[1].updated);}
function isRecordKind(value){return Object.prototype.hasOwnProperty.call(names,value);}
function finished(r){return r.kind==='todo'&&!!r.done;}
// To-dos, configs, questions and the notebook's notes are features of their own: each shows only under its own category (and in the trash), never in
// 全部, 已置顶 or their search.
const separateKinds=new Set(['todo','config','question','page']);
function inCategory(r,category){return category==='trash'||(separateKinds.has(category)?r.kind===category:!separateKinds.has(r.kind));}
// Passwords are deliberately not searchable; everything else a record shows is.
function matches(r,query){return !query||[r.title,r.kind==='page'?r.body.replace(/<[^>]+>/g,' '):r.body,r.note,r.account,r.tag,r.site].join(' ').toLowerCase().includes(query);}
// 笔记本 holds three parts: its notes, 题库 and 语法学习. The categories have one button for them, which opens the part
// used last; the parts have their own buttons inside.
const parts=['page','question','grammar'];let part='page';
function categorySelection(value){filter=value;quickFilter=['trash','stocks'].includes(value)?'all':value;if(parts.includes(value))part=value;}
function syncCategoryButtons(){
 for(const [selector,current,field] of [['[data-filter]',filter,'filter'],['[data-quick-filter]',quickFilter,'quickFilter']]){
  document.querySelectorAll(selector).forEach(button=>{const value=button.dataset[field],active=value===current||value==='notebook'&&parts.includes(current);button.classList.toggle('active',active);button.setAttribute('aria-pressed',String(active));});
 }
}
function libraryRecords(){
 if(filter==='page')return [];
 if(filter==='question')return listQuestions(plain,bankPlace,{...bankShow,query:$('search').value});
 const query=$('search').value.trim().toLowerCase(),tag=$('tag-filter').value.trim().toLowerCase(),here=memoFilter(filter);
 return orderedRecords().filter(([id,r])=>here(id)&&(filter==='trash'?r.deleted:!r.deleted)&&(filter==='all'||filter==='trash'||r.kind===filter||(filter==='pinned'&&r.pinned))&&inCategory(r,filter)&&(filter!=='todo'||!todoTag||r.tag===todoTag)&&(!tag||(r.tag||'').toLowerCase().includes(tag))&&matches(r,query));
}
function chooseCategory(value){
 if(value==='notebook'){if(parts.includes(library?filter:quickFilter))return;value=part;}
 if(value==='page'&&inNotebook()||inNotebook()&&!mayLeave())return;
 if(value==='stocks'||value==='page'&&library){
  if(value==='stocks'&&!config.stocks||!mayLeave())return;
  categorySelection(value);
  openLibraryPage();
  return;
 }
 const draft=editing&&selected===null;
 if(library&&editing&&!draft&&!mayLeave())return;
 categorySelection(value);
 if(draft&&isRecordKind(value)){
  if($('kind').value!==value){$('kind').value=value;markDirty();}
  updateKind();
 }else if(library&&!draft){openDefaultRecord();}
 renderList();rememberPlace();
 if(value==='grammar')void loadGrammar();
 if(value==='question')void takeRounds(true);
 // Opening 待办 is usually to jot one down.
 if(value==='todo'&&!draft)$(library?'todo-title-library':'todo-title-quick').focus({preventScroll:true});
}
function setEditing(value){
 editing=value;$('edit-fields').hidden=!value;$('record-view').hidden=value;
 $('kind').hidden=!value;$('kind-label').hidden=value;$('edit').hidden=value;
 $('edit').disabled=!selected||!!plain.get(selected)?.deleted;
 $('pin').disabled=!selected&&!value;$('copy').disabled=!selected&&!value;
 $('delete').disabled=!selected;$('save').disabled=!!plain.get(selected)?.deleted;
 // In the trash this button brings the record back, so it must not look like a second delete.
 const gone=!!plain.get(selected)?.deleted,label=gone?'恢复记录':'移到回收站';
 $('delete').title=label;$('delete').setAttribute('aria-label',label);setIcon($('delete'),gone?'undo-2':'trash-2',gone?'恢复':'删除');
 // A to-do gets a done button in place of copy.
 const todo=plain.get(selected)?.kind==='todo';
 $('done').hidden=value||!todo;$('done').disabled=!todo||gone;$('copy').hidden=todo&&!value;
 showLevel();
 if(value)fitEditor();
}
function showViewer(){
 const r=plain.get(selected);
 $('empty-record').hidden=!!r;$('read-content').hidden=!r;
 showQuestion(r);
 if(!r){$('kind-label').textContent='备忘录';$('edited').textContent='';$('prompt-tools').hidden=true;return;}
 $('kind-label').textContent=names[r.kind]||'记录';
 // A config shows its code coloured, with line numbers, and its 说明 under it in place of the body.
 const config=r.kind==='config';$('read-config').hidden=!config||!r.body;
 if(config&&r.body){const format=formatOf(r);$('read-format').textContent=formatNames[format];$('read-format').title=r.lang?'格式':'自动识别的格式，编辑时可以改';$('read-lines').textContent=renderCode($('read-code'),r.body,format)+' 行';}
 else $('read-code').replaceChildren();
 renderLinked($('read-title'),r.title);
 $('read-body').oncopy=$('read-body').onclick=null;$('read-body').classList.toggle('nb-body',r.kind==='page');
 if(r.kind==='page'){$('read-body').replaceChildren();void showPage(selected,r).catch(e=>{if(e!==loggedOut)notice(e.message,'error');});}
 else if(r.kind==='question')renderAnswer($('read-body'),r.body,copyBlock);else renderRich($('read-body'),config?r.note||'':r.body||'');
 $('read-body').classList.toggle('config-note',config);$('read-body').classList.toggle('bank-answer',r.kind==='question');
 $('read-tag').textContent=r.tag||'';$('read-secret').hidden=r.kind!=='password';
 $('read-account').textContent=r.account||'';$('view-password').value=r.password||'';
 $('view-password').type='password';renderSite($('read-site'),r.site||'');
 $('read-site-row').hidden=!r.site;$('prompt-tools').hidden=r.kind!=='prompt';
 $('read-title').classList.toggle('done',finished(r));
 const when=r.kind==='todo'?'添加于 '+shortTime(r.created||r.updated)+(r.done?' · '+todoTime(r):''):(r.deleted?'':'更新于 ')+shortTime(r.updated);
 $('edited').textContent=(r.deleted?'已移到回收站 · ':'')+when;$('read-when').textContent=$('edited').textContent;
 if(r.kind==='todo'){
  const label=r.done?'标为未完成':'标记完成';$('done').title=label;$('done').setAttribute('aria-label',label);
  $('done').setAttribute('aria-pressed',String(!!r.done));setIcon($('done'),r.done?'circle-check':'circle',r.done?'已完成':'完成');
 }
}
function resetEditor(){
 const category=library?filter:quickFilter;
 if(category==='page'){openNote();return;}
 forms++;filledWith=null;overtaken=false;
 document.body.classList.remove('quick-list');
 if(['trash','grammar','stocks'].includes(category))categorySelection('all');
 selected=null;$('kind').value=isRecordKind(category)?category:'note';for(const id of fields)$(id).value='';
 if($('kind').value==='todo')$('tag').value=todoTag;
 placeForm.set({category:bankPlace.category===none?'':bankPlace.category,subs:bankPlace.sub?[bankPlace.sub]:[],qtype:bankShow.type});placeChosen=!!bankPlace.sub;
 setMemoFolder(category==='note'&&memoAt!==none?memoAt:'',true);
 pinned=false;$('pin').setAttribute('aria-pressed','false');$('edited').textContent='新建记录';
 dirty=false;updateKind();setEditing(true);renderList();fitReadingWindow();$('title').focus();
}
function loadEditor(id,edit=false,open=true){
 const r=plain.get(id);if(!r)return;selected=id;forms++;filledWith=r;overtaken=false;
 document.body.classList.toggle('quick-list',!open);
 for(const field of fields)$(field).value=r[field]||'';
 placeForm.set(r);placeChosen=!!r.category;setMemoFolder(memos.refresh().note(id)?.folder||'');
 $('kind').value=r.kind;pinned=!!r.pinned;$('pin').setAttribute('aria-pressed',String(pinned));
 dirty=false;updateKind();setEditing(edit&&!r.deleted);showViewer();renderList();
 try{localStorage.setItem('tnotes-last-viewed',id);}catch{}
 rememberPlace();fitReadingWindow();
}
// Where the user left off: quick list or library, the categories, the selected record, whether it was open, and
// how far each list was scrolled. Only record ids and category names are kept, in this window's own browser
// storage; never any record content. It is put back after every login, including the automatic one.
const placeKey='tnotes-place',listScroll={quick:0,library:0};let placeTimer;
const lists=Object.fromEntries([['quick','recent-list'],['library','record-list']].map(([view,id])=>[view,{box:$(id),rows:longList($(id),{ready:refreshIcons})}]));
function rememberPlace(){
 if(!keys)return;
 const place={library,filter,quickFilter,part,todoTag,selected,grammarEntry,bankPlace,bankShow,bankOpen:[...bankOpen],memoAt,memoOpen:[...memoOpen],notebook:notebookPlace,open:!document.body.classList.contains('quick-list'),scroll:listScroll};
 try{localStorage.setItem(placeKey,JSON.stringify(place));}catch{}
}
function rememberPlaceSoon(){clearTimeout(placeTimer);placeTimer=setTimeout(rememberPlace,300);}
function restoreScroll(){
 const view=library?'library':'quick',{box,rows}=lists[view],top=listScroll[view];
 if(top)requestAnimationFrame(()=>{rows.reach(top);box.scrollTop=top;});
}
function restorePlace(){
 let place=null;try{place=JSON.parse(localStorage.getItem(placeKey)||'null');}catch{}
 if(!place||typeof place!=='object'){openDefaultRecord();return;}
 const known=value=>typeof value==='string'&&(isRecordKind(value)||['all','pinned','trash','grammar'].includes(value));
 if(known(place.filter)||(config.stocks&&place.filter==='stocks'))filter=place.filter;
 if(known(place.quickFilter)&&place.quickFilter!=='trash')quickFilter=place.quickFilter;
 part=[filter,quickFilter,place.part].find(value=>parts.includes(value))||'page';
 if(place.notebook&&typeof place.notebook==='object')notebookPlace=place.notebook;
 if(typeof place.todoTag==='string')setTodoTag(place.todoTag);
 const text=value=>typeof value==='string'?value:'';
 bankPlace={inbox:place.bankPlace?.inbox===true,category:text(place.bankPlace?.category),sub:text(place.bankPlace?.sub)};
 bankShow={type:types[place.bankShow?.type]?place.bankShow.type:'',level:text(place.bankShow?.level)};
 bankOpen=new Set((Array.isArray(place.bankOpen)?place.bankOpen:[]).filter(name=>typeof name==='string'));
 memoAt=text(place.memoAt);for(const id of Array.isArray(place.memoOpen)?place.memoOpen:[])if(typeof id==='string')memoOpen.add(id);
 for(const view of ['quick','library'])if(Number.isFinite(place.scroll?.[view]))listScroll[view]=place.scroll[view];
 if(typeof place.selected==='string'&&plain.has(place.selected))selected=place.selected;
 if(place.library===true&&!library)setView(true);
 if(typeof place.grammarEntry==='string')grammarEntry=place.grammarEntry;
 if(inBank())checkPlace();
 openDefaultRecord();
 if(inGrammar())void loadGrammar();
 if(inBank())void takeRounds(true);
 // In the quick view a record that was open is opened again; otherwise the list shows with it selected.
 if(!library&&place.open&&selected&&plain.has(selected)&&!plain.get(selected).deleted)loadEditor(selected,false,true);
 else restoreScroll();
}
function openDefaultRecord(){
 let previous;try{previous=localStorage.getItem('tnotes-last-viewed');}catch{}
 const here=memoFilter(quickFilter),candidates=library?libraryRecords():quickFilter==='page'?[]:quickFilter==='question'?listQuestions(plain,bankPlace):orderedRecords().filter(([id,r])=>!r.deleted&&inCategory(r,quickFilter)&&here(id));
 const available=new Set(candidates.map(([id])=>id));
 const wanted=available.has(selected)?selected:available.has(previous)?previous:candidates[0]?.[0];
 if(wanted){loadEditor(wanted,false,false);return;}
 selected=null;for(const id of fields)$(id).value='';pinned=false;dirty=false;
 $('pin').setAttribute('aria-pressed','false');setEditing(false);showViewer();if(library&&isRecordKind(filter))$('kind-label').textContent=names[filter];document.body.classList.add('quick-list');renderList();fitReadingWindow();
}
function mayLeave(){return (!dirty||confirm('当前修改尚未保存。确定放弃这次修改吗？'))&&(!notebook||notebook.leave());}
function showQuickList(){
 if(!mayLeave())return;
 if(selected)loadEditor(selected,false,false);else openDefaultRecord();
 $('quick-search').focus({preventScroll:true});restoreScroll();
}
function focusSearch(){
 if(library&&filter==='stocks'){stockView?.focus();return;}
 if(inNotebook()){notebook?.find();return;}
 if(!library&&!document.body.classList.contains('quick-list')){showQuickList();return;}
 const box=library?$('search'):$('quick-search');box.focus();box.select();
}
// The quick window lives just above the T button. A record opened from it, and the library, show in a larger window that
// grows from there, from the toolbar side: its right and bottom edges stay where the quick window's were and it opens
// to the left and upwards (kept on the screen). Going back puts the quick window exactly where it was. If the large window was moved in
// between (for example by another click on T, which puts it above the button), the quick window keeps its centre and
// bottom edge, or the screen edge it touches, so it never drifts away from the button. Where it was is also kept for
// this window alone (session storage), so a reload while the window is large still knows the way back.
const isFrame=frame=>!!frame&&['x','y','w','h'].every(key=>Number.isFinite(frame[key]));
const frameNow=()=>({x:window.screenX,y:window.screenY,w:window.outerWidth,h:window.outerHeight});
const sameFrame=(a,b)=>!!b&&['x','y','w','h'].every(key=>Math.abs(a[key]-b[key])<=2);
let big=null;
try{const saved=JSON.parse(sessionStorage.getItem('tnotes-big')||'null');if(isFrame(saved?.home)&&isFrame(saved?.placed))big=saved;}catch{}
// `width` is how wide a record's column is; it stays that wide (centred) when the window is made larger by hand.
function setBig(value){
 big=value;try{if(value)sessionStorage.setItem('tnotes-big',JSON.stringify(value));else sessionStorage.removeItem('tnotes-big');}catch{}
 const editor=document.querySelector('.editor');if(value?.width)editor.style.setProperty('--read-max',value.width+'px');else editor.style.removeProperty('--read-max');
}
setBig(big);
// Going from one large size to another (a record being read, then edited) keeps the same right and bottom edges, or
// those of where the window was moved to in between. `form` marks a size chosen for editing.
function openBig(w,h,width,form=false){
 const area=window.screen,left=area.availLeft||0,top=area.availTop||0,right=left+area.availWidth,bottom=top+area.availHeight;
 const now=frameNow(),moved=!!big&&!sameFrame(now,big.placed),clamp=(value,low,high)=>Math.max(low,Math.min(value,high));
 const home=!big?now:moved?quickFrame(now):big.home,from=!big||moved?now:big.from||home;
 const placed={x:clamp(from.x+from.w-w,left,right-w),y:clamp(from.y+from.h-h,top,bottom-h),w,h};
 setBig({home,from,placed,width,form});
 window.resizeTo(w,h);window.moveTo(placed.x,placed.y);
}
// Where the quick window goes back to from a large window that is at `now`.
function quickFrame(now){
 const {home,placed}=big;if(sameFrame(now,placed))return home;
 const area=window.screen,left=area.availLeft||0,top=area.availTop||0,right=left+area.availWidth,bottom=top+area.availHeight;
 const clamp=(value,low,high)=>Math.max(low,Math.min(value,high));let centerX=now.x+now.w/2;
 if(now.x<=left+1)centerX=left+home.w/2;else if(now.x+now.w>=right-1)centerX=right-home.w/2;
 return {x:clamp(Math.round(centerX-home.w/2),left,right-home.w),y:clamp(now.y+now.h-home.h,top,bottom-home.h),w:home.w,h:home.h};
}
function closeBig(){
 if(!big)return;
 try{const frame=quickFrame(frameNow());setBig(null);window.resizeTo(frame.w,frame.h);window.moveTo(frame.x,frame.y);}catch{setBig(null);}
}
function fitReadingWindow(){
 if(library||$('workspace').hidden)return;
 if(editing){growForEditing();return;}
 const open=!document.body.classList.contains('quick-list');
 if(open&&!$('read-content').hidden){if(!big||big.form)widenForRecord();}
 else closeBig();
}
// Editing: the window is as tall as the whole form where the screen allows, and never smaller than the quick window. It
// only grows; cancelling fits it to the record again (fitReadingWindow).
function growForEditing(){
 try{
  const area=window.screen,margin=24,now=frameNow(),home=big?.home||now,scroller=$('edit-fields').closest('.editor-body');
  const bars=innerHeight-scroller.clientHeight+Math.max(0,now.h-innerHeight);
  scroller.style.flex='none';scroller.style.height='0';const tall=scroller.scrollHeight;scroller.style.flex='';scroller.style.height='';
  const w=Math.max(now.w,home.w),h=Math.max(now.h,home.h,Math.min(area.availHeight-2*margin,bars+tall+16));
  if(w>now.w||h>now.h)openBig(w,h,w>now.w?undefined:big?.width,true);
 }catch{}
}
// How wide a record wants to be with no line wrapped: its longest line of title, text, heading, code or account
// details, or its widest table.
function naturalWidth(content){
 // An answer is read like a page: a comfortable column, wider only for a table or for its code.
 if($('read-body').classList.contains('bank-answer')){
  const code=Math.max(0,...[...content.querySelectorAll('.bank-pre')].map(pre=>pre.scrollWidth+2));
  return Math.max(680,tableWidth(content),Math.min(980,code));
 }
 content.classList.add('measuring');let widest=0;
 for(const element of content.querySelectorAll('#read-title,#read-body>.md-text,#read-body>.md-h,#read-body>.md-pre,#read-code,.read-field p'))
  if(element.getClientRects().length)widest=Math.max(widest,element.getBoundingClientRect().width+(element.id==='read-code'?2:0));
 content.classList.remove('measuring');
 return Math.max(widest,tableWidth(content));
}
// How wide the widest table wants to be: each column as wide as its longest line, up to 380 px (see tableBlock).
function tableWidth(content){return Math.max(0,...[...content.querySelectorAll('.md-table')].map(table=>Number(table.dataset.width)||0));}
// A record opened from the quick list: never smaller than the quick window, so a short one shows in the same upright
// window; wider for its longest line (so a line stays one line wherever the screen allows) and taller for a long
// record, within the screen.
function widenForRecord(){
 try{
  const area=window.screen,margin=24,now=frameNow(),home=big?.home||now;
  const frameW=Math.max(0,now.w-innerWidth),frameH=Math.max(0,now.h-innerHeight);
  const content=$('read-content'),scroller=content.closest('.editor-body'),side=innerWidth-content.getBoundingClientRect().width;
  const room=area.availWidth-2*margin-frameW-side;
  const wanted=Math.min(naturalWidth(content)+4,room),width=Math.round(Math.max(home.w-frameW-side,wanted));
  // How tall the record is at that width, measured in place before anything is drawn: the panel's bars and margins
  // stay as they are, the scrolling part is as tall as its content.
  const bars=innerHeight-scroller.clientHeight;
  content.style.width=width+'px';scroller.style.flex='none';scroller.style.height='0';
  const tall=scroller.scrollHeight;
  content.style.width='';scroller.style.flex='';scroller.style.height='';
  // A record taller than the screen scrolls; the window is then a scroll bar wider, so no line has to wrap for it.
  const most=area.availHeight-2*margin,want=bars+tall+frameH+16,bar=want>most&&scroller.offsetWidth===scroller.clientWidth?17:0;
  openBig(Math.max(home.w,Math.round(wanted+side+bar+frameW)),Math.round(Math.max(home.h,Math.min(most,want))),width);
 }catch{}
}
function libraryWindow(open){
 try{if(!open){closeBig();return;}const area=window.screen,margin=24;openBig(Math.min(1480,area.availWidth-2*margin),Math.min(940,area.availHeight-2*margin));}catch{}
}
function setView(value){if(!value&&!mayLeave())return;library=value;document.body.classList.toggle('library',library);$('app-title').textContent=library?'我的资料库':'随手记';libraryWindow(library);if(!library){if(selected)loadEditor(selected,false,false);else openDefaultRecord();$('quick-search').focus({preventScroll:true});}else renderList();rememberPlace();}
function openPromptDialog(template){
 const variables=promptVariables(template);$('variables').replaceChildren();
 const update=()=>{let text=template;for(const input of $('variables').querySelectorAll('input'))text=text.split('{{'+input.dataset.variable+'}}').join(input.value);$('prompt-output').value=text;};
 for(const name of variables){
  const label=document.createElement('label'),input=document.createElement('input');label.textContent=name;input.dataset.variable=name;input.addEventListener('input',update);
  // Enter finishes the fill; while an input method is composing, Enter only confirms the candidate.
  input.addEventListener('keydown',event=>{if(event.key==='Enter'&&!event.isComposing){event.preventDefault();$('copy-prompt').click();}});
  label.append(input);$('variables').append(label);
 }
 update();$('prompt-dialog').showModal();$('variables').querySelector('input')?.focus();
}
let showDone=false;try{showDone=localStorage.getItem('tnotes-todo-done-open')==='1';}catch{}
// Tags of the to-dos outside the trash, with how many of each are still open; the most used first.
function todoTags(){
 const tags=new Map();
 for(const r of plain.values())if(r.kind==='todo'&&!r.deleted&&r.tag)tags.set(r.tag,(tags.get(r.tag)||0)+(r.done?0:1));
 return [...tags].sort((a,b)=>b[1]-a[1]||a[0].localeCompare(b[0],'zh-CN'));
}
// The tags to choose from for a new to-do: those still on a to-do outside the trash (finished ones count), the most
// recently used first. A tag whose to-dos were all deleted is no longer offered.
function todoTagHistory(){
 const last=new Map();
 for(const r of plain.values())if(r.kind==='todo'&&!r.deleted&&r.tag)last.set(r.tag,Math.max(last.get(r.tag)||0,r.created||r.updated));
 return [...last].sort((a,b)=>b[1]-a[1]).map(([tag])=>tag);
}
// New to-dos get the tag being filtered by. Choosing a filter fills the tag boxes; when the filter goes away by itself,
// only boxes still showing it are emptied, so a tag being typed is kept.
function setTodoTag(tag,chosen=true){
 for(const id of ['todo-tag-quick','todo-tag-library'])if(chosen||$(id).value===todoTag)$(id).value=tag;
 todoTag=tag;
}
function chooseTodoTag(tag){setTodoTag(tag);renderList();rememberPlace();}
// 语法学习: the lessons kte's answers end with, from the backend (grammar.cjs). In the library the middle column lists
// them by day, one entry per class and tool (Claude or Codex), and the right shows the chosen entry in full; the quick
// window lists the same and opens the library on one.
let grammarLessons=[],grammarLoaded=false,grammarAt=0,grammarTimer=null,grammarEntry=null,grammarDrawn='';
const inGrammar=()=>library?filter==='grammar':quickFilter==='grammar';
async function loadGrammar(force=false){
 if(!force&&Date.now()-grammarAt<15000)return;
 grammarAt=Date.now();clearTimeout(grammarTimer);
 try{
  const data=await api('/api/grammar');grammarLessons=Array.isArray(data.lessons)?data.lessons:[];
  // New conversations are being copied into the archives; their lessons follow shortly.
  if(data.updating)grammarTimer=setTimeout(()=>{if(keys&&inGrammar())void loadGrammar(true);},20000);
 }catch(e){notice(e.message,'error');}
 grammarLoaded=true;if(keys&&inGrammar())renderGrammar();
}
function renderGrammar(){
 const query=(library?$('search'):$('quick-search')).value,entries=groupEntries(grammarLessons,query);
 if(!entries.some(entry=>entry.key===grammarEntry))grammarEntry=entries[0]?.key||null;
 const list=library?$('grammar-days'):$('grammar-quick');
 renderEntryList(list,entries,library?grammarEntry:null,entry=>{grammarEntry=entry.key;rememberPlace();if(library)renderGrammar();else setView(true);});
 if(!entries.length){
  const p=document.createElement('p');p.className='empty';
  p.textContent=!grammarLoaded?'正在读取…':query.trim()?'没有找到匹配的语法课':'还没有语法课。用 kte 解释代码后，回答最后的“语法学习”会自动出现在这里。';
  list.append(p);
 }
 const total=entries.reduce((sum,entry)=>sum+entry.lessons.length,0);
 $('quick-count').textContent=new Set(entries.map(entry=>entry.day)).size+' 天 · '+total+' 篇';
 if(!library)return;
 // Drawn again only when something shown changed, so a sync does not lose the reader's place or folded lessons.
 const entry=entries.find(e=>e.key===grammarEntry),drawn=entry?entry.key+'|'+query+'|'+entry.lessons.map(l=>l.id+':'+l.v).join(','):'none|'+grammarLoaded+'|'+query;
 if(drawn===grammarDrawn)return;
 grammarDrawn=drawn;
 $('grammar-title').textContent=entry?entry.name:'语法学习';
 $('grammar-summary').replaceChildren(...(entry?[sourceBadge(entry.source),entrySummary(entry)]:[]));
 if(entry){renderLessons($('grammar-day'),entry,renderRich);$('grammar-page').scrollTop=0;}
 else $('grammar-day').replaceChildren(Object.assign(document.createElement('p'),{className:'empty',textContent:list.textContent}));
}
// 笔记本 (notebook.js) is a page of the library like stocker. It is loaded when it is first opened, or when a picture
// still has to go to the server.
let notebook=null,notebookPlace,notebookLoading=null,pictures=null,waitingNow=new Set();
const inNotebook=()=>!!keys&&library&&filter==='page';
// The quick window lists the notes too, with what the notebook knows of them; `wanted` is the one to open there (or
// 'new'), once the notebook is ready.
let noteTools=null,wanted=null;
async function loadNoteTools(){
 try{const {about,noteText}=await import('./notedoc.js');noteTools={about,noteText};if(keys&&!library&&quickFilter==='page')renderList();}
 catch(e){notice(e.message,'error');}
}
function openNote(id='new'){wanted=id;categorySelection('page');openLibraryPage();}
function showNotebook(){const id=wanted;wanted=null;if(id==='new')notebook.create();else if(id)notebook.show(id);else notebook.draw();}
const pictureDisk={
 async get(id){try{return new Uint8Array(await (await rawApi('/api/pictures/'+id)).arrayBuffer());}catch(e){if(e.status===404)return null;throw e;}},
 put:(id,data,sent)=>rawApi('/api/pictures/'+id+(sent?'?sent=1':''),{method:'PUT',body:data}),
 waiting:async()=>(await (await rawApi('/api/pictures')).json()).waiting,
 sent:id=>rawApi('/api/pictures/'+id,{method:'POST'})
};
const pictureServer={
 async get(id){if(!config.remote||!token)return null;try{return new Uint8Array(await (await rawApi('/v1/files/part?object='+id+'&n=0')).arrayBuffer());}catch{return null;}},
 enter:item=>rawApi('/v1/files',{method:'PUT',body:JSON.stringify({items:[item]})}).then(res=>res.json()),
 put:(id,data)=>rawApi('/v1/files/part?object='+id+'&n=0',{method:'PUT',body:data})
};
async function openPictures(){
 const mine=keys,{createPictures}=await import('./pictures.js');if(keys!==mine)throw loggedOut;
 return pictures||=createPictures({key:mine.key,vault:profile().id,disk:pictureDisk,server:pictureServer});
}
async function syncPictures(){
 try{
  if(!pictures&&!(await pictureDisk.waiting()).length)return;
  const ready=await openPictures();for(const id of ['notebook-page','read-body'])ready.retry($(id));await ready.send();
 }catch(e){if(e!==loggedOut&&keys)notice(e.message,'error','sync');}
}
function drawNotebook(){
 if(notebook){showNotebook();return;}
 notebookLoading||=(async()=>{
  const mine=keys,[{createNotebook},ready]=await Promise.all([import('./notebook.js'),openPictures()]);if(keys!==mine)return;
  notebook=createNotebook($('notebook-page'),{
   records:()=>{waitingNow=new Set((cache.data?.items||[]).filter(x=>x.pending).map(x=>x.id));return plain;},record:id=>plain.get(id),waiting:id=>waitingNow.has(id)||unsaved.has(id),
   apply:applyLocal,pictures:ready,copy:text=>navigator.clipboard.writeText(text),openLink:href=>guarded(()=>openLink(href))(),error:text=>notice(text,'error'),menu:openRowMenu,place:value=>{notebookPlace=value;rememberPlaceSoon();}
  },notebookPlace);
  if(inNotebook()){notebook.draw();if(wanted)showNotebook();}
 })().catch(e=>{if(e!==loggedOut)notice(e.message,'error');}).finally(()=>{notebookLoading=null;});
}
// A note of the notebook in the trash, read only.
async function showPage(id,r){
 const [{drawBody},ready]=await Promise.all([import('./notedoc.js'),openPictures()]);if(selected!==id||plain.get(id)!==r)return;
 drawBody($('read-body'),r.body,{pictures:ready,copy:text=>navigator.clipboard.writeText(text),openLink:href=>guarded(()=>openLink(href))()});
}
// What is being written in the notebook is saved before the vault is closed or backed up.
const saveNotebook=async()=>{if(notebook?.touched())await notebook.save();};
function setRail(wide){
 document.body.classList.toggle('rail-wide',wide);const label=wide?'只显示图标':'显示名称',button=$('rail-toggle');setIcon(button,wide?'panel-left-close':'panel-left-open',label);button.title=label;refreshIcons(button);
}
for(const button of document.querySelectorAll('.sidebar>[data-filter]'))button.title=button.textContent.trim();
$('rail-toggle').addEventListener('click',()=>{const wide=!document.body.classList.contains('rail-wide');setRail(wide);try{localStorage.setItem('tnotes-rail',wide?'1':'0');}catch{}});
{let wide=false;try{wide=localStorage.getItem('tnotes-rail')==='1';}catch{}setRail(wide);}
let stockView;
function openLibraryPage(){
 if(!library)setView(true);
 openDefaultRecord();
 rememberPlace();
}
function renderList(){
 // A row being dragged stays until it is dropped.
 if(memoTree.dragging())return;
 syncCategoryButtons();if(inBank())checkPlace();drawMemoFolders();
 const stockOpen=!!(keys&&library&&filter==='stocks'&&stockView);
 document.body.classList.toggle('stock-library',stockOpen);
 $('stock-page').hidden=!stockOpen;
 stockView?.setActive(stockOpen);
 const partsOpen=!!keys&&library&&parts.includes(filter);document.body.classList.toggle('notebook-open',partsOpen);
 $('notebook-parts').hidden=!partsOpen;$('quick-parts').hidden=library||!parts.includes(quickFilter);
 document.body.classList.toggle('notebook-library',inNotebook());$('notebook-page').hidden=!inNotebook();if(inNotebook())drawNotebook();
 const notesQuick=!library&&quickFilter==='page';if(notesQuick&&!noteTools)void loadNoteTools();
 const noteShelf=notesQuick&&shelf(plain);
 const grammarLibrary=library&&filter==='grammar',grammarQuick=!library&&quickFilter==='grammar';
 document.body.classList.toggle('bank-open',inBank());
 document.body.classList.toggle('grammar-library',grammarLibrary);
 for(const [id,shown] of [['record-list',!grammarLibrary],['grammar-days',grammarLibrary],['grammar-page',grammarLibrary],['new-record',!grammarLibrary],['recent-list',!grammarQuick],['grammar-quick',grammarQuick],['quick-new',!grammarQuick]])$(id).hidden=!shown;
 // A tag filter whose to-dos are all gone shows everything again.
 const tags=todoTags();if(todoTag&&!tags.some(([tag])=>tag===todoTag))setTodoTag('',false);
 const quickQuery=$('quick-search').value.trim().toLowerCase();
 const waiting=new Set((cache.data?.items||[]).filter(x=>x.pending).map(x=>x.id));
 // In the 待办 category open to-dos come first, newest added on top, then the finished ones folded under 已完成,
 // most recently finished on top. Editing one does not move it.
 function draw(view,shows,rows,previews=false,todos=false,questions=false){
  const added=r=>r.created||r.updated,finishedAt=r=>r.doneAt||r.updated;
  const open=todos?rows.filter(([,r])=>!r.done).sort(([,a],[,b])=>Number(!!b.pinned)-Number(!!a.pinned)||added(b)-added(a)):rows;
  const done=todos?rows.filter(([,r])=>r.done).sort(([,a],[,b])=>finishedAt(b)-finishedAt(a)):[];
  const row=entry=>()=>recordRow(entry,previews);
  lists[view].rows.fill(JSON.stringify(shows),[
   ...(open.length?open.map(row):[()=>element('p','empty',todos?(done.length?'待办都完成了':'暂无待办'):questions?bankEmpty():memoAt&&inMemos()&&!(library?$('search'):$('quick-search')).value.trim()?'这里还没有备忘录。点“＋”写第一条。':notesQuick?(quickQuery?'没有找到匹配的笔记':'还没有笔记。点“＋”写第一篇。'):'暂无记录')]),
   ...(done.length?[()=>doneHeading(done.map(([id])=>id)),...(showDone?done.map(row):[])]:[])]);
 }
 function recordRow([id,r],previews){
   const todo=r.kind==='todo',config=r.kind==='config',question=r.kind==='question',note=r.kind==='page'&&!r.deleted;
   const memo=r.kind==='note'&&!r.deleted,folder=memo&&memos.shelf.note(id)?.folder;
   const b=document.createElement('div');b.className='record'+(todo?' todo':'')+(question?' question':'')+(finished(r)?' done':'')+(id===selected?' active':'');b.dataset.id=id;
   if(todo){
    const check=document.createElement('button'),mark=document.createElement('i'),label=r.done?'标为未完成':'标记完成';
    check.className='todo-check';check.title=label;check.setAttribute('aria-label',label+'：'+r.title);check.setAttribute('aria-pressed',String(!!r.done));check.disabled=!!r.deleted;
    mark.dataset.lucide=r.done?'circle-check':'circle';check.append(mark);check.addEventListener('click',guarded(()=>toggleDone(id)));b.append(check);
   }
   const open=document.createElement('button');open.className='record-open';open.title=r.title;open.setAttribute('aria-label','查看 '+r.title);
   const i=document.createElement('i');i.dataset.lucide=icons[r.kind]||'file-text';
   const wrap=document.createElement('div'),title=document.createElement('strong'),meta=document.createElement('small');
   // A to-do's check already says what it is, so its second line shows its tag and when it was added or finished.
   title.textContent=r.title;
   if(todo){
    if(r.tag){const pill=document.createElement('span');pill.className='todo-tag';pill.textContent=r.tag;meta.append(pill);}
    meta.append(todoTime(r)+(waiting.has(id)?' · 待同步':''));
   // A question says where it belongs and how well it is known.
   }else if(question){
    if(levels[r.level])meta.append(element('span','bank-mark level-'+r.level,levels[r.level]));
    meta.append([placeName(r),r.qtype==='point'?types.point:'',r.pinned?'置顶':''].filter(Boolean).join(' · ')+(waiting.has(id)?' · 待同步':''));
   // A note of the notebook says which folder it is in.
   }else if(note){meta.textContent=[noteShelf?noteShelf.pathText(noteShelf.note(id).folder):names.page,r.tag,r.pinned?'置顶':''].filter(Boolean).join(' · ')+(waiting.has(id)?' · 待同步':'');
   // So does a memo, and a click there puts it into another one.
   }else if(memo){
    const place=element('span','record-place');place.title='点一下，换一个文件夹';place.append(icon('folder'),folder?memos.shelf.pathText(folder):outside);
    place.addEventListener('click',event=>{event.stopPropagation();guarded(()=>changeFolder(id))();});
    meta.append(...(folder?[]:['备忘录 · ']),place,(r.tag?' · '+r.tag:'')+(waiting.has(id)?' · 待同步':''));
   // A config says which format it is in, and previews its 说明, or its code when it has none.
   }else meta.textContent=(config?formatNames[formatOf(r)]:names[r.kind])+' · '+(r.tag||'未分类')+(waiting.has(id)?' · 待同步':'');
   wrap.append(title,meta);
   if(previews&&(!todo||r.body)){
    const known=note&&noteTools?.about(r),preview=document.createElement('p'),code=note?!!known&&!known.plain:config&&!r.note;preview.className='record-preview'+(code?' code-preview':'');
    // Each line of the preview stays one line (the first two show, cut short with … when too long).
    const lines=(note?known?known.plain||known.firstCode:'':r.kind==='password'?(r.account||'未填写账户'):code?r.body:plainText(config?r.note:r.body||'')).split('\n');
    lines.forEach((line,index)=>{if(index)preview.append('\n');const span=document.createElement('span');span.textContent=line;preview.append(span);});wrap.append(preview);
   }
   if(!todo&&!question)open.append(i);open.append(wrap);open.addEventListener('click',()=>{if(!mayLeave())return;if(note)openNote(id);else loadEditor(id);});b.append(open);
   const actions=document.createElement('div');actions.className='record-actions';
   // run() returns false when nothing reached the clipboard yet, e.g. a dialog took over.
   const action=(icon,label,enabled,run)=>{
    const button=document.createElement('button');button.title=label;button.setAttribute('aria-label',label);button.disabled=!enabled;
    const drawIcon=name=>{const symbol=document.createElement('i');symbol.dataset.lucide=name;button.replaceChildren(symbol);refreshIcons();};
    const symbol=document.createElement('i');symbol.dataset.lucide=icon;button.append(symbol);
    button.addEventListener('click',guarded(async()=>{
     if(await run()===false)return;
     button.classList.add('copied');drawIcon('check');
     setTimeout(()=>{if(button.isConnected){button.classList.remove('copied');drawIcon(icon);}},1400);
    }));actions.append(button);
   };
   const copyAction=(icon,label,text,secret=false)=>action(icon,label,!!text,()=>copy(text,secret));
   const link=r.deleted||note?null:firstLink(r);
   if(link&&!question)action('external-link','用默认浏览器打开链接',true,()=>openLink(link));
   if(!r.deleted){
    if(note)action('copy','复制全文',!!noteTools,()=>copy(noteTools.noteText(r)));
    else if(r.kind==='password'){copyAction('user-round','复制账号',r.account);copyAction('key-round','复制密码',r.password,true);}
    // Copying a template with unfilled {{variables}} is never what is wanted; ask for the values first.
    else if(r.kind==='prompt'&&promptVariables(r.body).length)action('braces','填充变量后复制',true,()=>{openPromptDialog(r.body);return false;});
    else if(config)copyAction('copy','复制配置',r.body);
    else if(question){if(previews)copyAction('copy','复制答案',r.body||r.title);}
    else if(!todo)copyAction('copy',r.body?'复制内容':'复制标题',r.body||r.title);
   }
   b.append(actions);if(library&&filter==='note')memoTree.drag(b,{item:id},r.title);return b;
 }
 // Only the list on the screen has rows; the other one is drawn when it is opened.
 const here=memoFilter(quickFilter),visible=library?libraryRecords():[],quickRows=library?[]:quickFilter==='question'?listQuestions(plain,bankPlace,{query:quickQuery}):orderedRecords().filter(([id,r])=>!r.deleted&&here(id)&&matches(r,quickQuery)&&(quickFilter==='all'||r.kind===quickFilter||(quickFilter==='pinned'&&r.pinned))&&inCategory(r,quickFilter)&&(quickFilter!=='todo'||!todoTag||r.tag===todoTag));
 for(const [id,category] of [['todo-add-quick',quickFilter],['todo-add-library',filter]])$(id).parentElement.hidden=category!=='todo';
 // Tag filters for to-dos: 全部 and each tag with its open count. A tag with nothing left to do is left out, unless it
 // is the one being filtered by. Choosing the chosen tag again shows all.
 const shownTags=tags.filter(([tag,count])=>count||tag===todoTag);
 for(const [id,category] of [['todo-tags-quick',quickFilter],['todo-tags-library',filter]]){
  const box=$(id);box.replaceChildren();box.hidden=category!=='todo'||!shownTags.length;if(box.hidden)continue;
  for(const [tag,count] of [['',0],...shownTags]){
   const chip=document.createElement('button'),active=tag===todoTag;chip.textContent=tag||'全部';
   if(count){const n=document.createElement('small');n.textContent=count;chip.append(n);}
   chip.title=tag?'只看标签“'+tag+'”':'看全部待办';chip.classList.toggle('active',active);chip.setAttribute('aria-pressed',String(active));
   chip.addEventListener('click',()=>chooseTodoTag(active?'':tag));box.append(chip);
   if(tag)chip.addEventListener('contextmenu',event=>openRowMenu(event,chip,[{icon:'trash-2',label:'删除“'+tag+'”的全部待办',danger:true,run:()=>deleteTodoTag(tag)}]));
  }
  // With a tag chosen, the end of the row offers to move all of that tag's to-dos to the trash at once.
  if(todoTag){
   const tag=todoTag,remove=document.createElement('button'),icon=document.createElement('i'),text=document.createElement('span');
   remove.className='todo-tag-delete';remove.title='把标签“'+tag+'”的待办全部移到回收站';remove.setAttribute('aria-label',remove.title);
   icon.dataset.lucide='trash-2';text.textContent='删除全部';remove.append(icon,text);remove.addEventListener('click',guarded(()=>deleteTodoTag(tag)));box.append(remove);
   // The chosen chip stays in sight beside the button (the row's scroll padding keeps it clear of the button).
   box.querySelector('button.active')?.scrollIntoView({block:'nearest',inline:'nearest'});
  }
 }
 $('todo-tag-list').replaceChildren(...todoTagHistory().map(tag=>Object.assign(document.createElement('option'),{value:tag})));
 lists[library?'quick':'library'].box.replaceChildren();
 if(library)draw('library',[filter,todoTag,bankPlace,bankShow,memoAt,$('search').value,$('tag-filter').value],visible,false,filter==='todo',filter==='question');
 else draw('quick',[quickFilter,todoTag,bankPlace,memoAt,quickQuery],quickRows,true,quickFilter==='todo',quickFilter==='question');
 renderBank(visible.length);
 $('quick-title').textContent={all:'全部记录',pinned:'已置顶',grammar:'语法学习',question:'题库',page:'笔记本'}[quickFilter]||names[quickFilter];
 $('quick-count').textContent=quickFilter==='todo'?quickRows.filter(([,r])=>!r.done).length+' 条未完成':quickRows.length+(notesQuick?' 篇':' 条');
 if(grammarLibrary||grammarQuick)renderGrammar();
 refreshIcons();
}
// ---- 备忘录 in folders with sub-folders (folders.js holds what the notebook and the phone share). In the library the folders
// are a column of their own beside the list, the quick window has them as chips. `memoAt` is the place shown (placeOn);
// `memoFolder` is what the form says, which counts once it was chosen there.
let memoAt='',memoFolder='',memoMoved=false;const memoOpen=new Set();
const inMemos=()=>library?filter==='note':quickFilter==='note';
const memos=folderTools({records:()=>plain,apply:applyLocal},drawMemos,memoFolders);
const memoTree=folderTree(memos,$('memo-tree'),{open:memoOpen,add:'新建备忘录',create:newMemo,select:chooseMemos,added:chooseMemos,active:id=>memoAt===id,
 rows:()=>{
  const all=memos.shelf.notes,out=all.filter(n=>!n.folder).length,row=(at,icon,label,count,takes)=>({icon,label,count,active:memoAt===at,takes,run:()=>chooseMemos(at)});
  return [row('','files','全部备忘录',all.length),...(memos.shelf.folders.size?[row(none,'sticky-note',outside,out,true)]:[])];
 },
 // A memo being written in a folder that goes: the form closes first.
 may:f=>{if(!editing||!memos.shelf.below(f.id).includes(memoFolder))return true;if(!mayLeave())return false;editing=false;dirty=false;return true;},
 menu:openRowMenu,kept:rememberPlaceSoon,draw:renderList,empty:'还没有文件夹。在这里点右键，或者点右上角的按钮新建一个，再把备忘录拖进去。'});
const memoPlaceName=()=>memoAt===none?outside:memos.shelf.folder(memoAt)?.name||'';
function memoFilter(category){
 if(category!=='note')return ()=>true;
 memoAt=placeOn(memos.refresh(),memoAt);return inPlace(memos.shelf,memoAt);
}
function drawMemos(){
 if(!editing&&(!selected||plain.get(selected)?.deleted&&filter!=='trash')){selected=null;openDefaultRecord();return;}
 if(!editing)showViewer();renderList();
}
function chooseMemos(at){
 if(editing&&!mayLeave())return;
 if(editing){editing=false;dirty=false;}
 memoAt=at;memoTree.reveal(at);listScroll[library?'library':'quick']=0;
 if(library)openDefaultRecord();else renderList();
 rememberPlace();
}
// While the memo is being edited, its folder belongs to the form, as pinning does.
function changeFolder(id){const n=memos.refresh().note(id);if(editing&&id===selected)$('folder').click();else if(n)return memos.moveTo(n);}
function newMemo(folder=memoAt){if(!mayLeave())return;editing=false;dirty=false;memoAt=folder;memoTree.reveal(folder);resetEditor();}
function drawMemoFolders(){
 const open=library&&filter==='note';memoAt=placeOn(memos.refresh(),memoAt);const s=memos.shelf,quick=!library&&quickFilter==='note'&&s.folders.size>0;
 document.body.classList.toggle('memos-open',open);$('memo-tree').hidden=!open;$('memo-quick').hidden=!quick;
 if(open)memoTree.draw();
 if(!quick)return;
 const chip=(label,count,active,at,f)=>{
  const button=element('button',active?'active':'',label);button.type='button';button.setAttribute('aria-pressed',String(active));if(count)button.append(element('small','',String(count)));
  button.addEventListener('click',()=>chooseMemos(at));if(f)button.addEventListener('contextmenu',event=>openRowMenu(event,button,memoTree.items(f)));return button;
 };
 // The chosen folder once more goes back to the one around it.
 const lines=folderLines(s,memoAt).map(line=>line.map(({f,count,active})=>chip(f.name,count,active,f.id===memoAt?f.parent:f.id,f)));
 lines[0].unshift(chip('全部',0,!memoAt,''),chip(outside,s.notes.filter(n=>!n.folder).length,memoAt===none,none));
 $('memo-quick').replaceChildren(...lines.map(line=>{const box=element('div','todo-tags');box.append(...line);return box;}));
}
// Which folder it is in, over a memo; a click moves it.
function showMemoFolder(r){
 const n=r?.kind==='note'&&!r.deleted&&memos.refresh().note(selected);if(!n||!memos.shelf.folders.size)return;
 const place=element('button','bank-crumb');place.type='button';place.title='移动到别的文件夹';place.append(icon('folder'),n.folder?memos.shelf.pathText(n.folder):outside);
 place.addEventListener('click',()=>memos.moveTo(n));$('read-bank').replaceChildren(place);$('read-bank').hidden=false;
}
function setMemoFolder(id,moved=false){
 memoFolder=id;memoMoved=moved;$('folder').replaceChildren(icon('folder'),element('span','',id?memos.shelf.pathText(id):outside),icon('chevron-down'));
}
$('folder').addEventListener('click',guarded(async()=>{const form=forms,to=await memos.pick('放进哪个文件夹',memoFolder,[],outside);if(to!==undefined&&to!==memoFolder&&form===forms){setMemoFolder(to,true);markDirty();}}));
// A memo saved into another folder than the one shown takes the list along.
function followMemo(id){const n=memos.refresh().note(id);if(n&&memoAt&&inMemos()&&!inPlace(memos.shelf,memoAt)(id)){memoAt=n.folder||none;memoTree.reveal(memoAt);}}
// ---- 题库: questions and answers under categories with sub-categories of their own (bank.js holds what the phone shares).
// In the library the categories are the left column, the middle lists the questions and the right shows the answer; the
// quick window has the categories as chips.
let bankPlace={inbox:false,category:'',sub:''},bankShow={type:'',level:''},bankOpen=new Set(),placeChosen=false;
const inBank=()=>library?filter==='question':quickFilter==='question';
const bankCatalog=()=>catalogOf(plain.values());
const equal=(a,b)=>a.toLowerCase()===b.toLowerCase();
const copyBlock=async text=>{try{await copy(text);}catch(e){notice(e.message,'error');}};
const placeForm=placePicker($('bank-fields'),{catalog:bankCatalog,ask:askName,changed:()=>{placeChosen=true;markDirty();}});
function element(tag,className,text){const e=document.createElement(tag);if(className)e.className=className;if(text!==undefined)e.textContent=text;return e;}
function iconButton(className,name,label,run){
 const button=element('button',className),symbol=document.createElement('i');button.type='button';button.title=label;button.setAttribute('aria-label',label);
 symbol.dataset.lucide=name;button.append(symbol);button.addEventListener('click',guarded(run));return button;
}
// A name for a category: resolves to what was typed, or null when the dialog was closed.
function askName(title,initial=''){
 return new Promise(resolve=>{
  const dialog=$('name-dialog');$('name-label').textContent=title;$('name-input').value=initial;dialog.returnValue='';
  dialog.addEventListener('close',()=>resolve(dialog.returnValue==='ok'?$('name-input').value:null),{once:true});
  dialog.showModal();$('name-input').select();
 });
}
$('name-form').addEventListener('submit',event=>{event.preventDefault();$('name-dialog').close('ok');});
function choosePlace(place){
 if(editing&&!mayLeave())return;
 if(editing){editing=false;dirty=false;}
 bankPlace={inbox:false,category:'',sub:'',...place};
 if(bankPlace.category)bankOpen.add(bankPlace.category);
 listScroll[library?'library':'quick']=0;
 if(library)openDefaultRecord();else renderList();
 rememberPlace();
}
const placeTitle=()=>bankPlace.inbox?'待整理':!bankPlace.category?'全部题目':(bankPlace.category===none?'未分类':bankPlace.category)+(bankPlace.sub?' › '+bankPlace.sub:'');
function bankEmpty(){
 if((library?$('search'):$('quick-search')).value.trim()||library&&(bankShow.type||bankShow.level))return '没有找到匹配的题目';
 if(bankPlace.inbox)return '没有等着整理的内容。在 Claude 或 Codex 里对一个回答说“加入题库”，它就会出现在这里。';
 return '这里还没有题目。点“＋”新建，把 Claude 或 Codex 的回答粘贴进来就行。';
}
function renderBank(shown){
 const bank=library&&filter==='question',quick=!library&&quickFilter==='question';
 for(const [id,visible] of [['bank-tree',bank],['bank-head',bank],['bank-quick',quick]])$(id).hidden=!visible;
 const hint=value=>value==='note'&&memoAt?'在「'+memoPlaceName()+'」里搜索':({question:'搜索题目和答案',grammar:'搜索语法课',page:'搜索笔记'})[value]||'搜索记录';$('search').placeholder=hint(filter);$('quick-search').placeholder=hint(quickFilter);
 if(!bank&&!quick)return;
 const catalog=bankCatalog(),counts=countPlaces(plain.values());
 if(quick){drawQuickPlaces(catalog,counts);return;}
 drawTree(catalog,counts);
 $('bank-place').textContent=placeTitle();$('bank-count').textContent=shown+' 题';
 $('bank-type').replaceChildren(...[['','全部'],...Object.entries(types)].map(([value,label])=>{
  const active=bankShow.type===value,button=element('button',active?'active':'',label);button.type='button';button.setAttribute('aria-pressed',String(active));
  button.addEventListener('click',()=>showOnly({type:value}));return button;
 }));
 $('bank-level').value=bankShow.level;$('bank-level').classList.toggle('chosen',!!bankShow.level);
}
function showOnly(change){Object.assign(bankShow,change);if(editing)renderList();else openDefaultRecord();rememberPlace();}
$('bank-level').replaceChildren(...[['','掌握程度'],...levels.map((label,index)=>[String(index),label]),[none,'没标过']].map(([value,label])=>Object.assign(document.createElement('option'),{value,textContent:label})));
$('bank-level').addEventListener('change',()=>showOnly({level:$('bank-level').value}));
// A place that is gone (renamed or deleted, here or on another computer) shows everything again.
function checkPlace(){
 const at=bankCatalog().find(item=>equal(item.name,bankPlace.category));
 if(bankPlace.category&&bankPlace.category!==none&&!at)bankPlace={inbox:false,category:'',sub:''};
 else if(bankPlace.sub&&!at?.subs.some(sub=>equal(sub,bankPlace.sub)))bankPlace.sub='';
}
function drawTree(catalog,counts){
 const rows=[],row=(place,label,count,{level=0,icon,open,menu}={})=>{
  const active=!!place.inbox===bankPlace.inbox&&equal(place.category||'',bankPlace.category)&&equal(place.sub||'',bankPlace.sub),box=element('div','bank-node depth-'+level+(active?' active':''));
  if(open!==undefined){
   const fold=iconButton('bank-fold',open?'chevron-down':'chevron-right',(open?'收起':'展开')+label,()=>{if(open)bankOpen=new Set([...bankOpen].filter(item=>!equal(item,label)));else bankOpen.add(label);renderList();rememberPlace();});
   fold.setAttribute('aria-expanded',String(open));box.append(fold);
  }
  const name=element('button','bank-name');name.type='button';name.title=label;name.setAttribute('aria-pressed',String(active));
  if(icon){const symbol=document.createElement('i');symbol.dataset.lucide=icon;name.append(symbol);}
  name.append(element('span','',label),element('small',count?'':'zero',String(count)));name.addEventListener('click',()=>choosePlace(place));box.append(name);
  if(menu){
   if(level===0)box.append(iconButton('bank-more','plus','在“'+label+'”下面新建子分类',()=>addSub(label)));
   box.addEventListener('contextmenu',event=>openRowMenu(event,box,menu));
  }
  rows.push(box);
 };
 row({inbox:true},'待整理',counts.get('inbox')||0,{icon:'inbox'});
 row({},'全部题目',counts.get('all')||0,{icon:'layers'});
 for(const {name,subs} of catalog){
  const open=[...bankOpen].some(item=>equal(item,name));
  row({category:name},name,countOf(counts,name),{open,menu:[{icon:'plus',label:'新建子分类',run:()=>addSub(name)},{icon:'pencil',label:'重命名',run:()=>renamePlace(name)},null,{icon:'trash-2',label:'删除分类',danger:true,run:()=>removePlace(name)}]});
  if(open)for(const sub of subs)row({category:name,sub},sub,countOf(counts,name,sub),{level:1,menu:[{icon:'pencil',label:'重命名',run:()=>renamePlace(name,sub)},null,{icon:'trash-2',label:'删除子分类',danger:true,run:()=>removePlace(name,sub)}]});
 }
 if(countOf(counts,none))row({category:none},'未分类',countOf(counts,none),{icon:'circle-help'});
 const add=element('button','bank-add','＋ 新分类');add.type='button';add.addEventListener('click',guarded(addCategory));
 $('bank-tree').replaceChildren(...rows,add);
}
function drawQuickPlaces(catalog,counts){
 const line=items=>{
  const box=element('div','todo-tags');
  for(const [label,count,active,place] of items){
   const chip=element('button',active?'active':'',label);chip.type='button';chip.setAttribute('aria-pressed',String(active));
   if(count)chip.append(element('small','',String(count)));chip.addEventListener('click',()=>choosePlace(place));box.append(chip);
  }
  return box;
 };
 const {category:here,sub:under,inbox}=bankPlace,at=here&&catalog.find(item=>equal(item.name,here)),waiting=counts.get('inbox')||0,loose=countOf(counts,none);
 const parts=[line([['全部',0,!inbox&&!here,{}],...(waiting||inbox?[['待整理',waiting,inbox,{inbox:true}]]:[]),
  ...catalog.map(({name})=>[name,countOf(counts,name),!inbox&&equal(name,here),{category:name}]),...(loose?[['未分类',loose,here===none,{category:none}]]:[])])];
 if(at&&at.subs.length)parts.push(line(at.subs.map(sub=>[sub,countOf(counts,at.name,sub),equal(sub,under),{category:at.name,sub:equal(sub,under)?'':sub}])));
 $('bank-quick').replaceChildren(...parts);
}
// The categories are saved as one record; lists other computers saved while offline are folded into it. `change` gives what
// a question becomes when its category is renamed or deleted; questions in the trash follow too.
async function saveCatalog(categories,change=()=>null){
 const id=await bankId(profile().id,'catalog'),now=Date.now(),previous=plain.get(id);
 const entries=[{id,previous,value:{kind:catalogKind,title:'题库分类',body:'',tag:'',categories,pinned:false,deleted:false,created:previous?.created||now,updated:now}}];
 for(const [other,r] of plain){
  if(r.kind===catalogKind&&!r.deleted&&other!==id)entries.push({id:other,previous:r,value:{...r,deleted:true,updated:now}});
  const changed=r.kind==='question'?change(r):null;if(changed)entries.push({id:other,previous:r,value:{...r,...changed}});
 }
 applyLocal(entries);
}
async function addCategory(){
 const name=cleanName(await askName('新分类的名字'));if(!name)return;
 const catalog=bankCatalog(),known=catalog.find(item=>equal(item.name,name));
 if(!known)await saveCatalog([...catalog,{name,subs:[]}]);
 choosePlace({category:known?.name||name});
}
async function addSub(category){
 const name=cleanName(await askName('“'+category+'”下面新子分类的名字'));if(!name)return;
 const catalog=bankCatalog(),known=catalog.find(item=>equal(item.name,category))?.subs.find(sub=>equal(sub,name));
 if(!known)await saveCatalog(catalog.map(item=>equal(item.name,category)?{...item,subs:[...item.subs,name]}:item));
 choosePlace({category,sub:known||name});
}
const unique=list=>list.filter((item,index)=>list.findIndex(other=>equal(other,item))===index);
const within=(r,category,sub)=>equal(r.category||'',category)&&(!sub||subsOf(r).some(item=>equal(item,sub)));
// Renaming to a name that is already there puts the two together.
async function renamePlace(category,sub=''){
 const old=sub||category,name=cleanName(await askName((sub?'子分类':'分类')+'“'+old+'”改名为',old));if(!name||name===old)return;
 if(sub){
  const swap=list=>unique(list.map(item=>equal(item,sub)?name:item));
  await saveCatalog(bankCatalog().map(item=>equal(item.name,category)?{...item,subs:swap(item.subs)}:item),r=>within(r,category,sub)?{subs:swap(subsOf(r))}:null);
  if(equal(bankPlace.sub,sub))bankPlace.sub=name;
 }else{
  const list=[];
  for(const item of bankCatalog()){
   const to=equal(item.name,category)?name:item.name,known=list.find(other=>equal(other.name,to));
   if(known)known.subs=unique([...known.subs,...item.subs]);else list.push({name:to,subs:item.subs});
  }
  await saveCatalog(list,r=>within(r,category)?{category:name}:null);
  bankOpen=new Set([...bankOpen].map(item=>equal(item,category)?name:item));
  if(equal(bankPlace.category,category))bankPlace.category=name;
 }
 afterPlaces('已改名为“'+name+'”');
}
// Deleting a category keeps its questions: they move to 未分类, or stay in the category when a sub-category goes.
async function removePlace(category,sub=''){
 const count=countOf(countPlaces(plain.values()),category,sub);
 if(!confirm(sub?'删除子分类“'+sub+'”？'+(count?'里面的 '+count+' 道题留在“'+category+'”里。':''):'删除分类“'+category+'”和它的子分类？'+(count?'里面的 '+count+' 道题会移到“未分类”，不会删除。':'')))return;
 if(sub)await saveCatalog(bankCatalog().map(item=>equal(item.name,category)?{...item,subs:item.subs.filter(other=>!equal(other,sub))}:item),r=>within(r,category,sub)?{subs:subsOf(r).filter(item=>!equal(item,sub))}:null);
 else await saveCatalog(bankCatalog().filter(item=>!equal(item.name,category)),r=>within(r,category)?{category:'',subs:[]}:null);
 checkPlace();afterPlaces('已删除');
}
function afterPlaces(text){
 if(editing)renderList();else if(library)openDefaultRecord();else renderList();
 rememberPlace();notice(text);
}
// Above the question: where it belongs (a click changes it), its type and which tool answered; for one still to be
// sorted, what the content was taken for.
function showQuestion(r){
 const question=r?.kind==='question',waiting=question&&!!r.inbox&&!r.deleted;
 $('read-bank').hidden=!question;$('read-inbox').hidden=!waiting;
 if(!question){showMemoFolder(r);return;}
 const place=element('button','bank-crumb',placeName(r));place.type='button';place.title='改分类';place.disabled=!!r.deleted;place.addEventListener('click',()=>openPlace(selected));
 $('read-bank').replaceChildren(place,element('span','bank-pill',types[r.qtype]||types.interview),...(r.from?[sourceBadge(r.from)]:[]));
 if(!waiting)return;
 const from='来自 '+(r.from||'对话')+' 的对话，';
 $('read-inbox-text').textContent=from+(r.category?'看内容像是“'+placeName(r)+'”。':'还不知道放哪里。');
 $('inbox-keep').textContent=r.category?'就放这里':'选分类';$('inbox-place').hidden=!r.category;
}
$('inbox-keep').addEventListener('click',()=>{const id=selected,r=plain.get(id);if(!r)return;if(r.category)settle(id,{});else openPlace(id);});
$('inbox-place').addEventListener('click',()=>openPlace(selected));
$('inbox-drop').addEventListener('click',()=>trashRecord(selected));
// Sorted: the question leaves 待整理 and the next one waiting comes up.
function settle(id,change){
 const waiting=!!plain.get(id)?.inbox;updateRecords([id],()=>({...change,inbox:false}));
 notice('已放到“'+placeName(plain.get(id))+'”');
 if(waiting&&bankPlace.inbox&&inBank()&&library){selected=null;openDefaultRecord();return;}
 if(id===selected&&!editing)showViewer();renderList();
}
let placing=null;
const placeDialog=placePicker($('place-fields'),{catalog:bankCatalog,ask:askName});
function openPlace(id){
 const r=plain.get(id);if(!r||editing&&id===selected&&!mayLeave())return;
 if(editing&&id===selected)loadEditor(id);
 placing=id;placeDialog.set(r);$('place-dialog').showModal();
}
$('place-save').addEventListener('click',()=>{
 const value=placeDialog.value();if(!value.category){notice('先选一个分类','keep');return;}
 $('place-dialog').close();if(plain.has(placing))settle(placing,value);
});
// 不会 / 模糊 / 会了 under the answer; choosing the chosen one again takes it back.
function showLevel(){
 const r=plain.get(selected),row=$('level-row');row.hidden=editing||r?.kind!=='question'||!!r.deleted;if(row.hidden)return;
 row.replaceChildren(element('span','muted','掌握程度'),...levels.map((label,index)=>{
  const active=r.level===index,button=element('button','level-'+index+(active?' active':''),label);button.type='button';button.setAttribute('aria-pressed',String(active));
  button.addEventListener('click',()=>{updateRecords([selected],x=>({level:x.level===index?undefined:index}));showLevel();renderList();});return button;
 }));
}
function questionForm(previous){
 const old=previous.kind==='question'?previous:{},typed=$('title').value.trim();
 return {...placeForm.value(),title:typed||splitQuestion($('body').value).title||'未命名题目',level:old.level,from:old.from||'',inbox:false};
}
// Which code the answer holds, as it is typed or pasted.
let hintTimer;
function bankHint(){clearTimeout(hintTimer);hintTimer=setTimeout(()=>{$('bank-hint').textContent=codeHint($('body').value);},120);}
$('bank-code').addEventListener('mousedown',event=>event.preventDefault());
$('bank-code').addEventListener('click',()=>{if(!markCode($('body')))notice('没有找到还没标出来的代码。可以先选中那几行，再点一次。');});
// Questions written into the bank's folder go straight to their categories. One that is there already gets the new answer
// when its file has another, unless it was edited here (a saved form has no `wrote`) or thrown away. What each file said
// last is kept on this computer: one that still says the same must not bring its old answer back over what another
// computer wrote since. Without that memory yet, the newer of the two counts.
let writtenSeen='';
async function takeWritten(files,catalog){
 const seen=JSON.stringify(files.map(file=>[file.name,file.at])),entries=[],now=Date.now(),key='tnotes-bank-files:'+profile().id;
 if(seen===writtenSeen)return {entries,keep(){}};
 let said;try{said=JSON.parse(localStorage.getItem(key));}catch{}
 const known=!!said,done=new Set();said??={};
 for(const file of files)for(const [index,item] of writtenQuestions(file.text||'',catalog).entries()){
  const id=await bankId(profile().id,'written|'+item.title.toLowerCase()),wrote=await bankId(profile().id,item.body);if(!keys)return {entries:[],keep(){}};
  if(done.has(file.name+'|'+id))continue;
  done.add(file.name+'|'+id);
  const old=plain.get(id),here=said[id]??={},last=here[file.name];
  const changed=last?last!==wrote:!Object.values(here).includes(wrote)&&(known||file.at>old?.updated);
  here[file.name]=wrote;
  if(entries.some(entry=>entry.id===id)||old&&(old.deleted||!old.wrote||old.wrote===wrote||!changed))continue;
  entries.push({id,previous:old,value:old?{...old,body:item.body,wrote,updated:now}:{kind:'question',tag:'',inbox:false,pinned:false,account:'',password:'',site:'',note:'',lang:'',done:false,deleted:false,created:file.at-index,updated:now,...item,wrote}});
 }
 writtenSeen=seen;
 const lost=files.filter(file=>file.text===null).map(file=>file.name);
 if(lost.length)notice('题目文件读不出来，可能被加密了：'+lost.join('、'),'keep');
 return {entries,keep(){try{localStorage.setItem(key,JSON.stringify(said));}catch{}}};
}
// Rounds of Claude and Codex conversations marked for the bank (see bank.js): new ones go to 待整理. Asked for after a sync,
// so what another computer already took over is known; `fresh` (the bank is open) has new conversations read first.
let roundsAt=0,roundsTimer;
async function takeRounds(fresh=false){
 if(!keys||config.remote&&!cache.data.lastSync||Date.now()-roundsAt<(fresh?5000:120000))return;
 roundsAt=Date.now();clearTimeout(roundsTimer);
 try{
  const {rounds,written=[],updating}=await api('/api/bank'+(fresh?'?fresh=1':''));if(!keys)return;
  if(updating)roundsTimer=setTimeout(()=>{if(keys)void takeRounds(true);},20000);
  const catalog=bankCatalog(),entries=[];
  for(const round of rounds){const id=await bankId(profile().id,'round|'+round.id);if(!keys)return;if(!plain.has(id))entries.push({id,value:questionFromRound(round,catalog)});}
  const {entries:direct,keep}=await takeWritten(written,catalog);if(!keys)return;
  if(!entries.length&&!direct.length)return keep();
  applyLocal([...entries,...direct]).then(keep,()=>{writtenSeen='';});
  if(!editing&&direct.some(({id})=>id===selected))showViewer();
  if(inBank()&&!editing&&!selected)openDefaultRecord();else renderList();
  const added=direct.filter(entry=>!entry.previous).length,changed=direct.length-added;
  notice([entries.length&&'收到 '+entries.length+' 道从对话加入的题目，在“笔记本 › 题库 › 待整理”里',added&&'题库新增 '+added+' 道题，已放进各自的分类',changed&&'更新了 '+changed+' 道题的答案'].filter(Boolean).join('；'));
 }catch(e){if(fresh&&e.status!==404)notice(e.message,'error');}
}
// Memos that Claude or Codex wrote for a folder (skills/mem) come over into the vault, with the folders they name. The file
// goes only once the memo is saved here, and then no plain copy is left. The id comes from the file, so one that could not
// be deleted yet is not taken twice. A file can also ask for a memo, and bring the new text for it.
let takingMemos=false;const memosTold=new Set();
const memoVersion=r=>bankId(profile().id,'version|'+r.title+'|'+r.body);
// What was asked for goes to Claude or Codex in the clear. What they wrote is given at once; a memo written or changed by
// hand, or one that seems to hold a password, only once the user allows it here. Undefined while that is open; null when
// nobody waits for the answer any more.
let memoAsk=null;const memoAnswers=new Map();
function closeMemoAsk(){memoAsk?.box.remove();memoAsk=null;}
async function memoFor(wanted,request,at){
 if(Date.now()-at>6e5)return null;
 const s=memos.refresh(),found=findMemos(s,wanted),[n]=found;if(found.length!==1)return memoReply(s,found);
 const secret=looksSecret(n.r.title+'\n'+n.r.body),answer=memoAnswers.get(request);
 if(answer==='no')return '状态：不允许读取\n';
 if(answer!==n.id&&(secret||!n.r.ai)){
  if(!memoAsk){
   const box=element('div','memo-ask'),say=value=>{memoAnswers.set(request,value);closeMemoAsk();void takeMemos();},button=(label,value)=>{const b=element('button','',label);b.type='button';b.addEventListener('click',()=>say(value));return b;};
   box.setAttribute('role','alert');box.append(element('p','','Claude 或 Codex 要读取备忘录「'+n.r.title+'」来更新它，内容会发给 AI。'+(secret?'里面好像有密码。':'')),button('不允许','no'),button('允许',n.id));
   document.body.append(box);memoAsk={request,box};
  }
  return undefined;
 }
 return memoReply(s,found,await memoVersion(n.r));
}
// The new text for a memo. What was there goes to the trash as a memo of its own. Changed here since it was read, or gone,
// the new text becomes a memo beside it. Undefined while the memo is being edited.
async function updateMemo(id,{id:number,version,folder,title,body}){
 const n=memos.refresh().note(number),same=n&&await memoVersion(n.r)===version;
 if(!keys||n&&plain.get(number)!==n.r||same&&editing&&selected===number)return undefined;
 const now=Date.now(),place=folder&&folder!==outside?memos.folderFor(folder):{id:folder?'':n?.folder||'',entries:[]},name=title||n?.r.title||'未命名记录';
 if(!same){
  const beside=name.slice(0,190)+'（更新稿）';
  await applyLocal([...place.entries,{id,value:{...newMemoFrom(beside,body,place.id),created:now}}]);
  return {keep:true,text:n?'「'+n.r.title+'」在更新期间改过，没有覆盖。更新稿另存为「'+beside+'」。':'要更新的备忘录已经不在了，内容另存为「'+beside+'」。'};
 }
 if(name===n.r.title&&body===n.r.body&&place.id===n.folder)return {text:'「'+name+'」的内容没有变化'};
 await applyLocal([...place.entries,{id,value:{...n.r,title:n.r.title.slice(0,170)+'（'+minute(now)+' 更新前）',pinned:false,deleted:true,updated:now}},{id:number,previous:n.r,value:{...n.r,title:name,body,folder:place.id,ai:true,updated:now}}]);
 if(selected===number&&!editing)showViewer();
 return {text:'已更新备忘录「'+name+'」，更新前的内容在回收站'};
}
const newMemoFrom=(title,body,folder)=>({kind:'note',title,body,folder,tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',ai:true,deleted:false,updated:Date.now()});
async function takeMemos(){
 // On a new computer the folders come with the first sync; before that they would be made again.
 if(!keys||takingMemos||config.remote&&!cache.data.lastSync)return;
 takingMemos=true;const mine=keys,taken=[];
 try{
  const files=(await api('/api/memos')).memos,requests=new Set();
  for(const {name,at,text} of files){
   const done=more=>api('/api/memos',{method:'POST',body:{name,at,...more}});
   const id=await bankId(profile().id,'memo|'+name+'|'+at);if(keys!==mine)return;
   if(!plain.has(id)){
    const memo=writtenMemo(name,text||''),{folder,title,body}=memo;
    if(memo.wanted){
     requests.add(id);const reply=await memoFor(memo.wanted,id,at);if(keys!==mine)return;
     if(reply!==undefined)await done(reply===null?{}:{reply});
     continue;
    }
    const trouble=text===null?'读不出来，可能被加密了':body.length>50000?'超过 5 万字，请分成几条':memo.id&&!body.trim()?'没有正文':'';
    if(trouble&&!memosTold.has(id)){memosTold.add(id);notice('备忘录文件“'+name+'”没有收进来：'+trouble,'keep');}
    if(trouble||!text.trim())continue;
    if(memo.id){const told=await updateMemo(id,memo);if(!told)continue;taken.push(told);}
    else{
     const place=memos.folderFor(folder);await applyLocal([...place.entries,{id,value:{...newMemoFrom(title,body,place.id),created:at}}]);
     taken.push({text:'已收进备忘录：「'+title+'」→ '+(place.id?memos.refresh().pathText(place.id):outside)});
    }
   }
   if(keys!==mine)return;
   await done();
  }
  if(memoAsk&&!requests.has(memoAsk.request))closeMemoAsk();
 }catch{/* The files are still there and come over the next time. */}
 finally{
  takingMemos=false;
  if(taken.length&&keys===mine){
   if(inMemos()&&!editing&&!selected)openDefaultRecord();else renderList();
   const kept=taken.filter(told=>told.keep);
   if(kept.length)notice(kept.map(told=>told.text).join('\n'),'keep');else notice(taken.length>1?'已收进备忘录：'+taken.length+' 条':taken[0].text);
  }
 }
}
function doneHeading(ids){
 const head=document.createElement('div'),toggle=document.createElement('button'),chevron=document.createElement('i'),text=document.createElement('span'),clear=document.createElement('button');
 head.className='todo-done-heading';toggle.className='text';clear.className='text';
 chevron.dataset.lucide=showDone?'chevron-down':'chevron-right';text.textContent='已完成 '+ids.length;toggle.append(chevron,text);toggle.setAttribute('aria-expanded',String(showDone));
 toggle.addEventListener('click',()=>{showDone=!showDone;try{localStorage.setItem('tnotes-todo-done-open',showDone?'1':'0');}catch{}renderList();});
 clear.textContent='清除';clear.title='把已完成的待办移到回收站';clear.addEventListener('click',guarded(()=>clearDone(ids)));
 head.append(toggle,clear);return head;
}
async function saveInner(){
 // Pressed twice, the second finds the form already closed.
 if(!keys||!editing)return;
 const form=forms,before=typed,id=selected||crypto.randomUUID(),mine=recordFromForm();
 const {value,copy}=overtaken?keepBoth(filledWith,plain.get(id),mine):{value:mine};
 const encoded=await encrypt(keys.key,profile().id,id,value),beside=copy&&{id:crypto.randomUUID(),rev:0,envelope:null,pending:true};
 if(beside)beside.envelope=await encrypt(keys.key,profile().id,beside.id,copy);
 const existing=cache.data.items.find(r=>r.id===id),previous=existing?{...existing}:null;
 if(existing){existing.envelope=encoded;existing.pending=true;}else cache.data.items.push({id,rev:0,envelope:encoded,pending:true});
 if(beside)cache.data.items.push(beside);
 try{await persist();}catch(e){if(previous)Object.assign(existing,previous);cache.data.items=cache.data.items.filter(x=>x!==beside&&(previous||x.id!==id));throw e;}
 plain.set(id,value);if(beside)plain.set(beside.id,copy);
 followMemo(id);
 // The form closes on what was saved. Typed on while it was being written, it stays open with the new text still to save;
 // left for something else in the meantime, that stays open.
 if(!editing||form!==forms){if(!editing&&selected===id)showViewer();renderList();}
 else if(typed!==before){selected=id;filledWith=value;overtaken=false;setEditing(true);renderList();}
 else{selected=id;dirty=false;loadEditor(id,false,library);}
 status('本机已加密保存 · '+pending()+' 条待同步');settleErrors('save');
 if(copy)notice('已保存。这条记录在别处也改过，那边的内容另存为“'+copy.title+'”，两份都在。','keep');else notice('已保存');
}
async function save(){await exclusive(saveInner);void sync();}
// Quick changes (adding or checking off a to-do, pinning, deleting) show at once. They are encrypted and saved in the
// background, one after another, and synced together a moment after the last one, so nothing holds the window up. Until a
// change is saved, a sync neither sends nor overwrites it.
// If saving fails, records still showing the change go back to how they were and the error is shown.
const unsaved=new Map();let syncTimer;
function syncSoon(){clearTimeout(syncTimer);syncTimer=setTimeout(()=>{if(keys)void sync();},1500);}
function applyLocal(entries){
 for(const {id,value} of entries){plain.set(id,value);unsaved.set(id,(unsaved.get(id)||0)+1);}
 const release=()=>{for(const {id} of entries){const left=(unsaved.get(id)||1)-1;if(left)unsaved.set(id,left);else unsaved.delete(id);}};
 const saved=exclusive(async()=>{
  if(!keys)throw Error('已退出登录，修改没有保存');
  const touched=[];
  for(const {id,value} of entries){
   const envelope=await encrypt(keys.key,profile().id,id,value),item=cache.data.items.find(x=>x.id===id);
   touched.push([id,item,item?{...item}:null]);
   if(item){item.envelope=envelope;item.pending=true;}else cache.data.items.push({id,rev:0,envelope,pending:true});
  }
  try{await persist();}
  catch(e){for(const [id,item,previous] of touched){if(item)Object.assign(item,previous);else cache.data.items=cache.data.items.filter(x=>x.id!==id);}throw e;}
 });
 saved.then(()=>{release();settleErrors('save');syncSoon();},e=>{
  release();if(!keys)return;
  for(const {id,value,previous} of entries)if(plain.get(id)===value){if(previous)plain.set(id,previous);else plain.delete(id);}
  if(selected&&!plain.has(selected))selected=null;
  if(!editing){if(selected)showViewer();else openDefaultRecord();}
  renderList();notice('保存失败，已撤回这次修改：'+e.message,'error');
 });
 return saved;
}
function updateRecords(ids,change){
 const now=Date.now(),entries=[];
 for(const id of ids){const r=plain.get(id);if(r)entries.push({id,previous:r,value:{...r,...change(r),updated:now}});}
 return applyLocal(entries);
}
function toggleDone(id){
 const r=plain.get(id);if(!r||r.deleted)return;
 updateRecords([id],x=>({done:!x.done,doneAt:x.done?undefined:Date.now()}));
 if(id===selected&&!editing)showViewer();
 renderList();notice(r.done?'已标为未完成':'已完成');
}
function clearDone(ids){
 // A to-do open in the editor is left alone; saving it would bring it back from the trash.
 const gone=ids.filter(id=>!(editing&&id===selected));
 if(!gone.length||!confirm('把 '+gone.length+' 条已完成的待办移到回收站？'))return;
 updateRecords(gone,()=>({deleted:true}));
 if(gone.includes(selected)){selected=null;openDefaultRecord();}else renderList();
 notice('已移到回收站');
}
// Every to-do with the tag, finished ones included, goes to the trash (where each can be restored). With the tag gone,
// the tag filter shows all to-dos again.
function deleteTodoTag(tag){
 const ids=[...plain].filter(([id,r])=>r.kind==='todo'&&!r.deleted&&r.tag===tag&&!(editing&&id===selected)).map(([id])=>id);
 if(!ids.length)return;
 const done=ids.filter(id=>plain.get(id).done).length;
 if(!confirm('把标签“'+tag+'”的 '+ids.length+' 条待办'+(done?'（其中 '+done+' 条已完成）':'')+'移到回收站？'))return;
 updateRecords(ids,()=>({deleted:true}));
 if(ids.includes(selected)){selected=null;openDefaultRecord();}else renderList();
 rememberPlace();notice('已把 '+ids.length+' 条待办移到回收站');
}
// One record to the trash, or back from it. Choosing this from the right-click menu is the decision, so it does not ask
// again (the trash keeps it); unsaved edits to it still ask first.
function trashRecord(id,restore=false){
 const r=plain.get(id);if(!r||!!r.deleted!==restore)return;
 if(editing&&id===selected&&!mayLeave())return;
 updateRecords([id],()=>({deleted:!restore}));
 if(id===selected){selected=null;editing=false;dirty=false;openDefaultRecord();}else renderList();
 notice(restore?'已恢复':'已移到回收站，可在回收站恢复');
}
function togglePin(id){
 // While the record is being edited, pinning belongs to the form like the 置顶 button there.
 if(editing&&id===selected){$('pin').click();return;}
 const r=plain.get(id);if(!r)return;
 updateRecords([id],x=>({pinned:!x.pinned}));
 if(id===selected){pinned=!r.pinned;$('pin').setAttribute('aria-pressed',String(pinned));}
 renderList();notice(r.pinned?'已取消置顶':'已置顶');
}
// A row's right-click menu holds what its buttons and the record panel offer, then delete; in the trash, view and restore.
function recordMenu(id){
 const r=plain.get(id);if(!r)return [];
 const view={icon:'eye',label:'查看',run:()=>{if(mayLeave())loadEditor(id);}};
 if(r.deleted)return [view,null,{icon:'undo-2',label:'恢复',run:()=>trashRecord(id,true)}];
 if(r.kind==='page')return [{icon:'eye',label:'打开',run:()=>openNote(id)},{icon:r.pinned?'pin-off':'pin',label:r.pinned?'取消置顶':'置顶',run:()=>togglePin(id)},{icon:'copy',label:'复制全文',run:()=>copy(noteTools.noteText(r))},null,{icon:'trash-2',label:'删除',danger:true,run:()=>trashRecord(id)}];
 const items=[view,{icon:'pencil',label:'编辑',run:()=>{if(mayLeave())loadEditor(id,true);}}];
 if(r.kind==='todo')items.push({icon:r.done?'circle':'circle-check',label:r.done?'标为未完成':'标记完成',run:()=>toggleDone(id)});
 if(r.kind==='question')items.push({icon:'folder-input',label:r.inbox?'放到分类里':'改分类',run:()=>openPlace(id)});
 if(r.kind==='note')items.push({icon:'folder-input',label:'移动到文件夹…',run:()=>changeFolder(id)});
 items.push({icon:r.pinned?'pin-off':'pin',label:r.pinned?'取消置顶':'置顶',run:()=>togglePin(id)});
 if(r.kind==='password'){
  if(r.account)items.push({icon:'user-round',label:'复制账号',run:()=>copy(r.account)});
  if(r.password)items.push({icon:'key-round',label:'复制密码',run:()=>copy(r.password,true)});
 }else if(r.kind==='prompt'&&promptVariables(r.body).length)items.push({icon:'braces',label:'填充变量后复制',run:()=>openPromptDialog(r.body)});
 else if(r.kind==='config')items.push({icon:'copy',label:'复制配置',run:()=>copy(r.body)});
 else if(r.kind==='todo')items.push({icon:'copy',label:'复制文字',run:()=>copy([r.title,r.body].filter(Boolean).join('\n'))});
 else items.push({icon:'copy',label:r.body?'复制内容':'复制标题',run:()=>copy(r.body||r.title)});
 const link=firstLink(r);if(link)items.push({icon:'external-link',label:'用默认浏览器打开链接',run:()=>openLink(link)});
 items.push(null,{icon:'trash-2',label:'删除',danger:true,run:()=>trashRecord(id)});
 return items;
}
// Right-clicking a list row (or a to-do tag) opens this menu at the pointer; Shift+right-click still opens the browser's
// own menu. From the keyboard (the menu key) it opens under the focused row, and the arrow keys move through it. It
// closes on Escape, on a click elsewhere, and when anything scrolls or the window loses focus.
let menuTarget=null;
function closeRowMenu(){if($('row-menu').hidden)return;$('row-menu').hidden=true;menuTarget?.classList.remove('menu-target');menuTarget=null;}
function openRowMenu(event,target,items){
 if(event.shiftKey)return;
 event.preventDefault();closeRowMenu();
 const menu=$('row-menu');
 menu.replaceChildren(...items.map(item=>{
  if(!item){const line=document.createElement('div');line.className='row-menu-line';line.setAttribute('role','separator');return line;}
  const {icon,label,danger,run}=item,button=document.createElement('button'),symbol=document.createElement('i'),text=document.createElement('span');
  button.type='button';button.setAttribute('role','menuitem');button.classList.toggle('danger',!!danger);symbol.dataset.lucide=icon;text.textContent=label;button.append(symbol,text);
  button.addEventListener('click',()=>{closeRowMenu();guarded(run)();});return button;
 }));
 menuTarget=target;target.classList.add('menu-target');menu.hidden=false;refreshIcons();
 const keyboard=!event.clientX&&!event.clientY,box=target.getBoundingClientRect();
 const x=keyboard?box.left+16:event.clientX,y=keyboard?box.bottom:event.clientY;
 menu.style.left=Math.max(4,Math.min(x,innerWidth-menu.offsetWidth-4))+'px';menu.style.top=Math.max(4,Math.min(y,innerHeight-menu.offsetHeight-4))+'px';
 menu.querySelector('button')?.focus({preventScroll:true});
}
for(const list of ['recent-list','record-list'])$(list).addEventListener('contextmenu',event=>{
 const row=event.target.closest('.record'),id=row?.dataset.id,r=plain.get(id);if(!r)return;
 openRowMenu(event,row,recordMenu(id));
});
document.addEventListener('pointerdown',event=>{if(!$('row-menu').contains(event.target))closeRowMenu();},true);
document.addEventListener('keydown',event=>{
 if($('row-menu').hidden)return;
 if(event.key==='Escape'){event.preventDefault();event.stopPropagation();closeRowMenu();return;}
 if(!['ArrowDown','ArrowUp','Home','End'].includes(event.key))return;
 event.preventDefault();event.stopPropagation();
 const buttons=[...$('row-menu').querySelectorAll('button')],at=buttons.indexOf(document.activeElement);
 const next={ArrowDown:(at+1)%buttons.length,ArrowUp:(at-1+buttons.length)%buttons.length,Home:0,End:buttons.length-1}[event.key];
 buttons[next]?.focus();
},true);
document.addEventListener('scroll',closeRowMenu,true);window.addEventListener('blur',closeRowMenu);window.addEventListener('resize',closeRowMenu);
// Selecting a run of one character says how long it is, in a bubble at the upper right of the selection (of the box while
// writing: the place of the text inside it is not known). A hidden password is not counted.
// The bubble is kept here: it goes into an open dialog, and is not in the page any more once that one is taken away.
const runBox=$('run-count');
function showRuns(){
 const box=runBox,field=document.activeElement,typing=!!field?.matches('textarea,input')&&field.selectionStart<field.selectionEnd,selection=getSelection();
 const runs=field?.type==='password'?[]:sameRuns(typing?field.value.slice(field.selectionStart,field.selectionEnd):selection.toString());
 const area=!runs.length?null:typing?field.getBoundingClientRect():[...selection.getRangeAt(0).getClientRects()].find(rect=>rect.width);
 box.hidden=!area;if(!area)return;
 const host=document.querySelector('dialog[open]')||document.body;if(box.parentElement!==host)host.append(box);
 box.textContent='连续 '+runs.map(({char,count})=>count+' 个'+(char.trim()?' '+char:'空格')).join('、');
 const {width,height}=box.getBoundingClientRect(),above=area.top-height-4;
 box.style.left=Math.max(4,Math.min(typing?area.right-width:area.right-6,innerWidth-width-4))+'px';
 box.style.top=(above<4?area.bottom+4:above)+'px';
}
let runsFrame=0;
document.addEventListener('selectionchange',()=>{cancelAnimationFrame(runsFrame);runsFrame=requestAnimationFrame(showRuns);});
for(const [target,type] of [[document,'scroll'],[document,'focusout'],[window,'resize']])target.addEventListener(type,()=>{runBox.hidden=true;},true);
// The add box grows with its text up to about seven lines, then scrolls.
function fitTodoBox(box){box.style.height='';if(box.value&&box.scrollHeight>box.clientHeight)box.style.height=Math.min(box.scrollHeight,180)+'px';}
// A typed title is the to-do's title and the text box, all of it, its note. Without one, pasted text keeps its line
// breaks: the first line becomes the title and the rest the note. The to-do shows at once and the boxes are emptied so
// the next one can be typed (the tag box goes back to the tag being filtered by); if saving fails, the text comes back
// into the empty boxes. Markdown marks (# or **) stay out of the title; a paste that starts with a table keeps the
// whole table as the note and is named after its columns.
function addTodo(box,tagBox,titleBox){
 const text=box.value.replace(/\r\n?/g,'\n').trim(),typed=titleBox.value.trim();if(!text&&!typed||!keys)return;
 const cut=text.indexOf('\n'),first=(cut<0?text:text.slice(0,cut)).trim(),table=first.startsWith('|')||tabCells(first)>=2;
 const title=typed||plainText(first).trim()||first,body=typed||table?text:cut<0?'':text.slice(cut+1).replace(/^(?:[ \t]*\n)+/,'').trimEnd();
 const tag=tagBox.value.trim();box.value='';titleBox.value='';fitTodoBox(box);tagBox.value=todoTag;
 if(document.activeElement===box)titleBox.focus();
 const now=Date.now(),value={kind:'todo',title,body,tag,pinned:false,account:'',password:'',site:'',done:false,deleted:false,created:now,updated:now};
 applyLocal([{id:crypto.randomUUID(),value}]).catch(()=>{if(!box.value&&!titleBox.value){box.value=text;titleBox.value=typed;fitTodoBox(box);}});
 renderList();
 if(todoTag&&tag!==todoTag)notice('已添加到'+(tag?'标签“'+tag+'”':'无标签')+'；现在只显示“'+todoTag+'”');
}
async function copy(text,secret=false){
 if(!text){notice('没有可复制的内容');return;}
 await navigator.clipboard.writeText(text);notice(secret?'已复制密码，30 秒后尝试清除剪贴板':'已复制');
 if(secret){clearTimeout(clipboardTimer);clipboardTimer=setTimeout(async()=>{try{if(await navigator.clipboard.readText()===text)await navigator.clipboard.writeText('');}catch{notice('浏览器未允许自动清除剪贴板，请手动覆盖已复制的密码','keep');}},30000);}
}
function guarded(fn){return async event=>{try{await fn(event);}catch(e){notice(e.message,'error');}};}
// Web addresses in notes become links (rich.js). They open in the default browser through the local backend, since
// this window runs on its own browser profile, not the one the user browses with.
async function openLink(href){await api('/api/open-url',{method:'POST',body:{url:href}});notice('已用默认浏览器打开');}
setLinkOpener(href=>guarded(()=>openLink(href))());
$('lang').replaceChildren(...formats.map(([value,label])=>Object.assign(document.createElement('option'),{value,textContent:label})));
function backupData(raw){
 const data=raw?.format==='tnotes-encrypted-backup-v1'?raw.data:null,p=data?.profile;
 const envelope=e=>!!e&&typeof e.iv==='string'&&typeof e.data==='string';
 if(!p||typeof p.id!=='string'||typeof p.name!=='string'||typeof p.salt!=='string'||!envelope(p.check)||!Array.isArray(data.items)||!data.items.every(x=>x&&typeof x.id==='string'&&envelope(x.envelope)))throw Error('这不是有效的 T Notes 加密备份文件');
 return data;
}
async function readBackup(file){
 if(file.size>32*1024*1024)throw Error('备份文件过大，无法读取');
 let raw;try{raw=JSON.parse(await file.text());}catch{throw Error('这不是有效的 T Notes 加密备份文件');}
 return backupData(raw);
}
// Merging never overwrites: records this computer lacks come back as they were, and records
// whose content differs are added beside the current version as a copy.
async function importBackup(file){
 const data=await readBackup(file);
 if(data.profile.id!==profile().id)throw Error('这个备份属于另一个资料库（'+data.profile.name+'），不能合并到当前资料库');
 const incoming=[];
 try{for(const item of data.items)incoming.push([item,await decrypt(keys.key,profile().id,item.id,item.envelope)]);}
 catch{throw Error('备份内容校验失败，文件可能已损坏，未导入任何记录');}
 let restored=0,copies=0;
 await exclusive(async()=>{
  const before=cache.data.items.length,added=[],known=new Set([...plain.values()].map(textOf));
  for(const [item,value] of incoming){
   const local=plain.get(item.id);
   if(!local){
    // Revision 0 marks it as a new write: a server that lost the record accepts it, one that still has it matches the ciphertext.
    cache.data.items.push({id:item.id,rev:0,envelope:item.envelope,pending:true});added.push([item.id,value]);known.add(textOf(value));restored++;continue;
   }
   if(value.deleted||textOf(local)===textOf(value))continue;
   const duplicate={...value,title:value.title+'（备份副本）',pinned:false,deleted:false,updated:Date.now()};
   // Importing the same file twice must not pile up copies.
   if(known.has(textOf(duplicate)))continue;
   const id=crypto.randomUUID();
   cache.data.items.push({id,rev:0,envelope:await encrypt(keys.key,profile().id,id,duplicate),pending:true});added.push([id,duplicate]);known.add(textOf(duplicate));copies++;
  }
  if(!added.length)return;
  try{await persist();}catch(e){cache.data.items.length=before;throw e;}
  for(const [id,value] of added)plain.set(id,value);
 });
 if(restored+copies){if(editing)renderList();else openDefaultRecord();void sync();}
 return {restored,copies};
}
function setRestoring(data){
 restoring=data;
 $('restore-hint').hidden=!data;$('username').readOnly=!!data;$('auth-mode').hidden=!!data;
 $('restore-backup').textContent=data?'取消恢复':'从加密备份恢复';
 $('auth-submit').querySelector('span').textContent=data?'恢复资料库':createMode?'创建加密资料库':'登录资料库';
 if(data){
  $('username').value=data.profile.name;$('auth-error').textContent='';
  $('restore-hint').textContent='已选择备份“'+data.profile.name+'”，共 '+data.items.length+' 条记录。输入它的主密码完成恢复。';$('master').focus();
 }
}
function showBackup(info){
 $('backup-dir').value=info.dir;
 const summary=info.latest?'最近一次 '+new Date(info.latest.time).toLocaleString([],{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'})+' · 共 '+info.count+' 份':'尚未生成备份，创建资料库后自动开始';
 $('backup-state').textContent=info.error?'上次备份失败：'+info.error:summary;
}
async function loadBackup(){try{showBackup(await api('/api/backup'));}catch(e){$('backup-state').textContent=e.message;}}
function clearUnlocked(){
 stockView?.reset();
 notebook?.close();pictures?.close();notebook=pictures=null;notebookPlace=undefined;
 if(!library)closeBig();keys=null;token=null;plain.clear();selected=null;dirty=false;editing=false;remembered=false;lastSyncError='';
 $('master').value='';$('master-confirm').value='';$('workspace').hidden=true;$('auth-screen').hidden=false;$('lock-state').textContent='未登录';
 for(const id of [...fields,'prompt-output','view-password','search','quick-search','tag-filter','todo-add-quick','todo-add-library','todo-title-quick','todo-title-library','todo-tag-quick','todo-tag-library'])$(id).value='';
 todoTag='';for(const id of ['todo-add-quick','todo-add-library'])fitTodoBox($(id));
 memoAt='';closeMemoAsk();memoAnswers.clear();memos.close();memoTree.clear();$('memo-quick').replaceChildren();$('folder').replaceChildren();
 bankPlace={inbox:false,category:'',sub:''};placeForm.set({});roundsAt=0;writtenSeen='';clearTimeout(roundsTimer);
 for(const id of ['bank-tree','bank-quick','bank-place','bank-count','read-bank','read-inbox-text','place-fields','bank-hint'])$(id).replaceChildren();
 for(const id of ['todo-tags-quick','todo-tags-library','todo-tag-list'])$(id).replaceChildren();
 for(const menu of document.querySelectorAll('.todo-tag-menu')){menu.hidden=true;menu.replaceChildren();}
 for(const id of ['read-title','read-body','read-tag','read-when','read-account','read-site','read-format','read-lines'])$(id).textContent='';
 for(const {rows} of Object.values(lists))rows.clear();
 $('variables').replaceChildren();$('read-code').replaceChildren();
 for(const d of document.querySelectorAll('dialog[open]'))d.close();closeRowMenu();
 for(const id of ['view','lock','sync-now','export','import','backup-now'])$(id).disabled=true;
 status('已退出登录');notice('');
}
async function lockInner(){
 if(!keys)return;if(dirty)await saveInner();
 await api('/api/session',{method:'DELETE'});
 clearUnlocked();channel.postMessage({type:'logout'});
}
function authMode(){
 createMode=!createMode;$('confirm-row').hidden=!createMode;$('create-warning').hidden=!createMode;
 $('master-confirm').required=createMode;$('auth-submit').querySelector('span').textContent=createMode?'创建加密资料库':'登录资料库';
 $('auth-mode').textContent=createMode?'已有资料库，返回登录':'创建新资料库';
 $('master').autocomplete=createMode?'new-password':'current-password';$('auth-error').textContent='';
}
async function finishLogin(){
 plain=await decryptAll(cache.data.items);if(createMode)authMode();
 $('master').value='';$('master-confirm').value='';$('auth-screen').hidden=true;$('workspace').hidden=false;$('lock-state').textContent=profile().name;
 $('restore-backup').hidden=true;
 for(const id of ['view','lock','sync-now','export','import','backup-now'])$(id).disabled=false;
 restorePlace();status('本机已登录');
 if(!library)$('quick-search').focus({preventScroll:true});
 void takeMemos();
}
$('auth-form').addEventListener('submit',async event=>{
 event.preventDefault();if(busy)return;busy=true;$('auth-submit').disabled=true;$('auth-error').textContent='';
 try {
  const name=$('username').value.trim(),master=$('master').value;
  const remember=!!config.rememberSupported&&$('remember').checked;
  cache=await api('/api/cache');
  if(restoring){
   if(cache.data)throw Error('本机已有资料库。请先登录，再到“同步与备份”中导入这个备份。');
   const p=restoring.profile;keys=await derive(master,p.salt,remember);
   // Nothing is written until the master password has verified every record in the file.
   try{
    if((await decrypt(keys.key,p.id,'check',p.check)).ok!=='tnotes-v1')throw Error('check');
    for(const item of restoring.items)await decrypt(keys.key,p.id,item.id,item.envelope);
   }catch{throw Error('主密码错误，或备份文件已损坏');}
   // Revision 0 and pending: a server that lost the vault receives every record again, and one
   // that still has it matches them by ciphertext without creating duplicates.
   cache.data={profile:p,items:restoring.items.map(x=>({id:x.id,rev:0,envelope:x.envelope,pending:true})),enrolled:false,lastSync:null};
   await persist();setRestoring(null);
  } else if(createMode){
   if(cache.data)throw Error('本机已有资料库，请先使用原资料库登录并导出备份，不会覆盖现有数据。');
   if(master.length<12)throw Error('主密码至少 12 个字符，建议使用不重复的长口令。');
   if(master!==$('master-confirm').value)throw Error('两次主密码不一致');
   const p={id:crypto.randomUUID(),name,salt:randomSalt(),kdf:'pbkdf2-sha256-hkdf-v1'};
   keys=await derive(master,p.salt,remember);p.check=await encrypt(keys.key,p.id,'check',{ok:'tnotes-v1'});
   if(config.remote){if(!config.enrollment)throw Error('此电脑没有首次初始化授权。已有资料库请返回登录。');await api('/v1/register',{method:'POST',body:{...p,auth:keys.auth}});config.enrollment=false;}
   cache.data={profile:p,items:[],enrolled:!!config.remote,lastSync:null};await persist();
  } else {
   if(cache.data&&cache.data.profile.name!==name)throw Error('此电脑已有其他资料库，不能直接覆盖。请使用已缓存的资料库名称。');
   let p=cache.data?.profile;
   if(!p){if(!config.remote)throw Error('本机没有资料库且服务器尚未配置');p=await api('/v1/profile?name='+encodeURIComponent(name));}
   keys=await derive(master,p.salt,remember);let check;
   try{check=await decrypt(keys.key,p.id,'check',p.check);}catch{throw Error('主密码错误或资料库数据损坏');}
   if(check.ok!=='tnotes-v1')throw Error('资料库校验失败');
   if(!cache.data){cache.data={profile:p,items:[],enrolled:true,lastSync:null};await persist();}
  }
  try {
   if(remember){await api('/api/session',{method:'PUT',body:{version:1,vaultId:profile().id,encryptionKey:keys.material,auth:keys.auth}});remembered=true;}
   else{await api('/api/session',{method:'DELETE'});remembered=false;}
  }catch{notice('本次登录成功，但未能记住这台电脑。下次打开仍需要主密码。','keep');}
  keys.material=null;
  await finishLogin();void sync();
 }catch(e){keys=null;token=null;$('auth-error').textContent=e.message;}
 finally{busy=false;$('auth-submit').disabled=false;}
});
$('auth-mode').addEventListener('click',authMode);
$('restore-backup').addEventListener('click',()=>{if(restoring)setRestoring(null);else $('restore-file').click();});
$('restore-file').addEventListener('change',async event=>{
 const file=event.target.files[0];event.target.value='';if(!file)return;
 try{const data=await readBackup(file);if(createMode)authMode();setRestoring(data);}
 catch(e){$('auth-error').textContent=e.message;}
});
$('view').addEventListener('click',()=>setView(!library));$('open-library').addEventListener('click',()=>setView(true));
$('lock').addEventListener('click',guarded(async()=>{await saveNotebook();if(!notebook?.touched())await exclusive(lockInner);}));
$('save').addEventListener('click',guarded(save));$('sync-now').addEventListener('click',guarded(()=>sync(true)));
for(const id of ['new-record','quick-new','new-from-empty'])$(id).addEventListener('click',()=>{if(mayLeave())resetEditor();});
$('edit').addEventListener('click',()=>{if(selected)loadEditor(selected,true);});
$('back-to-list').addEventListener('click',showQuickList);
$('cancel-edit').addEventListener('click',()=>{if(mayLeave()){if(selected)loadEditor(selected);else openDefaultRecord();}});
for(const id of fields)$(id).addEventListener('input',markDirty);
$('body').addEventListener('input',formatHint);
// A box is fitted again as it is typed in and whenever its width changes (window size, library or quick view, the
// reading width), since that changes how its lines wrap.
const fittedWidth=new WeakMap(),widthWatch=new ResizeObserver(entries=>{
 for(const {target,contentRect} of entries){const width=Math.round(contentRect.width);if(fittedWidth.get(target)!==width){fittedWidth.set(target,width);fitText(target);}}
});
for(const id of ['body','note']){$(id).addEventListener('input',()=>fitText($(id)));widthWatch.observe($(id));}
for(const id of ['body','note','todo-add-quick','todo-add-library'])$(id).addEventListener('paste',event=>{
 if(id==='body'&&$('kind').value==='config')return;
 if(id==='body'&&$('kind').value==='question')pasteAnswer(event,{title:$('title'),body:$('body'),catalog:bankCatalog(),suggest:place=>{if(!placeChosen)placeForm.set(place);}});
 else pasteRich(event);
});
$('kind').addEventListener('change',()=>{markDirty();categorySelection($('kind').value);updateKind();renderList();});
$('pin').addEventListener('click',guarded(async()=>{
 if(editing){pinned=!pinned;markDirty();$('pin').setAttribute('aria-pressed',String(pinned));return;}
 if(!selected)return;
 const id=selected;updateRecords([id],r=>({pinned:!r.pinned}));loadEditor(id);
}));
$('done').addEventListener('click',guarded(()=>selected&&toggleDone(selected)));
for(const [button,input] of [['reveal','password'],['view-reveal','view-password']])$(button).addEventListener('click',()=>{$(input).type=$(input).type==='password'?'text':'password';});
$('generate').addEventListener('click',()=>{
 const alphabet='ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*';let result='';
 while(result.length<22){const [n]=crypto.getRandomValues(new Uint8Array(1));if(n<Math.floor(256/alphabet.length)*alphabet.length)result+=alphabet[n%alphabet.length];}
 $('password').value=result;markDirty();
});
$('copy').addEventListener('click',guarded(()=>copy($('body').value)));
$('copy-code').addEventListener('click',guarded(()=>copy(plain.get(selected)?.body||'')));
for(const id of ['copy-account','view-copy-account'])$(id).addEventListener('click',guarded(()=>copy($('account').value)));
for(const id of ['copy-password','view-copy-password'])$(id).addEventListener('click',guarded(()=>copy($('password').value,true)));
$('delete').addEventListener('click',guarded(async()=>{
 if(!selected)return;if(!mayLeave())return;const r=plain.get(selected),restoreRecord=!!r.deleted;
 if(!confirm(restoreRecord?'恢复这条记录？':'将这条记录移到回收站？'))return;
 updateRecords([selected],()=>({deleted:!restoreRecord}));
 selected=null;editing=false;dirty=false;openDefaultRecord();notice(restoreRecord?'已恢复':'已移到回收站');
}));
document.querySelectorAll('[data-filter]').forEach(b=>b.addEventListener('click',()=>chooseCategory(b.dataset.filter)));
document.querySelectorAll('[data-quick-filter]').forEach(b=>b.addEventListener('click',()=>chooseCategory(b.dataset.quickFilter)));
for(const id of ['search','quick-search','tag-filter'])$(id).addEventListener('input',renderList);
// Enter adds the to-do, from the title, text or tag box; Shift+Enter or Ctrl+Enter starts a new line in the text box
// (from the title it goes on to the text box).
// While an input method is composing, Enter only confirms the candidate. Escape closes the tag list, empties the title
// or text box, or puts the tag box back to the tag being filtered by.
// The tag box opens a list of the tags to-dos have used: all of them on focus or with the arrow, narrowed while typing.
// Several lines pasted into the one-line title box go to the text box instead, so no line break is lost.
for(const [boxId,tagId,titleId] of [['todo-add-quick','todo-tag-quick','todo-title-quick'],['todo-add-library','todo-tag-library','todo-title-library']]){
 const box=$(boxId),tagBox=$(tagId),titleBox=$(titleId),menu=tagBox.parentElement.querySelector('.todo-tag-menu'),arrow=tagBox.parentElement.querySelector('.todo-tag-open');
 titleBox.addEventListener('paste',event=>{
  const text=event.clipboardData?.getData('text/plain')||'';if(!/\n/.test(text.trim()))return;
  event.preventDefault();box.focus();box.setSelectionRange(box.value.length,box.value.length);
  document.execCommand('insertText',false,(box.value&&!box.value.endsWith('\n')?'\n':'')+(richPaste(event.clipboardData)??text));fitTodoBox(box);
 });
 const closeMenu=()=>{menu.hidden=true;};
 const showMenu=(typed=false)=>{
  const query=typed?tagBox.value.trim().toLowerCase():'',current=tagBox.value.trim();
  const tags=todoTagHistory().filter(tag=>tag.toLowerCase().includes(query));
  menu.replaceChildren(...tags.map(tag=>{
   const option=document.createElement('button');option.type='button';option.textContent=tag;option.classList.toggle('active',tag===current);
   // Pressing keeps the focus in the tag box, so choosing does not close the list before the click lands.
   option.addEventListener('mousedown',event=>event.preventDefault());
   option.addEventListener('click',()=>{tagBox.value=tag;closeMenu();titleBox.focus();});
   return option;
  }));
  menu.hidden=!tags.length;
 };
 tagBox.addEventListener('focus',()=>showMenu());tagBox.addEventListener('input',()=>showMenu(true));tagBox.addEventListener('blur',closeMenu);
 arrow.addEventListener('mousedown',event=>event.preventDefault());
 arrow.addEventListener('click',()=>{if(!menu.hidden)closeMenu();else if(document.activeElement===tagBox)showMenu();else tagBox.focus();});
 box.addEventListener('input',()=>fitTodoBox(box));
 for(const field of [box,tagBox,titleBox])field.addEventListener('keydown',event=>{
  if(event.isComposing)return;
  if(event.key==='Enter'&&field===box&&(event.shiftKey||event.ctrlKey)){if(event.ctrlKey){event.preventDefault();document.execCommand('insertText',false,'\n');}return;}
  // In the one-line title, a new line means going on to the text under it.
  if(event.key==='Enter'&&field===titleBox&&(event.shiftKey||event.ctrlKey)){event.preventDefault();box.focus();return;}
  if(event.key==='Enter'){event.preventDefault();closeMenu();addTodo(box,tagBox,titleBox);return;}
  if(event.key!=='Escape')return;
  if(field===tagBox&&!menu.hidden){event.stopPropagation();closeMenu();}
  else if(field===box&&box.value){event.stopPropagation();box.value='';fitTodoBox(box);}
  else if(field===titleBox&&titleBox.value){event.stopPropagation();titleBox.value='';}
  else if(field===tagBox&&tagBox.value!==todoTag){event.stopPropagation();tagBox.value=todoTag;}
 });
}
$('notice').addEventListener('click',()=>notice(''));
$('error-log').addEventListener('click',()=>{drawErrors();$('error-dialog').showModal();});
$('error-clear').addEventListener('click',()=>{errorLog=[];keepErrors();drawErrors();});
showErrors();
$('settings').addEventListener('click',()=>{
 $('server-url').textContent=config.remote||'尚未配置';$('pending-count').textContent=pending();
 $('remember-state').textContent=remembered?'已记住这台电脑 · Windows 用户加密保护':'未记住登录';
 $('settings-dialog').showModal();void loadBackup();
});
document.querySelectorAll('[data-close]').forEach(b=>b.addEventListener('click',()=>$(b.dataset.close).close()));
// A message still showing when its dialog closes moves back to the page instead of vanishing with it.
document.querySelectorAll('dialog').forEach(dialog=>dialog.addEventListener('close',()=>{if(dialog.contains($('notice')))document.body.append($('notice'));}));
$('backup-dir-save').addEventListener('click',guarded(async()=>{
 showBackup(await api('/api/backup',{method:'PUT',body:{dir:$('backup-dir').value.trim()}}));notice('备份文件夹已更新');
}));
$('backup-now').addEventListener('click',guarded(async()=>{
 await saveNotebook();
 // Waiting in the queue also lets changes still being saved in the background land first.
 await exclusive(async()=>{if(dirty)await saveInner();});
 const info=await api('/api/backup',{method:'POST'});showBackup(info);notice('已备份到 '+info.dir);
}));
$('export').addEventListener('click',guarded(async()=>{
 await saveNotebook();
 await exclusive(async()=>{if(dirty)await saveInner();});
 const raw=JSON.stringify({format:'tnotes-encrypted-backup-v1',data:cache.data});
 const url=URL.createObjectURL(new Blob([raw],{type:'application/json'}));const a=document.createElement('a');
 a.href=url;a.download='tnotes-encrypted-'+new Date().toISOString().slice(0,10)+'.json';a.click();
 setTimeout(()=>URL.revokeObjectURL(url),1000);notice('已导出加密备份；恢复时仍需要主密码。');
}));
$('import').addEventListener('click',()=>$('import-file').click());
$('import-file').addEventListener('change',guarded(async event=>{
 const file=event.target.files[0];event.target.value='';if(!file||!keys)return;
 const {restored,copies}=await importBackup(file);$('settings-dialog').close();
 notice(restored+copies?'导入完成：恢复 '+restored+' 条记录，另存 '+copies+' 条“备份副本”。':'备份中的记录本机都已存在，没有需要导入的内容。','keep');
}));
$('fill-prompt').addEventListener('click',()=>openPromptDialog($('body').value));
$('copy-prompt').addEventListener('click',guarded(async()=>{await copy($('prompt-output').value);$('prompt-dialog').close();}));
document.addEventListener('keydown',event=>{
 const key=event.key.toLowerCase(),open=!!document.querySelector('dialog[open]');
 if((event.ctrlKey||event.metaKey)&&!event.altKey&&['s','n','t','f'].includes(key)){
  // An app window hands these to the page first. Left alone they open the browser's save dialog,
  // its find bar, or a second browser window, which this tool must never have.
  event.preventDefault();
  if(event.shiftKey||!keys||open)return;
  if(inNotebook()){if(key==='s')void notebook?.save();else if(key==='n')notebook?.create();else if(key==='f')notebook?.find();return;}
  if(key==='s'){if(editing&&!$('save').disabled)$('save').click();}
  else if(key==='n'){if(mayLeave())resetEditor();}
  else if(key==='f')focusSearch();
  return;
 }
 if(event.key==='Escape'&&!event.isComposing&&keys&&!open){
  if(inNotebook()){if(notebook?.editing())notebook.cancel();else notebook?.clearSearch();}
  else if(editing)$('cancel-edit').click();
  else if(!library&&!document.body.classList.contains('quick-list'))showQuickList();
  else{const box=library?$('search'):$('quick-search');if(box.value){box.value='';renderList();}}
 }
});
setInterval(()=>{if(keys&&config.remote&&!syncing)void sync();},30000);
setInterval(()=>void takeMemos(),15000);
document.addEventListener('visibilitychange',()=>{if(!document.hidden)void takeMemos();});
// Rounds marked for the bank since the page opened show up while it is open.
setInterval(()=>{if(keys&&inBank()&&!document.hidden)void takeRounds(true);},120000);
// Lessons from conversations held since the page opened show up while 语法学习 is open.
setInterval(()=>{if(keys&&inGrammar()&&!document.hidden)void loadGrammar(true);},120000);
window.addEventListener('online',()=>{if(keys)void sync();});
window.addEventListener('beforeunload',event=>{if(dirty||notebook?.touched()||unsaved.size){event.preventDefault();event.returnValue='';}});
// The toolbar changes to a new version by itself and closes this window for it. The title tells it what is not saved.
function showUnsaved(){
 const open=dirty||notebook?.touched()||unsaved.size||['todo-add-quick','todo-add-library'].some(id=>$(id).value.trim());
 const title='T Notes v4'+(open?' · 未保存':'');if(document.title!==title)document.title=title;
}
setInterval(showUnsaved,2000);
document.addEventListener('visibilitychange',showUnsaved);
window.addEventListener('pagehide',rememberPlace);
for(const [view,{box}] of Object.entries(lists))box.addEventListener('scroll',()=>{listScroll[view]=box.scrollTop;rememberPlaceSoon();});
channel.onmessage=event=>{
 if(event.data.type==='logout'){
  void exclusive(async()=>{remembered=false;if(dirty||notebook?.touched())notice('另一窗口已退出登录。请先保存当前修改，再退出此窗口，避免丢失内容。','error');else clearUnlocked();});return;
 }
 if(event.data.version>cache.version&&keys)notice('另一窗口更新了记录。为避免覆盖，请退出后重新登录，再继续编辑。','error');
};
// A remembered login opens the vault without the master password. Right after Windows sign-in or a backend restart
// the local backend, or the Windows protection it unlocks the login with, may not answer yet; that is retried for
// about 20 seconds instead of falling back to the login screen. Only a definite answer (no remembered login, or one
// that does not match the vault) asks for the password.
for(let attempt=1;;attempt++){
 try{
  config=await api('/api/config');cache=await api('/api/cache');
  if(config.stocks){
   const {createStockView}=await import('./stocks.js');
   stockView=createStockView($('stock-page'),api,()=>{
    if(!config.remote||!keys)return null;
    const mine=keys;
    return {vault:profile().id,key:mine.key,remembered,read:async()=>{
     if(!token)await (syncing||sync());
     if(keys!==mine||!token)throw loggedOut;
     return api('/api/stocks/cloud');
    },write:body=>{
     if(keys!==mine||!token)throw loggedOut;
     return api('/api/stocks/cloud',{method:'PUT',body});
    }};
   });
   document.querySelector('[data-filter="stocks"]').hidden=false;
   const quick=document.createElement('button');quick.textContent='stocker';
   quick.onclick=()=>chooseCategory('stocks');
   document.querySelector('.quick-filters').append(quick);
  }
  if(cache.data)$('username').value=cache.data.profile.name;
  // Restoring is only offered where it cannot overwrite anything: a computer without a vault.
  $('restore-backup').hidden=!!cache.data;
  $('remember-row').hidden=!config.rememberSupported;$('remember').checked=!!config.rememberSupported;
  $('connection-hint').textContent=config.remote?'已配置加密同步服务':'本机离线模式 · 可在部署后启用同步';
  const saved=await api('/api/session');
  if(saved.session&&cache.data){
   keys=await restore(saved.session);
   const check=await decrypt(keys.key,profile().id,'check',profile().check);
   if(check.ok!=='tnotes-v1')throw Error('本机登录记忆校验失败，请重新登录');
   remembered=true;$('auth-error').textContent='';await finishLogin();void sync();
  }
  break;
 }catch(e){
  keys=null;token=null;
  if(!e.transient||attempt>=14){$('auth-error').textContent=e.message;break;}
  $('auth-error').textContent='正在连接本机后台，自动登录中…';
  await new Promise(resolve=>setTimeout(resolve,1500));
 }
}
busy=false;$('auth-submit').disabled=false;
refreshIcons();
