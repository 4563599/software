// 笔记本: notes in folders and sub-folders, for the desktop's library and the phone page. A note is a record like the
// others (kind `page`, its text in `body`, see notedoc.js). The folders are one record of their own, each with the time
// it was last changed: when two devices changed folders at once, the newest word on each folder counts. A deleted
// folder stays there for a while as gone, and comes back with a note that is restored into it.
import {folderKind,keepBoth,pageKind} from './bank.js';
import {shortTime} from './rich.js';
import {about,drawBody,h,icon,noteText,picturesIn} from './notedoc.js';
import {closePop,pop,popItem,richEditor} from './noteedit.js';

const base={id:'main',name:'我的笔记',parent:'',at:0},blank={body:'',tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',deleted:false};
const day=864e5,largest=110000,byName=(a,b)=>a.name.localeCompare(b.name,'zh-CN',{numeric:true});

// The folders and notes as they are now.
export function shelf(records){
 const notes=[],lists=[],known=new Map([[base.id,base]]);
 for(const [id,r] of records){if(r.deleted)continue;if(r.kind===folderKind)lists.push([id,r]);else if(r.kind===pageKind)notes.push({id,r});}
 lists.sort(([,a],[,b])=>(a.created||0)-(b.created||0));
 for(const [,r] of lists)for(const f of Array.isArray(r.folders)?r.folders:[])if(f&&typeof f.id==='string'&&typeof f.name==='string'&&!(known.get(f.id)?.at>=f.at))known.set(f.id,{...f,parent:typeof f.parent==='string'?f.parent:''});
 const live=new Map(),raise=id=>{while(known.has(id)&&!live.has(id)){const f=known.get(id);live.set(id,{...f});id=f.parent;}};
 for(const f of known.values())if(!f.gone)raise(f.id);
 for(const n of notes){n.folder=known.has(n.r.folder)?n.r.folder:base.id;raise(n.folder);}
 if(!live.size)raise(base.id);
 // Two devices can have moved two folders into each other: one of them goes back out.
 for(const f of live.values()){const seen=new Set([f.id]);let up=f;while(up&&up.parent){up=live.get(up.parent);if(!up||seen.has(up.id)){if(!up||up===f)f.parent=live.has(f.parent)&&up!==f?f.parent:'';break;}seen.add(up.id);}}
 const kids=new Map();for(const f of live.values())kids.set(f.parent,[...(kids.get(f.parent)||[]),f]);for(const list of kids.values())list.sort(byName);
 const subs=id=>kids.get(id)||[],below=id=>[id,...subs(id).flatMap(f=>below(f.id))];
 const path=id=>{const out=[];for(let f=live.get(id);f;f=live.get(f.parent))out.unshift(f);return out;};
 return {notes,lists,known,folders:live,subs,below,path,folder:id=>live.get(id),note:id=>notes.find(n=>n.id===id),pathText:id=>path(id).map(f=>f.name).join(' › ')||'最外层',count:id=>{const all=new Set(below(id));return notes.filter(n=>all.has(n.folder)).length;}};
}

// ---- What the desktop and the phone share. `hooks`: records() gives [id,record] pairs, apply(entries) saves changes,
// waiting(id) says whether one still has to be synced, pictures, copy(text), openLink(href), error(text).
function tools(hooks,draw){
 let s=shelf([]),toastTimer;const refresh=()=>s=shelf(hooks.records());
 function toast(text,undo){
  document.querySelector('.nb-toast')?.remove();clearTimeout(toastTimer);
  const box=h('div',{class:'nb-toast',role:'status'},h('span',{text}),undo&&h('button',{text:'撤销',onclick:()=>{box.remove();undo();}}));
  (document.querySelector('dialog[open]')||document.body).append(box);toastTimer=setTimeout(()=>box.remove(),undo?7000:2600);
 }
 // ---- Dialogs
 const dialog=fill=>new Promise(resolve=>{let answer;const box=h('dialog',{class:'nb-dialog',onclose:()=>{box.remove();resolve(answer);}}),done=value=>{answer=value;box.close();};box.append(...fill(done));document.body.append(box);box.showModal();});
 const ask=(label,value='',most=40)=>dialog(done=>{
  const input=h('input',{value,maxLength:most,autocomplete:'off'});setTimeout(()=>input.select());
  return [h('form',{onsubmit:e=>{e.preventDefault();if(input.value.trim())done(input.value.trim());}},h('label',{},label,input),h('div',{class:'nb-buttons'},h('button',{text:'取消',onclick:()=>done()}),h('button',{class:'primary',type:'submit',text:'确定'})))];
 });
 const pick=(title,current,without=[],outside=false)=>dialog(done=>{
  let chosen=current;const list=h('div',{class:'nb-pick'}),row=(id,name,depth)=>{const e=h('div',{class:'nb-row'+(chosen===id?' active':'')},h('button',{class:'nb-name','aria-pressed':String(chosen===id),onclick:()=>{chosen=id;fill();},ondblclick:()=>done(id)},icon(id?'folder':'notebook-text'),h('span',{text:name}),chosen===id&&icon('check')));e.style.setProperty('--depth',depth);return e;};
  const all=(parent,depth)=>s.subs(parent).filter(f=>!without.includes(f.id)).flatMap(f=>[row(f.id,f.name,depth),...all(f.id,depth+1)]);
  const fill=()=>list.replaceChildren(...(outside?[row('','最外层',0)]:[]),...all('',outside?1:0));fill();
  return [h('header',{},h('h2',{text:title}),h('button',{'aria-label':'关闭',onclick:()=>done()},icon('x'))),list,h('div',{class:'nb-buttons'},h('button',{text:'取消',onclick:()=>done()}),h('button',{class:'primary',text:'放到这里',onclick:()=>done(chosen)}))];
 });
 // ---- Changes
 const write=entries=>{const saved=hooks.apply(entries);saved.catch(()=>{});draw();return saved;};
 const put=(id,change)=>({id,previous:s.note(id)?.r||null,value:{...s.note(id).r,...change}});
 function changeFolders(changes,more=[]){
  refresh();const now=Date.now(),all=new Map(s.known);
  for(const change of changes){const old=all.get(change.id);all.set(change.id,{...old,...change,at:Math.max(now,(old?.at||0)+1)});}
  const folders=[...all.values()].filter(f=>!f.gone||now-f.at<200*day).map(({id,name,parent,at,gone})=>({id,name,parent,at,...(gone?{gone}:{})}));
  const [first,...others]=s.lists;
  return write([{id:first?.[0]||crypto.randomUUID(),previous:first?.[1]||null,value:{...blank,kind:folderKind,title:'笔记本的文件夹',folders,created:first?.[1].created||now,updated:now}},...others.map(([id,r])=>({id,previous:r,value:{...r,deleted:true,updated:now}})),...more]);
 }
 async function addFolder(parent=''){
  const name=await ask(parent?`在「${s.folder(parent).name}」里新建子文件夹`:'新建文件夹');if(!name)return null;
  const id=crypto.randomUUID();changeFolders([{id,name,parent}]);toast(`已新建「${name}」`);return id;
 }
 async function renameFolder(f){const name=await ask('重命名文件夹',f.name);if(name&&name!==f.name)changeFolders([{id:f.id,name}]);}
 function moveFolder(id,parent){const f=s.folder(id),before=f.parent;changeFolders([{id,parent}]);toast(`「${f.name}」已移到${parent?`「${s.folder(parent).name}」里`:'最外层'}`,()=>changeFolders([{id,parent:before}]));}
 async function moveFolderTo(f){const to=await pick('把「'+f.name+'」移动到',f.parent,s.below(f.id),true);if(to!==undefined&&to!==f.parent)moveFolder(f.id,to);}
 function dropFolder(f){
  const ids=s.below(f.id),inside=new Set(ids),notes=s.notes.filter(n=>inside.has(n.folder)),now=Date.now();
  changeFolders(ids.map(id=>({id,gone:true})),notes.map(n=>put(n.id,{deleted:true,updated:now})));
  toast(notes.length?`「${f.name}」和里面的 ${notes.length} 篇笔记已放进回收站`:`已删除「${f.name}」`,()=>changeFolders(ids.map(id=>({id,gone:false})),notes.map(n=>({id:n.id,previous:null,value:n.r}))));
 }
 function pin(n){const on=!n.r.pinned;write([put(n.id,{pinned:on})]);toast(on?'已置顶':'已取消置顶');}
 function move(id,folder){const before=s.note(id).r.folder;write([put(id,{folder})]);toast(`已移到「${s.folder(folder).name}」`,()=>{refresh();if(s.note(id))write([put(id,{folder:before})]);});}
 async function moveTo(n){const to=await pick('移动到哪个文件夹',n.folder);if(to&&to!==n.folder)move(n.id,to);}
 function drop(n){write([put(n.id,{deleted:true,updated:Date.now()})]);toast('已放进回收站',()=>write([{id:n.id,previous:null,value:n.r}]));}
 const tick=(id,body)=>{refresh();if(s.note(id))write([put(id,{body,updated:Date.now()})]);};
 const copyNote=async n=>{await hooks.copy(noteText(n.r));toast('已复制全文');};
 // ---- Writing: `e` holds what is being written, `e.filled` the version it began with.
 function begin(n,folder){return {id:n?.id||null,filled:n?.r||null,folder:n?.folder||folder,title:n?.r.title||'',tag:n?.r.tag||'',start:{title:n?.r.title||'',tag:n?.r.tag||'',folder:n?.folder||folder},editor:null};}
 function openEditor(e,phone){e.editor=richEditor(e.filled?.body||e.body||'',{pictures:hooks.pictures,copy:hooks.copy,say:toast,ask:(label,value)=>ask(label,value,2000),changed:()=>{}},phone);return e.editor;}
 const touched=e=>e.unsaved||e.title!==e.start.title||e.tag!==e.start.tag||e.folder!==e.start.folder||e.editor.touched();
 // Saves and gives the note's id, or null when there was a reason not to. The pictures are on the disk before the note
 // that shows them; what is typed meanwhile is taken along.
 async function save(e){
  if(e.saving)return null;e.saving=true;
  try{
   closePop();let body;
   do{body=await e.editor.finish();await hooks.pictures.keep(picturesIn(body));}while(e.editor.read()!==body);
   if(!e.title.trim()&&!body){toast('先写点内容');return null;}
   refresh();const now=Date.now(),previous=e.id?hooks.record(e.id):null;
   let value={...blank,kind:pageKind,title:e.title.trim(),body,tag:e.tag.trim(),folder:e.folder,pinned:!!previous?.pinned,created:previous?.created||now,updated:now};
   if(!value.title){const known=about(value);value.title=(known.plain||known.firstCode||'图片').slice(0,30);}
   if(new TextEncoder().encode(JSON.stringify(value)).length>largest){hooks.error('这篇笔记太长，存不下，请把一部分移到另一篇（图片不算在内）');return null;}
   const both=e.filled&&previous&&previous!==e.filled?keepBoth(e.filled,previous,value):{value},id=previous?e.id:crypto.randomUUID();
   hooks.apply([{id,previous,value:both.value},...(both.copy?[{id:crypto.randomUUID(),previous:null,value:both.copy}]:[])]).catch(()=>hooks.failed?.(id,value));
   toast(both.copy?'已保存。别处也改过这篇，那边的内容另存为“冲突副本”':'已保存');return id;
  }catch(problem){hooks.error('还没有保存：'+problem.message);return null;}
  finally{e.saving=false;}
 }
 // ---- One note in a list
 const newest=(a,b)=>Number(!!b.r.pinned)-Number(!!a.r.pinned)||b.r.updated-a.r.updated;
 function marked(text,query){const at=query?text.toLowerCase().indexOf(query):-1;return at<0?[text]:[text.slice(0,at),h('mark',{text:text.slice(at,at+query.length)}),text.slice(at+query.length)];}
 function item(n,{query='',place=false,active=false,open}){
  const {plain,firstCode,lines,langs,pictures}=about(n.r);let text=plain,code=false;if(!text){text=firstCode;code=!!text;}
  if(query&&!text.slice(0,40).toLowerCase().includes(query)){const hit=lines.find(line=>line.toLowerCase().includes(query));if(hit){const at=hit.toLowerCase().indexOf(query);text=(at>14?'…':'')+hit.slice(Math.max(0,at-14),at+160).trim();}}
  return h('button',{class:'nb-item'+(active?' active':''),title:n.r.title,'data-id':n.id,onclick:open},
   h('span',{class:'nb-item-title'},n.r.pinned&&icon('pin'),h('span',{},marked(n.r.title,query))),h('span',{class:'nb-item-text'+(code?' code':'')},marked(text.slice(0,200)||(pictures?'［图片］':'（没有内容）'),query)),
   h('span',{class:'nb-item-foot'},h('span',{text:shortTime(n.r.updated)+(place?' · '+s.folder(n.folder).name:'')+(hooks.waiting(n.id)?' · 待同步':'')}),langs.slice(0,2).map(name=>h('em',{class:'nb-lang',text:name}))));
 }
 return {get shelf(){return s;},refresh,toast,ask,pick,addFolder,renameFolder,moveFolder,moveFolderTo,dropFolder,pin,move,moveTo,drop,tick,copyNote,begin,openEditor,touched,save,newest,item};
}

// ---- The desktop: folders, the notes of one, and the note. `hooks` has besides: menu(event,target,items), as the app's
// other lists have it, and place(value), which keeps where the user was (ids only).
export function createNotebook(host,hooks,kept={}){
 const list_=value=>Array.isArray(value)?value.filter(id=>typeof id==='string'):[];
 const state={sel:['all','pinned','folder'].includes(kept.sel?.type)?kept.sel:{type:'all'},open:new Set(list_(kept.open)),deep:kept.deep!==false,sort:['updated','created','title'].includes(kept.sort)?kept.sort:'updated',query:'',everywhere:false,note:typeof kept.note==='string'?kept.note:null,edit:null,outline:typeof kept.outline==='boolean'?kept.outline:null};
 const t=tools(hooks,draw);let dragged=null,drawn=null;
 const search=h('input',{placeholder:'搜索标题、正文和代码','aria-label':'搜索笔记',title:'搜索标题、正文和代码（Ctrl+F）',oninput:()=>{
  state.query=search.value;const n=t.shelf.note(state.note);
  if(!state.query&&n&&!listed().includes(n)){state.everywhere=false;state.sel={type:'folder',id:n.folder};reveal(n.folder);drawTree();}drawList();
 }}),quick=h('div',{class:'nb-quick'}),folders=h('div',{class:'nb-folders'}),place=h('div',{class:'nb-place'}),items=h('div',{class:'nb-items'}),pane=h('section',{class:'nb-note','aria-label':'笔记'});
 const grid=h('div',{class:'nb'},
  h('nav',{class:'nb-tree','aria-label':'文件夹'},h('div',{class:'nb-tree-head'},h('strong',{text:'文件夹'}),h('button',{class:'nb-icon',title:'全部展开或收起','aria-label':'全部展开或收起',onclick:()=>{if(state.open.size)state.open.clear();else for(const id of t.shelf.folders.keys())state.open.add(id);drawTree();keep();}},icon('chevrons-down-up')),h('button',{class:'nb-icon',title:'新建文件夹','aria-label':'新建文件夹',onclick:()=>t.addFolder('')},icon('folder-plus'))),h('div',{class:'nb-tree-scroll'},quick,folders)),
  h('section',{class:'nb-list','aria-label':'笔记列表'},h('div',{class:'searchbar'},icon('search'),search,h('button',{title:'新建笔记（Ctrl+N）','aria-label':'新建笔记',onclick:()=>create()},icon('plus'))),place,items),pane);
 host.replaceChildren(grid);
 const keep=()=>hooks.place({sel:state.sel,open:[...state.open],deep:state.deep,sort:state.sort,note:state.note,outline:state.outline});
 const reveal=id=>{for(const f of t.shelf.path(id).slice(0,-1))state.open.add(f.id);};
 const here=()=>state.sel.type==='folder'?state.sel.id:t.shelf.note(state.note)?.folder||t.shelf.subs('')[0].id;

 // ---- Folders
 function select(sel){
  if(!leave())return;
  state.sel=sel;state.query=search.value='';state.everywhere=false;state.deep=true;if(sel.type==='folder')reveal(sel.id);
  const list=listed();if(!list.some(n=>n.id===state.note))state.note=list[0]?.id||null;draw();keep();
 }
 const fold=id=>{state.open.has(id)?state.open.delete(id):state.open.add(id);drawTree();keep();};
 function folderRow(f,depth){
  const has=t.shelf.subs(f.id).length>0,open=state.open.has(f.id),active=state.edit?state.edit.folder===f.id:state.sel.type==='folder'&&state.sel.id===f.id;
  const row=h('div',{class:'nb-row has-more'+(active?' active':''),draggable:true,'data-folder':f.id},
   h('button',{class:'nb-fold'+(has?'':' none'),'aria-label':(open?'收起':'展开')+f.name,'aria-expanded':String(open),onclick:()=>fold(f.id)},icon('chevron-right')),
   h('button',{class:'nb-name',title:f.name,onclick:()=>select({type:'folder',id:f.id}),ondblclick:()=>has&&fold(f.id)},icon(open&&has?'folder-open':'folder'),h('span',{text:f.name}),h('small',{text:t.shelf.count(f.id)||''})),
   h('button',{class:'nb-more',title:'更多','aria-label':f.name+'的更多操作',onclick:e=>folderMenu(e,f,row)},icon('ellipsis')));
  row.style.setProperty('--depth',depth);
  row.oncontextmenu=e=>folderMenu(e,f,row);
  row.ondragstart=e=>{dragged={folder:f.id};e.dataTransfer.effectAllowed='move';e.dataTransfer.setData('text/plain',f.name);row.classList.add('dragging');};
  row.ondragend=()=>{dragged=null;row.classList.remove('dragging');draw();};
  dropOn(row,f.id);return row;
 }
 function dropOn(element,target){
  const can=()=>dragged&&(dragged.note?target&&t.shelf.note(dragged.note)?.folder!==target:!t.shelf.below(dragged.folder).includes(target)&&t.shelf.folder(dragged.folder)?.parent!==target);
  element.ondragover=e=>{e.stopPropagation();if(!can())return;e.preventDefault();element.classList.add('drop');};
  element.ondragleave=()=>element.classList.remove('drop');
  element.ondrop=e=>{e.stopPropagation();if(!can())return;e.preventDefault();element.classList.remove('drop');const {note,folder}=dragged;dragged=null;if(note)t.move(note,target);else{if(target)state.open.add(target);t.moveFolder(folder,target);}};
 }
 function drawTree(){
  const quickRow=(type,name,label,count)=>h('div',{class:'nb-row'+(state.sel.type===type&&!state.edit?' active':'')},h('button',{class:'nb-name',onclick:()=>select({type})},icon(name),h('span',{text:label}),h('small',{text:count||''})));
  const rows=(parent,depth)=>t.shelf.subs(parent).flatMap(f=>[folderRow(f,depth),...(state.open.has(f.id)?rows(f.id,depth+1):[])]);
  quick.replaceChildren(quickRow('all','files','全部笔记',t.shelf.notes.length),quickRow('pinned','pin','已置顶',t.shelf.notes.filter(n=>n.r.pinned).length));folders.replaceChildren(...rows('',0));
 }
 dropOn(folders,'');
 function folderMenu(event,f,row){
  hooks.menu(event,row,[{icon:'square-pen',label:'新建笔记',run:()=>create(f.id)},{icon:'folder-plus',label:'新建子文件夹',run:async()=>{state.open.add(f.id);await t.addFolder(f.id);}},null,
   {icon:'pencil',label:'重命名',run:()=>t.renameFolder(f)},{icon:'folder-input',label:'移动到…',run:()=>t.moveFolderTo(f)},null,
   {icon:'trash-2',label:'删除文件夹',danger:true,run:()=>{if(state.edit&&t.shelf.below(f.id).includes(state.edit.folder)&&!leave())return;t.dropFolder(f);}}]);
 }

 // ---- The notes
 function listed(){
  const query=state.query.trim().toLowerCase(),{type,id}=state.sel,ids=type==='folder'?new Set(state.deep||query?t.shelf.below(id):[id]):null;
  const list=t.shelf.notes.filter(n=>(query&&state.everywhere||type==='all'||(type==='pinned'?n.r.pinned:ids.has(n.folder)))&&(!query||about(n.r).all.includes(query)));
  return list.sort((a,b)=>state.sort==='title'?a.r.title.localeCompare(b.r.title,'zh-CN',{numeric:true}):Number(!!b.r.pinned)-Number(!!a.r.pinned)||b.r[state.sort]-a.r[state.sort]);
 }
 function drawList(){
  const {type,id}=state.sel,query=state.query.trim().toLowerCase(),list=listed(),name=type==='all'?'全部笔记':type==='pinned'?'已置顶':t.shelf.folder(id).name;
  const segment=options=>h('div',{class:'bank-segment',role:'group'},options.map(([label,on,go])=>h('button',{class:on?'active':'',text:label,'aria-pressed':String(on),onclick:()=>{go();drawList();keep();}})));
  const has=type==='folder'&&t.shelf.subs(id).length>0,own=has&&t.shelf.notes.filter(n=>n.folder===id).length;
  const sort=h('select',{'aria-label':'排序',onchange:()=>{state.sort=sort.value;drawList();keep();}},[['updated','最近修改'],['created','最近新建'],['title','按标题']].map(([value,text])=>h('option',{value,text,selected:state.sort===value})));
  const bar=query?type!=='all'&&segment([[name,!state.everywhere,()=>{state.everywhere=false;}],['全部笔记',state.everywhere,()=>{state.everywhere=true;}]]):has&&segment([['含子文件夹 '+t.shelf.count(id),state.deep,()=>{state.deep=true;}],['仅本层 '+own,!state.deep,()=>{state.deep=false;}]]);
  place.replaceChildren(h('div',{class:'nb-place-line'},h('strong',{text:query?'搜索结果':name}),h('span',{class:'count',text:list.length+' 篇'}),sort),...(bar?[bar]:[]));
  const focused=items.contains(document.activeElement)&&document.activeElement.dataset.id;
  const rows=list.map(n=>{
   const row=t.item(n,{query,place:type!=='folder'||n.folder!==id,active:n.id===state.note&&!state.edit,open:()=>{if(!leave())return;state.note=n.id;draw();keep();}});
   row.draggable=true;row.ondragstart=e=>{dragged={note:n.id};e.dataTransfer.effectAllowed='move';e.dataTransfer.setData('text/plain',n.r.title);row.classList.add('dragging');};row.ondragend=()=>{dragged=null;row.classList.remove('dragging');draw();};
   row.oncontextmenu=e=>noteMenu(e,n,row);return row;
  });
  items.replaceChildren(...(rows.length?rows:[h('div',{class:'nb-none'},h('p',{text:query?'没有找到包含「'+state.query.trim()+'」的笔记':type==='pinned'?'还没有置顶的笔记':'这里还没有笔记'}),!query&&type!=='pinned'&&h('button',{class:'primary',onclick:()=>create()},icon('plus'),'写第一篇'))]));
  if(focused)items.querySelector(`[data-id="${focused}"]`)?.focus({preventScroll:true});
 }
 function noteMenu(event,n,row){hooks.menu(event,row,[{icon:'pencil',label:'编辑',run:()=>write(n)},{icon:n.r.pinned?'pin-off':'pin',label:n.r.pinned?'取消置顶':'置顶',run:()=>t.pin(n)},{icon:'folder-input',label:'移动到…',run:()=>t.moveTo(n)},{icon:'copy',label:'复制全文',run:()=>t.copyNote(n)},null,{icon:'trash-2',label:'删除',danger:true,run:()=>drop(n)}]);}
 function drop(n){if(state.edit?.id===n.id&&!leave())return;const list=listed(),at=list.findIndex(x=>x.id===n.id);if(state.note===n.id)state.note=(list[at+1]||list[at-1])?.id||null;t.drop(n);}

 // ---- One note. Drawn again only when it or the room for it changed, so a sync leaves reading and selecting alone.
 function drawNote(){
  grid.classList.toggle('editing',!!state.edit);if(state.edit)return;
  const n=t.shelf.note(state.note),docks=pane.clientWidth>=900,key=JSON.stringify([state.note,docks,state.outline,n&&t.shelf.pathText(n.folder)]);
  if(drawn&&drawn.r===(n?.r||null)&&drawn.key===key){hooks.pictures.retry(pane);return;}
  const top=drawn?.id===state.note?pane.querySelector('.nb-scroll')?.scrollTop||0:0;drawn={r:n?.r||null,key,id:state.note};
  if(!n){pane.replaceChildren(h('div',{class:'nb-empty'},icon('notebook-text'),h('p',{text:t.shelf.notes.length?'选一篇笔记，或者新建一篇':'写下第一篇笔记，图片可以直接粘贴进来'}),h('button',{class:'primary',onclick:()=>create()},icon('plus'),'新建笔记')));return;}
  const body=h('div',{class:'nb-body'});drawBody(body,n.r.body,{pictures:hooks.pictures,copy:hooks.copy,openLink:hooks.openLink,tick:doc=>t.tick(n.id,doc)});
  const scroll=h('div',{class:'nb-scroll',ondblclick:e=>{if(!e.target.closest('.nb-code,button,img,a,ul.check'))write(n);}},h('article',{class:'nb-paper'},h('h1',{text:n.r.title}),h('div',{class:'nb-meta'},n.r.tag&&h('span',{class:'nb-tag',text:n.r.tag}),h('span',{text:'更新于 '+shortTime(n.r.updated)}),h('span',{text:about(n.r).letters+' 字'})),body));
  const heads=[...body.querySelectorAll('h1,h2,h3,h4,h5,h6')].filter(head=>head.textContent.trim()),page=h('div',{class:'nb-page'},scroll),shown=heads.length>1&&(state.outline??docks);
  const crumbs=h('nav',{class:'nb-crumbs','aria-label':'所在文件夹'},t.shelf.path(n.folder).flatMap((f,i)=>[i>0&&icon('chevron-right'),h('button',{text:f.name,onclick:()=>select({type:'folder',id:f.id})})]));
  const toggle=heads.length>1&&h('button',{'aria-pressed':String(!!shown),title:'显示 / 隐藏目录',onclick:()=>{state.outline=!shown;drawNote();keep();}},icon('list-tree'),'目录');
  const action=(name,label,go,pressed)=>h('button',{onclick:go,'aria-pressed':pressed===undefined?undefined:String(pressed)},icon(name),h('span',{text:label})),parts=[h('div',{class:'nb-note-top'},crumbs,toggle),page];
  if(shown){
   const lowest=Math.min(...heads.map(head=>+head.tagName[1])),outline=h('nav',{class:'nb-outline'+(docks?'':' floating'),'aria-label':'目录'},h('strong',{text:'目录'}),heads.map((head,i)=>h('button',{class:'level-'+Math.min(4,1+(head.tagName[1]-lowest)),text:head.textContent,onclick:()=>{scroll.scrollTop+=head.getBoundingClientRect().top-scroll.getBoundingClientRect().top-10;went={i,top:scroll.scrollTop};mark();if(!docks){state.outline=false;outline.remove();toggle.setAttribute('aria-pressed','false');drawn=null;}}})));
   let went=null;const mark=()=>{const buttons=[...outline.querySelectorAll('button')],set=at=>buttons.forEach((b,i)=>b.classList.toggle('active',i===at));if(went&&Math.abs(went.top-scroll.scrollTop)<2){set(went.i);return;}went=null;const line=scroll.getBoundingClientRect().top+60;let at=heads.findLastIndex(head=>head.getBoundingClientRect().top<=line);if(scroll.scrollTop+scroll.clientHeight>=scroll.scrollHeight-4&&scroll.scrollTop>0)at=heads.length-1;set(at);};
   scroll.addEventListener('scroll',mark);if(docks){page.classList.add('docked');page.append(outline);}else parts.push(outline);requestAnimationFrame(mark);
  }
  parts.push(h('div',{class:'editor-actions'},action('pencil','编辑',()=>write(n)),action('pin','置顶',()=>t.pin(n),!!n.r.pinned),action('folder-input','移动',()=>t.moveTo(n)),action('copy','复制',()=>t.copyNote(n)),action('trash-2','删除',()=>drop(n))));
  pane.replaceChildren(...parts);scroll.scrollTop=top;
 }

 // ---- Writing
 function edit(e){
  state.edit=e;drawn=null;const editor=t.openEditor(e,false),label=h('span',{text:t.shelf.pathText(e.folder)});
  const place=h('button',{class:'nb-in',title:'换一个文件夹',onclick:async()=>{const to=await t.pick('放进哪个文件夹',e.folder);if(to){e.folder=to;label.textContent=t.shelf.pathText(to);drawTree();}}},icon('folder'),label,icon('chevron-down'));
  const title=h('input',{class:'nb-title',value:e.title,placeholder:'标题','aria-label':'标题',maxLength:200,oninput:()=>{e.title=title.value;},onkeydown:k=>{if(k.key==='Enter'&&!k.isComposing){k.preventDefault();editor.start();}}}),tag=h('input',{class:'nb-in',value:e.tag,placeholder:'标签','aria-label':'标签',maxLength:40,oninput:()=>{e.tag=tag.value;}});
  pane.replaceChildren(h('div',{class:'nb-edit-top'},place,tag),editor.bar,h('div',{class:'nb-scroll'},h('div',{class:'nb-paper'},title,editor.frame)),h('div',{class:'editor-actions'},h('button',{title:'取消编辑（Esc）',onclick:()=>cancel()},icon('x'),'取消'),h('button',{class:'primary',title:'保存（Ctrl+S）',onclick:()=>save()},icon('check'),'保存')));
  drawTree();drawList();grid.classList.add('editing');if(e.id)editor.start();else title.focus();
 }
 const write=n=>{if(leave()){state.note=n.id;edit(t.begin(n));}};
 function create(folder=here()){if(leave())edit(t.begin(null,folder));}
 function finish(){state.edit.editor.close();state.edit=null;}
 // Ends writing, unless something is not saved and the user wants to go on.
 function leave(){
  if(!state.edit)return true;if(t.touched(state.edit)&&!confirm('这篇笔记的修改还没有保存。确定放弃这次修改吗？'))return false;
  finish();return true;
 }
 const cancel=()=>{if(leave())draw();};
 async function save(){
  const e=state.edit,id=e&&await t.save(e);if(!id||state.edit!==e)return;
  finish();state.note=id;t.refresh();if(state.sel.type!=='folder'||!t.shelf.below(state.sel.id).includes(e.folder)||state.query)state.sel={type:'folder',id:e.folder};state.query=search.value='';reveal(e.folder);draw();keep();
 }
 // Saving to the disk failed: the text goes back into the editor.
 hooks.failed=(id,value)=>{if(state.edit)return;t.refresh();const n=t.shelf.note(id),e={...t.begin(n,value.folder),title:value.title,tag:value.tag,folder:value.folder,body:value.body,filled:null,id:n?id:null,unsaved:true};edit(e);e.filled=n?.r||null;};

 // Opens one note, from another list of the app.
 function show(id){
  if(!leave())return;t.refresh();const n=t.shelf.note(id);
  if(n){state.query=search.value='';state.everywhere=false;state.note=id;if(!listed().includes(n)){state.sel={type:'folder',id:n.folder};state.deep=true;reveal(n.folder);}}
  draw();keep();items.querySelector('.active')?.scrollIntoView({block:'nearest'});
 }
 function draw(){
  if(dragged)return;t.refresh();
  if(state.sel.type==='folder'&&!t.shelf.folder(state.sel.id))state.sel={type:'all'};
  if(!t.shelf.note(state.note))state.note=listed()[0]?.id||null;
  drawTree();drawList();drawNote();
 }
 new ResizeObserver(()=>{if(host.offsetParent&&!state.edit&&drawn&&JSON.parse(drawn.key)[1]!==(pane.clientWidth>=900))drawNote();}).observe(pane);
 return {draw,show,leave,create,save,cancel,editing:()=>!!state.edit,touched:()=>!!state.edit&&t.touched(state.edit),find(){search.focus();search.select();},clearSearch(){if(search.value){search.value='';search.dispatchEvent(new Event('input'));}},close(){if(state.edit)finish();closePop();host.replaceChildren();document.querySelector('.nb-toast')?.remove();}};
}

// ---- The phone: folders to step into, a note and its editor over the whole screen. `hooks` has besides: push(name,close)
// and back(name,close), the page's way to have the back gesture close what is open; title, what stands over the folders.
export function createPhoneNotebook(host,hooks){
 const p={folder:'',query:'',note:null,edit:null},t=tools(hooks,()=>draw()),layer=h('div',{class:'nb-layer',hidden:true});let drawn=null,after=null;
 document.body.append(layer);
 const round=(name,label,go,more='')=>h('button',{class:'round '+more,'aria-label':label,onclick:go},icon(name)),menu=(anchor,...rows)=>pop(anchor,h('div',{},rows.map(row=>row?popItem(row[0],row[1],()=>{closePop();row[2]();}):h('div',{class:'nb-pop-line'}))));
 // The toolbar stays above the keyboard.
 const fit=()=>{const v=window.visualViewport;if(!v||layer.hidden)return;layer.style.height=v.height+'px';layer.style.transform=`translateY(${v.offsetTop}px)`;};
 window.visualViewport?.addEventListener('resize',fit);window.visualViewport?.addEventListener('scroll',fit);
 const over=(...parts)=>{layer.replaceChildren(...parts);layer.hidden=false;fit();};

 const search=h('input',{type:'search','aria-label':'搜索笔记',autocomplete:'off',oninput:()=>{p.query=search.value;fill();}}),content=h('div',{class:'nb-phone-list'}),head=h('div');
 host.replaceChildren(head,h('div',{class:'search'},h('span',{class:'search-icon'},icon('search')),search),content);
 function openFolder(id){const from=p.folder;p.folder=id;p.query=search.value='';draw();host.scrollTop=0;hooks.push('nb-folder',()=>{p.folder=from;p.query=search.value='';draw();});}
 const up=()=>hooks.back('nb-folder',()=>{p.folder=t.shelf.folder(p.folder)?.parent||'';draw();});
 function fill(){
  const query=p.query.trim().toLowerCase(),inside=p.folder&&new Set(t.shelf.below(p.folder)),none=text=>h('p',{class:'empty',text}),row=(n,place,query='')=>t.item(n,{query,place,open:()=>openNote(n.id)});
  if(query){const hits=t.shelf.notes.filter(n=>(!inside||inside.has(n.folder))&&about(n.r).all.includes(query)).sort(t.newest);content.replaceChildren(...(hits.length?hits.map(n=>row(n,true,query)):[none('没有找到匹配的笔记')]));return;}
  const own=p.folder?t.shelf.notes.filter(n=>n.folder===p.folder).sort(t.newest):[...t.shelf.notes].sort(t.newest).slice(0,20),folders=t.shelf.subs(p.folder);
  content.replaceChildren(...folders.map(f=>h('button',{class:'nb-folder',onclick:()=>openFolder(f.id)},icon('folder'),h('span',{text:f.name}),h('small',{text:t.shelf.count(f.id)||''}),icon('chevron-right'))),
   ...(own.length?[h('div',{class:'nb-label',text:p.folder?'笔记':'最近修改'}),...own.map(n=>row(n,!p.folder))]:[]),...(!own.length&&(p.folder?!folders.length:true)?[none(p.folder?'这个文件夹里还没有笔记':'还没有笔记，点右上角“＋”写一篇')]:[]));
 }
 function drawHead(){
  const f=t.shelf.folder(p.folder),add=round('plus','新建',e=>menu(e.currentTarget,['square-pen','新建笔记',()=>openEdit(null,p.folder||t.shelf.subs('')[0].id)],['folder-plus',f?'新建子文件夹':'新建文件夹',()=>t.addFolder(p.folder)]),'accent');
  search.placeholder=f?`在「${f.name}」里搜索`:'搜索标题、正文和代码';
  head.className=f?'nb-sub':'tab-head';
  if(!f){head.replaceChildren(h('div',{class:'tab-title'},hooks.title,h('span',{class:'sync-line',text:`${t.shelf.notes.length} 篇 · ${t.shelf.folders.size} 个文件夹`})),add);return;}
  head.replaceChildren(round('arrow-left','上一层',up),h('h2',{},f.name,h('small',{text:(f.parent?t.shelf.pathText(f.parent)+' · ':'')+t.shelf.count(f.id)+' 篇'})),
   round('ellipsis-vertical','文件夹的更多操作',e=>menu(e.currentTarget,['pencil','重命名',()=>t.renameFolder(f)],['folder-input','移动到…',()=>t.moveFolderTo(f)],null,['trash-2','删除文件夹',()=>{if(confirm(`把「${f.name}」和里面的笔记放进回收站？`)){up();t.dropFolder(f);}}])),add);
 }
 // ---- One note
 const hide=()=>{p.note=null;layer.hidden=true;layer.replaceChildren();draw();};
 function openNote(id){p.note=id;drawn=null;drawNote();hooks.push('nb-note',hide);}
 // The note counts as closed at once: a second step back, before the first has come through, would leave the page.
 const shut=()=>{p.note=null;hooks.back('nb-note',hide);};
 function drawNote(){
  const n=t.shelf.note(p.note);if(!n){if(p.note)shut();return;}
  if(drawn===n.r){hooks.pictures.retry(layer);return;}
  const top=layer.querySelector('.nb-scroll')?.scrollTop||0,body=h('div',{class:'nb-body'});drawBody(body,n.r.body,{pictures:hooks.pictures,copy:hooks.copy,openLink:hooks.openLink,tick:doc=>t.tick(n.id,doc)});
  const now=()=>t.shelf.note(n.id)||n;
  over(h('div',{class:'nb-sub'},round('arrow-left','返回',shut),h('h2',{class:'path',text:t.shelf.pathText(n.folder)}),round('pencil','编辑',()=>openEdit(now())),
   round('ellipsis-vertical','更多',e=>menu(e.currentTarget,[n.r.pinned?'pin-off':'pin',n.r.pinned?'取消置顶':'置顶',()=>t.pin(now())],['folder-input','移动到…',()=>t.moveTo(now())],['copy','复制全文',()=>t.copyNote(now())],null,['trash-2','删除',()=>{const gone=now();shut();t.drop(gone);}]))),
   h('div',{class:'nb-scroll'},h('article',{},h('h1',{text:n.r.title}),h('div',{class:'nb-meta'},n.r.tag&&h('span',{class:'nb-tag',text:n.r.tag}),h('span',{text:'更新于 '+shortTime(n.r.updated)+(hooks.waiting(n.id)?' · 待同步':'')})),body)));
  if(drawn)layer.querySelector('.nb-scroll').scrollTop=top;drawn=n.r;
 }
 // ---- Writing
 function openEdit(n,folder){start(t.begin(n,folder));}
 function start(e){
  p.edit=e;const editor=t.openEditor(e,true),title=h('input',{class:'nb-title',value:e.title,placeholder:'标题','aria-label':'标题',maxLength:200,oninput:()=>{e.title=title.value;}}),place=h('small',{text:t.shelf.pathText(e.folder)});
  over(h('div',{class:'nb-sub'},round('x','取消',()=>hooks.back('nb-edit',closed)),h('h2',{onclick:async()=>{const to=await t.pick('放进哪个文件夹',e.folder);if(to){e.folder=to;place.textContent=t.shelf.pathText(to);}}},e.id?'编辑':'新笔记',place),h('button',{class:'primary small',text:'保存',onclick:()=>save()})),h('div',{class:'nb-scroll'},title,editor.frame),editor.bar);
  if(!e.id)title.focus();hooks.push('nb-edit',closed);
 }
 function closed(){
  const e=p.edit;if(!e)return;
  if(!e.done&&t.touched(e)&&!confirm('修改还没有保存，确定放弃吗？')){hooks.push('nb-edit',closed);return;}
  e.editor.close();p.edit=null;drawn=null;const next=after;after=null;
  if(p.note)draw();else{layer.hidden=true;layer.replaceChildren();draw();if(next)openNote(next);}
 }
 async function save(){const e=p.edit,id=e&&await t.save(e);if(!id||p.edit!==e)return;e.done=true;if(!p.note)after=id;else p.note=id;hooks.back('nb-edit',closed);}
 hooks.failed=(id,value)=>{if(p.edit)return;t.refresh();const n=t.shelf.note(id),e={...t.begin(n,value.folder),title:value.title,tag:value.tag,folder:value.folder,body:value.body,filled:null,id:n?id:null,unsaved:true};start(e);e.filled=n?.r||null;};
 function draw(){t.refresh();if(p.folder&&!t.shelf.folder(p.folder))p.folder='';drawHead();fill();if(p.note&&!p.edit)drawNote();}
 return {draw,close(){p.edit?.editor.close();p.edit=p.note=null;p.folder='';closePop();layer.hidden=true;layer.replaceChildren();host.querySelector('.nb-phone-list')?.replaceChildren();}};
}
