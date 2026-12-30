// 笔记本: notes in folders and sub-folders, for the desktop's library and the phone page. A note is a record like the
// others (kind `page`, its text in `body`, see notedoc.js); its folders are those of folders.js.
import {keepBoth,pageKind} from './bank.js';
import {folderTools,folderTree,noteFolders} from './folders.js';
import {shortTime} from './rich.js';
import {about,drawBody,h,icon,noteText,picturesIn} from './notedoc.js';
import {closePop,pop,popItem,richEditor} from './noteedit.js';

const blank={body:'',tag:'',pinned:false,account:'',password:'',site:'',note:'',lang:'',deleted:false},largest=110000;

// ---- What the desktop and the phone share. `hooks`: records() gives [id,record] pairs, apply(entries) saves changes,
// waiting(id) says whether one still has to be synced, pictures, copy(text), openLink(href), error(text).
function tools(hooks,draw){
 const t=folderTools(hooks,draw,noteFolders),{toast,ask,write,put,refresh}=t;
 function pin(n){const on=!n.r.pinned;write([put(n.id,{pinned:on})]);toast(on?'已置顶':'已取消置顶');}
 function drop(n){write([put(n.id,{deleted:true,updated:Date.now()})]);toast('已放进回收站',()=>write([{id:n.id,previous:null,value:n.r}]));}
 const tick=(id,body)=>{refresh();if(t.shelf.note(id))write([put(id,{body,updated:Date.now()})]);};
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
   h('span',{class:'nb-item-foot'},h('span',{text:shortTime(n.r.updated)+(place?' · '+t.shelf.folder(n.folder).name:'')+(hooks.waiting(n.id)?' · 待同步':'')}),langs.slice(0,2).map(name=>h('em',{class:'nb-lang',text:name}))));
 }
 return Object.assign(t,{pin,drop,tick,copyNote,begin,openEditor,touched,save,newest,item});
}

