// Folders with sub-folders, for the notes of the notebook (notebook.js) and for the memos (app.js and mobile/app.js).
// A record says itself which folder it is in (`folder`). The folders are one record of their own for each of the two,
// each folder with the time it was last changed, and its place (`order`) once it was given one: when two devices changed
// folders at once, the newest word on each folder counts. A deleted folder stays there for a while as gone, and comes back with something restored into it.
import {folderKind,memoFolderKind,none,pageKind} from './bank.js';
import {h,icon} from './noteicons.js';

// What is kept in folders: the kind of its records and of the record that lists the folders, and the folder of whatever
// names none. A memo needs no folder. Older versions show the list of its folders as a record, hence its title.
export const noteFolders={kind:pageKind,list:folderKind,title:'笔记本的文件夹',base:{id:'main',name:'我的笔记',parent:'',at:0},some:'篇笔记'};
export const memoFolders={kind:'note',list:memoFolderKind,title:'备忘录的文件夹（请勿删除）',base:null,some:'条备忘录'};
export const outside='未分类';
const blank={body:'',tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',deleted:false};
// Folders that were put somewhere come in that order, the others after them by name.
const day=864e5,rank=f=>Number.isFinite(f.order)?f.order:Infinity,inOrder=(a,b)=>rank(a)-rank(b)||a.name.localeCompare(b.name,'zh-CN',{numeric:true});

// The folders and what is in them, as they are now.
export function shelf(records,what=noteFolders){
 const {base}=what,notes=[],lists=[],thrown=[],known=new Map(base?[[base.id,base]]:[]);
 for(const [id,r] of records){if(r.kind===what.list)(r.deleted?thrown:lists).push([id,r]);else if(r.kind===what.kind&&!r.deleted)notes.push({id,r});}
 // A list thrown away on a computer whose version does not know it still counts while there is no other.
 if(!lists.length)lists.push(...thrown);
 lists.sort(([,a],[,b])=>(a.created||0)-(b.created||0));
 for(const [,r] of lists)for(const f of Array.isArray(r.folders)?r.folders:[])if(f&&typeof f.id==='string'&&typeof f.name==='string'&&!(known.get(f.id)?.at>=f.at))known.set(f.id,{...f,parent:typeof f.parent==='string'?f.parent:''});
 const live=new Map(),raise=id=>{while(known.has(id)&&!live.has(id)){const f=known.get(id);live.set(id,{...f});id=f.parent;}};
 for(const f of known.values())if(!f.gone)raise(f.id);
 for(const n of notes){n.folder=known.has(n.r.folder)?n.r.folder:base?.id||'';raise(n.folder);}
 if(base&&!live.size)raise(base.id);
 // Two devices can have moved two folders into each other: one of them goes back out.
 for(const f of live.values()){const seen=new Set([f.id]);let up=f;while(up&&up.parent){up=live.get(up.parent);if(!up||seen.has(up.id)){if(!up||up===f)f.parent=live.has(f.parent)&&up!==f?f.parent:'';break;}seen.add(up.id);}}
 const kids=new Map();for(const f of live.values())kids.set(f.parent,[...(kids.get(f.parent)||[]),f]);for(const list of kids.values())list.sort(inOrder);
 const subs=id=>kids.get(id)||[],below=id=>[id,...subs(id).flatMap(f=>below(f.id))],byId=new Map(notes.map(n=>[n.id,n]));
 const path=id=>{const out=[];for(let f=live.get(id);f;f=live.get(f.parent))out.unshift(f);return out;};
 return {notes,lists,known,folders:live,subs,below,path,folder:id=>live.get(id),note:id=>byId.get(id),pathText:id=>path(id).map(f=>f.name).join(' › ')||'最外层',count:id=>{const all=new Set(below(id));return notes.filter(n=>all.has(n.folder)).length;}};
}
// A chosen place: '' is everything, none what is in no folder, else a folder with all that is below it. One that is gone
// shows everything again.
export const placeOn=(s,at)=>at===none?s.folders.size?at:'':s.folder(at)?at:'';
export function inPlace(s,at){
 if(!at)return ()=>true;
 const ids=new Set(at===none?['']:s.below(at));return id=>ids.has(s.note(id)?.folder);
}
const slashes=text=>text.replace(/[／›>\\]/g,'/'),key=name=>slashes(name).replace(/\s+/g,'').toLowerCase(),steps=text=>slashes(text).split('/').map(name=>name.trim()).filter(Boolean);
// Where "工作 / 网关" is, and which folders have to be made for it. A folder inside another one can be named alone while
// there is only one of that name, and a name may hold a slash itself.
export function folderAt(s,text){
 const names=steps(text).map(name=>name.slice(0,40));
 if(!names.length||names.length===1&&names[0]===outside)return {id:'',make:[]};
 const down=(id,rest)=>{
  for(let n=rest.length;n;n--){const f=s.subs(id).find(f=>key(f.name)===key(rest.slice(0,n).join('/')));if(f)return down(f.id,rest.slice(n));}
  return {id,rest};
 };
 let {id,rest}=down('',names);
 if(!id){const inner=[...s.folders.values()].filter(f=>key(f.name)===key(names[0]));if(inner.length===1)({id,rest}=down(inner[0].id,names.slice(1)));}
 const make=[];for(const name of rest){const next=crypto.randomUUID();make.push({id:next,name,parent:id});id=next;}
 return {id,make};
}
// The memos meant by "工作 / 网关 / 串口调试步骤": by the number, by the title, or else by a part of it. Folders in front narrow
// it down, and need not all be named.
export function findMemos(s,text){
 const one=s.note(text.trim()),names=steps(text);if(one)return [one];
 const inside=(n,place)=>!place.length||place.length===1&&place[0]===outside&&!n.folder||('/'+s.path(n.folder).map(f=>key(f.name)).join('/')+'/').includes('/'+place.map(key).join('/')+'/');
 for(const fits of [(title,wanted)=>title===wanted,(title,wanted)=>title.includes(wanted)])for(let at=0;at<names.length;at++){
  const wanted=key(names.slice(at).join('/')),found=s.notes.filter(n=>fits(key(n.r.title),wanted)&&inside(n,names.slice(0,at)));if(found.length)return found;
 }
 return [];
}
// A folder's place the way skills/mem writes it, and as folderAt reads it.
const written=(s,id)=>s.path(id).map(f=>f.name).join(' / ');
export const minute=at=>{const d=new Date(at),two=n=>String(n).padStart(2,'0');return d.getFullYear()+'-'+two(d.getMonth()+1)+'-'+two(d.getDate())+' '+two(d.getHours())+':'+two(d.getMinutes());};
// The answer to a file that asks for a memo: the memo, or which ones it could be.
export function memoReply(s,found,version=''){
 const place=n=>written(s,n.folder)||outside;
 if(!found.length)return '状态：没有找到\n';
 if(found.length>1)return '状态：找到 '+found.length+' 条，请写编号再取一次\n\n'+found.slice(0,20).map(n=>'- '+place(n)+' / '+n.r.title+'（编号：'+n.id+'，改于 '+minute(n.r.updated)+'）\n').join('');
 const [n]=found;return '状态：已取出\n编号：'+n.id+'\n版本：'+version+'\n文件夹：'+place(n)+'\n标题：'+n.r.title+'\n改于：'+minute(n.r.updated)+'\n\n'+n.r.body+'\n';
}
// Whether a password or the like seems to be in there.
export const looksSecret=text=>/(密码|口令|密钥|令牌|password|passwd|pwd|secret|token|api[ _-]?key)["'`*]*\s*(是|为|[:：=|])\s*\S/i.test(text);
// A memo that Claude or Codex wrote as a file (skills/mem): "文件夹：工作 / 网关" and "标题：…" on top, then the text. With only
// "取出：…" it asks for a memo; with the number and version of that answer on top it is the new text for it.
export function writtenMemo(name,text){
 const clean=text.replace(/^\uFEFF/,'').replace(/\r\n?/g,'\n'),wanted=clean.trim().match(/^取出\s*[:：]\s*(.+)$/);if(wanted)return {wanted:wanted[1]};
 const lines=clean.split('\n'),said={};
 if(/^\s*(状态|编号)\s*[:：]/.test(clean)){
  const end=lines.findIndex((line,i)=>i&&!line.trim()),top=end<0?lines.splice(0):lines.splice(0,end+1),say={};
  for(const line of top){const head=line.match(/^\s*(编号|版本|文件夹|标题)\s*[:：]\s*(.*)$/);if(head)say[head[1]]=head[2].trim();}
  if(say['编号'])return {id:say['编号'],version:say['版本']||'',folder:say['文件夹']||'',title:(say['标题']||'').slice(0,200),body:lines.join('\n').replace(/^\n+/,'').trimEnd()};
  lines.unshift(...top);
 }
 while(lines.length){
  const head=lines[0].match(/^\s*(文件夹|标题)\s*[:：]\s*(.*)$/);
  if(head&&!(head[1] in said))said[head[1]]=head[2].trim();else if(lines[0].trim())break;
  lines.shift();
 }
 const body=lines.join('\n').trimEnd(),first=(lines[0]||'').replace(/^\s*#+\s*/,'').trim();
 return {folder:said['文件夹']||'',title:(said['标题']||first||name.replace(/\.md$/i,'')).slice(0,200),body};
}
// The folders as lines of buttons, where there is no room for a tree: the outermost, then those inside each chosen one.
export function folderLines(s,at){
 const path=s.path(at).map(f=>f.id);
 return ['',...path].map((id,depth)=>s.subs(id).map(f=>({f,count:s.count(f.id),active:path[depth]===f.id}))).filter(line=>line.length);
}

// The dialogs and changes the desktop and the phone share. `hooks`: records() gives [id,record] pairs, apply(entries)
// saves changes.
export function folderTools(hooks,draw,what){
 let s=shelf([],what),toastTimer;const refresh=()=>s=shelf(hooks.records(),what);
 function toast(text,undo){
  document.querySelector('.nb-toast')?.remove();clearTimeout(toastTimer);
  const box=h('div',{class:'nb-toast',role:'status'},h('span',{text}),undo&&h('button',{text:'撤销',onclick:()=>{box.remove();undo();}}));
  (document.querySelector('dialog[open]')||document.body).append(box);toastTimer=setTimeout(()=>box.remove(),undo?7000:2600);
 }
 // ---- Dialogs
 const dialog=fill=>new Promise(resolve=>{let answer;const box=h('dialog',{class:'nb-dialog',onclose:()=>{box.remove();resolve(answer);}}),done=value=>{answer=value;box.close();};box.append(...fill(done));document.body.append(box);box.showModal();});
 const heading=(title,done)=>h('header',{},h('h2',{text:title}),h('button',{'aria-label':'关闭',onclick:()=>done()},icon('x')));
 const ask=(label,value='',most=40)=>dialog(done=>{
  const input=h('input',{value,maxLength:most,autocomplete:'off'});setTimeout(()=>input.select());
  return [h('form',{onsubmit:e=>{e.preventDefault();if(input.value.trim())done(input.value.trim());}},h('label',{},label,input),h('div',{class:'nb-buttons'},h('button',{text:'取消',onclick:()=>done()}),h('button',{class:'primary',type:'submit',text:'确定'})))];
 });
 // `out` names the choice of no folder at all, `drop` asks which one goes. Memos may have no folder yet, so theirs offers to
 // make one.
 const pick=(title,current,without=[],out='',drop=false)=>dialog(done=>{
  let chosen=current;const list=h('div',{class:'nb-pick'}),row=(id,name,depth)=>{const e=h('div',{class:'nb-row'+(chosen===id?' active':'')},h('button',{class:'nb-name','aria-pressed':String(chosen===id),onclick:()=>{chosen=id;fill();},ondblclick:()=>!drop&&done(id)},icon(id?'folder':what.base?'notebook-text':'files'),h('span',{text:name}),chosen===id&&icon('check')));e.style.setProperty('--depth',depth);return e;};
  const all=(parent,depth)=>s.subs(parent).filter(f=>!without.includes(f.id)).flatMap(f=>[row(f.id,f.name,depth),...all(f.id,depth+1)]);
  const go=h('button',{class:drop?'primary danger':'primary',text:drop?'删除':'放到这里',onclick:()=>done(chosen)}),fill=()=>{list.replaceChildren(...(out?[row('',out,0)]:[]),...all('',out?1:0));go.disabled=drop&&!chosen;};fill();
  const more=!what.base&&!drop&&h('button',{class:'nb-another',onclick:async()=>{const id=await addFolder(s.folder(chosen)?chosen:'');if(id){chosen=id;fill();}}},icon('folder-plus'),'新建文件夹');
  return [heading(title,done),list,h('div',{class:'nb-buttons'},more,h('button',{text:'取消',onclick:()=>done()}),go)];
 });
 // ---- Changes
 const write=entries=>{const saved=hooks.apply(entries);saved.catch(()=>{});refresh();draw();return saved;};
 const put=(id,change)=>({id,previous:s.note(id)?.r||null,value:{...s.note(id).r,...change}});
 const changeFolders=(changes,more=[])=>write([...folderEntries(changes),...more]);
 function folderEntries(changes){
  refresh();const now=Date.now(),all=new Map(s.known);
  for(const change of changes){const old=all.get(change.id);all.set(change.id,{...old,...change,at:Math.max(now,(old?.at||0)+1)});}
  const folders=[...all.values()].filter(f=>!f.gone||now-f.at<200*day).map(({id,name,parent,at,gone,order})=>({id,name,parent,at,...(gone?{gone}:{}),...(Number.isFinite(order)?{order}:{})}));
  const [first,...others]=s.lists;
  return [{id:first?.[0]||crypto.randomUUID(),previous:first?.[1]||null,value:{...blank,kind:what.list,title:what.title,folders,created:first?.[1].created||now,updated:now}},...others.map(([id,r])=>({id,previous:r,value:{...r,deleted:true,updated:now}}))];
 }
 // The folder that is named, with what has to be saved for it: nothing when it is there already.
 function folderFor(text){refresh();const {id,make}=folderAt(s,text);return {id,entries:make.length?folderEntries(make):[]};}
 async function addFolder(parent=''){
  const name=await ask(parent?`在「${s.folder(parent).name}」里新建子文件夹`:'新建文件夹');if(!name)return null;
  const id=crypto.randomUUID();changeFolders([{id,name,parent}]);toast(`已新建「${name}」`);return id;
 }
 async function renameFolder(f){const name=await ask('重命名文件夹',f.name);if(name&&name!==f.name)changeFolders([{id:f.id,name}]);}
 function moveFolder(id,parent){const f=s.folder(id),before=f.parent;changeFolders([{id,parent,order:undefined}]);toast(`「${f.name}」已移到${parent?`「${s.folder(parent).name}」里`:'最外层'}`,()=>changeFolders([{id,parent:before,order:f.order}]));}
 // Puts a folder right before or after another one, also out of a third. All beside it get a place of their own then.
 function placeFolder(id,near,after){
  const f=s.folder(id),{parent}=s.folder(near),list=s.subs(parent).filter(x=>x.id!==id);list.splice(list.findIndex(x=>x.id===near)+after,0,f);
  if(f.parent===parent&&list.every((x,i)=>x.id===s.subs(parent)[i].id))return;
  const old=list.map(x=>({id:x.id,parent:x.parent,order:x.order})),moved=list.map((x,i)=>({id:x.id,parent,order:i+1})).filter((x,i)=>x.parent!==old[i].parent||x.order!==old[i].order);
  changeFolders(moved);toast(`「${f.name}」已移到「${s.folder(near).name}」${after?'后面':'前面'}`,()=>changeFolders(old.filter(x=>moved.some(({id})=>id===x.id))));
 }
 async function moveFolderTo(f){const to=await pick('把「'+f.name+'」移动到',f.parent,s.below(f.id),'最外层');if(to!==undefined&&to!==f.parent)moveFolder(f.id,to);}
 function dropFolder(f){
  const ids=s.below(f.id),inside=new Set(ids),notes=s.notes.filter(n=>inside.has(n.folder)),now=Date.now();
  changeFolders(ids.map(id=>({id,gone:true})),notes.map(n=>put(n.id,{deleted:true,updated:now})));
  toast(notes.length?`「${f.name}」和里面的 ${notes.length} ${what.some}已放进回收站`:`已删除「${f.name}」`,()=>changeFolders(ids.map(id=>({id,gone:false})),notes.map(n=>({id:n.id,previous:null,value:n.r}))));
 }
 function move(id,folder){const before=s.note(id).r.folder;write([put(id,{folder})]);toast(folder?`已移到「${s.folder(folder).name}」`:'已移出文件夹',()=>{refresh();if(s.note(id))write([put(id,{folder:before})]);});}
 async function moveTo(n){const to=await pick('移动到哪个文件夹',n.folder,[],what.base?'':outside);if(to!==undefined&&to!==n.folder&&s.note(n.id))move(n.id,to);}
 // What can be done with a folder. added(id) hears of a new one inside it, may() can keep it from being deleted.
 const actions=(f,{added=()=>{},may=()=>true}={})=>{const beside=s.subs(f.parent),at=beside.findIndex(x=>x.id===f.id),up=beside[at-1],down=beside[at+1];return [{icon:'folder-plus',label:'新建子文件夹',run:async()=>{const id=await addFolder(f.id);if(id)added(id);}},null,
  {icon:'pencil',label:'重命名',run:()=>renameFolder(f)},{icon:'folder-input',label:'移动到…',run:()=>moveFolderTo(f)},
  ...(up?[{icon:'chevron-up',label:'上移',run:()=>placeFolder(f.id,up.id,0)}]:[]),...(down?[{icon:'chevron-down',label:'下移',run:()=>placeFolder(f.id,down.id,1)}]:[]),null,
  {icon:'trash-2',label:'删除文件夹',danger:true,run:()=>{if(may())dropFolder(f);}}];};
 // The same as a dialog, for the phone.
 async function manage(f,options){
  const run=await dialog(done=>[heading(s.pathText(f.id),done),h('div',{class:'nb-pick'},actions(f,options).filter(Boolean).map(({icon:name,label,run})=>h('div',{class:'nb-row'},h('button',{class:'nb-name',onclick:()=>done(run)},icon(name),h('span',{text:label})))))]);
  await run?.();
 }
 // Logged out: nothing of the records stays here or on the screen.
 const close=()=>{s=shelf([],what);clearTimeout(toastTimer);document.querySelector('.nb-toast')?.remove();};
 return {get shelf(){return s;},refresh,close,toast,ask,pick,write,put,folderFor,addFolder,renameFolder,moveFolder,moveFolderTo,placeFolder,dropFolder,move,moveTo,actions,manage};
}

// The desktop's tree of folders, drawn into `host`. `tree` has: open, the set of unfolded folders; rows(), what stands
// above the folders; active(id) and select(id); add, the label for something new, and create(id); added(id), after a
// folder was made; may(f), whether one may be deleted now; menu(event,row,items); kept(), after folding; draw(), after
// something was dragged; empty, what to say without folders.
export function folderTree(t,host,tree){
 const top=h('div',{class:'nb-quick'}),folders=h('div',{class:'nb-folders'}),{open}=tree;let dragged=null;
 const make=async parent=>{const id=await t.addFolder(parent);if(id)tree.added?.(id);};
 host.replaceChildren(h('div',{class:'nb-tree-head'},h('strong',{text:'文件夹'}),
  h('button',{class:'nb-icon',title:'全部展开或收起','aria-label':'全部展开或收起',onclick:()=>foldAll(!open.size)},icon('chevrons-down-up')),
  h('button',{class:'nb-icon',title:'新建文件夹','aria-label':'新建文件夹',onclick:()=>make('')},icon('folder-plus'))),h('div',{class:'nb-tree-scroll',oncontextmenu:e=>{if(!e.defaultPrevented)tree.menu(e,folders,around());}},top,folders));
 const foldAll=unfold=>{open.clear();if(unfold)for(const id of t.shelf.folders.keys())open.add(id);draw();tree.kept();};
 // The menu beside the folders: a new one, what the chosen one allows, by name, and all of them.
 const around=()=>{
  const all=[...t.shelf.folders.values()],f=all.find(f=>tree.active(f.id)),inner=all.filter(f=>t.shelf.subs(f.id).length),menu=[{icon:'folder-plus',label:'新建文件夹',run:()=>make('')}];
  const drop=async()=>{const id=await t.pick('删除哪个文件夹','',[],'',true),f=id&&t.shelf.folder(id);if(f&&tree.may(f))t.dropFolder(f);};
  if(f){
   const its=Object.fromEntries(items(f).filter(Boolean).map(item=>[item.label,item])),name='「'+(f.name.length>12?f.name.slice(0,12)+'…':f.name)+'」',say=(label,text)=>its[label]?[{...its[label],label:text}]:[];
   menu.push(...say('新建子文件夹','在'+name+'里新建子文件夹'),its[tree.add],null,...say('复制路径','复制'+name+'的路径'),...say('重命名','重命名'+name),...say('移动到…','移动'+name),...say('上移','上移'+name),...say('下移','下移'+name),...say('删除文件夹','删除'+name));
  }else menu.push({icon:'square-pen',label:tree.add,run:()=>tree.create()},...(all.length?[null,{icon:'trash-2',label:'删除文件夹…',danger:true,run:drop}]:[]));
  if(inner.length)menu.push(null);
  if(inner.some(f=>!open.has(f.id)))menu.push({icon:'chevrons-up-down',label:'全部展开',run:()=>foldAll(true)});
  if(inner.some(f=>open.has(f.id)))menu.push({icon:'chevrons-down-up',label:'全部收起',run:()=>foldAll(false)});
  return menu;
 };
 const fold=id=>{open.has(id)?open.delete(id):open.add(id);draw();tree.kept();};
 const items=f=>{
  const [sub,...others]=t.actions(f,{added:tree.added,may:()=>tree.may(f)}),copy=text=>async()=>{await navigator.clipboard.writeText(text);t.toast('已复制「'+text+'」');};
  return [{icon:'square-pen',label:tree.add,run:()=>tree.create(f.id)},{...sub,run:()=>{open.add(f.id);return sub.run();}},null,
   {icon:'copy',label:'复制名称',run:copy(f.name)},{icon:'link',label:'复制路径',run:copy(written(t.shelf,f.id))},...others];
 };
 // Something of the list or a folder, dragged onto another folder. `what` is {item:id} or {folder:id}.
 function drag(element,what,text){
  element.draggable=true;
  element.ondragstart=e=>{dragged=what;e.dataTransfer.effectAllowed='move';e.dataTransfer.setData('text/plain',text);element.classList.add('dragging');};
  element.ondragend=()=>{dragged=null;element.classList.remove('dragging');tree.draw();};
 }
 // Over the row of a folder `f`, another folder goes before it at the upper edge, after it at the lower one, else into it.
 function dropOn(element,target,takes={item:true,folder:true},f=null){
  const where=e=>{
   if(!dragged)return '';
   if(dragged.item)return takes.item&&t.shelf.note(dragged.item)?.folder!==target?'drop':'';
   const below=t.shelf.below(dragged.folder),box=element.getBoundingClientRect(),y=(e.clientY-box.top)/box.height;
   if(f&&(y<.3||y>.7&&!(open.has(f.id)&&t.shelf.subs(f.id).length)))return below.includes(f.id)?'':y<.3?'before':'after';
   return takes.folder&&!below.includes(target)&&t.shelf.folder(dragged.folder)?.parent!==target?'drop':'';
  },mark=how=>{for(const name of ['drop','before','after'])element.classList.toggle(name,name===how);};
  element.ondragover=e=>{e.stopPropagation();const how=where(e);mark(how);if(how)e.preventDefault();};
  element.ondragleave=()=>mark('');
  element.ondrop=e=>{
   e.stopPropagation();const how=where(e);mark('');if(!how)return;e.preventDefault();const {item,folder}=dragged;dragged=null;
   if(item)t.move(item,target);else if(how!=='drop')t.placeFolder(folder,f.id,how==='after'?1:0);else{if(target)open.add(target);t.moveFolder(folder,target);}
  };
 }
 dropOn(folders,'',{folder:true});
 function folderRow(f,depth){
  const has=t.shelf.subs(f.id).length>0,unfolded=open.has(f.id),menu=e=>tree.menu(e,row,items(f));
  const row=h('div',{class:'nb-row has-more'+(tree.active(f.id)?' active':''),'data-folder':f.id},
   h('button',{class:'nb-fold'+(has?'':' none'),'aria-label':(unfolded?'收起':'展开')+f.name,'aria-expanded':String(unfolded),onclick:()=>fold(f.id)},icon('chevron-right')),
   h('button',{class:'nb-name',title:f.name,onclick:()=>tree.select(f.id),ondblclick:()=>has&&fold(f.id)},icon(unfolded&&has?'folder-open':'folder'),h('span',{text:f.name}),h('small',{text:t.shelf.count(f.id)||''})),
   h('button',{class:'nb-more',title:'更多','aria-label':f.name+'的更多操作',onclick:menu},icon('ellipsis')));
  row.style.setProperty('--depth',depth);row.oncontextmenu=menu;drag(row,{folder:f.id},f.name);dropOn(row,f.id,undefined,f);return row;
 }
 function draw(){
  const rows=(parent,depth)=>t.shelf.subs(parent).flatMap(f=>[folderRow(f,depth),...(open.has(f.id)?rows(f.id,depth+1):[])]),all=rows('',0);
  top.replaceChildren(...tree.rows().map(({icon:name,label,count,active,run,takes})=>{
   const row=h('div',{class:'nb-row'+(active?' active':'')},h('button',{class:'nb-name',onclick:run},icon(name),h('span',{text:label}),h('small',{text:count||''})));if(takes)dropOn(row,'',{item:true});return row;
  }));
  folders.replaceChildren(...(all.length||!tree.empty?all:[h('p',{class:'nb-hint',text:tree.empty})]));
 }
 return {draw,drag,items,dragging:()=>!!dragged,reveal(id){for(const f of t.shelf.path(id).slice(0,-1))open.add(f.id);},clear(){dragged=null;open.clear();top.replaceChildren();folders.replaceChildren();}};
}
