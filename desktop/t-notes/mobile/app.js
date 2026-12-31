// T Notes on the phone. The same vault as the desktop: the same encryption (crypto.js) and the same way of showing
// records (rich.js), synced with the same server. Records are decrypted only here; the server and the network only
// ever see ciphertext. Layout: design A (list + bottom tab bar), rows slide left for pin and delete, and a record opens
// in a sheet that slides up from the bottom.
import {derive,encrypt,decrypt,serverRecords,unb64} from './crypto.js';
import {detectLang,formatNames,formatOf,formats,longList,pasteRich,plainText,promptVariables,renderCode,renderRich,renderSite,richPaste,shortTime,tabCells} from './rich.js';
import {entrySummary,fetchBooks,groupEntries,readBooks,renderEntryList,renderLessons,sourceBadge} from './grammar.js';
import {folderTools,inPlace,looksSecret,memoFolders,outside,placeOn} from './folders.js';
import {icon as noteIcon} from './noteicons.js';
import {catalogOf,codeHint,countOf,countPlaces,hiddenKinds,keepBoth,levels,listQuestions,markCode,none,pasteAnswer,placeName,placePicker,renderAnswer,renderNote,splitQuestion,types} from './bank.js';

const $=id=>document.getElementById(id);
const names={note:'备忘录',prompt:'AI 提示词',password:'账号密码',todo:'待办',config:'配置',question:'题目',page:'笔记'};
const marks={note:'记',prompt:'词',password:'账',config:'码',todo:'办',question:'题',page:'本'};
const recordChips=[['all','全部'],['note','备忘录'],['prompt','提示词'],['password','账号'],['config','配置'],['pinned','置顶']];