// ---- The desktop: folders, the notes of one, and the note. `hooks` has besides: menu(event,target,items), as the app's
// other lists have it, and place(value), which keeps where the user was (ids only).
export function createNotebook(host,hooks,kept={}){
 const list_=value=>Array.isArray(value)?value.filter(id=>typeof id==='string'):[];
 const state={sel:['all','pinned','folder'].includes(kept.sel?.type)?kept.sel:{type:'all'},open:new Set(list_(kept.open)),deep:kept.deep!==false,sort:['updated','created','title'].includes(kept.sort)?kept.sort:'updated',query:'',everywhere:false,note:typeof kept.note==='string'?kept.note:null,edit:null,outline:typeof kept.outline==='boolean'?kept.outline:null};
 const t=tools(hooks,draw);let drawn=null;
 const search=h('input',{placeholder:'搜索标题、正文和代码','aria-label':'搜索笔记',title:'搜索标题、正文和代码（Ctrl+F）',oninput:()=>{
  state.query=search.value;const n=t.shelf.note(state.note);
  if(!state.query&&n&&!listed().includes(n)){state.everywhere=false;state.sel={type:'folder',id:n.folder};tree.reveal(n.folder);tree.draw();}drawList();
 }}),place=h('div',{class:'nb-place'}),items=h('div',{class:'nb-items'}),pane=h('section',{class:'nb-note','aria-label':'笔记'});
 const folders=h('nav',{class:'nb-tree','aria-label':'文件夹'}),grid=h('div',{class:'nb'},folders,
  h('section',{class:'nb-list','aria-label':'笔记列表'},h('div',{class:'searchbar'},icon('search'),search,h('button',{title:'新建笔记（Ctrl+N）','aria-label':'新建笔记',onclick:()=>create()},icon('plus'))),place,items),pane);
 host.replaceChildren(grid);
 const keep=()=>hooks.place({sel:state.sel,open:[...state.open],deep:state.deep,sort:state.sort,note:state.note,outline:state.outline});
 const here=()=>state.sel.type==='folder'?state.sel.id:t.shelf.note(state.note)?.folder||t.shelf.subs('')[0].id;

 // ---- Folders
 function select(sel){
  if(!leave())return;
  state.sel=sel;state.query=search.value='';state.everywhere=false;state.deep=true;if(sel.type==='folder')tree.reveal(sel.id);
  const list=listed();if(!list.some(n=>n.id===state.note))state.note=list[0]?.id||null;draw();keep();
 }
 const everything=(type,name,label,count)=>({icon:name,label,count,active:state.sel.type===type&&!state.edit,run:()=>select({type})});
 const tree=folderTree(t,folders,{open:state.open,add:'新建笔记',create:id=>create(id),select:id=>select({type:'folder',id}),
  active:id=>state.edit?state.edit.folder===id:state.sel.type==='folder'&&state.sel.id===id,
  rows:()=>[everything('all','files','全部笔记',t.shelf.notes.length),everything('pinned','pin','已置顶',t.shelf.notes.filter(n=>n.r.pinned).length)],
  may:f=>!(state.edit&&t.shelf.below(f.id).includes(state.edit.folder)&&!leave()),menu:hooks.menu,kept:()=>keep(),draw:()=>draw()});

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
   tree.drag(row,{item:n.id},n.r.title);row.oncontextmenu=e=>noteMenu(e,n,row);return row;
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
  const place=h('button',{class:'nb-in',title:'换一个文件夹',onclick:async()=>{const to=await t.pick('放进哪个文件夹',e.folder);if(to){e.folder=to;label.textContent=t.shelf.pathText(to);tree.draw();}}},icon('folder'),label,icon('chevron-down'));
  const title=h('input',{class:'nb-title',value:e.title,placeholder:'标题','aria-label':'标题',maxLength:200,oninput:()=>{e.title=title.value;},onkeydown:k=>{if(k.key==='Enter'&&!k.isComposing){k.preventDefault();editor.start();}}}),tag=h('input',{class:'nb-in',value:e.tag,placeholder:'标签','aria-label':'标签',maxLength:40,oninput:()=>{e.tag=tag.value;}});
  pane.replaceChildren(h('div',{class:'nb-edit-top'},place,tag),editor.bar,h('div',{class:'nb-scroll'},h('div',{class:'nb-paper'},title,editor.frame)),h('div',{class:'editor-actions'},h('button',{title:'取消编辑（Esc）',onclick:()=>cancel()},icon('x'),'取消'),h('button',{class:'primary',title:'保存（Ctrl+S）',onclick:()=>save()},icon('check'),'保存')));
  tree.draw();drawList();grid.classList.add('editing');if(e.id)editor.start();else title.focus();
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
  finish();state.note=id;t.refresh();if(state.sel.type!=='folder'||!t.shelf.below(state.sel.id).includes(e.folder)||state.query)state.sel={type:'folder',id:e.folder};state.query=search.value='';tree.reveal(e.folder);draw();keep();
 }
 // Saving to the disk failed: the text goes back into the editor.
 hooks.failed=(id,value)=>{if(state.edit)return;t.refresh();const n=t.shelf.note(id),e={...t.begin(n,value.folder),title:value.title,tag:value.tag,folder:value.folder,body:value.body,filled:null,id:n?id:null,unsaved:true};edit(e);e.filled=n?.r||null;};

 // Opens one note, from another list of the app.
 function show(id){
  if(!leave())return;t.refresh();const n=t.shelf.note(id);
  if(n){state.query=search.value='';state.everywhere=false;state.note=id;if(!listed().includes(n)){state.sel={type:'folder',id:n.folder};state.deep=true;tree.reveal(n.folder);}}
  draw();keep();items.querySelector('.active')?.scrollIntoView({block:'nearest'});
 }
 function draw(){
  if(tree.dragging())return;t.refresh();
  if(state.sel.type==='folder'&&!t.shelf.folder(state.sel.id))state.sel={type:'all'};
  if(!t.shelf.note(state.note))state.note=listed()[0]?.id||null;
  tree.draw();drawList();drawNote();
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
   round('ellipsis-vertical','更多',e=>menu(e.currentTarget,[n.r.pinned?'pin-off':'pin',n.r.pinned?'取消置顶':'置顶',()=>t.pin(now())],['folder-input','移动到…',()=>t.moveTo(now())],['copy','复制全文',()=>t.copyNote(now())],['share','导出',()=>hooks.share(now().r)],null,['trash-2','删除',()=>{const gone=now();shut();t.drop(gone);}]))),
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