// Icons: lucide shapes (ISC licence, see LUCIDE-LICENSE.txt on the desktop), drawn as inline SVG.
const ICONS={
 'trending-up':'<path d="M16 7h6v6"/><path d="m22 7-8.5 8.5-5-5L2 17"/>',
 search:'<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
 plus:'<path d="M5 12h14"/><path d="M12 5v14"/>',
 cloud:'<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/>',
 copy:'<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
 pin:'<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
 'pin-off':'<path d="M12 17v5"/><path d="M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"/><path d="m2 2 20 20"/><path d="M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"/>',
 trash:'<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
 undo:'<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11"/>',
 pencil:'<path d="M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/><path d="m15 5 4 4"/>',
 circle:'<circle cx="12" cy="12" r="10"/>',
 'circle-check':'<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>',
 eye:'<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
 key:'<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/><circle cx="16.5" cy="7.5" r=".5" fill="currentColor"/>',
 user:'<circle cx="12" cy="8" r="5"/><path d="M20 21a8 8 0 0 0-16 0"/>',
 lock:'<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
 layers:'<path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/>',
 'list-checks':'<path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>',
 'arrow-left':'<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
 share:'<path d="M12 2v13"/><path d="m16 6-4-4-4 4"/><path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8"/>',
 'chevron-right':'<path d="m9 18 6-6-6-6"/>',
 'chevron-left':'<path d="m15 18-6-6 6-6"/>',
 refresh:'<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
 'chevron-down':'<path d="m6 9 6 6 6-6"/>',
 'notebook-text':'<path d="M2 6h4"/><path d="M2 10h4"/><path d="M2 14h4"/><path d="M2 18h4"/><rect width="16" height="20" x="4" y="2" rx="2"/><path d="M9.5 8h5"/><path d="M9.5 12H16"/><path d="M9.5 16H14"/>',
 'square-code':'<path d="M10 9.5 8 12l2 2.5"/><path d="m14 9.5 2 2.5-2 2.5"/><rect width="18" height="18" x="3" y="3" rx="2"/>',
 dices:'<rect width="12" height="12" x="2" y="10" rx="2" ry="2"/><path d="m17.92 14 3.5-3.5a2.24 2.24 0 0 0 0-3l-5-4.92a2.24 2.24 0 0 0-3 0L10 6"/><path d="M6 18h.01"/><path d="M10 14h.01"/><path d="M15 6h.01"/><path d="M18 9h.01"/>',
 link:'<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>',
 braces:'<path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"/><path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/>'
};
function icon(name){
 const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
 for(const [key,value] of Object.entries({viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':'2','stroke-linecap':'round','stroke-linejoin':'round','aria-hidden':'true'}))svg.setAttribute(key,value);
 svg.innerHTML=ICONS[name]||'';return svg;
}
// A small element builder: el('div',{class:'x',onClick:fn},child,…). Text goes in as text, never as HTML.
function el(tag,props={},...children){
 const node=document.createElement(tag);
 for(const [key,value] of Object.entries(props||{})){
  if(value===undefined||value===null||value===false)continue;
  if(key.startsWith('on'))node.addEventListener(key.slice(2).toLowerCase(),value);
  else if(key==='class')node.className=value;
  else if(key==='text')node.textContent=value;
  else node.setAttribute(key,value===true?'':value);
 }
 for(const child of children.flat())if(child!==null&&child!==undefined&&child!==false)node.append(child);
 return node;
}
const button=(props,...children)=>el('button',{type:'button',...props},...children);

// ---- Storage on the phone: the encrypted records (IndexedDB, so a vault of many megabytes fits) and, when the
// phone is remembered, the encryption key as a key the page can use but never read out.
const dbReady=new Promise(resolve=>{
 try{const request=indexedDB.open('tnotes-mobile',1);request.onupgradeneeded=()=>request.result.createObjectStore('kv');request.onsuccess=()=>resolve(request.result);request.onerror=()=>resolve(null);}
 catch{resolve(null);}
});
async function kv(mode,action){
 const db=await dbReady;if(!db)return undefined;
 return new Promise((resolve,reject)=>{const tx=db.transaction('kv',mode),request=action(tx.objectStore('kv'));tx.oncomplete=()=>resolve(request.result);tx.onerror=()=>reject(tx.error);tx.onabort=()=>reject(tx.error);});
}
const kvGet=key=>kv('readonly',store=>store.get(key)).catch(()=>undefined);
const kvSet=(key,value)=>kv('readwrite',store=>store.put(value,key));
const kvDel=key=>kv('readwrite',store=>store.delete(key)).catch(()=>undefined);

let cache=null,keys=null,token=null,lastSyncError='',syncTimer=null,syncing=false,drawnOn='';
const plain=new Map(),unsaved=new Map();
let serial=Promise.resolve();
function exclusive(task){const next=serial.then(task,task);serial=next.catch(()=>{});return next;}
const saveCache=()=>kvSet('cache',cache);
const pending=()=>cache?cache.items.filter(item=>item.pending).length:0;

// ---- Server
const serverErrors={'Invalid credentials':'资料库名称或主密码不对','Vault not found':'服务器上没有这个资料库','Please wait before retrying':'尝试太频繁，请过一分钟再试','Vault quota exceeded':'资料库已满','Session expired':'登录已过期','Busy':'服务器忙，请稍后再试'};
async function api(path,{method='GET',body}={}){
 const headers={};if(token)headers.Authorization='Bearer '+token;if(body)headers['Content-Type']='application/json';
 let response;
 try{response=await fetch(path,{method,headers,body:body?JSON.stringify(body):undefined,cache:'no-store',credentials:'omit'});}
 catch{throw Object.assign(Error('连不上服务器，修改先保存在手机里，联网后会自动同步'),{offline:true});}
 let data;try{data=await response.json();}catch{throw Error('服务器返回了无法识别的响应');}
 if(!response.ok){const error=Error(serverErrors[data.error]||data.error||'操作失败');error.status=response.status;throw error;}
 return data;
}

// ---- Messages: short notes float above the tab bar; errors go to 我的 › 错误日志 (a red dot says there are some),
// struck out once a later save or sync works, as on the desktop.
let toastTimer;
function toast(text){const box=$('toast');clearTimeout(toastTimer);box.textContent=text;box.classList.add('show');toastTimer=setTimeout(()=>box.classList.remove('show'),2200);}
const errorKey='tnotes-mobile-errors';let errorLog=[];
try{const saved=JSON.parse(localStorage.getItem(errorKey)||'[]');if(Array.isArray(saved))errorLog=saved.filter(e=>e&&typeof e.text==='string'&&Number.isFinite(e.at)).slice(0,100);}catch{}
function keepErrors(){try{localStorage.setItem(errorKey,JSON.stringify(errorLog));}catch{}renderBadges();if(meView==='errors')renderMeSub();}
function logError(text,kind='save'){errorLog.unshift({at:Date.now(),text,kind});errorLog.length=Math.min(errorLog.length,100);keepErrors();}
function settleErrors(kind){let changed=false;const now=Date.now();for(const e of errorLog)if(!e.done&&(kind==='sync')===(e.kind==='sync')){e.done=now;changed=true;}if(changed)keepErrors();}

// ---- Login: the vault name and master password, as on the desktop. The key is derived here (PBKDF2, then HKDF) and
// checked against the vault's check value; the server only sees a proof derived from it.
async function openVaultWith(name,master,remember){
 const cached=await kvGet('cache');
 let profile=cached?.profile?.name===name?cached.profile:null;
 if(!profile)profile=await api('/v1/profile?name='+encodeURIComponent(name));
 const derived=await derive(master,profile.salt,remember);
 let check;try{check=await decrypt(derived.key,profile.id,'check',profile.check);}catch{throw Error('主密码不对');}
 if(check.ok!=='tnotes-v1')throw Error('资料库校验失败');
 keys={key:derived.key,auth:derived.auth};token=null;
 cache=cached?.profile?.id===profile.id?cached:{profile,items:[],lastSync:null};
 await saveCache();
 if(remember){
  // Kept as a key that can be used but not read out by any script; its proof for the server is encrypted with it.
  const kept=await crypto.subtle.importKey('raw',unb64(derived.material),{name:'AES-GCM'},false,['encrypt','decrypt']);
  await kvSet('remember',{vault:profile.id,key:kept,auth:await encrypt(kept,profile.id,'remember',{auth:derived.auth})});
 }else await kvDel('remember');
 await enterVault();
}
async function resumeRemembered(){
 const saved=await kvGet('remember'),cached=await kvGet('cache');
 if(cached?.profile?.name)$('login-name').value=cached.profile.name;
 if(!saved||!cached?.profile||saved.vault!==cached.profile.id)return false;
 try{
  const check=await decrypt(saved.key,cached.profile.id,'check',cached.profile.check);
  if(check.ok!=='tnotes-v1')throw Error();
  const {auth}=await decrypt(saved.key,cached.profile.id,'remember',saved.auth);
  keys={key:saved.key,auth};cache=cached;await enterVault();return true;
 }catch{await kvDel('remember');return false;}
}
async function enterVault(){
 plain.clear();let broken=0;
 for(const item of cache.items){try{plain.set(item.id,await decrypt(keys.key,cache.profile.id,item.id,item.envelope));}catch{broken++;}}
 if(broken)logError(broken+' 条记录无法解密，已跳过');
 $('login').hidden=true;$('app').hidden=false;
 $('me-vault').textContent=cache.profile.name;$('me-server').textContent=location.host;
 grammarLessons=[];grammarAt=0;grammarDrawn='';await openSavedGrammar();
 showTab(currentTab);render();
 setSync(cache.lastSync?'上次同步 '+shortTime(cache.lastSync):'尚未同步');
 void sync();
}
function showLogin(message=''){
 $('app').hidden=true;$('login').hidden=false;$('login-error').textContent=message;$('login-master').value='';
 $('login-submit').disabled=false;$('login-submit').textContent='登录';
 (($('login-name').value)?$('login-master'):$('login-name')).focus();
}
$('login-form').addEventListener('submit',async event=>{
 event.preventDefault();
 const name=$('login-name').value.trim(),master=$('login-master').value;
 if(!/^[a-zA-Z0-9_-]{3,40}$/.test(name)){$('login-error').textContent='资料库名称是 3 到 40 个字母、数字、下划线或连字符';return;}
 $('login-submit').disabled=true;$('login-submit').textContent='正在解锁…';$('login-error').textContent='';
 try{await openVaultWith(name,master,$('login-remember').checked);$('login-master').value='';}
 catch(e){$('login-error').textContent=e.message;keys=null;}
 finally{$('login-submit').disabled=false;$('login-submit').textContent='登录';}
});

// ---- Sync, as the desktop does it: changes waiting on the phone go up first (a record changed in both places keeps
// both, the phone's as a 冲突副本), then what is new comes down, checked before it is kept.
function setSync(text,state=''){$('sync-line').textContent=text;$('sync-line').classList.toggle('error',state==='error');$('me-sync').textContent=text;}
async function syncInner(manual=false,retried=false){
 if(!keys||!cache)return;
 syncing=true;setSync('同步中…');
 try{
  if(!token)token=(await api('/v1/login',{method:'POST',body:{name:cache.profile.name,auth:keys.auth}})).token;
  const remote=await serverRecords(api,cache.items);
  const remoteMap=new Map(remote.map(r=>[r.id,r])),sent=new Set(),first=!cache.lastSync;let conflicts=0,changed=0;
  for(const item of cache.items.filter(r=>r.pending)){
   const other=remoteMap.get(item.id);changed++;
   if(other?.envelope?.iv===item.envelope.iv){item.rev=other.rev;item.pending=false;continue;}
   let candidate=item;
   if((other&&other.rev!==item.rev)||(!other&&item.rev!==0)){
    const mine=plain.get(item.id)||{};
    const value={...mine,title:(mine.title||'未命名记录')+'（冲突副本）',deleted:false,updated:Date.now()};
    const id=crypto.randomUUID();candidate={id,rev:0,pending:true,envelope:await encrypt(keys.key,cache.profile.id,id,value)};
    cache.items.push(candidate);plain.set(id,value);item.pending=false;if(!hiddenKinds.has(value.kind))conflicts++;
    if(other){Object.assign(item,other);plain.set(item.id,await decrypt(keys.key,cache.profile.id,item.id,other.envelope));}
    await saveCache();
   }
   try{const result=await api('/v1/records',{method:'PUT',body:{id:candidate.id,base:candidate.rev,envelope:candidate.envelope}});candidate.rev=result.rev;candidate.pending=false;sent.add(candidate.id);}
   catch(e){if(e.status!==409)throw e;}
   await saveCache();
  }
  // What went up just now is newer than the list from above. Of the rest only records that differ from the copy here are
  // decrypted, which verifies them before any is kept.
  const here=new Map(cache.items.map(x=>[x.id,x])),news=[];
  for(const item of remote){
   const local=here.get(item.id);
   if(item.envelope&&!sent.has(item.id)&&!(local&&local.rev===item.rev&&local.envelope.iv===item.envelope.iv))news.push([item,await decrypt(keys.key,cache.profile.id,item.id,item.envelope)]);
  }
  // A change still being saved on the phone is newer than anything the server has.
  for(const [item,value] of news){
   const local=here.get(item.id);
   if(local?.pending||unsaved.has(item.id))continue;
   if(local)Object.assign(local,item,{pending:false});else cache.items.push({...item,pending:false});
   plain.set(item.id,value);changed++;
  }
  cache.lastSync=Date.now();if(changed||first)await saveCache();
  // Drawn again only when something changed (or a new day did: 今天 is 昨天 then), so the checks every 30 seconds leave
  // reading and selecting alone.
  const today=new Date().toDateString(),draw=changed||today!==drawnOn;drawnOn=today;
  lastSyncError='';settleErrors('sync');if(draw){render();refreshSheet();}
  setSync(pending()?pending()+' 条等待同步':'已同步 · '+shortTime(cache.lastSync));
  if(conflicts)toast('已保留 '+conflicts+' 个冲突副本，请核对');
  if(currentTab==='stocks'){stockLive?.retry();void loadStocks();}
  void syncPictures();
 }catch(e){
  if(e.status===401&&!retried){token=null;syncing=false;return syncInner(manual,true);}
  setSync(e.offline?(pending()?'离线 · '+pending()+' 条待同步':'离线'):'同步失败','error');
  if(manual||e.message!==lastSyncError)logError(e.message,'sync');
  if(currentTab==='stocks')stockStatus('离线');
  lastSyncError=e.message;
 }finally{syncing=false;}
}
const sync=(manual=false)=>exclusive(()=>syncInner(manual));
function syncSoon(){clearTimeout(syncTimer);syncTimer=setTimeout(()=>{if(keys)void sync();},1500);}
setInterval(()=>{if(keys&&document.visibilityState==='visible'&&!syncing)void sync();},30000);
document.addEventListener('visibilitychange',()=>{if(keys&&document.visibilityState==='visible')void sync();});
window.addEventListener('online',()=>{if(keys)void sync();});

// ---- Changes show at once; they are encrypted and kept on the phone one after another, then synced a moment later.
// If keeping one fails, the record goes back to how it was and the error is logged.
function applyLocal(entries){
 for(const {id,value} of entries){plain.set(id,value);unsaved.set(id,(unsaved.get(id)||0)+1);}
 const release=()=>{for(const {id} of entries){const left=(unsaved.get(id)||1)-1;if(left)unsaved.set(id,left);else unsaved.delete(id);}};
 const saved=exclusive(async()=>{
  if(!keys)throw Error('已退出登录，修改没有保存');
  const touched=[];
  for(const {id,value} of entries){
   const envelope=await encrypt(keys.key,cache.profile.id,id,value),item=cache.items.find(x=>x.id===id);
   touched.push([id,item,item?{...item}:null]);
   if(item){item.envelope=envelope;item.pending=true;}else cache.items.push({id,rev:0,envelope,pending:true});
  }
  try{await saveCache();}
  catch(e){for(const [id,item,previous] of touched){if(item)Object.assign(item,previous);else cache.items=cache.items.filter(x=>x.id!==id);}throw e;}
 });
 saved.then(()=>{release();settleErrors('save');render();syncSoon();},e=>{
  release();if(!keys)return;
  for(const {id,value,previous} of entries)if(plain.get(id)===value){if(previous)plain.set(id,previous);else plain.delete(id);}
  render();refreshSheet();logError('保存失败，已撤回这次修改：'+e.message);
 });
 render();refreshSheet();
 return saved;
}
function updateRecords(ids,change){
 const now=Date.now(),entries=[];
 for(const id of ids){const r=plain.get(id);if(r)entries.push({id,previous:r,value:{...r,...change(r),updated:now}});}
 return applyLocal(entries);
}
function togglePin(id){const r=plain.get(id);if(!r)return;updateRecords([id],x=>({pinned:!x.pinned}));toast(r.pinned?'已取消置顶':'已置顶');}
function toggleDone(id){const r=plain.get(id);if(!r||r.deleted)return;updateRecords([id],x=>({done:!x.done,doneAt:x.done?undefined:Date.now()}));toast(r.done?'已标为未完成':'已完成');}
function trashRecord(id){const r=plain.get(id);if(!r||r.deleted)return;if(sheetId===id)closeSheet();updateRecords([id],()=>({deleted:true}));toast('已移到回收站');}
function restoreRecord(id){const r=plain.get(id);if(!r||!r.deleted)return;if(sheetId===id)closeSheet();updateRecords([id],()=>({deleted:false}));toast('已恢复');}

// ---- Copying
async function copyText(text,message='已复制'){
 if(!text){toast('没有可复制的内容');return;}
 try{await navigator.clipboard.writeText(text);}
 catch{
  const area=el('textarea',{readonly:true});area.value=text;document.body.append(area);area.select();
  const done=document.execCommand('copy');area.remove();if(!done){logError('浏览器没有允许复制');return;}
 }
 if(message)toast(message);
}
function copyRecord(r){
 if(r.kind==='password')return copyText(r.password,'已复制密码');
 if(r.kind==='todo')return copyText([r.title,r.body].filter(Boolean).join('\n'));
 return copyText(r.body||r.title);
}

// ---- Shared record helpers (the same rules as the desktop)
const separateKinds=new Set(['todo','config','question','page']);
function inCategory(r,category){return category==='trash'||(separateKinds.has(category)?r.kind===category:!separateKinds.has(r.kind));}
function matches(r,query){return !query||[r.title,r.body,r.note,r.account,r.tag,r.site].join(' ').toLowerCase().includes(query);}
// The bank's list of categories and the notebook's of folders are records too, but never ones to show.
const ordered=()=>[...plain].filter(([,r])=>!hiddenKinds.has(r.kind)).sort((a,b)=>Number(!!b[1].pinned)-Number(!!a[1].pinned)||b[1].updated-a[1].updated);
const isWaiting=id=>!!cache?.items.find(x=>x.id===id)?.pending;
const firstLine=text=>(text||'').split('\n').find(line=>line.trim())||'';
// The first line of a text, without the sign of a list, a box to tick or a quotation before it.
const opening=text=>firstLine(plainText(text)).replace(/^\s*(?:>\s?)*(?:[-*+•]\s+(?:\[[ xX]\]\s+)?)?/,'');
function todoTime(r){return r.done?'完成于 '+shortTime(r.doneAt||r.updated):shortTime(r.created||r.updated);}

// ---- Rows: a row slides left to show 置顶 and 删除; a tap opens the record in the sheet.
// While a row is being slid or stands open, the lists are not drawn again (a sync would otherwise swap the row out
// from under the finger); they catch up a moment after it closes.
let openRow=null,sliding=false,renderQueued=false;
function setRowOpen(row,open){
 const main=row.querySelector('.row-main');
 // The buttons stay drawn while the row slides shut, then hide (no sliver of them shows at the row's edge).
 if(!open&&(row.classList.contains('open')||row.classList.contains('dragging'))){row.classList.add('closing');setTimeout(()=>row.classList.remove('closing'),260);}
 row.classList.toggle('open',open);main.style.transform=open?'translateX(-150px)':'';
 if(open){if(openRow&&openRow!==row)setRowOpen(openRow,false);openRow=row;}else if(openRow===row)openRow=null;
 if(!openRow&&!sliding&&renderQueued)setTimeout(()=>{if(!openRow&&!sliding&&renderQueued)render();},400);
}
document.addEventListener('pointerdown',event=>{if(openRow&&!openRow.contains(event.target))setRowOpen(openRow,false);},true);
function attachSwipe(row,main,onTap){
 let start=null,axis=null,base=0,offset=0,moved=false;
 main.addEventListener('pointerdown',event=>{if(event.pointerType==='mouse'&&event.button!==0)return;start={x:event.clientX,y:event.clientY,id:event.pointerId};axis=null;moved=false;base=row.classList.contains('open')?-150:0;offset=base;sliding=true;});
 main.addEventListener('pointermove',event=>{
  if(!start||event.pointerId!==start.id)return;
  const dx=event.clientX-start.x,dy=event.clientY-start.y;
  if(!axis){if(Math.abs(dx)<8&&Math.abs(dy)<8)return;axis=Math.abs(dx)>Math.abs(dy)?'x':'y';if(axis==='x'){moved=true;
   // A shut row has nothing at its left: there the finger pulls the folders out, if anything. With them out, a finger
   // moving left pushes them back.
   if(!base&&(dx>0||foldersOut()))axis='other';else{try{main.setPointerCapture(event.pointerId);}catch{}row.classList.add('dragging');}}}
  if(axis!=='x')return;
  moved=true;offset=Math.max(-190,Math.min(0,base+dx));main.style.transform='translateX('+offset+'px)';
 });
 // A tap's click comes after this, so the lists catch up only a moment later (setRowOpen), never under the finger.
 const finish=()=>{if(!start)return;start=null;sliding=false;row.classList.remove('dragging');setRowOpen(row,axis==='x'?offset<-75:row.classList.contains('open'));};
 main.addEventListener('pointerup',finish);main.addEventListener('pointercancel',finish);
 main.addEventListener('click',event=>{
  if(moved){moved=false;event.stopPropagation();return;}
  if(event.target.closest('button'))return;
  if(row.classList.contains('open')){setRowOpen(row,false);return;}
  onTap();
 });
}
function rowShell(id,r,extraClass=''){
 const row=el('li',{class:'row '+extraClass});row.dataset.id=id;
 const actions=el('div',{class:'row-actions'},
  button({class:'pin','aria-label':r.pinned?'取消置顶':'置顶',onClick:()=>{setRowOpen(row,false);togglePin(id);}},icon(r.pinned?'pin-off':'pin'),r.pinned?'取消置顶':'置顶'),
  button({class:'del','aria-label':'删除',onClick:()=>{setRowOpen(row,false);trashRecord(id);}},icon('trash'),'删除'));
 const main=el('div',{class:'row-main'});
 row.append(actions,main);
 return {row,main};
}
function titleLine(r){return el('div',{class:'row-title'},el('span',{text:r.title||'未命名记录'}),r.pinned?(()=>{const s=icon('pin');s.setAttribute('role','img');s.setAttribute('aria-label','已置顶');s.removeAttribute('aria-hidden');return s;})():null);}
function recordRow(id,r){
 const {row,main}=rowShell(id,r);
 const config=r.kind==='config',code=config&&!r.note;
 const folder=r.kind==='note'&&!r.deleted&&memos.shelf.note(id)?.folder;
 const meta=[config?formatNames[formatOf(r)]:folder?memos.shelf.pathText(folder):names[r.kind],r.tag,shortTime(r.updated)].filter(Boolean).join(' · ')+(isWaiting(id)?' · 待同步':'');
 const preview=r.kind==='password'?(r.account||'未填写账户'):code?firstLine(r.body):opening(config?r.note:r.body);
 main.append(el('span',{class:'mark '+r.kind,'aria-hidden':'true',text:marks[r.kind]||'记'}),
  el('div',{class:'row-text'},titleLine(r),el('span',{class:'row-meta',text:meta}),preview?el('span',{class:'row-preview'+(code?' code':''),text:preview}):null));
 const quick=el('div',{class:'row-quick'});
 if(r.kind==='password'){
  if(r.account)quick.append(button({'aria-label':'复制账户',onClick:()=>copyText(r.account,'已复制账户')},icon('user')));
  quick.append(button({'aria-label':'复制密码',onClick:()=>copyText(r.password,'已复制密码')},icon('key')));
 }else if(r.kind==='prompt'&&promptVariables(r.body).length)quick.append(button({'aria-label':'填充变量后复制',onClick:()=>openSheet(id,{fill:true})},icon('braces')));
 else quick.append(button({'aria-label':config?'复制配置':'复制内容',onClick:()=>copyText(r.body||r.title)},icon('copy')));
 main.append(quick);
 attachSwipe(row,main,()=>openSheet(id));
 return row;
}
function todoRow(id,r){
 const {row,main}=rowShell(id,r,'todo'+(r.done?' done':''));
 const label=r.done?'标为未完成':'标记完成';
 main.append(button({class:'check'+(r.done?' on':''),'aria-label':label+'：'+(r.title||''),'aria-pressed':String(!!r.done),onClick:()=>toggleDone(id)},icon(r.done?'circle-check':'circle')));
 const meta=el('span',{class:'row-meta'});
 if(r.tag)meta.append(el('span',{class:'pill',text:r.tag}));
 meta.append(todoTime(r)+(isWaiting(id)?' · 待同步':''));
 const preview=opening(r.body);
 main.append(el('div',{class:'row-text'},titleLine(r),meta,preview?el('span',{class:'row-preview',text:preview}):null));
 attachSwipe(row,main,()=>openSheet(id));
 return row;
}
function emptyRow(text){return el('li',{class:'empty',text});}
// These lists can get long, so they draw their rows as they come into view.
const lists=Object.fromEntries([['record-list','tab-records'],['todo-done-list','tab-todo'],['vault-list','tab-vault'],['bank-list','tab-bank'],['me-sub-list','tab-me']].map(([id,tab])=>[id,longList($(id),{scroller:$(tab)})]));
function fillList(id,shows,rows,row,empty){lists[id].fill(shows,rows.length?rows.map(entry=>()=>row(...entry)):[()=>emptyRow(empty)]);}

// ---- Tabs
let currentTab='records',recordFilter='all',todoTag='',meView='home';
let showDone=false;try{showDone=localStorage.getItem('tnotes-mobile-done-open')==='1';}catch{}
// 笔记本 holds three parts: its notes, 题库 and 语法学习. They are chosen where the other tabs have their title, and the tab
// opens the one used last.
const parts={notebook:'笔记',bank:'题库',grammar:'语法'};let part='notebook';
try{const kept=localStorage.getItem('tnotes-mobile-part');if(Object.hasOwn(parts,kept))part=kept;}catch{}
const partButtons=()=>el('div',{class:'bank-segment parts',role:'group','aria-label':'笔记本里的内容'},...Object.entries(parts).map(([name,label])=>button({'data-part':name,onClick:()=>openTab(name)},label)));
for(const name of ['bank','grammar'])$('tab-'+name).querySelector('.tab-title').prepend(partButtons());
function markPart(){document.querySelectorAll('.parts button').forEach(b=>{const active=b.dataset.part===part;b.classList.toggle('active',active);b.setAttribute('aria-pressed',String(active));});}
function openTab(name){showTab(name);render();}
function showTab(name){
 if(name!=='stocks')closeStockChart();
 if(name!=='records')closeDrawer();
 currentTab=name;
 if(Object.hasOwn(parts,name)){part=name;markPart();try{localStorage.setItem('tnotes-mobile-part',part);}catch{}}
 for(const tab of ['records','todo','notebook','vault','bank','grammar','stocks','me'])$('tab-'+tab).hidden=tab!==name;
 if(name==='grammar'){renderGrammar();void loadGrammar();}
 stockLive?.setActive(name==='stocks'&&!!token);
 if(name==='stocks')void loadStocks();
 document.querySelectorAll('.tab-btn').forEach(b=>{const active=b.dataset.tab===(Object.hasOwn(parts,name)?'notebook':name);b.classList.toggle('active',active);b.setAttribute('aria-current',active?'page':'false');});
 if(name==='me'){meView='home';$('me-home').hidden=false;$('me-sub').hidden=true;}
 if(openRow)setRowOpen(openRow,false);
}
document.querySelectorAll('.tab-btn').forEach(b=>b.addEventListener('click',()=>openTab(b.dataset.tab==='notebook'?part:b.dataset.tab)));

function render(){
 if(!cache)return;
 if(sliding||openRow){renderQueued=true;renderBadges();return;}
 renderQueued=false;
 // Only what is on the screen: a tab is drawn when it is opened.
 ({records:renderRecords,todo:renderTodos,notebook:renderNotebook,vault:renderVault,bank:renderBank,me:renderMe})[currentTab]?.();renderBadges();
}
function renderRecords(){
 const chips=$('record-chips');chips.replaceChildren(...recordChips.map(([value,label])=>button({class:'chip'+(value===recordFilter?' active':''),'aria-pressed':String(value===recordFilter),onClick:()=>{recordFilter=value;renderRecords();}},label)));
 const query=$('record-search').value.trim().toLowerCase(),here=drawMemoFolders();
 const rows=ordered().filter(([id,r])=>!r.deleted&&here(id)&&(recordFilter==='all'||r.kind===recordFilter||(recordFilter==='pinned'&&r.pinned))&&inCategory(r,recordFilter)&&matches(r,query));
 fillList('record-list',recordFilter+' '+memoAt+' '+query,rows,recordRow,query?'没有找到匹配的记录':here.folder?'这个文件夹里还没有备忘录，点右上角“＋”写一条':'暂无记录');
}
// ---- 备忘录 in folders with sub-folders (folders.js): a line under 备忘录 says which place is shown, and the folders are
// a tree beside the page (the drawer). `memoAt` is the place shown (placeOn), `memoFolded` are the folders folded in the tree;
// `memoFolder` is what the editor says, which counts once it was chosen there.
let memoAt='',memoFolder='',memoMoved=false,memoFolded=new Set();
try{const kept=JSON.parse(localStorage.getItem('tnotes-mobile-folded')||'[]');if(Array.isArray(kept))memoFolded=new Set(kept);}catch{}
function keepFolded(){try{localStorage.setItem('tnotes-mobile-folded',JSON.stringify([...memoFolded]));}catch{}}
const memos=folderTools({records:()=>plain,apply:applyLocal},()=>{render();refreshSheet();},memoFolders);
function chooseMemos(at){
 recordFilter='note';memoAt=at;for(const f of memos.shelf.path(at).slice(0,-1))memoFolded.delete(f.id);keepFolded();
 renderRecords();$('tab-records').scrollTop=0;
}
const folderMenu=folder=>memos.manage(folder,{added:chooseMemos,may:()=>confirm('把「'+folder.name+'」和里面的备忘录放进回收站？')});
async function newFolder(){const id=await memos.addFolder('');if(id)chooseMemos(id);}
// Draws the line and the open drawer, and says which records belong to the chosen place.
function drawMemoFolders(){
 const s=memos.refresh(),box=$('memo-folders'),shown=recordFilter==='note';memoAt=placeOn(s,memoAt);const folder=shown?s.folder(memoAt):null;
 if(!$('drawer').hidden)drawFolderTree();
 box.hidden=!shown;$('record-search').placeholder=folder?'在「'+folder.name+'」里搜索':'搜索标题、正文、标签、网站';if(!shown){box.replaceChildren();return ()=>true;}
 // Where there is no room for all of it, the folders around the shown one are cut short first.
 const around=folder?.parent?s.pathText(folder.parent)+' › ':'',path=el('span',{class:'memo-path'},around?el('i',{text:around}):null,el('b',{text:folder?folder.name:memoAt===none?outside:'全部备忘录'}));
 box.replaceChildren(button({class:'memo-at',onClick:toggleDrawer},noteIcon(folder?'folder-open':memoAt===none?'sticky-note':'files'),path,icon('chevron-right')),
  ...(folder?[button({class:'text',onClick:()=>folderMenu(folder)},'管理文件夹')]:[]));
 return Object.assign(inPlace(s,memoAt),{folder});
}
// The tree in the drawer. A tap on a name shows that folder beside it, on the arrow before it folds it. “…” says what can
// be done; for want of room only the shown folder has it, holding a finger on another one does the same.
function drawFolderTree(){
 const s=memos.shelf,at=recordFilter==='note'?memoAt:null,parents=[...s.folders.values()].filter(f=>s.subs(f.id).length),unfolded=parents.some(f=>!memoFolded.has(f.id));
 const row=(place,text,count,depth=0,before=null,after=null)=>{
  const line=el('div',{class:'drawer-row'+(place===at?' active':'')},before,button({class:'drawer-name','aria-current':place===at?'true':null,onClick:()=>{chooseMemos(place);closeSheet();}},el('span',{text}),count?el('small',{text:String(count)}):null),after);
  line.style.setProperty('--depth',depth);return line;
 };
 const inside=(parent,depth)=>s.subs(parent).flatMap(f=>{
  const has=s.subs(f.id).length>0,open=has&&!memoFolded.has(f.id);
  const fold=has?button({class:'drawer-fold','aria-label':(open?'收起':'展开')+f.name,'aria-expanded':String(open),onClick:()=>{if(open)memoFolded.add(f.id);else memoFolded.delete(f.id);keepFolded();drawFolderTree();}},noteIcon('chevron-right')):el('span',{class:'drawer-fold'});
  const line=row(f.id,f.name,s.count(f.id),depth,fold,f.id===at?button({class:'drawer-more','aria-label':f.name+'的更多操作',onClick:()=>folderMenu(f)},noteIcon('ellipsis')):null);
  line.addEventListener('contextmenu',event=>{event.preventDefault();void folderMenu(f);});
  return [line,...(open?inside(f.id,depth+1):[])];
 }),tree=inside('',0);
 const all=$('drawer-fold');all.hidden=!parents.length;all.setAttribute('aria-label',unfolded?'全部收起':'全部展开');all.replaceChildren(noteIcon(unfolded?'chevrons-down-up':'list-chevrons-up-down'));
 all.onclick=()=>{memoFolded=new Set(unfolded?parents.map(f=>f.id):[]);keepFolded();drawFolderTree();};
 $('drawer-list').replaceChildren(row('','全部备忘录',s.notes.length),row(none,outside,s.notes.filter(n=>!n.folder).length),el('hr'),
  ...(tree.length?tree:[el('p',{class:'drawer-hint',text:'还没有文件夹，点上面的“＋”新建一个。'})]));
}
function setMemoFolder(id,moved=false){memoFolder=id;memoMoved=moved;$('ed-folder').textContent=id?memos.shelf.pathText(id):outside;}
$('ed-folder').addEventListener('click',async()=>{const to=await memos.pick('放进哪个文件夹',memoFolder,[],outside);if(to!==undefined&&to!==memoFolder&&!$('editor').hidden){setMemoFolder(to,true);editorDirty=true;}});
function todoTagCounts(){
 const tags=new Map();
 for(const r of plain.values())if(r.kind==='todo'&&!r.deleted&&r.tag)tags.set(r.tag,(tags.get(r.tag)||0)+(r.done?0:1));
 return [...tags].sort((a,b)=>b[1]-a[1]||a[0].localeCompare(b[0],'zh-CN'));
}
function todoTagHistory(){
 const last=new Map();
 for(const r of plain.values())if(r.kind==='todo'&&!r.deleted&&r.tag)last.set(r.tag,Math.max(last.get(r.tag)||0,r.created||r.updated));
 return [...last].sort((a,b)=>b[1]-a[1]).map(([tag])=>tag);
}
function renderTodos(){
 const counts=todoTagCounts();
 if(todoTag&&!counts.some(([tag])=>tag===todoTag)){if($('todo-tag').value===todoTag)$('todo-tag').value='';todoTag='';}
 const shown=counts.filter(([tag,count])=>count||tag===todoTag);
 const chips=[button({class:'chip'+(todoTag?'':' active'),onClick:()=>chooseTodoTag('')},'全部')];
 for(const [tag,count] of shown)chips.push(button({class:'chip'+(tag===todoTag?' active':''),onClick:()=>chooseTodoTag(tag===todoTag?'':tag)},tag,count?el('small',{text:String(count)}):null));
 if(todoTag)chips.push(button({class:'chip danger',onClick:()=>deleteTodoTag(todoTag)},'删除这个标签的全部待办'));
 $('todo-chips').replaceChildren(...chips);$('todo-chips').hidden=!shown.length;
 const all=[...plain].filter(([,r])=>r.kind==='todo'&&!r.deleted&&(!todoTag||r.tag===todoTag));
 const added=r=>r.created||r.updated,finishedAt=r=>r.doneAt||r.updated;
 const open=all.filter(([,r])=>!r.done).sort(([,a],[,b])=>Number(!!b.pinned)-Number(!!a.pinned)||added(b)-added(a));
 const done=all.filter(([,r])=>r.done).sort(([,a],[,b])=>finishedAt(b)-finishedAt(a));
 $('todo-count').textContent=open.length+' 条未完成';
 $('todo-list').replaceChildren(...(open.length?open.map(([id,r])=>todoRow(id,r)):[emptyRow(done.length?'待办都完成了':'暂无待办')]));
 $('todo-done-head').hidden=!done.length;$('todo-done-list').hidden=!done.length||!showDone;
 const toggle=$('todo-done-toggle');toggle.replaceChildren(icon(showDone?'chevron-down':'chevron-right'),'已完成 '+done.length);toggle.setAttribute('aria-expanded',String(showDone));
 if(showDone&&done.length)fillList('todo-done-list',todoTag,done,todoRow);else lists['todo-done-list'].clear();
 $('todo-clear').onclick=()=>clearDone(done.map(([id])=>id));
}
function chooseTodoTag(tag){todoTag=tag;$('todo-tag').value=tag;renderTodos();}
function deleteTodoTag(tag){
 const ids=[...plain].filter(([,r])=>r.kind==='todo'&&!r.deleted&&r.tag===tag).map(([id])=>id);if(!ids.length)return;
 const done=ids.filter(id=>plain.get(id).done).length;
 if(!confirm('把标签“'+tag+'”的 '+ids.length+' 条待办'+(done?'（其中 '+done+' 条已完成）':'')+'移到回收站？'))return;
 updateRecords(ids,()=>({deleted:true}));todoTag='';$('todo-tag').value='';toast('已把 '+ids.length+' 条待办移到回收站');
}
function clearDone(ids){
 if(!ids.length||!confirm('把 '+ids.length+' 条已完成的待办移到回收站？'))return;
 updateRecords(ids,()=>({deleted:true}));toast('已移到回收站');
}
$('todo-done-toggle').addEventListener('click',()=>{showDone=!showDone;try{localStorage.setItem('tnotes-mobile-done-open',showDone?'1':'0');}catch{}renderTodos();});
function renderVault(){
 const query=$('vault-search').value.trim().toLowerCase();
 const rows=ordered().filter(([,r])=>!r.deleted&&r.kind==='password'&&matches(r,query));
 fillList('vault-list',query,rows,recordRow,query?'没有找到匹配的账号':'还没有账号密码');
}
// ---- 题库: the questions and answers kept on the computer or added here (bank.js), by category and sub-category.
let bankPlace={inbox:false,category:'',sub:''},bankShow={type:'',level:''};
const equal=(a,b)=>a.toLowerCase()===b.toLowerCase();
const bankCatalog=()=>catalogOf(plain.values());
const askName=async title=>prompt(title);
function chooseBank(place){bankPlace={inbox:false,category:'',sub:'',...place};renderBank();$('tab-bank').scrollTop=0;}
function renderBank(){
 const catalog=bankCatalog(),counts=countPlaces(plain.values()),waiting=counts.get('inbox')||0,loose=countOf(counts,none);
 // A place renamed or deleted on the computer shows everything again.
 let at=catalog.find(item=>equal(item.name,bankPlace.category));
 if(bankPlace.category&&bankPlace.category!==none&&!at)bankPlace={inbox:false,category:'',sub:''};
 else if(bankPlace.sub&&!at?.subs.some(sub=>equal(sub,bankPlace.sub)))bankPlace.sub='';
 const {inbox,category,sub}=bankPlace;
 const chip=(label,count,active,run)=>button({class:'chip'+(active?' active':''),'aria-pressed':String(active),onClick:run},label,count?el('small',{text:String(count)}):null);
 $('bank-chips').replaceChildren(chip('全部',0,!inbox&&!category,()=>chooseBank({})),
  ...(waiting||inbox?[chip('待整理',waiting,inbox,()=>chooseBank({inbox:true}))]:[]),
  ...catalog.map(({name})=>chip(name,countOf(counts,name),!inbox&&equal(name,category),()=>chooseBank({category:name}))),
  ...(loose?[chip('未分类',loose,category===none,()=>chooseBank({category:none}))]:[]));
 $('bank-subs').hidden=!at?.subs.length;
 $('bank-subs').replaceChildren(...(at?.subs||[]).map(name=>chip(name,countOf(counts,at.name,name),equal(name,sub),()=>chooseBank({category:at.name,sub:equal(name,sub)?'':name}))));
 $('bank-type').replaceChildren(...[['','全部'],...Object.entries(types)].map(([value,label])=>button({class:bankShow.type===value?'active':'','aria-pressed':String(bankShow.type===value),onClick:()=>{bankShow.type=value;renderBank();}},label)));
 $('bank-level').classList.toggle('chosen',!!bankShow.level);
 const query=$('bank-search').value,rows=listQuestions(plain,bankPlace,{...bankShow,query}),filtered=query.trim()||bankShow.type||bankShow.level;
 $('bank-count').textContent=(counts.get('all')||0)+' 题'+(waiting?' · '+waiting+' 条待整理':'');
 fillList('bank-list',JSON.stringify([bankPlace,bankShow,query]),rows,questionRow,filtered?'没有找到匹配的题目':inbox?'没有等着整理的内容':'这里还没有题目。点右上角“＋”，把 Claude 或 Codex 的回答粘贴进来。');
}
function questionRow(id,r){
 const {row,main}=rowShell(id,r,'question'),meta=el('span',{class:'row-meta'});
 if(levels[r.level])meta.append(el('span',{class:'bank-mark level-'+r.level,text:levels[r.level]}));
 meta.append([placeName(r),r.qtype==='point'?types.point:''].filter(Boolean).join(' · ')+(isWaiting(id)?' · 待同步':''));
 main.append(el('div',{class:'row-text'},titleLine(r),meta));
 attachSwipe(row,main,()=>openSheet(id));
 return row;
}
$('bank-level').replaceChildren(...[['','掌握程度'],...levels.map((label,index)=>[String(index),label]),[none,'没标过']].map(([value,label])=>el('option',{value,text:label})));
$('bank-level').addEventListener('change',()=>{bankShow.level=$('bank-level').value;renderBank();});
$('bank-search').addEventListener('input',renderBank);
$('new-question').addEventListener('click',()=>openEditor(null,'question'));
// The open question: 待整理 asks for its place, the place itself can be changed, and 不会 / 模糊 / 会了 stand under the answer.
let sheetPlacing=false;
function settle(id,change){
 sheetPlacing=false;const next=plain.get(id)?.inbox&&bankPlace.inbox?listQuestions(plain,bankPlace).find(([other])=>other!==id)?.[0]:null;
 updateRecords([id],()=>({...change,inbox:false}));toast('已放到“'+placeName(plain.get(id))+'”');
 if(bankPlace.inbox){if(next){openSheet(next);$('sheet-body').scrollTop=0;}else closeSheet();}
}
function placePanel(id,r){
 const box=el('div',{class:'place-panel'}),fields=el('div'),picker=placePicker(fields,{catalog:bankCatalog,ask:askName});picker.set(r);
 box.append(fields,el('div',{class:'place-buttons'},button({class:'text',onClick:()=>{sheetPlacing=false;buildSheet();}},'取消'),
  button({class:'primary small',onClick:()=>{const value=picker.value();if(value.category)settle(id,value);else toast('先选一个分类');}},'保存')));
 return box;
}
function questionParts(id,r){
 const answer=el('div',{class:'rich bank-answer'});renderAnswer(answer,r.body,copyCode);
 const change=()=>{sheetPlacing=true;buildSheet();$('sheet-body').scrollTop=0;};
 const place=button({class:'bank-crumb',disabled:r.deleted||sheetPlacing,'aria-label':'改分类：'+placeName(r),onClick:change},placeName(r));
 const about=el('div',{class:'read-bank'},place,el('span',{class:'bank-pill',text:types[r.qtype]||types.interview}),r.from?sourceBadge(r.from):null);
 const waiting=r.inbox&&!r.deleted&&!sheetPlacing?el('div',{class:'read-inbox'},
  el('span',{text:'来自 '+(r.from||'对话')+' 的对话，'+(r.category?'看内容像是“'+placeName(r)+'”。':'还不知道放哪里。')}),
  el('div',{},button({class:'primary small',onClick:()=>r.category?settle(id,{}):change()},r.category?'就放这里':'选分类'),r.category?button({class:'plain',onClick:change},'换个分类'):null,button({class:'text',onClick:()=>trashRecord(id)},'不要了'))):null;
 const known=r.deleted?null:el('div',{class:'level-row',role:'group','aria-label':'掌握程度'},levels.map((label,index)=>button({class:'level-'+index+(r.level===index?' active':''),'aria-pressed':String(r.level===index),onClick:()=>updateRecords([id],x=>({level:x.level===index?undefined:index}))},label)));
 return {before:[waiting,about,sheetPlacing?placePanel(id,r):null].filter(Boolean),after:[answer,known].filter(Boolean)};
}
function renderBadges(){
 if(!cache)return;
 const open=[...plain.values()].filter(r=>r.kind==='todo'&&!r.deleted&&!r.done).length;
 $('todo-badge').hidden=!open;$('todo-badge').textContent=open>99?'99+':String(open);
 const errors=errorLog.filter(e=>!e.done).length;$('me-badge').hidden=!errors;
 $('me-error-count').textContent=errors?errors+' 个错误':(errorLog.length?'无未处理的错误':'');$('me-error-count').classList.toggle('alert',!!errors);
}
function renderMe(){
 const trash=[...plain.values()].filter(r=>r.deleted&&!hiddenKinds.has(r.kind)).length;
 $('me-trash-count').textContent=trash?trash+' 条':'空';
 if(meView!=='home')renderMeSub();
}
function renderMeSub(){
 if(meView==='trash'){
  $('me-sub-title').textContent='回收站';$('me-sub-action').hidden=true;
  const rows=[...plain].filter(([,r])=>r.deleted&&!hiddenKinds.has(r.kind)).sort((a,b)=>b[1].updated-a[1].updated);
  fillList('me-sub-list','trash',rows,(id,r)=>{
   const row=el('li',{class:'row'});const main=el('div',{class:'row-main'},el('span',{class:'mark '+r.kind,'aria-hidden':'true',text:marks[r.kind]||'记'}),el('div',{class:'row-text'},titleLine(r),el('span',{class:'row-meta',text:names[r.kind]+' · 删除于 '+shortTime(r.updated)})),el('div',{class:'row-quick'},button({'aria-label':'恢复',onClick:()=>restoreRecord(id)},icon('undo'))));
   main.addEventListener('click',event=>{if(!event.target.closest('button'))openSheet(id);});row.append(main);return row;
  },'回收站是空的');
 }else if(meView==='errors'){
  $('me-sub-title').textContent='错误日志';$('me-sub-action').hidden=!errorLog.length;$('me-sub-action').textContent='清空';
  fillList('me-sub-list','errors',errorLog.map(e=>[e]),e=>el('li',{class:'log-row'+(e.done?' done':'')},el('time',{text:shortTime(e.at)}),el('span',{text:e.text}),e.done?el('small',{text:'已于 '+shortTime(e.done)+(e.kind==='sync'?' 同步成功':' 保存成功')}):null),'没有错误');
 }
}
function openMeSub(view){meView=view;$('me-home').hidden=true;$('me-sub').hidden=false;renderMeSub();pushOverlay('me-sub',()=>{meView='home';$('me-home').hidden=false;$('me-sub').hidden=true;renderMe();});}
$('me-trash').addEventListener('click',()=>openMeSub('trash'));
$('me-errors').addEventListener('click',()=>openMeSub('errors'));
$('me-back').addEventListener('click',()=>closeOverlay('me-sub'));
$('me-sub-action').addEventListener('click',()=>{if(meView==='errors'){errorLog=[];keepErrors();}});
$('me-sync-now').addEventListener('click',()=>sync(true));
$('sync-now').addEventListener('click',()=>sync(true));
$('me-logout').addEventListener('click',async()=>{
 if(!confirm('退出登录？这台手机记住的登录会被清除，下次要输入主密码。'))return;
 keys=null;token=null;plain.clear();grammarLessons=[];grammarDrawn='';$('grammar-day').replaceChildren();$('todo-list').replaceChildren();for(const list of Object.values(lists))list.clear();
 memoAt='';memos.close();memoFolded.clear();try{localStorage.removeItem('tnotes-mobile-folded');}catch{}$('memo-folders').replaceChildren();$('drawer-list').replaceChildren();hideDrawer();$('ed-folder').textContent='';
 notebook?.close();pictures?.close();notebook=pictures=null;resetStocks();await kvDel('remember');closeSheet();showLogin();
});
$('record-search').addEventListener('input',renderRecords);
$('vault-search').addEventListener('input',renderVault);

// Only the desktop publishes this snapshot. Keep the phone's cache encrypted and vault-specific.
const stockId='22d5f872-9c0a-48d8-99cf-a6ecf0a4ba56';
let stockTools,stockLive,stockDays=[],stockDate='',stockSnapshot=null,stockRequest=null,stockState='';
function resetStocks(){
 closeStockChart();
 stockLive?.reset();
 stockDays=[];stockDate='';stockSnapshot=stockRequest=null;stockState='';
 $('stock-tools').hidden=true;$('stock-search').value='';$('stock-refresh').disabled=false;
 for(const id of ['stock-days','stock-tables','stock-sector','stock-line'])$(id).replaceChildren();
}
function stockStatus(state){
 stockState=state;
 const day=stockDays.find(d=>d.date===stockDate);
 $('stock-line').textContent=day?.intradayOnly?'QMT · 盘中':[day&&day.edition+'版',day?.time,day&&stockTools.uniqueStocks(day.sections).length+' 只',state].filter(Boolean).join(' · ');
}
function stockSection(title,rows,ranked=false,reason='',message=''){
 const section=el('section',{class:'stock-group'},el('h2',{},title,el('small',{text:message?'':rows.length+' 只'})));
 if(reason)section.append(el('p',{class:'stock-reason',text:reason}));
 if(!rows.length){section.append(el('p',{class:'stock-empty',text:message||'没有符合条件的记录'}));return section;}
 const table=el('table',{'aria-label':title}),head=table.createTHead().insertRow();
 for(const label of ['名称 / 代码',ranked?'5拉升重心':'涨跌幅','板数 / 时间','上涨逻辑'])head.append(el('th',{scope:'col',text:label}));
 if(ranked)head.cells[1].setAttribute('aria-sort','descending');
 const body=table.createTBody();
 for(const s of rows){
  const row=body.insertRow();
  row.dataset.stockCode=s.code;row.tabIndex=0;
  row.insertCell().append(el('strong',{text:s.name}),el('small',{text:s.code}));
  const value=row.insertCell(),gain=stockTools.percent(s.gain);
  if(ranked)value.append(Number.isFinite(s.value)?stockTools.signed(s.value):'暂无',el('small',{text:gain}));
  else value.textContent=gain;
  row.insertCell().append(s.boards||'—',el('small',{text:s.time||'—'}));
  row.insertCell().textContent=s.reasons.join(' / ')||'—';
 }
 section.append(table);return section;
}
function drawStocks(){
 const day=stockDays.find(d=>d.date===stockDate);
 if(!day||day.intradayOnly){$('stock-tables').replaceChildren();return;}
 const values=day.focus?.date===day.date?stockTools.focusValues(day.focus):null;
 const {groups,matches}=stockTools.selectStocks(day,values,$('stock-search').value,$('stock-sector').value);
 $('stock-tables').replaceChildren(
  stockSection('10日1阴1阳',matches,true,'',values?'':'当日精选数据待同步'),
  ...groups.map(g=>stockSection(g.title,g.rows,false,g.attribution))
 );
}
function selectStockDate(date,manual=false){
 const changed=stockDate!==date;
 if(changed)closeStockChart();
 stockDate=date;
 if(changed)$('tab-stocks').scrollTop=0;
 const day=stockDays.find(d=>d.date===date),sector=$('stock-sector'),previous=sector.value;
 stockLive.select(day,manual);
 $('stock-tools').hidden=!day||!!day.intradayOnly;
 const names=new Set(day?.sections.map(s=>s.title));
 sector.replaceChildren(new Option('全部题材',''),...Array.from(names,n=>new Option(n,n)));
 if(!changed&&names.has(previous))sector.value=previous;
 $('stock-days').replaceChildren(...stockDays.map(d=>{
  const active=d.date===date,[label,weekday]=stockTools.dateParts(d.date);
  return button({class:'chip'+(active?' active':''),'aria-pressed':String(active),onClick:()=>selectStockDate(d.date,true)},label,el('small',{text:weekday}));
 }));
 stockStatus(stockState);drawStocks();
}
async function showStockSnapshot(record,login,vault){
 const today=Date.now()+8*3600000;
 const dates=Array.from({length:7},(_,n)=>new Date(today-n*86400000).toISOString().slice(0,10).replaceAll('-',''));
 if(record===stockSnapshot&&record.today===dates[0])return;
 const week=await stockTools.openWeek({vault,key:login.key},record.envelope);
 if(keys!==login)return;
 stockSnapshot={rev:record.rev,updated:record.updated,envelope:record.envelope,today:dates[0]};
 stockDays=stockLive.withMarketDay(stockTools.combineWeek({days:[],dates},week,''));
 selectStockDate(stockLive.pinned&&stockDays.some(d=>d.date===stockDate)?stockDate:stockDays[0]?.date||'');
}
async function loadStocks(){
 if(!keys||stockRequest)return;
 const login=keys,vault=cache.profile.id,storage='stocker-v1:'+vault;
 stockRequest=login;$('stock-refresh').disabled=true;
 if(!stockDays.length)stockStatus('正在同步…');
 try{
  stockTools??=await import('./stocks.js');
  if(keys!==login)return;
  stockLive??=stockTools.createIntraday($('stock-live'),api,true,()=>{
   stockDays=stockLive.withMarketDay(stockDays);
   selectStockDate(stockDays[0].date);
  });
  stockLive.setActive(currentTab==='stocks'&&!!token);
  if(typeof DecompressionStream!=='function'){stockStatus('请升级浏览器后查看涨停数据');return;}
  if(!stockSnapshot){
   const saved=await kvGet(storage);
   if(saved&&login===keys){
    try{await showStockSnapshot(saved,login,vault);if(login===keys)stockStatus('上次同步');}catch{}
   }
  }
  for(let attempt=0;login===keys;attempt++){
   try{
    if(!token){
     const result=await api('/v1/login',{method:'POST',body:{name:cache.profile.name,auth:login.auth}});
     if(keys!==login)return;
     token=result.token;
     stockLive.setActive(currentTab==='stocks');
    }
    const prior=stockSnapshot;
    let record;
    if(prior){
     const listing=await api('/v1/blobs');
     if(keys!==login)return;
     const info=listing.items.find(item=>item.id===stockId);
     if(info&&info.rev===prior.rev&&info.updated===prior.updated)record=prior;
    }
    if(!record)record=await api('/v1/blobs?id='+stockId);
    if(keys!==login)return;
    await showStockSnapshot(record,login,vault);
    if(keys!==login)return;
    if(prior!==record)await kvSet(storage,{rev:record.rev,updated:record.updated,envelope:record.envelope}).catch(()=>{});
    if(keys===login)stockStatus(stockDays.length?'已同步':'最近一周暂无涨停数据');
    break;
   }catch(e){if(e.status===401&&!attempt&&keys===login){token=null;continue;}throw e;}
  }
 }catch(e){
  if(keys===login){
   const state=e.status===404?'云端暂无报表':e.offline?'离线':'同步失败';
   stockStatus(state+(stockDays.length?' · 上次同步':''));
  }
 }finally{
  if(stockRequest===login){stockRequest=null;$('stock-refresh').disabled=false;}
 }
}
$('stock-refresh').append(icon('refresh'));
$('stock-refresh').addEventListener('click',()=>{void stockLive?.refresh();void loadStocks();});
$('stock-search').addEventListener('input',drawStocks);
$('stock-sector').addEventListener('change',drawStocks);

// The same Eastmoney daily chart as Focus. Only the tapped symbol is requested.
const chart=$('stock-kline'),chartImage=chart.querySelector('img'),chartNote=chart.querySelector('span');
let chartRow=null,chartFrame=0;
function closeStockChart(){
 if(!chartRow)return;
 chartRow.classList.remove('is-kline-open');chartRow=null;chart.hidden=true;
 chartImage.removeAttribute('src');chartImage.alt='';chartNote.textContent='';
}
function placeStockChart(){
 if(!chartRow)return;
 const bounds=chartRow.getBoundingClientRect(),bottom=$('tabbar').getBoundingClientRect().top;
 if(bounds.bottom<=0||bounds.top>=bottom){closeStockChart();return;}
 const gap=4,frame=6,ratio=chartImage.naturalWidth&&chartImage.naturalHeight?chartImage.naturalWidth/chartImage.naturalHeight:520/365;
 const width=Math.min(document.documentElement.clientWidth-4,700);
 const height=(width-frame)/ratio+frame;
 const after=chartRow.nextElementSibling?.getBoundingClientRect().bottom??bounds.bottom;
 const before=chartRow.previousElementSibling?.getBoundingClientRect().top??bounds.top;
 // Keep a neighbour available for switching where there is enough room.
 const below=bottom-after-2*gap>=height,above=before-2*gap>=height;
 const down=below||(!above&&(bottom-bounds.bottom-2*gap>=height||bottom-bounds.bottom>=bounds.top));
 const anchor=down?(below?after:bounds.bottom):(above?before:bounds.top);
 const space=(down?bottom-anchor:anchor)-2*gap;
 chart.style.width=Math.max(frame,Math.min(width,Math.floor((space-frame)*ratio+frame)))+'px';
 chart.style.top=(down?anchor+gap:anchor-gap-chart.getBoundingClientRect().height)+'px';
}
function queueChartPosition(){
 if(chartRow&&!chartFrame)chartFrame=requestAnimationFrame(()=>{chartFrame=0;placeStockChart();});
}
function toggleStockChart(row){
 if(!row||row===chartRow){closeStockChart();return;}
 const code=row.dataset.stockCode;
 if(!/^[0-9]{6}$/.test(code)){closeStockChart();return;}
 chartRow?.classList.remove('is-kline-open');
 chartRow=row;row.classList.add('is-kline-open');
 chartImage.hidden=true;chartNote.textContent='正在加载日K线…';chart.hidden=false;
 chartImage.alt=row.cells[0].querySelector('strong').textContent+' '+code+' 日K线';
 const market=code.startsWith('6')?'1':'0';
 chartImage.src='https://webquoteklinepic.eastmoney.com/GetPic.aspx?nid='+market+'.'+code+'&imageType=KXL&token=44c9d251add88e27b65ed86506f6e5da&at=1';
 placeStockChart();
}
chartImage.onload=()=>{
 if(!chartRow)return;
 chartNote.textContent='';chartImage.hidden=false;placeStockChart();
};
chartImage.onerror=()=>{
 if(!chartRow)return;
 chartImage.hidden=true;chartNote.textContent='日K线加载失败，点击重试';placeStockChart();
};
document.addEventListener('click',event=>{
 if(currentTab!=='stocks')return;
 if(chart.contains(event.target)&&chartImage.hidden&&chartImage.complete&&chartRow){
  const row=chartRow;closeStockChart();toggleStockChart(row);return;
 }
 toggleStockChart(event.target.closest('#tab-stocks tr[data-stock-code]'));
});
$('tab-stocks').addEventListener('keydown',event=>{
 if(event.key==='Escape')closeStockChart();
 const row=event.target.closest('tr[data-stock-code]');
 if(row&&(event.key==='Enter'||event.key===' ')){event.preventDefault();toggleStockChart(row);}
});
$('tab-stocks').addEventListener('scroll',queueChartPosition,{passive:true});
window.addEventListener('resize',queueChartPosition);
// A 3-second refresh can replace or reorder rows. Keep the chart on the same stock.
new MutationObserver(()=>{
 if(!chartRow)return;
 if(!chartRow.isConnected){
  const row=$('tab-stocks').querySelector('table[aria-label="'+CSS.escape(chartRow.closest('table').getAttribute('aria-label'))+'"] tr[data-stock-code="'+chartRow.dataset.stockCode+'"]');
  if(!row){closeStockChart();return;}
  chartRow=row;row.classList.add('is-kline-open');
 }
 queueChartPosition();
}).observe($('tab-stocks'),{childList:true,subtree:true});

// ---- 语法学习: the lessons kte's answers end with, which the computer's notes backend publishes as one encrypted book
// per month (grammar.js). The books are kept on the phone as they came (encrypted) and opened here; a book is
// downloaded again only after it changed. One class of one day (from Claude or from Codex) shows at a time: ‹ › or a
// swipe go to the one before or after, and the name above opens the list, by day.
let grammarLessons=[],grammarEntry=null,grammarState='',grammarError='',grammarAt=0,grammarDrawn='',grammarBroken=0;
async function openGrammar(books){
 if(typeof DecompressionStream!=='function'){grammarState='unsupported';return;}
 const {lessons,broken}=await readBooks({key:keys.key,vault:cache.profile.id,books});
 grammarLessons=lessons;grammarBroken=broken;
}
async function openSavedGrammar(){
 try{const saved=await kvGet('grammar');if(saved?.vault===cache.profile.id)await openGrammar(saved.books);}catch{}
}
async function loadGrammar(force=false){
 if(!keys||!cache||grammarState==='loading'||(!force&&Date.now()-grammarAt<5*60000))return;
 grammarState='loading';renderGrammar();
 try{
  for(let attempt=0;;attempt++){
   try{
    if(!token)token=(await api('/v1/login',{method:'POST',body:{name:cache.profile.name,auth:keys.auth}})).token;
    const saved=await kvGet('grammar'),vault=cache.profile.id;
    const books=await fetchBooks({api,key:keys.key,vault,kept:saved?.vault===vault?saved.books:{}});
    await kvSet('grammar',{vault,books});await openGrammar(books);break;
   }catch(e){if(e.status===401&&attempt===0){token=null;continue;}throw e;}
  }
  grammarAt=Date.now();if(grammarState==='loading')grammarState='ok';grammarError='';
 }catch(e){
  grammarState=e.status===404?'old':e.offline?'offline':'error';grammarError=e.message;
  if(force)logError('语法课读取失败：'+e.message,'sync');
 }
 renderGrammar();
}
function renderGrammar(){
 if(!cache)return;
 const entries=groupEntries(grammarLessons),total=entries.reduce((sum,e)=>sum+e.lessons.length,0);
 if(!entries.some(e=>e.key===grammarEntry))grammarEntry=entries[0]?.key||null;
 const index=entries.findIndex(e=>e.key===grammarEntry),entry=entries[index];
 const counts=entries.length?new Set(entries.map(e=>e.day)).size+' 天 · '+total+' 篇':'';
 $('grammar-line').textContent={loading:'正在读取…',old:'服务器还没有升级，暂时读不到语法课',offline:'离线'+(counts?' · '+counts:''),unsupported:'这个浏览器版本太旧，打不开语法课',error:'读取失败'+(counts?' · '+counts:'')}[grammarState]||counts+(grammarBroken?' · '+grammarBroken+' 个月暂时打不开':'');
 $('grammar-line').classList.toggle('error',['old','error','unsupported'].includes(grammarState));
 $('grammar-date-text').textContent=entry?entry.name:'语法学习';
 $('grammar-date-sub').replaceChildren(...(entry?[sourceBadge(entry.source),entrySummary(entry)]:[]));
 // ‹ goes back to the one before (older), › to the one after.
 $('grammar-prev').disabled=!entry||index>=entries.length-1;$('grammar-next').disabled=!entry||index<=0;$('grammar-date').disabled=!entries.length;
 renderEntryList($('grammar-days'),entries,grammarEntry,e=>{grammarEntry=e.key;closeOverlay('grammar-days');renderGrammar();});
 // Drawn again only when the entry or its lessons changed, so a refresh keeps the reader's place.
 const drawn=entry?entry.key+'|'+entry.lessons.map(l=>l.id+':'+l.v).join(','):'none|'+grammarState;
 if(drawn===grammarDrawn)return;
 grammarDrawn=drawn;
 if(entry)renderLessons($('grammar-day'),entry,renderRich);
 else $('grammar-day').replaceChildren(el('p',{class:'empty',text:grammarState==='loading'?'正在读取…':'还没有语法课。在电脑上用 kte 解释代码后，回答最后的“语法学习”会同步到这里。'}));
}
function showGrammarEntry(step){
 const entries=groupEntries(grammarLessons),index=entries.findIndex(e=>e.key===grammarEntry)+step;
 if(index<0||index>=entries.length)return;
 grammarEntry=entries[index].key;renderGrammar();$('tab-grammar').scrollTop=0;
}
function setGrammarDays(open){
 $('grammar-days').hidden=!open;$('grammar-day').hidden=open;$('grammar-date').setAttribute('aria-expanded',String(open));
 if(open)$('grammar-days').querySelector('.active')?.scrollIntoView({block:'center'});
}
$('grammar-prev').addEventListener('click',()=>showGrammarEntry(1));
$('grammar-next').addEventListener('click',()=>showGrammarEntry(-1));
$('grammar-refresh').addEventListener('click',()=>loadGrammar(true));
$('grammar-date').addEventListener('click',()=>{
 if(!$('grammar-days').hidden){closeOverlay('grammar-days');return;}
 setGrammarDays(true);pushOverlay('grammar-days',()=>setGrammarDays(false));
});
// A sideways swipe over the page turns to the next one; one that starts in a table or code that scrolls sideways does not.
let swipeStart=null;
$('grammar-day').addEventListener('touchstart',event=>{
 const touch=event.touches[0],wide=event.target.closest?.('.md-table-wrap,pre');
 swipeStart=event.touches.length===1&&!(wide&&wide.scrollWidth>wide.clientWidth)?{x:touch.clientX,y:touch.clientY}:null;
},{passive:true});
$('grammar-day').addEventListener('touchend',event=>{
 if(!swipeStart)return;
 const touch=event.changedTouches[0],dx=touch.clientX-swipeStart.x,dy=touch.clientY-swipeStart.y;swipeStart=null;
 if(Math.abs(dx)>70&&Math.abs(dx)>2*Math.abs(dy))showGrammarEntry(dx>0?1:-1);
},{passive:true});

// ---- 笔记本 (notebook.js): loaded when its tab is first opened, or when a picture still has to go to the server. Its
// pictures are kept sealed on the phone beside the records, by vault.
let notebook=null,notebookLoading=null,pictures=null;
async function rawApi(path,{method='GET',body}={}){
 const headers={};if(token)headers.Authorization='Bearer '+token;if(body)headers['Content-Type']='application/octet-stream';
 const response=await fetch(path,{method,headers,body,cache:'no-store',credentials:'omit'});
 if(!response.ok)throw Object.assign(Error('图片没有上传（'+response.status+'）'),{status:response.status});return response;
}
let waitingSerial=Promise.resolve();
const waitingPictures=vault=>kvGet('pictures-waiting:'+vault).then(ids=>Array.isArray(ids)?ids:[]);
function pictureDisk(vault){
 const change=how=>waitingSerial=waitingSerial.catch(()=>{}).then(async()=>kvSet('pictures-waiting:'+vault,how(await waitingPictures(vault))));
 return {
  get:async id=>await kvGet('picture:'+vault+':'+id)||null,
  async put(id,data,sent){if(!await dbReady)throw Error('这个浏览器不允许网页保存数据，图片存不下');await kvSet('picture:'+vault+':'+id,data);if(!sent)await change(ids=>[...ids.filter(other=>other!==id),id]);},
  waiting:()=>waitingPictures(vault),sent:id=>change(ids=>ids.filter(other=>other!==id))
 };
}
const pictureServer={
 async get(id){if(!token)return null;try{return new Uint8Array(await (await rawApi('/v1/files/part?object='+id+'&n=0')).arrayBuffer());}catch{return null;}},
 enter:item=>rawApi('/v1/files',{method:'PUT',body:JSON.stringify({items:[item]})}).then(response=>response.json()),
 put:(id,data)=>rawApi('/v1/files/part?object='+id+'&n=0',{method:'PUT',body:data})
};
async function openPictures(){
 const mine=keys,vault=cache.profile.id,{createPictures}=await import('./pictures.js');if(!keys||keys!==mine)throw Error('已退出登录');
 return pictures||=createPictures({key:mine.key,vault,disk:pictureDisk(vault),server:pictureServer});
}
async function syncPictures(){
 const mine=keys;
 try{
  if(!pictures&&!(await waitingPictures(cache.profile.id)).length)return;
  const ready=await openPictures();for(const root of document.querySelectorAll('.nb-layer,#sheet-body'))ready.retry(root);await ready.send();
 }catch(e){if(keys&&keys===mine)logError(e.message,'sync');}
}
function renderNotebook(){
 if(notebook){notebook.draw();return;}
 notebookLoading||=(async()=>{
  const mine=keys,[{createPhoneNotebook},ready]=await Promise.all([import('./notebook.js'),openPictures()]);if(keys!==mine)return;
  notebook=createPhoneNotebook($('tab-notebook'),{title:partButtons(),
   records:()=>plain,record:id=>plain.get(id),waiting:id=>isWaiting(id)||unsaved.has(id),apply:applyLocal,pictures:ready,copy:text=>copyText(text,null),share:exportRecord,error:text=>{toast(text);logError(text);},
   push:pushOverlay,back:(name,close)=>{if(overlays[overlays.length-1]?.name===name)closeOverlay(name);else close();}
  });notebook.draw();markPart();
 })().catch(e=>{if(keys)logError(e.message);}).finally(()=>{notebookLoading=null;});
}

// ---- Back button and gestures: the sheet, the editor and the pages in 我的 each add a step to the history, so the
// phone's back gesture closes them instead of leaving the page.
const overlays=[];
function pushOverlay(name,close){overlays.push({name,close});history.pushState({tnotes:overlays.length},'');}
function closeOverlay(name){const top=overlays[overlays.length-1];if(top&&top.name===name)history.back();}
// Two of them side by side, a record and the folders, are closed in any order: the one named becomes the last.
function raiseOverlay(name){const at=overlays.findIndex(overlay=>overlay.name===name);if(at>=0)overlays.push(...overlays.splice(at,1));return at>=0;}
function replaceOverlay(name,close){const top=overlays[overlays.length-1];if(top){top.close(true);top.name=name;top.close=close;}else pushOverlay(name,close);}
window.addEventListener('popstate',()=>{const top=overlays.pop();if(top)top.close();});

// ---- The drawer: the folders beside the page. A finger moving right over the list or over an open record brings them out,
// one moving left anywhere puts them back. Let go past a third of their width, or with a flick, and they go all the way;
// otherwise they return to where they were. They stay while folders and records are looked at.
const foldersOut=()=>$('drawer').classList.contains('show');
function openDrawer(){
 const panel=$('drawer');if(panel.hidden){panel.hidden=false;drawFolderTree();void panel.offsetWidth;}
 panel.classList.remove('dragging');panel.classList.add('show');panel.style.transform='';document.body.classList.add('beside');
 if(!overlays.some(overlay=>overlay.name==='drawer'))pushOverlay('drawer',hideDrawer);
}
function hideDrawer(){
 const panel=$('drawer');panel.classList.remove('show','dragging');panel.style.transform='';document.body.classList.remove('beside');
 setTimeout(()=>{if(!panel.matches('.show,.dragging'))panel.hidden=true;},250);
}
function closeDrawer(){if(!foldersOut())return;hideDrawer();if(raiseOverlay('drawer'))closeOverlay('drawer');}
const toggleDrawer=()=>foldersOut()?closeDrawer():openDrawer();
function slideDrawer(host,may){
 const panel=$('drawer');let start=null,opening=true,dragged=false,x=0,speed=0,last=null;
 host.addEventListener('pointerdown',event=>{dragged=false;if(!event.isPrimary)return;opening=!foldersOut();start=event.button===0&&may(event)?{x:event.clientX,y:event.clientY,id:event.pointerId}:null;});
 document.addEventListener('pointermove',event=>{
  if(!start||event.pointerId!==start.id)return;
  const dx=event.clientX-start.x,dy=event.clientY-start.y;
  if(!dragged){
   if(Math.abs(dx)<8&&Math.abs(dy)<8)return;
   if(Math.abs(dx)<=Math.abs(dy)||dx>0!==opening){start=null;return;}
   dragged=true;speed=0;last={x:start.x,at:event.timeStamp-16};if(opening){panel.hidden=false;drawFolderTree();}panel.classList.add('dragging');
  }
  const width=panel.offsetWidth,at=Math.max(-width,Math.min(0,(opening?-width:0)+dx));x=dx;
  if(event.timeStamp>last.at){speed=(event.clientX-last.x)/(event.timeStamp-last.at);last={x:event.clientX,at:event.timeStamp};}
  panel.style.transform='translateX('+at+'px)';
 });
 const end=event=>{
  if(!start||event.pointerId!==start.id)return;start=null;if(!dragged)return;
  const way=opening?1:-1,flick=event.timeStamp-last.at<80&&speed*way>.5,goes=event.type==='pointerup'&&x*way>0&&(flick||x*way>panel.offsetWidth/3);
  if(goes===opening)openDrawer();else if(opening)hideDrawer();else closeDrawer();
 };
 document.addEventListener('pointerup',end);document.addEventListener('pointercancel',end);
 // What was dragged is not tapped as well.
 host.addEventListener('click',event=>{if(dragged){dragged=false;event.preventDefault();event.stopPropagation();}},true);
}
slideDrawer($('tab-records'),event=>!openRow&&!event.target.closest('.chips,input'));
// In a record, code and tables wider than the page are moved by the finger themselves.
slideDrawer($('sheet'),event=>{const box=event.target.closest('pre,.md-table-wrap');return currentTab==='records'&&event.pointerType!=='mouse'&&!event.target.closest('input,textarea,select,.sheet-grip')&&!(box&&box.scrollWidth>box.clientWidth);});
slideDrawer($('drawer'),()=>true);
$('drawer-close').addEventListener('click',closeDrawer);
$('drawer-add').addEventListener('click',newFolder);$('open-folders').addEventListener('click',toggleDrawer);

// ---- The sheet: slides up with the record; its top edge drags down to close or up to full height.
let sheetId=null,sheetFill=false;
function openSheet(id,{fill=false}={}){
 if(!plain.get(id))return;
 const already=!$('sheet-layer').hidden;
 sheetId=id;sheetFill=fill;sheetPlacing=false;buildSheet();
 if(already)return;
 $('sheet').classList.remove('full');$('sheet').style.transform='';
 $('sheet-layer').hidden=false;$('sheet-body').scrollTop=0;
 requestAnimationFrame(()=>requestAnimationFrame(()=>$('sheet-layer').classList.add('show')));
 pushOverlay('sheet',hideSheet);
}
// Slides down, or goes at once when the editor takes its place.
function hideSheet(immediate=false){
 sheetId=null;sheetPlacing=false;$('sheet-layer').classList.remove('show');$('sheet').style.transform='';
 if(immediate){$('sheet-layer').hidden=true;return;}
 setTimeout(()=>{if(!$('sheet-layer').classList.contains('show'))$('sheet-layer').hidden=true;},300);
}
function closeSheet(){if($('sheet-layer').hidden)return;if(raiseOverlay('sheet'))closeOverlay('sheet');else hideSheet();}
function refreshSheet(){
 if(!sheetId||$('sheet-layer').hidden)return;
 if(!plain.get(sheetId)){closeSheet();return;}
 if(sheetPlacing||$('sheet').contains(document.activeElement)&&document.activeElement.matches('input,textarea'))return;
 buildSheet();
}
$('sheet-scrim').addEventListener('click',closeSheet);
(()=>{
 let start=null,offset=0;
 const down=event=>{if(event.target.closest('button'))return;start={y:event.clientY,id:event.pointerId};offset=0;$('sheet').classList.add('dragging');try{event.currentTarget.setPointerCapture(event.pointerId);}catch{}};
 const move=event=>{if(!start||event.pointerId!==start.id)return;offset=event.clientY-start.y;$('sheet').style.transform='translateY('+Math.max(-40,offset)+'px)';};
 const up=()=>{if(!start)return;start=null;$('sheet').classList.remove('dragging');$('sheet').style.transform='';
  if(offset>110)closeSheet();else if(offset<-40)$('sheet').classList.add('full');else if(offset>40&&$('sheet').classList.contains('full'))$('sheet').classList.remove('full');};
 for(const target of [$('sheet-grip')]){target.addEventListener('pointerdown',down);target.addEventListener('pointermove',move);target.addEventListener('pointerup',up);target.addEventListener('pointercancel',up);}
 $('sheet-body').addEventListener('pointerdown',event=>{if(event.target.closest('.sheet-head'))down(event);});
 $('sheet-body').addEventListener('pointermove',move);$('sheet-body').addEventListener('pointerup',up);$('sheet-body').addEventListener('pointercancel',up);
})();
const copyCode=text=>copyText(text,'已复制代码');
// 导出: a record as a PDF, a picture or its text, to keep on the phone or to hand on (export.js). Of a note of the notebook
// the pictures come along.
async function exportRecord(r){
 try{
  const title=r.title||'未命名记录',config=r.kind==='config',page=r.kind==='page',body=r.body||'',own=body.match(/^\s*#\s+(.+)/)?.[1].trim()===title.trim();
  const [{openExport},{drawBody,noteText},ready]=await Promise.all([import('./export.js'),page?import('./notedoc.js'):{},page?openPictures():null]);
  const plainWords=page?noteText(r):config?body:null;
  openExport({title,plain:plainWords,text:plainWords??(own?'':'# '+title+'\n\n')+body,secret:looksSecret([title,page?plainWords:body,r.note||''].join('\n')),async draw(box){
   if(page){box.classList.add('nb-body');drawBody(box,body,{pictures:ready,copy:()=>{}});await picturesIn(box);return;}
   box.classList.add('rich');
   if(r.kind==='question')renderAnswer(box,body);
   else if(config){const code=el('pre',{class:'code'}),frame=el('div',{class:'code-box'},code);renderCode(code,body,formatOf(r));box.append(frame);if(r.note){const note=el('div');renderNote(note,r.note);box.append(note);}}
   else renderNote(box,body);
  }},{toast,error:text=>{toast(text);logError(text);}});
 }catch(e){toast('导出没有成功');logError(e.message);}
}
// Its pictures are fetched when they are first shown; a file waits for them, but not for ever.
async function picturesIn(box){for(let i=0;i<80&&[...box.querySelectorAll('img')].some(img=>!img.src&&!img.classList.contains('gone'));i++)await new Promise(resolve=>setTimeout(resolve,100));}
function actionButton(label,iconName,run,extra=''){return button({class:extra,onClick:run},icon(iconName),label);}
function buildSheet(){
 const id=sheetId,r=plain.get(id);if(!r)return;
 const body=$('sheet-body'),actions=$('sheet-actions');
 const head=el('div',{class:'sheet-head'},el('span',{class:'kind-chip '+r.kind,text:names[r.kind]||'记录'}),r.pinned?el('span',{text:'已置顶'}):null,r.deleted?el('span',{text:'在回收站'}):null);
 const title=el('h2',{id:'sheet-title',class:'sheet-title'+(r.kind==='todo'&&r.done?' done':''),text:r.title||'未命名记录'});
 const when=r.kind==='todo'?'添加于 '+shortTime(r.created||r.updated)+(r.done?' · '+todoTime(r):''):'更新于 '+shortTime(r.updated);
 const meta=el('div',{class:'sheet-meta'},r.tag?el('span',{class:'tag',text:r.tag}):null,el('span',{text:when+(isWaiting(id)?' · 待同步':'')}));
 const parts=[head,title,meta];
 if(r.kind==='question'){const {before,after}=questionParts(id,r);parts.splice(1,0,...before);parts.push(...after);}
 // Which folder a memo is in; a tap moves it.
 const memo=r.kind==='note'&&!r.deleted&&memos.refresh().note(id);
 if(memo)head.append(button({class:'bank-crumb','aria-label':'移动到别的文件夹',onClick:()=>memos.moveTo(memo)},memo.folder?memos.shelf.pathText(memo.folder):outside));
 if(r.kind==='password'){
  const password=el('input',{type:'password',readonly:true,'aria-label':'密码',autocomplete:'off'});password.value=r.password||'';
  parts.push(
   el('div',{class:'secret-field'},el('div',{},el('span',{class:'label',text:'账户'}),el('span',{class:'value',text:r.account||'未填写'})),r.account?button({'aria-label':'复制账户',onClick:()=>copyText(r.account,'已复制账户')},icon('copy')):null),
   el('div',{class:'secret-field'},el('div',{},el('span',{class:'label',text:'密码'}),password),button({'aria-label':'显示或隐藏密码',onClick:()=>{password.type=password.type==='password'?'text':'password';}},icon('eye')),button({'aria-label':'复制密码',onClick:()=>copyText(r.password,'已复制密码')},icon('copy'))));
  if(r.site){const site=el('span',{class:'value'});renderSite(site,r.site);parts.push(el('div',{class:'secret-field'},el('div',{},el('span',{class:'label',text:'网站'}),site)));}
  if(r.body){const rich=el('div',{class:'rich'});renderNote(rich,r.body,copyCode);parts.push(el('span',{class:'section-label',text:'备注'}),rich);}
 }else if(r.kind==='config'){
  if(r.body){
   const code=el('pre',{class:'code','aria-label':'配置内容'});const format=formatOf(r);const lines=renderCode(code,r.body,format);
   parts.push(el('div',{class:'code-box'},el('div',{class:'code-head'},el('strong',{text:formatNames[format]}),el('span',{text:lines+' 行'}),button({class:'text',onClick:()=>copyText(r.body,'已复制配置')},'复制')),code));
  }
  if(r.note){const rich=el('div',{class:'rich'});renderNote(rich,r.note,copyCode);parts.push(el('span',{class:'section-label',text:'说明'}),rich);}
 }else if(r.kind==='page'){
  const rich=el('div',{class:'nb-body'});parts.push(rich);
  void Promise.all([import('./notedoc.js'),openPictures()]).then(([{drawBody},ready])=>drawBody(rich,r.body,{pictures:ready,copy:copyText})).catch(e=>logError(e.message));
 }else if(r.body&&r.kind!=='question'){const rich=el('div',{class:'rich note-card'});renderNote(rich,r.body,copyCode);parts.push(rich);}
 const variables=r.kind==='prompt'?promptVariables(r.body):[];
 let fillResult=null;
 if(variables.length){
  const result=el('div',{class:'fill-result'}),inputs=[];
  const update=()=>{let text=r.body;for(const input of inputs)text=text.split('{{'+input.dataset.variable+'}}').join(input.value);result.textContent=text;fillResult=text;};
  const fields=variables.map(name=>{const input=el('input',{'aria-label':name,autocomplete:'off'});input.dataset.variable=name;input.addEventListener('input',update);inputs.push(input);return el('label',{class:'field'},name,input);});
  parts.push(el('div',{class:'fill'},el('strong',{text:'填充变量'}),...fields,el('span',{class:'section-label',text:'结果'}),result));
  update();
  if(sheetFill)setTimeout(()=>inputs[0]?.focus(),320);
 }
 body.replaceChildren(...parts);
 const edit=actionButton('编辑','pencil',()=>openEditor(id));
 const pin=actionButton(r.pinned?'取消置顶':'置顶',r.pinned?'pin-off':'pin',()=>togglePin(id),r.pinned?'on':'');
 const remove=actionButton('删除','trash',()=>trashRecord(id),'danger'),out=actionButton('导出','share',()=>void exportRecord(plain.get(id)||r));
 if(r.deleted)actions.replaceChildren(actionButton('恢复','undo',()=>restoreRecord(id),'main'));
 else if(r.kind==='todo')actions.replaceChildren(actionButton(r.done?'已完成':'完成',r.done?'circle-check':'circle',()=>toggleDone(id),'main'),edit,pin,remove);
 else if(r.kind==='password')actions.replaceChildren(actionButton('复制密码','key',()=>copyText(r.password,'已复制密码'),'main'),edit,pin,remove);
 else if(variables.length)actions.replaceChildren(actionButton('复制结果','copy',()=>copyText(fillResult),'main'),out,edit,pin,remove);
 else actions.replaceChildren(actionButton(r.kind==='config'?'复制配置':'复制','copy',()=>copyRecord(r),'main'),...(r.kind==='page'||!(r.body||'').trim()?[]:[out]),edit,pin,remove);
 actions.classList.toggle('single',!!r.deleted);actions.style.setProperty('--buttons',actions.childElementCount);
}

// ---- The editor: a full screen for a new record or a change, the same fields as the desktop.
let editingId=null,editorDirty=false,placeChosen=false;
const placeForm=placePicker($('ed-bank'),{catalog:bankCatalog,ask:askName,changed:()=>{placeChosen=true;editorDirty=true;}});
$('ed-lang').replaceChildren(...formats.map(([value,label])=>el('option',{value,text:label})));
function editorKind(){
 const kind=$('ed-kind').value,secret=kind==='password',config=kind==='config',question=kind==='question';
 $('ed-secret').hidden=!secret;$('ed-format-row').hidden=!config;$('ed-note-row').hidden=!config;
 $('ed-bank').hidden=$('ed-bank-tools').hidden=!question;$('ed-tag-row').hidden=question;$('ed-folder-row').hidden=kind!=='note';
 $('ed-title-label').textContent=question?'题目':'标题';$('ed-title').placeholder=question?'例如：抽象类与接口的区别？':'给这条记录起个名字';
 $('ed-body-label').textContent=config?'配置内容':question?'答案':secret||kind==='todo'?'备注':'内容';
 $('ed-body').classList.toggle('code',config);$('ed-body').spellcheck=!config;
 $('ed-body').placeholder=config?'粘贴配置或代码，注释照常写在里面':question?'把 Claude 或 Codex 的回答粘贴到这里，表格、标题和代码都会保留':'记录你的想法…（可粘贴表格）';
 formatHint();fitEditor();
}
// 内容 / 备注 / 说明 grow with their text, so all of it shows and only the editor page scrolls, never a box inside it
// (on a phone a box that scrolls inside a scrolling page is hard to move through). Their rows keep the usual size.
function fitText(box){
 if(!box.offsetParent)return;
 const page=$('editor-form'),top=page.scrollTop;
 box.style.height='auto';box.style.height=box.scrollHeight+box.offsetHeight-box.clientHeight+'px';
 page.scrollTop=top;
}
function fitEditor(){for(const id of ['ed-body','ed-note'])fitText($(id));}
const fittedWidth=new WeakMap(),widthWatch=new ResizeObserver(entries=>{
 for(const {target,contentRect} of entries){const width=Math.round(contentRect.width);if(fittedWidth.get(target)!==width){fittedWidth.set(target,width);fitText(target);}}
});
for(const id of ['ed-body','ed-note']){$(id).addEventListener('input',()=>fitText($(id)));widthWatch.observe($(id));}
function formatHint(){const code=$('ed-kind').value==='config'?$('ed-body').value:'';$('ed-lang').options[0].textContent='自动识别'+(code.trim()?' · '+formatNames[detectLang(code)]:'');if($('ed-kind').value==='question')$('ed-bank-hint').textContent=codeHint($('ed-body').value);}
// What the editor was filled with: if a sync has brought another version since, saving keeps both.
let filledWith=null;
function openEditor(id=null,kind='note'){
 const r=id?plain.get(id):null;editingId=id;editorDirty=false;filledWith=r;
 $('editor-title').textContent=r?'编辑':'新建记录';
 $('ed-kind').value=r?.kind||kind;
 for(const [field,key] of [['ed-title','title'],['ed-account','account'],['ed-password','password'],['ed-site','site'],['ed-body','body'],['ed-note','note'],['ed-tag','tag'],['ed-lang','lang']])$(field).value=r?.[key]||'';
 if(!r&&kind==='todo')$('ed-tag').value=todoTag;
 memos.refresh();if(r)setMemoFolder(memos.shelf.note(id)?.folder||'');else setMemoFolder(recordFilter==='note'&&memoAt!==none?memoAt:'',true);
 placeForm.set(r||{category:bankPlace.category===none?'':bankPlace.category,subs:bankPlace.sub?[bankPlace.sub]:[],qtype:bankShow.type});placeChosen=r?!!r.category:!!bankPlace.sub;
 $('ed-password').type='password';
 $('ed-tag-list').replaceChildren(...[...new Set([...plain.values()].filter(x=>!x.deleted&&x.tag).map(x=>x.tag))].map(tag=>el('option',{value:tag})));
 $('editor').hidden=false;editorKind();$('editor-form').scrollTop=0;
 if(!$('sheet-layer').hidden&&raiseOverlay('sheet'))replaceOverlay('editor',hideEditor);
 else pushOverlay('editor',hideEditor);
 if(!r)setTimeout(()=>$('ed-title').focus(),50);
}
function hideEditor(){$('editor').hidden=true;editingId=null;editorDirty=false;}
function leaveEditor(){if(editorDirty&&!confirm('修改还没有保存，确定放弃吗？'))return;editorDirty=false;closeOverlay('editor');}
$('editor-cancel').addEventListener('click',leaveEditor);
$('editor-form').addEventListener('input',()=>{editorDirty=true;});
$('editor-form').addEventListener('submit',event=>event.preventDefault());
$('ed-kind').addEventListener('change',editorKind);$('ed-body').addEventListener('input',formatHint);
$('ed-reveal').append(icon('eye'));$('ed-generate').append(icon('dices'));
$('ed-reveal').addEventListener('click',()=>{$('ed-password').type=$('ed-password').type==='password'?'text':'password';});
$('ed-generate').addEventListener('click',()=>{
 const alphabet='ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*';let result='';
 while(result.length<22){const [n]=crypto.getRandomValues(new Uint8Array(1));if(n<Math.floor(256/alphabet.length)*alphabet.length)result+=alphabet[n%alphabet.length];}
 $('ed-password').value=result;$('ed-password').type='text';editorDirty=true;
});
for(const id of ['ed-body','ed-note'])$(id).addEventListener('paste',event=>{if(id==='ed-body'&&$('ed-kind').value==='config')return;
 if(id==='ed-body'&&$('ed-kind').value==='question')pasteAnswer(event,{title:$('ed-title'),body:$('ed-body'),catalog:bankCatalog(),suggest:place=>{if(!placeChosen)placeForm.set(place);}});
 else pasteRich(event);
 editorDirty=true;
});
$('ed-bank-code').append(icon('square-code'),'识别代码');
$('ed-bank-code').addEventListener('pointerdown',event=>event.preventDefault());
$('ed-bank-code').addEventListener('click',()=>{if(!markCode($('ed-body')))toast('没有找到还没标出来的代码，可以先选中那几行再点');});
$('editor-save').addEventListener('click',()=>{
 const kind=$('ed-kind').value,previous=editingId?plain.get(editingId)||{}:{},now=Date.now(),done=kind==='todo'&&!!previous.done;
 const value={kind,title:$('ed-title').value.trim()||'未命名记录',body:$('ed-body').value,tag:$('ed-tag').value.trim(),pinned:!!previous.pinned,account:$('ed-account').value,password:$('ed-password').value,site:$('ed-site').value,note:$('ed-note').value,lang:$('ed-lang').value,created:previous.created||now,done,doneAt:done?previous.doneAt:undefined,deleted:false,updated:now};
 if(kind==='question'){
  const old=previous.kind==='question'?previous:{};
  Object.assign(value,placeForm.value(),{title:$('ed-title').value.trim()||splitQuestion(value.body).title||'未命名题目',level:old.level,from:old.from||'',inbox:false});
 }
 if(kind==='note')value.folder=memoMoved?memoFolder:previous.folder||'';
 const id=editingId||crypto.randomUUID(),both=filledWith&&filledWith!==previous?keepBoth(filledWith,previous,value):{value};
 applyLocal([{id,previous:editingId?previous:null,value:both.value},...(both.copy?[{id:crypto.randomUUID(),previous:null,value:both.copy}]:[])]);
 // Saved into another folder than the one shown, the list goes along.
 if(kind==='note'&&memoAt&&!inPlace(memos.refresh(),memoAt)(id)){memoAt=memos.shelf.note(id)?.folder||none;render();}
 editorDirty=false;closeOverlay('editor');toast(both.copy?'已保存。别处也改过这条，那边的内容另存为“冲突副本”':'已保存');
});
$('new-record').addEventListener('click',()=>openEditor(null,['note','prompt','password','config'].includes(recordFilter)?recordFilter:'note'));
$('new-password').addEventListener('click',()=>openEditor(null,'password'));

// ---- Adding a to-do: a typed title names it and keeps all of the text as its note; without one, the first line of
// the text is the title (Markdown marks left out; a table keeps itself whole and is named after its columns).
function fitTodoBody(){const box=$('todo-body');box.style.height='';if(box.value&&box.scrollHeight>box.clientHeight)box.style.height=Math.min(box.scrollHeight,180)+'px';}
function addTodo(){
 const titleBox=$('todo-title'),box=$('todo-body'),tagBox=$('todo-tag');
 const text=box.value.replace(/\r\n?/g,'\n').trim(),typed=titleBox.value.trim();if(!text&&!typed)return;
 const cut=text.indexOf('\n'),first=(cut<0?text:text.slice(0,cut)).trim(),table=first.startsWith('|')||tabCells(first)>=2;
 const title=typed||plainText(first).trim()||first,body=typed||table?text:cut<0?'':text.slice(cut+1).replace(/^(?:[ \t]*\n)+/,'').trimEnd();
 const tag=tagBox.value.trim(),now=Date.now();
 titleBox.value='';box.value='';fitTodoBody();tagBox.value=todoTag;$('todo-tag-picks').hidden=true;
 applyLocal([{id:crypto.randomUUID(),previous:null,value:{kind:'todo',title,body,tag,pinned:false,account:'',password:'',site:'',note:'',lang:'',done:false,deleted:false,created:now,updated:now}}]);
 if(todoTag&&tag!==todoTag)toast('已添加到'+(tag?'标签“'+tag+'”':'无标签'));
}
$('todo-submit').addEventListener('click',addTodo);
$('todo-title').addEventListener('keydown',event=>{if(event.key==='Enter'&&!event.isComposing){event.preventDefault();addTodo();}});
$('todo-body').addEventListener('input',fitTodoBody);
$('todo-body').addEventListener('paste',event=>{pasteRich(event);setTimeout(fitTodoBody);});
// Several lines pasted into the one-line title go to the text box instead, so no line break is lost.
$('todo-title').addEventListener('paste',event=>{
 const text=event.clipboardData?.getData('text/plain')||'';if(!/\n/.test(text.trim()))return;
 event.preventDefault();const box=$('todo-body');box.focus();box.setSelectionRange(box.value.length,box.value.length);
 document.execCommand('insertText',false,(box.value&&!box.value.endsWith('\n')?'\n':'')+(richPaste(event.clipboardData)??text));fitTodoBody();
});
// The tag box offers the tags to-dos use, newest first, narrowed while typing.
function showTagPicks(){
 const query=$('todo-tag').value.trim().toLowerCase(),tags=todoTagHistory().filter(tag=>tag.toLowerCase().includes(query)&&tag!==$('todo-tag').value.trim());
 $('todo-tag-picks').replaceChildren(...tags.slice(0,12).map(tag=>button({onPointerdown:event=>event.preventDefault(),onClick:()=>{$('todo-tag').value=tag;$('todo-tag-picks').hidden=true;}},tag)));
 $('todo-tag-picks').hidden=!tags.length;
}
$('todo-tag').addEventListener('focus',showTagPicks);$('todo-tag').addEventListener('input',showTagPicks);
$('todo-tag').addEventListener('blur',()=>setTimeout(()=>{$('todo-tag-picks').hidden=true;},150));

// ---- Static icons, then the first screen.
$('open-folders').append(noteIcon('panel-left-open'));$('drawer-add').append(noteIcon('folder-plus'));$('drawer-close').append(noteIcon('panel-left-close'));
$('sync-now').append(icon('cloud'));$('new-record').append(icon('plus'));$('new-password').append(icon('plus'));$('new-question').append(icon('plus'));$('me-back').append(icon('arrow-left'));
$('grammar-refresh').append(icon('refresh'));$('grammar-prev').append(icon('chevron-left'));$('grammar-next').append(icon('chevron-right'));
document.querySelectorAll('.search-icon').forEach(span=>span.append(icon('search')));
document.querySelector('.todo-plus').append(icon('plus'));
document.querySelectorAll('.tab-icon').forEach(span=>span.append(icon(span.dataset.icon)));
if(!window.isSecureContext||!crypto?.subtle){
 showLogin('这个页面需要通过受信任的 HTTPS 打开，才能在手机上解密。请先安装服务器证书，再用 https:// 地址打开。');
 $('login-submit').disabled=true;
}else if(!(await resumeRemembered()))showLogin();
